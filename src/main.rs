//! SSI HRA - program start, project handling and all page logic (Slint UI). Created 2026-11-30 (UTC+7).
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).
//!
//! # The desktop program `ssi-hra`
//!
//! How a Slint program works (for beginners): the whole user interface is described in `ui/app.slint`. At build time
//! `build.rs` compiles it into Rust code, which `slint::include_modules!()` pastes in here. That code provides the
//! window type `AppWindow` and two "globals": `S` (state - all properties the pages show, plus callbacks such as
//! `on_new_project`) and `Bridge` (callbacks of the generic table component). The Rust side
//!
//! 1. **writes properties** (e.g. `s.set_kpis(...)`) - Slint redraws automatically when a property changes, and
//! 2. **reacts to callbacks** (e.g. `s.on_export_pdf(move || ...)`) - registered once in `wire` and
//!    `grids::wire_grids`.
//!
//! All program state lives in one `App` value shared as `Ctx` = `Rc<RefCell<App>>`. Callbacks borrow it with
//! `borrow_mut()` for a short time. **Important rule:** never keep a borrow while a message box or file dialog is open -
//! those run a nested event loop, other callbacks may fire, and a second borrow would panic. That is why many callbacks
//! first collect what they need in a `{ ... }` block, release the borrow, show the dialog, and borrow again.
//!
//! Page indices (also used by the test hook `HRA_PAGE`): 0 Dashboard, 1 Project, 2 Hazards, 3 Analysis, 4 Checks,
//! 5 Risk Charts, 6 RC / HC, 7 Actions, 8 Risk Matrix, 9 Terms & Spelling, 10 Settings, 11 Backup / Restore, 12 Help,
//! 13 About.
//!
//! The release build has no console window (`windows_subsystem = "windows"`); debug builds keep the console so that
//! `eprintln!` messages (e.g. SQL errors) are visible.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Pastes in the Rust code generated from ui/app.slint (AppWindow, globals S and Bridge, structs such as Kpi, Cell, Grid).
slint::include_modules!();

/// Table engine of the UI (see grids.rs).
mod grids;

use grids::GridState;
use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
use slint::{Color, ComponentHandle, Model, ModelRc, SharedString, VecModel};
use ssi_hra::db;
use ssi_hra::db::{backup, risk_colors, Db, Lock, LIST_NAMES, META_FIELDS, V};
use ssi_hra::{docx, export, help_data, importer, logic, p, pdf, report, template_export, terms};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

// Program name, version (also in Cargo.toml and installer.iss - keep all three equal) and copyright line.
pub const APP_NAME: &str = "SSI HRA";
pub const APP_VERSION: &str = "2.4.0 (2026-12-03)";
pub const APP_COPYRIGHT: &str = "© 2026 System Safety, Inc. - MIT License";

// License texts shown on the About page, built into the program.
static LICENSE_TXT: &str = include_str!("../assets/LICENSE.txt");
static NOTICES_TXT: &str = include_str!("../THIRD_PARTY_NOTICES.txt");

/// Names of the main pages (Backup / Restore and About were added later as pages 11 and 13; the UI holds the full list).
pub const PAGES: [&str; 12] = ["Dashboard", "Project", "Hazards", "Analysis", "Checks", "Risk Charts", "RC / HC", "Actions", "Risk Matrix",
                               "Terms & Spelling", "Settings", "Help"];

// ------------------------------------------------------------------ small helpers
/// &str -> Slint string.
pub fn ss(s: &str) -> SharedString {
    SharedString::from(s)
}
/// "#RRGGBB" -> Slint colour (black if invalid).
pub fn hexcol(h: &str) -> Color {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
    Color::from_rgb_u8(((v >> 16) & 255) as u8, ((v >> 8) & 255) as u8, (v & 255) as u8)
}
/// Vec -> Slint model (the list type that Slint properties use for repeated elements).
pub fn vm<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}
/// List of strings -> Slint model of strings (autocomplete lists, recent files).
fn sv(v: &[String]) -> ModelRc<SharedString> {
    vm(v.iter().map(|s| ss(s)).collect())
}

/// Information message box (blocks until OK). Do not call while holding a borrow of the App.
pub fn info(text: &str) {
    MessageDialog::new().set_title(APP_NAME).set_description(text).set_level(MessageLevel::Info).set_buttons(MessageButtons::Ok).show();
}
/// Error message box.
pub fn error(text: &str) {
    MessageDialog::new().set_title(APP_NAME).set_description(text).set_level(MessageLevel::Error).set_buttons(MessageButtons::Ok).show();
}
/// Yes / No question; true = Yes.
pub fn ask(text: &str) -> bool {
    MessageDialog::new().set_title(APP_NAME).set_description(text).set_level(MessageLevel::Warning).set_buttons(MessageButtons::YesNo).show()
        == MessageDialogResult::Yes
}

// ------------------------------------------------------------------ configuration (recent files, window size)
#[derive(serde::Serialize, serde::Deserialize, Default, Clone)]
/// Per-user settings in `%APPDATA%\SSI HRA\config_rs.json`: recent projects (max. 10) and the last window size.
/// `#[serde(default)]` lets older files without a field still load.
struct Config {
    #[serde(default)]
    recent: Vec<String>,
    #[serde(default)]
    width: Option<f32>,
    #[serde(default)]
    height: Option<f32>,
}

/// `%APPDATA%\SSI HRA` (current folder if APPDATA is not set). This is the `/SSI HRA/` folder ignored in .gitignore.
fn config_dir() -> PathBuf {
    std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(".")).join("SSI HRA")
}
/// Reads the config file (defaults if missing or damaged).
fn load_cfg() -> Config {
    std::fs::read_to_string(config_dir().join("config_rs.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
/// Writes the config file (errors are ignored - the settings are only a convenience).
fn save_cfg(c: &Config) {
    let _ = std::fs::create_dir_all(config_dir());
    let _ = std::fs::write(config_dir().join("config_rs.json"), serde_json::to_string_pretty(c).unwrap_or_default());
}
/// Folder for the first file dialog: the business OneDrive, else OneDrive, else the user's home folder.
fn default_dir() -> PathBuf {
    for v in ["OneDriveCommercial", "OneDrive", "USERPROFILE", "HOME"] {
        if let Ok(p) = std::env::var(v) {
            return PathBuf::from(p);
        }
    }
    PathBuf::from(".")
}

// ------------------------------------------------------------------ tree nodes (analysis)
#[derive(Clone, Debug, PartialEq)]
/// One entry of the analysis tree: H(hazard id), C(hazard id, cause text) - causes are grouped by text, not stored
/// separately - and L(risk line id) = one technical source with its ratings and controls.
pub enum Node {
    H(i64),
    C(i64, String),
    L(i64),
}

/// Which action the small text-input dialog belongs to: new hazard (optionally above a hazard) or new cause for a hazard.
pub enum Dlg {
    NewHazard(Option<i64>),
    NewCause(i64),
}

// ------------------------------------------------------------------ application state
/// The complete state of the running program (one instance, shared as [`Ctx`]).
pub struct App {
    /// The window (weak reference, so the App does not keep the window alive).
    pub ui: slint::Weak<AppWindow>,
    /// The open project (None on the welcome screen).
    pub db: Option<Db>,
    /// Lock file of the open project (released when another project is opened or the program ends).
    lock: Option<Lock>,
    /// Recent files and window size.
    cfg: Config,
    /// State of every table by table id.
    pub grids: HashMap<&'static str, GridState>,
    /// Risk line shown in the editor of the Analysis page.
    pub line_id: Option<i64>,
    /// Hazard selected in the tree.
    hz_sel: Option<i64>,
    /// Expanded hazards in the tree; `collapsed_causes` = collapsed cause groups (causes are expanded by default).
    expanded: HashSet<i64>,
    collapsed_causes: HashSet<(i64, String)>,
    /// Visible tree entries in display order (index = row in the UI); `tree_sel` = selected entry; `tree_edit` = row being renamed.
    tree: Vec<Node>,
    tree_sel: Option<Node>,
    tree_edit: Option<usize>,
    /// Change counters sent to the UI so it knows when to scroll / reload (tree, line editor, profile editor).
    tree_seq: i32,
    line_seq: i32,
    p_seq: i32,
    /// Analysis page shows the flat table instead of tree + editor.
    flat_view: bool,
    /// Purpose of the open text-input dialog.
    dlg: Option<Dlg>,
    /// Risk Matrix page: profile ids of the library list, selected library entry, ids of the "active profile" drop-down.
    lib_pids: Vec<i64>,
    lib_index: usize,
    profile_ids: Vec<i64>,
    /// Terms page: selected field; Settings page: selected pick list.
    pub field_index: usize,
    pub list_index: usize,
    /// Last scan of the Terms page: near-duplicate pairs, spelling issues and the chosen replacement per word.
    pub pairs: Vec<terms::Pair>,
    pub issues: Vec<terms::Issue>,
    pub repl: HashMap<String, String>,
    /// Models of the Project text sections (kept so single items can be updated without rebuilding the page).
    scope_model: Vec<Rc<VecModel<ScopeItem>>>,
    /// Hazard ids in the order of the hazard drop-down of the line editor.
    hz_ids: Vec<i64>,
}

/// Shared, mutable access to the App from all callbacks (single-threaded: Rc + RefCell).
pub type Ctx = Rc<RefCell<App>>;

impl App {
    /// The window (panics only if it was already closed).
    pub fn ui(&self) -> AppWindow {
        self.ui.upgrade().expect("window")
    }
    /// The open project. Only call when a project is open - callbacks check `a.db.is_none()` first.
    pub fn db(&self) -> &Db {
        self.db.as_ref().expect("project open")
    }
    /// Switches to a page and loads its content.
    pub fn go(&mut self, page: usize) {
        self.ui().global::<S>().set_page(page as i32);
        self.refresh_page(page);
    }
    /// Text in the status line at the bottom of the window.
    pub fn status(&self, t: &str) {
        self.ui().global::<S>().set_status(ss(t));
    }

    /// Reloads the content of a page from the database (pages are only filled when shown - this keeps the app fast).
    pub fn refresh_page(&mut self, page: usize) {
        if self.db.is_none() {
            return;
        }
        match page {
            0 => self.refresh_dashboard(),
            1 => self.refresh_project(),
            2 => self.refresh_grid("hazards"),
            3 => self.refresh_analysis(),
            4 => self.refresh_grid("checks"),
            5 => self.refresh_charts(),
            6 => { self.refresh_grid("rc"); self.refresh_grid("hc"); }
            7 => self.refresh_grid("actions"),
            8 => self.refresh_matrix(),
            9 => self.refresh_terms(),
            10 => self.refresh_settings(),
            11 => self.refresh_backups(),
            _ => {}
        }
    }
    /// Reloads the page that is currently shown.
    pub fn refresh_current(&mut self) {
        let p = self.ui().global::<S>().get_page() as usize;
        self.refresh_page(p);
    }

    // ---------------------------------------------------------------- backup / restore
    /// Backup / Restore page: list of backup copies (newest first), the backup folder, no selection.
    pub fn refresh_backups(&mut self) {
        let path = match self.db.as_ref() { Some(d) => d.path.clone(), None => return };
        let list = db::list_backups(&path);
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_backup_folder(ss(&db::backup_folder(&path).to_string_lossy()));
        s.set_backups(vm(list.iter().map(|(_, n, w, kb, k)| BackupItem { name: ss(n), when: ss(w), size: ss(&format!("{kb} kB")), kind: ss(k) }).collect()));
        s.set_backup_sel(-1);
    }

    // ---------------------------------------------------------------- dashboard
    /// Dashboard: 8 key-figure tiles, the two small risk matrices (before / after) and a statistics text.
    fn refresh_dashboard(&mut self) {
        let db = self.db();
        let d = logic::dashboard(db);
        // f = number without ".0" for whole numbers, one decimal otherwise, "-" if missing; k = one key-figure tile.
        let f = |v: Option<f64>| v.map(|x| if x.fract() == 0.0 { format!("{}", x as i64) } else { format!("{:.1}", x) }).unwrap_or("-".into());
        let red = hexcol("#C62828");
        let dark = hexcol("#263238");
        let k = |t: &str, v: String, s: String, c: Color| Kpi { title: ss(t), value: ss(&v), sub: ss(&s), color: c };
        let kpis = vec![
            k("Hazards (active)", d.hazards_active.to_string(), format!("{} dropped, {} not analysed", d.hazards_dropped, d.not_analysed), dark),
            k("Risk lines (bundles)", d.lines.to_string(), format!("{} causes ({} unique)", d.causes, d.unique_causes), dark),
            k("Risk control measures", d.controls.to_string(), format!("{} unique, {} create new hazards", d.unique_controls, d.new_hazards), dark),
            k("Average RPN before", f(d.pre.avg), format!("min {} / median {} / max {}", f(d.pre.min), f(d.pre.median), f(d.pre.max)), dark),
            k("Average RPN after", f(d.post.avg), format!("min {} / median {} / max {}", f(d.post.min), f(d.post.median), f(d.post.max)), dark),
            k("Intolerable residual risks", d.it_post.to_string(), format!("{} risk lines without residual rating", d.no_post), if d.it_post > 0 { red } else { dark }),
            k("Open checks", d.open_checks.to_string(), "see page Checks".into(), if d.open_checks > 0 { red } else { dark }),
            k("Overall residual risk acceptable?", d.overall.clone(), format!("{}  |  {}", d.profile, d.basis.split(" (").next().unwrap_or("")),
              match d.overall.as_str() { "YES" => hexcol("#2E7D32"), "NO" => red, _ => dark }),
        ];
        let m = logic::matrix(db, None, false);
        let mpre = mcells(&m, &logic::matrix_counts(db, true));
        let mpost = mcells(&m, &logic::matrix_counts(db, false));
        // Code -> name of MS and allocation, to explain the codes in the statistics text.
        let ms: HashMap<String, String> = logic::list_items(db, "ms").iter().map(|r| (if r.s("code").is_empty() { r.s("name") } else { r.s("code") }, r.s("name"))).collect();
        let al: HashMap<String, String> = logic::list_items(db, "alloc").iter().map(|r| (if r.s("code").is_empty() { r.s("name") } else { r.s("code") }, r.s("name"))).collect();
        let mut t = String::from("Risk class per risk line   (before → after)\n");
        for c in &d.classes {
            t += &format!("   {:<6}  {:>4}  →  {:>4}\n", c, d.class_pre.get(*c).unwrap_or(&0), d.class_post.get(*c).unwrap_or(&0));
        }
        t += &format!("\nRisk reduction\n   avg {}, min {}, max {}\n", f(d.rr.avg), f(d.rr.min), f(d.rr.max));
        t += &format!("\nSeverity of active hazards\n   avg {}, min {}, max {}\n", f(d.sev.avg), f(d.sev.min), f(d.sev.max));
        t += &format!("\nObservable  Y {} / N {}     R/B confirmed {}\n", d.observable_y, d.observable_n, d.rb);
        t += "\nMitigation strategy\n";
        for (k, v) in &d.ms {
            t += &format!("   {} {}   {}\n", k, ms.get(k).cloned().unwrap_or_default(), v);
        }
        t += "\nAllocation\n";
        for (k, v) in &d.alloc {
            t += &format!("   {} {}   {}\n", k, al.get(k).cloned().unwrap_or_default(), v);
        }
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_kpis(vm(kpis));
        s.set_m_pre(vm(mpre));
        s.set_m_post(vm(mpost));
        s.set_stats(ss(&t));
    }

    // ---------------------------------------------------------------- project
    /// Project page: header fields, one model of text sections per tab (with unknown words for the spell hints) and all
    /// tables of the tabs (team, revisions, users, references, characteristics, hazard examples, essential performance, software).
    fn refresh_project(&mut self) {
        let db = self.db();
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_meta_labels(vm(META_FIELDS.iter().map(|(_, l)| ss(l)).collect()));
        s.set_meta_values(vm(META_FIELDS.iter().map(|(k, _)| ss(&db.meta(k))).collect()));
        s.set_profile_label(ss(&logic::profile_label(db)));
        s.set_file_path(ss(&db.path));
        let all = report::shown_sections();
        let mut models = vec![];
        for (g, secs) in report::GROUPS.iter() {
            let items: Vec<ScopeItem> = secs.iter().map(|sec| {
                let txt = db.vals("SELECT text FROM scope WHERE section=?", p![*sec]);
                let idx = all.iter().position(|x| x == sec).unwrap_or(0) as i32;
                ScopeItem { title: ss(sec), words: vm(words(db, &txt)), text: ss(&txt), idx, hint: ss(report::hint(sec)) }
            }).collect();
            let m = Rc::new(VecModel::from(items));
            match *g {
                "Intended use" => s.set_scope_iu(ModelRc::from(m.clone())),
                "Scope" => s.set_scope_sc(ModelRc::from(m.clone())),
                "Safe state" => s.set_scope_ss(ModelRc::from(m.clone())),
                _ => s.set_scope_sw(ModelRc::from(m.clone())),
            }
            models.push(m);
        }
        self.scope_model = models;
        drop(s);
        for g in ["team", "revs", "users", "refs", "chars", "hzex", "ep", "sw"] {
            self.refresh_grid(g);
        }
    }

    // ---------------------------------------------------------------- analysis
    /// Analysis page: flat table (if chosen), the tree, and the line editor - or the hazard summary if no line is selected
    /// (also if the selected line was deleted meanwhile).
    pub fn refresh_analysis(&mut self) {
        if self.flat_view {
            self.refresh_grid("flat");
        }
        self.build_tree();
        if let Some(l) = self.line_id {
            if self.db().vali("SELECT COUNT(*) FROM risk_lines WHERE id=?", p![l]).unwrap_or(0) == 0 {
                self.line_id = None;
            }
        }
        if self.line_id.is_some() {
            self.load_line();
        } else {
            self.show_hazard(self.hz_sel);
        }
    }

    /// Builds the analysis tree: hazard (level 0) -> cause group (level 1) -> technical source = risk line (level 2).
    /// Each row shows a chip: hazard = severity or "not analysed" (red) / "dropped"; line = "risk before → after" coloured
    /// by the residual risk; rows with open checks are red with the checks as tooltip. Only expanded branches are listed.
    pub fn build_tree(&mut self) {
        let db = self.db();
        let nums = logic::hazard_numbers(db);
        let ls = logic::lines(db, None, None);
        let mut by_h: HashMap<i64, Vec<&logic::Line>> = HashMap::new();
        for l in &ls {
            by_h.entry(l.hazard_id).or_default().push(l);
        }
        let mut nodes = vec![];
        let mut rows = vec![];
        let transparent = Color::from_argb_u8(0, 0, 0, 0);
        let sel = self.tree_sel.clone();
        let mut sel_index = -1;
        for h in logic::hazard_rows(db) {
            let hid = h.id();
            let dropped = h.s("status") == "Dropped";
            let children = by_h.get(&hid);
            let expanded = self.expanded.contains(&hid);
            let node = Node::H(hid);
            if Some(&node) == sel.as_ref() { sel_index = rows.len() as i32; }
            rows.push(TreeRow {
                level: 0, text: ss(&format!("H-{}  {}", nums.get(&hid).unwrap_or(&0), h.s("situation"))),
                risk: ss(&if dropped { "dropped".to_string() } else if children.is_none() { "not analysed".into() } else { format!("S{}", h.s("severity")) }),
                risk_bg: if children.is_none() && !dropped { hexcol("#FFEBEE") } else { hexcol("#ECEFF1") },
                risk_fg: if children.is_none() && !dropped { hexcol("#C62828") } else { hexcol("#37474F") },
                bold: true, red: false, grey: dropped, expanded, has_children: children.is_some(), selected: Some(&node) == sel.as_ref(),
                tip: SharedString::new(),
            });
            nodes.push(node);
            if !expanded {
                continue;
            }
            // Group the lines of the hazard by cause text (in first-appearance order).
            let mut causes: Vec<(String, Vec<&logic::Line>)> = vec![];
            for l in children.cloned().unwrap_or_default() {
                let ck = l.cause.trim().to_string();
                match causes.iter_mut().find(|c| c.0 == ck) {
                    Some(c) => c.1.push(l),
                    None => causes.push((ck, vec![l])),
                }
            }
            for (ck, cl) in causes {
                let cexp = !self.collapsed_causes.contains(&(hid, ck.clone()));
                let node = Node::C(hid, ck.clone());
                if Some(&node) == sel.as_ref() { sel_index = rows.len() as i32; }
                rows.push(TreeRow {
                    level: 1, text: ss(if ck.is_empty() { "(cause missing)" } else { &ck }), risk: SharedString::new(), risk_bg: transparent, risk_fg: transparent,
                    bold: false, red: ck.is_empty(), grey: false, expanded: cexp, has_children: true, selected: Some(&node) == sel.as_ref(), tip: SharedString::new(),
                });
                nodes.push(node);
                if !cexp {
                    continue;
                }
                for l in cl {
                    let node = Node::L(l.id);
                    let (bg, fg) = risk_colors(&l.post_risk).unwrap_or(("#ECEFF1", "#37474F"));
                    if Some(&node) == sel.as_ref() { sel_index = rows.len() as i32; }
                    rows.push(TreeRow {
                        level: 2, text: ss(if l.source.is_empty() { "(no technical source)" } else { &l.source }),
                        risk: ss(&format!("{} → {}", if l.pre_risk.is_empty() { "?" } else { &l.pre_risk }, if l.post_risk.is_empty() { "?" } else { &l.post_risk })),
                        risk_bg: hexcol(bg), risk_fg: hexcol(fg), bold: false, red: !l.checks.is_empty(), grey: false, expanded: false, has_children: false,
                        selected: Some(&node) == sel.as_ref(), tip: ss(&l.checks.join("; ")),
                    });
                    nodes.push(node);
                }
            }
        }
        self.tree = nodes;
        self.tree_seq += 1;
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_tree(vm(rows));
        s.set_tree_edit_index(self.tree_edit.map(|x| x as i32).unwrap_or(-1));
        s.set_tree_scroll_to(sel_index);
        s.set_tree_scroll_seq(self.tree_seq);
        s.set_flat_view(self.flat_view);
    }

    /// The hazard a tree entry belongs to.
    fn hazard_of(&self, n: &Node) -> Option<i64> {
        match n {
            Node::H(h) | Node::C(h, _) => Some(*h),
            Node::L(l) => self.db().vali("SELECT hazard_id FROM risk_lines WHERE id=?", p![*l]),
        }
    }

    /// select a line (and expand its hazard / cause)
    pub fn goto_line(&mut self, lid: i64) {
        let r = self.db().q1("SELECT hazard_id, cause FROM risk_lines WHERE id=?", p![lid]);
        if let Some(r) = r {
            let h = r.i("hazard_id").unwrap_or(0);
            self.expanded.insert(h);
            self.collapsed_causes.remove(&(h, r.s("cause").trim().to_string()));
            self.hz_sel = Some(h);
        }
        self.line_id = Some(lid);
        self.tree_sel = Some(Node::L(lid));
        self.refresh_analysis();
    }

    /// Right side of the Analysis page when no line is selected: summary of the hazard and a hint how to add a line.
    fn show_hazard(&mut self, hz: Option<i64>) {
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_line_selected(false);
        let txt = match hz.and_then(|h| self.db().q1("SELECT * FROM hazards WHERE id=?", p![h])) {
            Some(h) => {
                let n = logic::hazard_numbers(self.db()).get(&h.id()).copied().unwrap_or(0);
                let sev = logic::severity(self.db()).get(&h.i("severity").unwrap_or(0)).cloned().unwrap_or("-".into());
                format!("H-{n}  {}\n\n{}\n\nHarm: {}     Severity: {} (S{})     Latency: {}\n\nClick '+ First risk line' (or '+ Risk line') to add a hazard cause with its technical source.",
                        h.s("situation"), h.s("description"), if h.s("harm").is_empty() { "-".into() } else { h.s("harm") }, sev,
                        if h.s("severity").is_empty() { "?".into() } else { h.s("severity") }, if h.s("latency").is_empty() { "-".into() } else { h.s("latency") })
            }
            None => "Select a hazard, cause or technical source on the left.".into(),
        };
        s.set_hazard_info(ss(&txt));
    }

    /// Fills the line editor: hazard drop-down, cause and source (with autocomplete lists), likelihood drop-downs
    /// (index 0 = empty), the optional severity after control (index 0 = "same as hazard"), bundle note, chips and the controls table.
    pub fn load_line(&mut self) {
        let lid = match self.line_id { Some(l) => l, None => return };
        let db = self.db();
        let l = match logic::lines(db, None, None).into_iter().find(|x| x.id == lid) { Some(l) => l, None => return };
        let nums = logic::hazard_numbers(db);
        let hz = logic::hazard_rows(db);
        let hz_ids: Vec<i64> = hz.iter().map(|h| h.id()).collect();
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_hz_names(vm(hz.iter().map(|h| ss(&format!("H-{}  {}", nums.get(&h.id()).unwrap_or(&0), h.s("situation")))).collect()));
        s.set_hz_index(hz_ids.iter().position(|x| *x == l.hazard_id).map(|x| x as i32).unwrap_or(-1));
        s.set_cause_text(ss(&l.cause));
        s.set_cause_all(sv(&terms::values(db, "cause")));
        s.set_source_text(ss(&l.source));
        s.set_source_all(sv(&terms::values(db, "source")));
        let mut lik = vec![ss("")];
        lik.extend(logic::likelihood_choices(db).into_iter().map(|(_, t)| ss(&t)));
        s.set_lik_names(vm(lik));
        s.set_pre_index(l.pre_l.unwrap_or(0) as i32);
        s.set_post_index(l.post_l.unwrap_or(0) as i32);
        let sev = logic::severity(db);
        let mut sn = vec![ss(&format!("same as hazard: {}", l.s.map(|x| format!("{x} {}", sev.get(&x).cloned().unwrap_or_default())).unwrap_or("-".into())))];
        for (k, v) in &sev { sn.push(ss(&format!("{k} {v}"))); }
        s.set_sev_names(vm(sn));
        let keys: Vec<i64> = sev.keys().copied().collect();
        s.set_post_s_index(l.post_s.and_then(|x| keys.iter().position(|k| *k == x)).map(|i| i as i32 + 1).unwrap_or(0));
        s.set_post_s_changed(l.post_s.is_some());
        s.set_note_text(ss(&l.bundle_note));
        s.set_line_selected(true);
        drop(s);
        self.hz_ids = hz_ids;
        self.line_seq += 1;
        self.ui().global::<S>().set_line_seq(self.line_seq);
        self.update_chips(&l);
        self.refresh_grid("controls");
    }

    /// The rating chips of the line editor: "S x L = RPN class" before and after (coloured), risk reduction, open checks,
    /// and the unknown-word hints for the bundle note and the texts of the line.
    pub fn update_chips(&self, l: &logic::Line) {
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        let chip = |sv: Option<i64>, lv: Option<i64>, rpn: Option<i64>, risk: &str| -> (String, Color, Color) {
            let (bg, fg) = risk_colors(risk).unwrap_or(("#ECEFF1", "#37474F"));
            (format!("S {} × L {} = RPN {}   {}", sv.map(|x| x.to_string()).unwrap_or("?".into()), lv.map(|x| x.to_string()).unwrap_or("?".into()),
                     rpn.map(|x| x.to_string()).unwrap_or("-".into()), risk),
             hexcol(bg), hexcol(fg))
        };
        let (t, b, f) = chip(l.s, l.pre_l, l.pre_rpn, &l.pre_risk);
        s.set_pre_chip(ss(&t));
        s.set_pre_bg(b);
        s.set_pre_fg(f);
        let (t, b, f) = chip(l.post_s.or(l.s), l.post_l, l.post_rpn, &l.post_risk);
        s.set_post_chip(ss(&t));
        s.set_post_bg(b);
        s.set_post_fg(f);
        s.set_rr_chip(ss(&format!("Risk reduction RR = {}", l.rr.map(|x| x.to_string()).unwrap_or("-".into()))));
        s.set_check_text(ss(&if l.checks.is_empty() { String::new() } else { format!("Check: {}", l.checks.join("; ")) }));
        let db = self.db();
        s.set_note_words(vm(words(db, &l.bundle_note)));
        let mut txt = format!("{} \n {}", l.cause, l.source);
        for c in logic::controls(db, l.id) {
            txt += &format!(" \n {} \n {}", c.s("measure"), c.s("requirement"));
        }
        s.set_line_words(vm(words(db, &txt)));
    }

    /// The selected risk line with all calculated values (None if no line is selected).
    pub fn current_line(&self) -> Option<logic::Line> {
        let lid = self.line_id?;
        logic::lines(self.db(), None, None).into_iter().find(|x| x.id == lid)
    }

    // ---------------------------------------------------------------- charts
    /// Risk Charts page: bubble matrices before / after and the risk reduction histogram with ~6 axis ticks (same scale as the PDF).
    fn refresh_charts(&mut self) {
        let db = self.db();
        let m = logic::matrix(db, None, false);
        let pre = logic::matrix_counts(db, true);
        let post = logic::matrix_counts(db, false);
        let sev = logic::severity(db);
        let lik = logic::likelihood(db);
        let rr = logic::rr_distribution(db);
        let mx = rr.iter().copied().max().unwrap_or(0).max(1);
        let step = ((mx as f32 / 6.0).ceil() as usize).max(1);
        let top_v = step * ((mx as f32 / step as f32).ceil() as usize);
        let mut ticks = vec![];
        let mut v = top_v as i64;
        while v >= 0 {
            ticks.push(ss(&v.to_string()));
            v -= step as i64;
        }
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_c_pre(vm(mcells(&m, &pre)));
        s.set_c_post(vm(mcells(&m, &post)));
        s.set_max_pre(pre.values().copied().max().unwrap_or(1) as i32);
        s.set_max_post(post.values().copied().max().unwrap_or(1) as i32);
        s.set_sev_labels(vm((1..=5).rev().map(|k| ss(&format!("{}  {}", k, sev.get(&k).cloned().unwrap_or_default()))).collect()));
        s.set_lik_labels(vm((1..=5).map(|k| ss(&format!("{}  {}", k, lik.get(&k).cloned().unwrap_or_default()))).collect()));
        s.set_rr_values(vm(rr.iter().map(|x| *x as i32).collect()));
        s.set_rr_ticks(vm(ticks));
        s.set_rr_top(top_v as i32);
    }

    // ---------------------------------------------------------------- risk matrix
    /// Risk Matrix page: regulatory basis with explanation, active profile with its matrix, the profile library (with the number
    /// of IT cells; the active one is marked) and the editor of the selected library profile (cells, name, rationale).
    fn refresh_matrix(&mut self) {
        let profs = self.db().q("SELECT * FROM profiles ORDER BY pos, id", p![]);
        let act = logic::active_profile(self.db());
        let act_id = act.as_ref().map(|a| a.id()).unwrap_or(0);
        self.profile_ids = profs.iter().map(|p| p.id()).collect();
        self.lib_pids = self.profile_ids.clone();
        if self.lib_index >= self.lib_pids.len() {
            self.lib_index = self.lib_pids.iter().position(|x| *x == act_id).unwrap_or(0);
        }
        self.p_seq += 1;
        let db = self.db();
        let b = logic::basis(db);
        let sev = logic::severity(db);
        let lik = logic::likelihood(db);
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_basis_names(vm(logic::BASIS.iter().map(|x| ss(x.1)).collect()));
        s.set_basis_index(if b == "EU" { 0 } else { 1 });
        s.set_basis_hint(ss(if b == "EU" {
            "EU MDR: risks must be reduced as far as possible (Annex I GSPR 1, 2, 4, 8). Only IT (intolerable) and AFAP are used - ALARP and BA cells of a profile are evaluated as AFAP. Every risk line needs risk control measures."
        } else {
            "ISO 14971 / FDA: all four classes IT / ALARP / AFAP / BA are used as defined in the profile. For devices placed on the EU market select EU MDR."
        }));
        s.set_profile_names(vm(profs.iter().map(|p| ss(&p.s("name"))).collect()));
        s.set_active_index(self.profile_ids.iter().position(|x| *x == act_id).map(|x| x as i32).unwrap_or(0));
        s.set_active_why(ss(&act.as_ref().map(|a| a.s("rationale")).unwrap_or_default()));
        s.set_active_cells(vm(mcells(&logic::matrix(db, Some(act_id), false), &HashMap::new())));
        s.set_m_sev_labels(vm((1..=5).rev().map(|k| ss(&format!("{}  {}", k, sev.get(&k).cloned().unwrap_or_default()))).collect()));
        s.set_m_lik_labels(vm((1..=5).map(|k| ss(&format!("{}  {}", k, lik.get(&k).cloned().unwrap_or_default()))).collect()));
        s.set_lib_items(vm(profs.iter().map(|p| {
            let n = db.vali("SELECT COUNT(*) FROM profile_cells WHERE profile_id=? AND code='IT'", p![p.id()]).unwrap_or(0);
            ss(&format!("{}   ({} IT){}", p.s("name"), n, if p.id() == act_id { "   ◄ active" } else { "" }))
        }).collect()));
        s.set_lib_index(self.lib_index as i32);
        let cur = self.lib_pids.get(self.lib_index).copied().unwrap_or(0);
        let pr = db.q1("SELECT * FROM profiles WHERE id=?", p![cur]);
        s.set_p_name(ss(&pr.as_ref().map(|x| x.s("name")).unwrap_or_default()));
        s.set_p_why(ss(&pr.as_ref().map(|x| x.s("rationale")).unwrap_or_default()));
        s.set_edit_cells(vm(mcells(&logic::matrix(db, Some(cur), false), &HashMap::new())));
        s.set_class_codes(vm(logic::classes(db).iter().map(|c| ss(c)).collect()));
        s.set_p_seq(self.p_seq);
    }

    // ---------------------------------------------------------------- terms
    /// Terms & Spelling page: tab 0 = near-duplicate pairs of the chosen field; tab 1 = spell check (first suggestion pre-selected).
    pub fn refresh_terms(&mut self) {
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_field_names(vm(terms::FIELDS.iter().map(|f| ss(f.3)).collect()));
        s.set_field_index(self.field_index as i32);
        let tab = s.get_terms_tab();
        drop(s);
        if tab == 0 {
            self.pairs = terms::similar_pairs(self.db(), terms::FIELDS[self.field_index].0);
            self.ui().global::<S>().set_pairs_count(ss(&format!("{} similar pair(s)", self.pairs.len())));
            self.refresh_grid("pairs");
        } else {
            if !terms::speller_ok() {
                self.ui().global::<S>().set_spell_count(ss("Spell checker not available."));
                return;
            }
            self.issues = terms::spelling_issues(self.db());
            self.repl = self.issues.iter().map(|i| (i.word.clone(), i.suggestions.first().cloned().unwrap_or_default())).collect();
            self.ui().global::<S>().set_spell_count(ss(&format!("{} unknown word(s)", self.issues.len())));
            self.refresh_grid("spell");
        }
    }

    // ---------------------------------------------------------------- settings
    /// Settings page: pick lists, severity / likelihood scales, risk classes, change log.
    pub fn refresh_settings(&mut self) {
        let ui_ = self.ui();
        let s = ui_.global::<S>();
        s.set_list_names(vm(LIST_NAMES.iter().map(|x| ss(x.1)).collect()));
        s.set_list_index(self.list_index as i32);
        drop(s);
        for g in ["lists", "sev", "lik", "classes", "log"] {
            self.refresh_grid(g);
        }
    }
}

/// 25 matrix cells, row-major (severity 5..1, likelihood 1..5)
///
/// Each cell carries severity, likelihood, class code, colours and `n` = number of risk lines (for the bubbles).
pub fn mcells(m: &logic::Matrix, counts: &HashMap<(i64, i64), usize>) -> Vec<MCell> {
    let mut out = vec![];
    for s in (1..=5).rev() {
        for l in 1..=5 {
            let code = m.get(&(s, l)).cloned().unwrap_or_default();
            let (bg, fg) = risk_colors(&code).unwrap_or(("#ECEFF1", "#212121"));
            out.push(MCell { s: s as i32, l: l as i32, code: ss(&code), bg: hexcol(bg), fg: hexcol(fg), n: *counts.get(&(s, l)).unwrap_or(&0) as i32 });
        }
    }
    out
}

/// Up to 12 unknown words of a text with their first suggestion - shown as clickable hints below text fields.
pub fn words(db: &Db, text: &str) -> Vec<Word> {
    terms::check_words(db, text).into_iter().take(12).map(|(w, s)| Word { word: ss(&w), sugg: ss(&s) }).collect()
}

/// replace a whole word in a text (keeps a leading capital)
pub fn replace_in(text: &str, word: &str, repl: &str) -> String {
    let re = regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(word))).unwrap();
    re.replace_all(text, |c: &regex::Captures| {
        if c[0].chars().next().map_or(false, |x| x.is_uppercase()) {
            let mut ch = repl.chars();
            ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
        } else {
            repl.to_string()
        }
    }).to_string()
}

/// ask whether to use an existing, almost identical entry instead of the typed text
pub fn pick_similar(db: &Db, key: &str, text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    match terms::similar(db, key, text) {
        Some((other, n)) => {
            let label = terms::field(key).2;
            let label = label[..label.len() - 1].to_lowercase();
            let r = MessageDialog::new().set_title(APP_NAME).set_level(MessageLevel::Info)
                .set_description(format!("A very similar {label} already exists:\n\n   new:       {text}\n   existing: {other}   (used {n}x)\n\nUse the existing entry? This avoids duplicates caused by typing differences."))
                .set_buttons(MessageButtons::OkCancelCustom("Use existing".into(), "Keep my text".into())).show();
            match r {
                MessageDialogResult::Custom(c) if c == "Use existing" => other,
                MessageDialogResult::Ok | MessageDialogResult::Yes => other,
                _ => text.to_string(),
            }
        }
        None => text.to_string(),
    }
}

/// Asks before deleting a hazard (names the number of lines / controls that go with it), deletes it and reports renumbered action references.
pub fn delete_hazard_dialog(db: &Db, hz: i64) -> bool {
    let h = match db.q1("SELECT * FROM hazards WHERE id=?", p![hz]) { Some(h) => h, None => return false };
    let n = logic::hazard_numbers(db).get(&hz).copied().unwrap_or(0);
    let nl = db.vali("SELECT COUNT(*) FROM risk_lines WHERE hazard_id=?", p![hz]).unwrap_or(0);
    let nc = db.vali("SELECT COUNT(*) FROM controls WHERE line_id IN (SELECT id FROM risk_lines WHERE hazard_id=?)", p![hz]).unwrap_or(0);
    if !ask(&format!("Delete hazard H-{n} '{}' permanently?\n\nThis also deletes its {nl} risk line(s) and {nc} risk control measure(s). The following hazards move up one number (H-{} becomes H-{n} ...).\n\nTip: to keep it documented instead, set the status to Dropped (page Hazards).", h.s("situation"), n + 1)) {
        return false;
    }
    let (_, changed) = logic::delete_hazard(db, hz);
    if changed > 0 {
        info(&format!("{changed} action reference(s) were renumbered."));
    }
    true
}

// ------------------------------------------------------------------ project open / new / import
/// Opens a project: warn if another PC holds the lock, open the database, make the automatic backup (newest 10 kept),
/// run migrations, release the old lock and take the new one, update the recent-files list, reset all view state and
/// show the Dashboard. Returns false if the user cancelled or the file could not be opened.
fn open_file(ctx: &Ctx, path: &str) -> bool {
    let lock = Lock::new(path);
    if let Some((who, age)) = lock.holder() {
        if !ask(&format!("The project is in use on {who} (since {age:.1} h).\n\nWorking on two PCs at the same time can lose changes.\nOpen anyway?")) {
            return false;
        }
    }
    let db = match Db::open(path, false) {
        Ok(d) => d,
        Err(e) => {
            error(&format!("Cannot open the project:\n{path}\n\n{e}"));
            return false;
        }
    };
    let _ = backup(path, 10);
    db.migrate();
    let mut a = ctx.borrow_mut();
    if let Some(mut l) = a.lock.take() {
        l.release();
    }
    a.db = Some(db);
    let mut lock = lock;
    lock.acquire();
    a.lock = Some(lock);
    let mut r = vec![path.to_string()];
    r.extend(a.cfg.recent.iter().filter(|p| !p.eq_ignore_ascii_case(path)).cloned());
    r.truncate(10);
    a.cfg.recent = r;
    save_cfg(&a.cfg);
    a.line_id = None;
    a.hz_sel = None;
    a.tree_sel = None;
    a.expanded.clear();
    a.collapsed_causes.clear();
    a.tree_edit = None;
    a.flat_view = false;
    for g in a.grids.values_mut() {
        g.reset();
    }
    let title = {
        let db = a.db();
        let t = db.meta("project");
        if t.is_empty() { Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() } else { t }
    };
    let ui_ = a.ui();
    let s = ui_.global::<S>();
    s.set_project_title(ss(&title));
    s.set_file_path(ss(path));
    s.set_has_project(true);
    s.set_status(ss(""));
    drop(s);
    a.go(0);
    true
}

/// Start folder for file dialogs: folder of the last project, else the default folder.
fn current_dir(ctx: &Ctx) -> PathBuf {
    let a = ctx.borrow();
    a.cfg.recent.first().and_then(|p| Path::new(p).parent().map(|x| x.to_path_buf())).unwrap_or_else(default_dir)
}

/// True if `path` is the project that is open now (it must not be overwritten by New / Import).
fn is_open(ctx: &Ctx, path: &Path) -> bool {
    ctx.borrow().db.as_ref().map(|d| Path::new(&d.path) == path).unwrap_or(false)
}

/// "New": asks for a file name, creates the project with defaults (project name = file name) and opens it.
fn new_project(ctx: &Ctx) {
    let dir = current_dir(ctx);
    let path = match FileDialog::new().set_title("New project").set_directory(&dir).set_file_name("New_project.hra")
        .add_filter("SSI HRA project", &["hra"]).save_file() { Some(p) => p, None => return };
    let path = if path.extension().map(|e| e.eq_ignore_ascii_case("hra")).unwrap_or(false) { path } else { path.with_extension("hra") };
    if is_open(ctx, &path) {
        error("This project is open. Choose another file name.");
        return;
    }
    let _ = std::fs::remove_file(&path);
    let ps = path.to_string_lossy().to_string();
    match Db::open(&ps, true) {
        Ok(db) => {
            db.set_meta("project", &path.file_stem().map(|s| s.to_string_lossy().replace('_', " ")).unwrap_or_default());
            db.log("Project created");
        }
        Err(e) => {
            error(&format!("Cannot create the project:\n{e}"));
            return;
        }
    }
    open_file(ctx, &ps);
}

/// "Open": file dialog, then [`open_file`].
fn open_project(ctx: &Ctx) {
    let dir = current_dir(ctx);
    if let Some(p) = FileDialog::new().set_title("Open project").set_directory(&dir).add_filter("SSI HRA project", &["hra"]).pick_file() {
        open_file(ctx, &p.to_string_lossy());
    }
}

/// "Import Excel": pick the workbook, choose where to save the new .hra, import, open it and show the import messages.
/// A failed import deletes the half-made file.
fn import_excel(ctx: &Ctx) {
    let dir = current_dir(ctx);
    let src = match FileDialog::new().set_title("Import Excel hazard analysis").set_directory(&dir).add_filter("Excel HRA", &["xlsm", "xlsx"]).pick_file() {
        Some(p) => p,
        None => return,
    };
    let target = match FileDialog::new().set_title("Save the imported project as").set_directory(src.parent().unwrap_or(&dir))
        .set_file_name(&format!("{}.hra", src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()))
        .add_filter("SSI HRA project", &["hra"]).save_file() { Some(p) => p, None => return };
    let target = if target.extension().map(|e| e.eq_ignore_ascii_case("hra")).unwrap_or(false) { target } else { target.with_extension("hra") };
    if is_open(ctx, &target) {
        error("This project is open. Choose another file name.");
        return;
    }
    let _ = std::fs::remove_file(&target);
    let ts = target.to_string_lossy().to_string();
    match importer::import_workbook(&src.to_string_lossy(), &ts) {
        Ok((db, kind, msgs)) => {
            drop(db);
            if open_file(ctx, &ts) {
                info(&format!("Imported ({}):\n\n{}", match kind.as_str() { "v4" => "template v4.x", "v2" => "legacy spreadsheet 2016", _ => "legacy spreadsheet v3.1" }, msgs.join("\n")));
            }
        }
        Err(e) => {
            let _ = std::fs::remove_file(&target);
            error(&format!("Import failed:\n{e}"));
        }
    }
}

/// Default name of an export next to the project: <project>_<yyyymmdd_hhmm>.<ext>.
fn out_name(db: &Db, ext: &str) -> PathBuf {
    let p = Path::new(&db.path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    p.parent().unwrap_or(Path::new(".")).join(format!("{}_{}.{}", stem, chrono::Local::now().format("%Y%m%d_%H%M"), ext))
}

/// Opens a file or folder with its default program (Explorer / Word / PDF viewer ...).
fn open_path(p: &Path) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd").args(["/C", "start", "", &p.to_string_lossy()]).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
}

// ------------------------------------------------------------------ main
/// Program start: create the window, restore its size, create the App state, fill the static content (version, help,
/// licenses), connect all callbacks, start the lock heartbeat, open a project given on the command line, run the event loop.
fn main() {
    let ui = AppWindow::new().expect("Cannot create the window");
    let cfg = load_cfg();
    match (cfg.width, cfg.height) {
        (Some(w), Some(h)) if w > 900.0 && h > 560.0 => ui.window().set_size(slint::LogicalSize::new(w, h)),
        _ => ui.window().set_maximized(true),
    }
    // Initial state: no project open; all table definitions created.
    let ctx: Ctx = Rc::new(RefCell::new(App {
        ui: ui.as_weak(), db: None, lock: None, cfg, grids: grids::make_grids(), line_id: None, hz_sel: None, expanded: HashSet::new(),
        collapsed_causes: HashSet::new(), tree: vec![], tree_sel: None, tree_edit: None, tree_seq: 0, line_seq: 0, p_seq: 0, flat_view: false, dlg: None,
        lib_pids: vec![], lib_index: 0, profile_ids: vec![], field_index: 0, list_index: 0, pairs: vec![], issues: vec![], repl: HashMap::new(),
        scope_model: vec![], hz_ids: vec![],
    }));
    {
        let s = ui.global::<S>();
        s.set_version(ss(APP_VERSION.split(' ').next().unwrap_or("")));
        s.set_copyright(ss(APP_COPYRIGHT));
        let recent: Vec<String> = ctx.borrow().cfg.recent.iter().filter(|p| Path::new(p).exists()).cloned().collect();
        s.set_recent(sv(&recent));
        s.set_manual(vm(help_data::MANUAL.iter().map(|(k, a, b)| {
            // h1: (number, title) ; h2/p/note/warn: (text) ; kv: (key, value) ; step: (n, text)
            Block { kind: ss(k), a: ss(a), b: ss(b) }
        }).collect()));
        s.set_license(ss(LICENSE_TXT));
        s.set_notices(ss(NOTICES_TXT));
        s.set_about_text(ss(&format!("Hazard and risk analysis according to ISO 14971:2019 / ISO/TR 24971:2020 for medical devices: hazards, risk lines with bundles of risk control \
            measures, risk matrix profiles (ISO / EU MDR), checks, charts, action list, PDF and Word reports and Excel exports.\n\n\
            Author: Markus Weber, System Safety, Inc.\nVersion {APP_VERSION}\n\
            Built with Rust and the Slint user interface toolkit.")));
    }
    wire(&ctx, &ui);
    grids::wire_grids(&ctx, &ui);

    // lock heartbeat (every 5 minutes)
    // The timer must stay alive (variable `t`) until the end of main, otherwise it stops.
    let t = slint::Timer::default();
    {
        let c = ctx.clone();
        t.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(300), move || {
            if let Ok(mut a) = c.try_borrow_mut() {
                if let Some(l) = a.lock.as_mut() {
                    l.acquire();
                }
            }
        });
    }
    // project from the command line (double-click on a .hra file)
    let arg = std::env::args().skip(1).find(|a| a.to_lowercase().ends_with(".hra"));
    if let Some(p) = arg {
        if Path::new(&p).exists() {
            let full = std::fs::canonicalize(&p).map(|x| x.to_string_lossy().trim_start_matches(r"\\?\").to_string()).unwrap_or(p);
            open_file(&ctx, &full);
            // test hooks (screenshots): HRA_PAGE=n, HRA_LINE=1 selects the first risk line, HRA_FLAT=1 table view, HRA_EDIT=gid:row:col
            if let Ok(pg) = std::env::var("HRA_PAGE") {
                let mut a = ctx.borrow_mut();
                if std::env::var("HRA_FLAT").is_ok() { a.flat_view = true; }
                if let Ok(t) = std::env::var("HRA_TAB") {
                    let t: i32 = t.parse().unwrap_or(0);
                    let ui_ = a.ui();
                    let s = ui_.global::<S>();
                    s.set_project_tab(t); s.set_terms_tab(t); s.set_settings_tab(t);
                }
                a.go(pg.parse().unwrap_or(0));
                if std::env::var("HRA_LINE").is_ok() {
                    if let Some(l) = a.db().vali("SELECT id FROM risk_lines ORDER BY hazard_id, pos LIMIT 1", p![]) { a.goto_line(l); }
                }
            }
            if let Ok(e) = std::env::var("HRA_EDIT") {
                let v: Vec<String> = e.split(':').map(|x| x.to_string()).collect();
                let b = ui.global::<Bridge>();
                b.invoke_grid_dbl(ss(&v[0]), v[1].parse().unwrap_or(0), v[2].parse().unwrap_or(0.0));
            }
        }
    }
    {
        let c = ctx.clone();
        // On closing: remember the window size and release the lock file.
        ui.window().on_close_requested(move || {
            if let Ok(mut a) = c.try_borrow_mut() {
                let sz = a.ui().window().size().to_logical(a.ui().window().scale_factor());
                a.cfg.width = Some(sz.width);
                a.cfg.height = Some(sz.height);
                save_cfg(&a.cfg);
                if let Some(mut l) = a.lock.take() {
                    l.release();
                }
            }
            slint::CloseRequestResponse::HideWindow
        });
    }
    // Runs until the window is closed; afterwards release the lock in any case (e.g. if the close handler could not borrow).
    ui.run().expect("event loop");
    let lock = ctx.try_borrow_mut().ok().and_then(|mut a| a.lock.take());
    if let Some(mut l) = lock {
        l.release();
    };
}

/// Short form for the most common callback: `cb!(ctx, s, on_x, |a, arg1, arg2| { ... })` registers `s.on_x`, borrows
/// the App mutably as `a` and does nothing if no project is open. Not usable for callbacks that show dialogs (borrow rule).
macro_rules! cb {
    ($ctx:expr, $s:expr, $name:ident, |$a:ident $(, $arg:ident)*| $body:block) => {{
        let c = $ctx.clone();
        $s.$name(move |$($arg),*| {
            #[allow(unused_mut)]
            let mut $a = c.borrow_mut();
            if $a.db.is_none() { return; }
            $body
        });
    }};
}

/// Connects all callbacks of the `S` global (buttons, fields and lists of every page) to the code.
fn wire(ctx: &Ctx, ui: &AppWindow) {
    let s = ui.global::<S>();
    // ---- app bar / welcome
    { let c = ctx.clone(); s.on_new_project(move || new_project(&c)); }
    { let c = ctx.clone(); s.on_open_project(move || open_project(&c)); }
    { let c = ctx.clone(); s.on_import_excel(move || import_excel(&c)); }
    {
        let c = ctx.clone();
        // Welcome page: open one of the recent projects.
        s.on_open_recent(move |i| {
            let p = c.borrow().cfg.recent.iter().filter(|p| Path::new(p).exists()).nth(i as usize).cloned();
            if let Some(p) = p {
                open_file(&c, &p);
            }
        });
    }
    {
        let c = ctx.clone();
        // "Save copy as": consistent copy of the open project (SQLite backup API) under a new name.
        s.on_save_copy(move || {
            let (src, dir) = { let a = c.borrow(); match a.db.as_ref() { Some(d) => (d.path.clone(), Path::new(&d.path).parent().map(|x| x.to_path_buf())), None => return } };
            let stem = Path::new(&src).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if let Some(p) = FileDialog::new().set_title("Save a copy of the project").set_directory(dir.unwrap_or_else(default_dir))
                .set_file_name(&format!("{stem}_copy.hra")).add_filter("SSI HRA project", &["hra"]).save_file() {
                let r = c.borrow().db().save_copy(&p.to_string_lossy());
                match r { Ok(_) => info(&format!("Copy saved:\n{}", p.display())), Err(e) => error(&e) }
            }
        });
    }
    {
        let c = ctx.clone();
        // The four export buttons all work the same way: suggest <project>_<date>.<ext> next to the project, ask for the file
        // name, run the exporter (borrow only during the export), log it, and open the result with its default program.
        s.on_export_xlsx(move || {
            let def = { let a = c.borrow(); match a.db.as_ref() { Some(d) => out_name(d, "xlsx"), None => return } };
            if let Some(p) = FileDialog::new().set_title("Export Excel").set_directory(def.parent().unwrap()).set_file_name(def.file_name().unwrap().to_string_lossy().to_string())
                .add_filter("Excel", &["xlsx"]).save_file() {
                let r = { let a = c.borrow(); export::export_xlsx(a.db(), &p.to_string_lossy()) };
                match r {
                    Ok(_) => { c.borrow().db().log(&format!("Excel export: {}", p.display())); open_path(&p); }
                    Err(e) => error(&format!("Export failed:\n{e}")),
                }
            }
        });
    }
    {
        let c = ctx.clone();
        s.on_export_docx(move || {
            let def = { let a = c.borrow(); match a.db.as_ref() { Some(d) => out_name(d, "docx"), None => return } };
            if let Some(p) = FileDialog::new().set_title("Word report").set_directory(def.parent().unwrap()).set_file_name(def.file_name().unwrap().to_string_lossy().to_string())
                .add_filter("Word", &["docx"]).save_file() {
                c.borrow().status("Creating Word report ...");
                let r = { let a = c.borrow(); docx::export_docx(a.db(), &p.to_string_lossy()) };
                c.borrow().status("");
                match r {
                    Ok(_) => { c.borrow().db().log(&format!("Word report: {}", p.display())); open_path(&p); }
                    Err(e) => error(&format!("Word report failed:\n{e}")),
                }
            }
        });
    }
    {
        let c = ctx.clone();
        s.on_export_pdf(move || {
            let def = { let a = c.borrow(); match a.db.as_ref() { Some(d) => out_name(d, "pdf"), None => return } };
            if let Some(p) = FileDialog::new().set_title("Create PDF").set_directory(def.parent().unwrap()).set_file_name(def.file_name().unwrap().to_string_lossy().to_string())
                .add_filter("PDF", &["pdf"]).save_file() {
                c.borrow().status("Creating PDF ...");
                let r = { let a = c.borrow(); pdf::make_pdf(a.db(), &p.to_string_lossy()) };
                c.borrow().status("");
                match r {
                    Ok(_) => { c.borrow().db().log(&format!("PDF created: {}", p.display())); open_path(&p); }
                    Err(e) => error(&format!("PDF failed:\n{e}")),
                }
            }
        });
    }
    {
        let c = ctx.clone();
        // Excel template v4.8: notes ("only the first 12 team members fit") are shown after the export.
        s.on_export_template(move || {
            let def = { let a = c.borrow(); match a.db.as_ref() { Some(d) => out_name(d, "xlsm"), None => return } };
            let fname = def.file_name().unwrap().to_string_lossy().replace(".xlsm", "_HRA_v4.8.xlsm");
            if let Some(p) = FileDialog::new().set_title("Export the analysis into the Excel HRA template v4.8").set_directory(def.parent().unwrap())
                .set_file_name(fname).add_filter("Excel macro workbook", &["xlsm"]).save_file() {
                c.borrow().status("Exporting into the Excel template ...");
                let r = { let a = c.borrow(); template_export::export_template(a.db(), &p.to_string_lossy()) };
                c.borrow().status("");
                match r {
                    Ok(notes) => {
                        if !notes.is_empty() { info(&format!("Exported. Please note:\n\n{}", notes.join("\n"))); }
                        open_path(&p);
                    }
                    Err(e) => error(&format!("Export failed:\n{e}")),
                }
            }
        });
    }
    // Navigation: a page is reloaded every time it is shown, so it always reflects the latest edits.
    cb!(ctx, s, on_page_changed, |a, i| { a.tree_edit = None; a.refresh_page(i as usize); });
    // Autocomplete helper used by the UI: up to 60 values that contain the typed text.
    s.on_match_values(|t, all| {
        let t = t.to_lowercase();
        let out: Vec<SharedString> = all.iter().filter(|v| t.is_empty() || v.to_lowercase().contains(&t)).take(60).collect();
        vm(out)
    });

    // ---- project page
    // Project page: header fields and the free-text sections (saved on every change).
    cb!(ctx, s, on_meta_edited, |a, i, t| {
        let k = META_FIELDS[i as usize].0;
        let t = t.trim().to_string();
        if a.db().meta(k) != t {
            a.db().set_meta(k, &t);
            if k == "project" { a.ui().global::<S>().set_project_title(ss(&t)); }
        }
    });
    cb!(ctx, s, on_scope_edited, |a, i, t| {
        let sec = report::shown_sections()[i as usize];
        a.db().x("UPDATE scope SET text=? WHERE section=?", p![t.trim(), sec]);
        let w = words(a.db(), &t);
        for m in a.scope_model.clone() {
            for r in 0..m.row_count() {
                if let Some(mut it) = m.row_data(r) {
                    if it.idx == i {
                        it.words = vm(w.clone());
                        it.text = t.clone();
                        m.set_row_data(r, it);
                    }
                }
            }
        }
    });
    // Click on a spelling hint below a text section: replace that word with the suggestion.
    cb!(ctx, s, on_scope_fix, |a, i, w, sg| {
        let sec = report::shown_sections()[i as usize];
        let txt = a.db().vals("SELECT text FROM scope WHERE section=?", p![sec]);
        a.db().x("UPDATE scope SET text=? WHERE section=?", p![replace_in(&txt, &w, &sg), sec]);
        a.refresh_project();
    });
    cb!(ctx, s, on_scope_add_word, |a, w| { terms::add_word(a.db(), &w); a.refresh_project(); });

    // ---- hazards
    {
        let c = ctx.clone();
        s.on_hz_add(move || ask_text(&c, Dlg::NewHazard(None), "New hazard", "Hazardous situation:", "situation"));
    }
    {
        let c = ctx.clone();
        // "Insert above": new hazard above the selected one - the following hazards get new numbers.
        s.on_hz_insert(move || {
            let cur = c.borrow().grids["hazards"].current_id();
            match cur {
                Some(id) => ask_text(&c, Dlg::NewHazard(Some(id)), "Insert hazard", "Hazardous situation:", "situation"),
                None => info("Select the hazard above which the new one should be inserted."),
            }
        });
    }
    // "Drop": mark the selected hazards as Dropped (kept in the list for traceability, not evaluated).
    cb!(ctx, s, on_hz_drop, |a| {
        for i in a.grids["hazards"].selected_ids() {
            let st = a.db().vals("SELECT status FROM hazards WHERE id=?", p![i]);
            a.db().x("UPDATE hazards SET status=? WHERE id=?", p![if st == "Dropped" { "Active" } else { "Dropped" }, i]);
        }
        a.refresh_grid("hazards");
    });
    {
        let c = ctx.clone();
        s.on_dlg_cancel(move || {
            let mut a = c.borrow_mut();
            a.dlg = None;
            a.ui().global::<S>().set_dlg_visible(false);
        });
    }
    {
        let c = ctx.clone();
        // OK in the text-input dialog: create the new hazard or the new cause (with its first risk line).
        s.on_dlg_ok(move |t| {
            let d = { let mut a = c.borrow_mut(); a.ui().global::<S>().set_dlg_visible(false); a.dlg.take() };
            let text = t.trim().to_string();
            if text.is_empty() {
                return;
            }
            match d {
                Some(Dlg::NewHazard(before)) => {
                    let text = { let a = c.borrow(); pick_similar(a.db(), "situation", &text) };
                    let r = { let a = c.borrow(); logic::add_hazard(a.db(), &text, before) };
                    match r {
                        Ok((id, n, changed)) => {
                            let mut a = c.borrow_mut();
                            a.refresh_grid("hazards");
                            if let Some(g) = a.grids.get_mut("hazards") { g.select_id(id); }
                            a.push_grid("hazards");
                            drop(a);
                            if before.is_some() {
                                info(&format!("Inserted H-{n}. Following hazards were renumbered automatically{}", if changed > 0 { format!("; {changed} action reference(s) updated.") } else { ".".into() }));
                            }
                        }
                        Err(e) => error(&e),
                    }
                }
                Some(Dlg::NewCause(hz)) => {
                    let text = { let a = c.borrow(); pick_similar(a.db(), "cause", &text) };
                    let mut a = c.borrow_mut();
                    let lid = logic::add_line(a.db(), hz, &text, "", None);
                    a.goto_line(lid);
                }
                None => {}
            }
        });
    }

    // ---- analysis tree
    // Analysis tree: expand / collapse, select (loads the line editor or the hazard summary), rename in place, delete.
    cb!(ctx, s, on_tree_toggle, |a, i| {
        match a.tree.get(i as usize).cloned() {
            Some(Node::H(h)) => { if !a.expanded.remove(&h) { a.expanded.insert(h); } }
            Some(Node::C(h, c)) => { let k = (h, c); if !a.collapsed_causes.remove(&k) { a.collapsed_causes.insert(k); } }
            _ => {}
        }
        a.build_tree();
    });
    cb!(ctx, s, on_tree_select, |a, i| {
        let n = match a.tree.get(i as usize).cloned() { Some(n) => n, None => return };
        a.tree_edit = None;
        match n.clone() {
            Node::H(h) => {
                a.hz_sel = Some(h);
                a.line_id = None;
                a.tree_sel = Some(n);
                if !a.expanded.contains(&h) { a.expanded.insert(h); }
                a.build_tree();
                a.show_hazard(Some(h));
            }
            Node::C(h, c) => {
                let first = a.db().vali("SELECT id FROM risk_lines WHERE hazard_id=? AND trim(coalesce(cause,''))=? ORDER BY pos, id LIMIT 1", p![h, c]);
                a.hz_sel = Some(h);
                match first {
                    Some(l) => { a.goto_line(l); }
                    None => { a.tree_sel = Some(n); a.build_tree(); }
                }
            }
            Node::L(l) => {
                a.hz_sel = a.hazard_of(&n);
                a.line_id = Some(l);
                a.tree_sel = Some(n);
                a.build_tree();
                a.load_line();
            }
        }
    });
    cb!(ctx, s, on_tree_start_edit, |a, i| {
        let n = match a.tree.get(i as usize).cloned() { Some(n) => n, None => return };
        let (txt, key) = match &n {
            Node::H(h) => (a.db().vals("SELECT situation FROM hazards WHERE id=?", p![*h]), "situation"),
            Node::C(_, c) => (c.clone(), "cause"),
            Node::L(l) => (a.db().vals("SELECT source FROM risk_lines WHERE id=?", p![*l]), "source"),
        };
        let all = terms::values(a.db(), key);
        a.tree_edit = Some(i as usize);
        let ui_ = a.ui();
    let s = ui_.global::<S>();
        s.set_tree_edit_text(ss(&txt));
        s.set_tree_edit_all(sv(&all));
        s.set_tree_edit_index(i);
    });
    {
        let c = ctx.clone();
        s.on_tree_commit(move |i, t| {
            let n = {
                let mut a = c.borrow_mut();
                if a.tree_edit != Some(i as usize) { return; }
                a.tree_edit = None;
                a.ui().global::<S>().set_tree_edit_index(-1);
                a.tree.get(i as usize).cloned()
            };
            if let Some(n) = n {
                rename_node(&c, n, t.trim());
            }
        });
    }
    cb!(ctx, s, on_tree_cancel, |a| { a.tree_edit = None; a.ui().global::<S>().set_tree_edit_index(-1); });
    {
        let c = ctx.clone();
        s.on_tree_delete(move |i| {
            let n = { let a = c.borrow(); a.tree.get(i as usize).cloned() };
            if let Some(n) = n {
                delete_node(&c, n);
            }
        });
    }
    {
        let c = ctx.clone();
        // "+ Risk line": new technical source under the selected cause (or the first line of the selected hazard).
        s.on_new_line(move || {
            let mut a = c.borrow_mut();
            if a.db.is_none() { return; }
            let sel = a.tree_sel.clone();
            let hz = sel.as_ref().and_then(|n| a.hazard_of(n)).or(a.hz_sel);
            let hz = match hz { Some(h) => h, None => { drop(a); info("Select a hazard first."); return; } };
            let (cause, after) = match sel {
                Some(Node::C(_, c)) => (c, None),
                Some(Node::L(l)) => (a.db().vals("SELECT cause FROM risk_lines WHERE id=?", p![l]), Some(l)),
                _ => (String::new(), None),
            };
            let lid = logic::add_line(a.db(), hz, &cause, "", after);
            a.goto_line(lid);
        });
    }
    {
        let c = ctx.clone();
        s.on_new_cause(move || {
            let hz = { let a = c.borrow(); if a.db.is_none() { return; } a.tree_sel.as_ref().and_then(|n| a.hazard_of(n)).or(a.hz_sel) };
            match hz {
                Some(h) => ask_text(&c, Dlg::NewCause(h), "New hazard cause", "Hazard cause:", "cause"),
                None => info("Select a hazard first."),
            }
        });
    }
    {
        let c = ctx.clone();
        s.on_delete_line(move || {
            let l = c.borrow().line_id;
            if let Some(l) = l {
                delete_node(&c, Node::L(l));
            }
        });
    }
    // Move the selected risk line up / down within its hazard.
    cb!(ctx, s, on_move_line, |a, d| {
        if let Some(l) = a.line_id {
            if logic::move_row(a.db(), "risk_lines", l, d as i64, "hazard_id") {
                a.build_tree();
            }
        }
    });
    {
        let c = ctx.clone();
        // "Sort": sort lines by cause / source and controls by measure in every hazard (like the Excel sort button).
        s.on_sort_all(move || {
            if c.borrow().db.is_none() { return; }
            if ask("Sort all risk lines by hazard cause and technical source, and the measures by name?") {
                let mut a = c.borrow_mut();
                logic::sort_analysis(a.db());
                a.refresh_analysis();
            }
        });
    }
    cb!(ctx, s, on_toggle_view, |a| { a.flat_view = !a.flat_view; a.tree_edit = None; a.refresh_analysis(); });
    // Line editor: move the line to another hazard; save cause / source / likelihoods.
    cb!(ctx, s, on_hz_changed, |a, i| {
        if let (Some(l), Some(hz)) = (a.line_id, a.hz_ids.get(i as usize).copied()) {
            a.db().x("UPDATE risk_lines SET hazard_id=?, pos=(SELECT COALESCE(MAX(pos),0)+1 FROM risk_lines WHERE hazard_id=?) WHERE id=?", p![hz, hz, l]);
            a.goto_line(l);
        }
    });
    {
        let c = ctx.clone();
        s.on_cause_committed(move |t| save_line_text(&c, "cause", t.trim()));
    }
    {
        let c = ctx.clone();
        s.on_source_committed(move |t| save_line_text(&c, "source", t.trim()));
    }
    cb!(ctx, s, on_pre_changed, |a, i| { save_lik(&mut a, "pre_l", i); });
    cb!(ctx, s, on_post_changed, |a, i| { save_lik(&mut a, "post_l", i); });
    cb!(ctx, s, on_backup_refresh, |a| { a.refresh_backups(); });
    // Backup / Restore page: manual backup, open folder, restore a listed backup or any project file.
    cb!(ctx, s, on_backup_now, |a| {
        let path = a.db().path.clone();
        match db::backup_tagged(&path, "manual", 0) {
            Ok(t) => {
                a.db().log(&format!("Manual backup: {t}"));
                a.refresh_backups();
                a.status(&format!("Backup created: {t}"));
            }
            Err(e) => error(&format!("Backup failed:\n{e}")),
        }
    });
    {
        let c = ctx.clone();
        s.on_backup_open_folder(move || {
            let p = { let a = c.borrow(); match a.db.as_ref() { Some(d) => db::backup_folder(&d.path), None => return } };
            let _ = std::fs::create_dir_all(&p);
            open_path(&p);
        });
    }
    {
        let c = ctx.clone();
        s.on_backup_restore(move |i| {
            let path = { let a = c.borrow(); match a.db.as_ref() { Some(d) => d.path.clone(), None => return } };
            if let Some((src, name, when, _, _)) = db::list_backups(&path).into_iter().nth(i.max(0) as usize) {
                restore_from(&c, &src, &format!("{name} ({when})"));
            }
        });
    }
    {
        let c = ctx.clone();
        s.on_backup_restore_file(move || {
            let path = { let a = c.borrow(); match a.db.as_ref() { Some(d) => d.path.clone(), None => return } };
            if let Some(p) = FileDialog::new().set_title("Restore project from file").set_directory(db::backup_folder(&path))
                .add_filter("SSI HRA project", &["hra"]).pick_file() {
                if Path::new(&path) == p.as_path() {
                    error("This is the open project file itself.");
                    return;
                }
                let n = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                restore_from(&c, &p, &n);
            }
        });
    }
    {
        let c = ctx.clone();
        // Severity after risk control (2.4): index 0 = same as the hazard (stored as NULL). Choosing the hazard's own severity
        // also means NULL. A different value needs a confirmation because it is rarely correct.
        s.on_post_s_selected(move |i| {
            let (lid, keys, cur, hz_s) = {
                let a = c.borrow();
                let lid = match a.line_id { Some(l) => l, None => return };
                let keys: Vec<i64> = logic::severity(a.db()).keys().copied().collect();
                let cur = a.db().vali("SELECT post_s FROM risk_lines WHERE id=?", p![lid]);
                let hz_s = a.db().vali("SELECT h.severity FROM risk_lines r JOIN hazards h ON h.id=r.hazard_id WHERE r.id=?", p![lid]);
                (lid, keys, cur, hz_s)
            };
            let new = if i <= 0 { None } else { keys.get(i as usize - 1).copied() };
            let new = if new == hz_s { None } else { new };
            if new == cur {
                c.borrow_mut().goto_line(lid);
                return;
            }
            if let Some(v) = new {
                if !ask(&format!("Change the severity after risk control to {v}?\n\nThis is rarely correct: risk control measures normally reduce the probability                     of harm, not its severity (the severity of the hazard stays the same).\nChange it only if a measure really limits the possible harm,                     e.g. a limiter that caps the delivered energy or dose, and document the reason in the bundle rationale.")) {
                    c.borrow_mut().goto_line(lid);
                    return;
                }
            }
            let mut a = c.borrow_mut();
            a.db().x("UPDATE risk_lines SET post_s=? WHERE id=?", vec![new.map(V::I).unwrap_or(V::N), V::I(lid)]);
            a.db().log(&format!("Severity after risk control of line {lid}: {}", new.map(|x| x.to_string()).unwrap_or("same as hazard".into())));
            a.goto_line(lid);
        });
    }
    // Bundle note (why several measures together justify the post likelihood) and spelling hints of the line.
    cb!(ctx, s, on_note_edited, |a, t| {
        if let Some(l) = a.line_id {
            a.db().x("UPDATE risk_lines SET bundle_note=? WHERE id=?", p![t.trim(), l]);
            let w = words(a.db(), &t);
            a.ui().global::<S>().set_note_words(vm(w));
        }
    });
    cb!(ctx, s, on_line_fix, |a, w, sg| {
        if let Some(l) = a.line_id {
            let db = a.db();
            if let Some(r) = db.q1("SELECT cause, source, bundle_note FROM risk_lines WHERE id=?", p![l]) {
                db.x("UPDATE risk_lines SET cause=?, source=?, bundle_note=? WHERE id=?",
                     p![replace_in(&r.s("cause"), &w, &sg), replace_in(&r.s("source"), &w, &sg), replace_in(&r.s("bundle_note"), &w, &sg), l]);
            }
            for cr in logic::controls(db, l) {
                db.x("UPDATE controls SET measure=?, requirement=? WHERE id=?",
                     p![replace_in(&cr.s("measure"), &w, &sg), replace_in(&cr.s("requirement"), &w, &sg), cr.id()]);
            }
            db.log(&format!("Spelling (risk line): '{w}' -> '{sg}'"));
            a.build_tree();
            a.load_line();
        }
    });
    cb!(ctx, s, on_line_add_word, |a, w| {
        terms::add_word(a.db(), &w);
        if let Some(l) = a.current_line() { a.update_chips(&l); }
    });
    cb!(ctx, s, on_ctrl_add, |a| { add_ctrl(&mut a, false); });
    cb!(ctx, s, on_ctrl_insert, |a| { add_ctrl(&mut a, true); });
    {
        let c = ctx.clone();
        s.on_ctrl_delete(move || {
            let ids = { let a = c.borrow(); if a.db.is_none() { return; } a.grids["controls"].selected_ids() };
            grids::delete_controls(&c, ids);
        });
    }
    // Controls table of the line editor: add, insert above, delete, move.
    cb!(ctx, s, on_ctrl_move, |a, d| {
        let ids = a.grids["controls"].selected_ids();
        if let Some(id) = ids.first() {
            if logic::move_row(a.db(), "controls", *id, d as i64, "line_id") {
                a.refresh_grid("controls");
            }
        }
    });

    // ---- actions
    // Actions page and the simple tables of the Project page: add / delete / move rows (generic by table id).
    cb!(ctx, s, on_act_add, |a| { grids::add_row(&mut a, "actions"); });
    {
        let c = ctx.clone();
        s.on_act_delete(move || grids::delete_rows(&c, "actions", None));
    }
    cb!(ctx, s, on_act_move, |a, d| { grids::move_rows(&mut a, "actions", d); });
    cb!(ctx, s, on_tbl_add, |a, g| { let g = grids::gid_static(&g); if !g.is_empty() { grids::add_row(&mut a, g); } });
    { let c = ctx.clone(); s.on_tbl_delete(move |g| { let g = grids::gid_static(&g); if !g.is_empty() { grids::delete_rows(&c, g, None) } }); }
    cb!(ctx, s, on_tbl_move, |a, g, d| { let g = grids::gid_static(&g); if !g.is_empty() { grids::move_rows(&mut a, g, d); } });
    cb!(ctx, s, on_team_add, |a| { grids::add_row(&mut a, "team"); });
    { let c = ctx.clone(); s.on_team_delete(move || grids::delete_rows(&c, "team", None)); }
    cb!(ctx, s, on_team_move, |a, d| { grids::move_rows(&mut a, "team", d); });
    cb!(ctx, s, on_rev_add, |a| { grids::add_row(&mut a, "revs"); });
    { let c = ctx.clone(); s.on_rev_delete(move || grids::delete_rows(&c, "revs", None)); }
    cb!(ctx, s, on_rev_move, |a, d| { grids::move_rows(&mut a, "revs", d); });

    // ---- risk matrix
    // Risk Matrix page: regulatory basis, active profile, library selection, name / rationale, copy, delete, cell class.
    cb!(ctx, s, on_basis_changed, |a, i| {
        let b = if i == 0 { "EU" } else { "ISO" };
        if b != logic::basis(a.db()) {
            a.db().set_meta("reg_basis", b);
            a.db().log(&format!("Regulatory basis: {}", logic::basis_label(b)));
        }
        a.refresh_matrix();
    });
    cb!(ctx, s, on_active_changed, |a, i| {
        if let Some(pid) = a.profile_ids.get(i as usize).copied() {
            a.db().set_meta("active_profile", &pid.to_string());
            let n = a.db().vals("SELECT name FROM profiles WHERE id=?", p![pid]);
            a.db().log(&format!("Active risk profile: {n}"));
        }
        a.refresh_matrix();
    });
    cb!(ctx, s, on_lib_select, |a, i| { a.lib_index = i as usize; a.refresh_matrix(); });
    cb!(ctx, s, on_p_name_edited, |a, t| {
        if let Some(pid) = a.lib_pids.get(a.lib_index).copied() {
            let t = t.trim().to_string();
            if !t.is_empty() && t != a.db().vals("SELECT name FROM profiles WHERE id=?", p![pid]) {
                a.db().x("UPDATE profiles SET name=? WHERE id=?", p![t, pid]);
                a.refresh_matrix();
            }
        }
    });
    cb!(ctx, s, on_p_why_edited, |a, t| {
        if let Some(pid) = a.lib_pids.get(a.lib_index).copied() {
            a.db().x("UPDATE profiles SET rationale=? WHERE id=?", p![t.trim(), pid]);
        }
    });
    cb!(ctx, s, on_p_copy, |a| {
        if let Some(pid) = a.lib_pids.get(a.lib_index).copied() {
            let db = a.db();
            let pr = db.q1("SELECT * FROM profiles WHERE id=?", p![pid]).unwrap_or_default();
            let new = db.x("INSERT INTO profiles(pos,name,rationale) VALUES((SELECT MAX(pos)+1 FROM profiles),?,?)", p![format!("{} (copy)", pr.s("name")), pr.s("rationale")]);
            db.x("INSERT INTO profile_cells SELECT ?, s, l, code FROM profile_cells WHERE profile_id=?", p![new, pid]);
            a.refresh_matrix();
            a.lib_index = a.lib_pids.iter().position(|x| *x == new).unwrap_or(0);
            a.refresh_matrix();
        }
    });
    {
        let c = ctx.clone();
        s.on_p_delete(move || {
            let (pid, act) = { let a = c.borrow(); if a.db.is_none() { return; } (a.lib_pids.get(a.lib_index).copied(), logic::active_profile(a.db()).map(|p| p.id())) };
            let pid = match pid { Some(p) => p, None => return };
            if Some(pid) == act {
                info("The active profile cannot be deleted. Select another active profile first.");
                return;
            }
            if ask("Delete this profile?") {
                let mut a = c.borrow_mut();
                a.db().x("DELETE FROM profiles WHERE id=?", p![pid]);
                a.lib_index = 0;
                a.refresh_matrix();
            }
        });
    }
    cb!(ctx, s, on_cell_set, |a, sv_, l, code| {
        if let Some(pid) = a.lib_pids.get(a.lib_index).copied() {
            a.db().x("UPDATE profile_cells SET code=? WHERE profile_id=? AND s=? AND l=?", p![code.as_str(), pid, sv_ as i64, l as i64]);
            a.refresh_matrix();
        }
    });

    // ---- terms
    cb!(ctx, s, on_terms_tab_changed, |a, _i| { a.refresh_terms(); });
    cb!(ctx, s, on_field_changed, |a, i| { a.field_index = i as usize; a.refresh_terms(); });
    cb!(ctx, s, on_recheck, |a| { a.refresh_terms(); });
    {
        let c = ctx.clone();
        // Terms page: merge the selected near-duplicate pairs, keeping entry A or B.
        s.on_keep(move |keep_a| {
            let (rows, key) = { let a = c.borrow(); if a.db.is_none() { return; } (a.grids["pairs"].selected_ids(), terms::FIELDS[a.field_index].0) };
            if rows.is_empty() {
                info("Select one or more pairs first.");
                return;
            }
            let n = {
                let a = c.borrow();
                rows.iter().filter_map(|r| a.pairs.get(*r as usize)).map(|d| {
                    let (keep, old) = if keep_a { (&d.a, &d.b) } else { (&d.b, &d.a) };
                    terms::merge(a.db(), key, old, keep)
                }).sum::<usize>()
            };
            c.borrow_mut().refresh_terms();
            info(&format!("{n} entr{} changed.", if n == 1 { "y" } else { "ies" }));
        });
    }
    {
        let c = ctx.clone();
        // Spelling tab: replace the selected words everywhere with the chosen replacement.
        s.on_replace_sel(move || {
            let rows = { let a = c.borrow(); if a.db.is_none() { return; } a.grids["spell"].selected_ids() };
            if rows.is_empty() {
                info("Select one or more words first.");
                return;
            }
            let n = {
                let a = c.borrow();
                rows.iter().filter_map(|r| a.issues.get(*r as usize)).map(|d| {
                    let rp = a.repl.get(&d.word).cloned().unwrap_or_default();
                    if rp.trim().is_empty() { 0 } else { terms::replace_word(a.db(), &d.word, rp.trim()) }
                }).sum::<usize>()
            };
            c.borrow_mut().refresh_terms();
            info(&format!("{n} replacement(s) made."));
        });
    }
    // Add the selected words to the dictionary (project + user file).
    cb!(ctx, s, on_add_dict, |a| {
        let rows = a.grids["spell"].selected_ids();
        for r in rows {
            if let Some(w) = a.issues.get(r as usize).map(|d| d.word.clone()) {
                terms::add_word(a.db(), &w);
            }
        }
        a.refresh_terms();
    });

    // ---- settings
    // Settings page: switch tab / pick list, edit list entries.
    cb!(ctx, s, on_settings_tab_changed, |a, _i| { a.refresh_settings(); });
    cb!(ctx, s, on_list_changed, |a, i| { a.list_index = i as usize; a.refresh_grid("lists"); });
    cb!(ctx, s, on_list_add, |a| { grids::add_row(&mut a, "lists"); });
    { let c = ctx.clone(); s.on_list_delete(move || grids::delete_rows(&c, "lists", None)); }
    cb!(ctx, s, on_list_move, |a, d| { grids::move_rows(&mut a, "lists", d); });
}

/// Opens the small text-input dialog (title, label, autocomplete values of the field `key`); `dlg_ok` handles the result.
fn ask_text(ctx: &Ctx, d: Dlg, title: &str, label: &str, key: &str) {
    let mut a = ctx.borrow_mut();
    if a.db.is_none() {
        return;
    }
    let all = terms::values(a.db(), key);
    a.dlg = Some(d);
    let ui_ = a.ui();
    let s = ui_.global::<S>();
    s.set_dlg_title(ss(title));
    s.set_dlg_label(ss(label));
    s.set_dlg_text(ss(""));
    s.set_dlg_all(sv(&all));
    s.set_dlg_visible(true);
}

/// Saves a likelihood of the selected line (`pre_l` / `post_l`; index 0 = empty) and updates tree and chips.
fn save_lik(a: &mut App, key: &str, i: i32) {
    if let Some(l) = a.line_id {
        let v = if i <= 0 { V::N } else { V::I(i as i64) };
        a.db().x(&format!("UPDATE risk_lines SET {key}=? WHERE id=?"), vec![v, V::I(l)]);
        a.build_tree();
        if let Some(l) = a.current_line() {
            a.update_chips(&l);
        }
    }
}

/// Saves cause or source of the selected line (after the similar-text question) and applies the software rule.
fn save_line_text(ctx: &Ctx, key: &str, value: &str) {
    let (lid, old) = {
        let a = ctx.borrow();
        match (a.db.as_ref(), a.line_id) {
            (Some(db), Some(l)) => (l, db.vals(&format!("SELECT {key} FROM risk_lines WHERE id=?"), p![l])),
            _ => return,
        }
    };
    if old == value {
        return;
    }
    let value = if value.is_empty() { String::new() } else { let a = ctx.borrow(); pick_similar(a.db(), key, value) };
    let mut a = ctx.borrow_mut();
    a.db().x(&format!("UPDATE risk_lines SET {key}=? WHERE id=?"), p![value, lid]);
    let n = logic::apply_software_rule(a.db(), &[lid]);
    a.goto_line(lid);
    if n > 0 {
        software_note(&a);
    }
}

/// Replaces the content of the open project with a backup. The current state is saved first (tag before-restore).
fn restore_from(ctx: &Ctx, src: &Path, label: &str) {
    let path = { let a = ctx.borrow(); match a.db.as_ref() { Some(d) => d.path.clone(), None => return } };
    // the backup must be a readable project
    if let Err(e) = db::is_project(&src.to_string_lossy()) {
        error(&format!("The file is not a readable SSI HRA project:\n{}\n\n{e}", src.display()));
        return;
    }
    if !ask(&format!("Restore the project from\n{label}?\n\nThe current content of\n{path}\nis replaced. It is saved first as a 'before-restore' backup, \
        so this step can be undone.")) {
        return;
    }
    // First save the current state as a tagged backup (never deleted automatically), then close the database and copy.
    let safety = match db::backup_tagged(&path, "before-restore", 0) {
        Ok(t) => t,
        Err(e) => { error(&format!("Backup of the current state failed - nothing was restored.\n{e}")); return; }
    };
    {
        let mut a = ctx.borrow_mut();
        a.db = None; // close the connection before overwriting
        if let Some(mut l) = a.lock.take() { l.release(); }
    }
    if let Err(e) = db::copy_db(&src.to_string_lossy(), &path) {
        error(&format!("Restore failed:\n{e}\n\nThe previous state is in\n{safety}"));
    }
    if open_file(ctx, &path) {
        let mut a = ctx.borrow_mut();
        a.db().log(&format!("Project restored from {label} (previous state saved as {safety})"));
        a.go(11);
        a.status(&format!("Restored from {label}. Previous state saved as {safety}"));
    }
}

/// Logs and shows in the status line that the software rule set the likelihood before control to the maximum.
fn software_note(a: &App) {
    let l = logic::max_likelihood(a.db());
    a.db().log(&format!("Software cause: likelihood before risk control set to L{l}"));
    a.status(&format!("Software cause detected: likelihood before risk control set to the highest level L{l} (IEC 62304: probability of a software failure = 100 %)."));
}

/// Adds a risk control measure to the selected line (at the end, or above the selected control) and starts typing the measure.
fn add_ctrl(a: &mut App, above: bool) {
    let l = match a.line_id { Some(l) => l, None => return };
    let before = if above { a.grids["controls"].current_id() } else { None };
    let id = logic::add_control(a.db(), l, before);
    a.refresh_grid("controls");
    if let Some(g) = a.grids.get_mut("controls") {
        g.select_id(id);
        g.start_edit_key(id, "measure");
    }
    a.prepare_edit("controls");
    a.push_grid("controls");
    a.build_tree();
}

/// Renames a tree entry in place: hazard = situation text (not empty, not a duplicate); cause = the cause text of all
/// lines of that group (after the similar-text question; software rule applied); line = technical source.
fn rename_node(ctx: &Ctx, n: Node, text: &str) {
    match n {
        Node::H(h) => {
            let a = ctx.borrow();
            if text.is_empty() {
                drop(a);
                error("The hazardous situation cannot be empty.");
                return;
            }
            if logic::situation_exists(a.db(), text, Some(h)) {
                drop(a);
                error("This hazardous situation already exists.");
                return;
            }
            a.db().x("UPDATE hazards SET situation=? WHERE id=?", p![text, h]);
        }
        Node::C(h, old) => {
            if text == old {
                ctx.borrow_mut().build_tree();
                return;
            }
            let t = { let a = ctx.borrow(); pick_similar(a.db(), "cause", text) };
            let a = ctx.borrow();
            a.db().x("UPDATE risk_lines SET cause=? WHERE hazard_id=? AND trim(coalesce(cause,''))=?", p![if t.is_empty() { V::N } else { V::S(t.clone()) }, h, old.clone()]);
            a.db().log(&format!("Hazard cause renamed: '{old}' -> '{t}'"));
            let ids: Vec<i64> = a.db().q("SELECT id FROM risk_lines WHERE hazard_id=? AND trim(coalesce(cause,''))=?", p![h, t.clone()]).iter().map(|r| r.id()).collect();
            let n = logic::apply_software_rule(a.db(), &ids);
            if n > 0 { software_note(&a); }
            drop(a);
            let mut a = ctx.borrow_mut();
            if a.tree_sel == Some(Node::C(h, old.clone())) {
                a.tree_sel = Some(Node::C(h, t));
            }
        }
        Node::L(l) => {
            let t = if text.is_empty() { String::new() } else { let a = ctx.borrow(); pick_similar(a.db(), "source", text) };
            ctx.borrow().db().x("UPDATE risk_lines SET source=? WHERE id=?", p![t, l]);
            let a = ctx.borrow();
            if logic::apply_software_rule(a.db(), &[l]) > 0 { software_note(&a); }
        }
    }
    let mut a = ctx.borrow_mut();
    a.refresh_analysis();
}

/// Deletes a tree entry after asking: a hazard (with lines and controls), a cause group (all its lines) or a single line.
fn delete_node(ctx: &Ctx, n: Node) {
    match n {
        Node::H(h) => {
            let ok = { let a = ctx.borrow(); delete_hazard_dialog(a.db(), h) };
            if ok {
                let mut a = ctx.borrow_mut();
                a.line_id = None;
                a.hz_sel = None;
                a.tree_sel = None;
                a.refresh_analysis();
            }
        }
        Node::C(h, c) => {
            let (ids, n) = {
                let a = ctx.borrow();
                let ids: Vec<i64> = a.db().q("SELECT id FROM risk_lines WHERE hazard_id=? AND trim(coalesce(cause,''))=?", p![h, c.clone()]).iter().map(|r| r.id()).collect();
                let n: i64 = ids.iter().map(|i| a.db().vali("SELECT COUNT(*) FROM controls WHERE line_id=?", p![*i]).unwrap_or(0)).sum();
                (ids, n)
            };
            if ask(&format!("Delete hazard cause '{}' with its {} risk line(s) and {} risk control measure(s)?", if c.is_empty() { "(cause missing)" } else { &c }, ids.len(), n)) {
                let mut a = ctx.borrow_mut();
                for i in &ids {
                    a.db().x("DELETE FROM risk_lines WHERE id=?", p![*i]);
                }
                a.db().log(&format!("Hazard cause deleted: '{c}' ({} risk lines)", ids.len()));
                if a.line_id.map(|l| ids.contains(&l)).unwrap_or(false) {
                    a.line_id = None;
                }
                a.tree_sel = Some(Node::H(h));
                a.refresh_analysis();
            }
        }
        Node::L(l) => {
            let n = ctx.borrow().db().vali("SELECT COUNT(*) FROM controls WHERE line_id=?", p![l]).unwrap_or(0);
            if ask(&format!("Delete this risk line with its {n} risk control measure(s)?")) {
                let mut a = ctx.borrow_mut();
                let hz = a.db().vali("SELECT hazard_id FROM risk_lines WHERE id=?", p![l]);
                a.db().x("DELETE FROM risk_lines WHERE id=?", p![l]);
                a.db().log("Risk line deleted");
                if a.line_id == Some(l) {
                    a.line_id = None;
                }
                a.tree_sel = hz.map(Node::H);
                a.refresh_analysis();
            }
        }
    }
}
