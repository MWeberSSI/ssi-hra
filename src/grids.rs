//! SSI HRA - editable tables (grid definitions, row building, editing, saving). Created 2026-11-30 (UTC+7).
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # The table engine of the desktop app
//!
//! Almost every page shows a table ("grid"): hazards, controls, actions, team, lists, checks ... All of them use one
//! generic table component in `ui/app.slint` and the code in this file. Each table has an id (`gid`, e.g.
//! `"hazards"`) and a `GridState` in `App::grids`.
//!
//! Flow of data:
//!
//! ```text
//! database --build_rows--> GridState.rows (cells + raw values) --apply_view--> shown (filter / sort)
//!          --push_grid--> Slint `Grid` struct --> table on screen
//! user double-clicks a cell --> edit mode (text field / drop-down) --> grid_commit --> save_cell --> UPDATE ... --> refresh_grid
//! ```
//!
//! * `cells` = what is drawn (text, colours, bold, centred, strike-through, DEL button);
//!   `raw` = the stored value of each column (used for editing, sorting and the info line below the table).
//! * Columns are described by `ColSpec`: database column key, title, width in pixels and `Kind`.
//! * The callbacks from the UI (click, double-click, typing, Enter, Esc, header click, filter) are connected in
//!   `wire_grids`. They borrow the shared `App` (a `RefCell`) only briefly and never while a dialog is open -
//!   a dialog runs its own event loop, and a second borrow would panic.
use crate::{ask, delete_hazard_dialog, error, hexcol, info, pick_similar, ss, vm, App, AppWindow, Bridge, Cell, Choice, Col, Ctx, GRow, Grid, S};
use slint::{Color, ComponentHandle, SharedString};
use ssi_hra::db::{risk_colors, today, LIST_NAMES, V};
use ssi_hra::{logic, p, report, terms};
use std::collections::HashMap;

/// How a column behaves when the user double-clicks it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Calculated / read-only (grey background) - cannot be edited.
    Calc,
    /// Free text field (with autocomplete if the column has `complete`).
    Text,
    /// Drop-down with a fixed list of values.
    Combo,
    /// Editable drop-down: pick a value from the list or type your own.
    ECombo,
    /// The DEL button column (deletes the row).
    Button,
}

#[derive(Clone)]
/// Column definition: `key` = database column (or a computed key), `title`, width `w` in pixels, `kind`, and
/// `complete` = field key of `terms.rs` whose existing values are offered as autocomplete suggestions.
pub struct ColSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub w: f32,
    pub kind: Kind,
    pub complete: Option<&'static str>,
}

/// Short constructor for a column without autocomplete.
fn c(key: &'static str, title: &'static str, w: f32, kind: Kind) -> ColSpec {
    ColSpec { key, title, w, kind, complete: None }
}
/// Text column with autocomplete from the field `complete` (see `terms::FIELDS`).
fn ct(key: &'static str, title: &'static str, w: f32, complete: &'static str) -> ColSpec {
    ColSpec { key, title, w, kind: Kind::Text, complete: Some(complete) }
}
/// The DEL button column (always first, 46 px).
fn del() -> ColSpec {
    c("_del", "", 46.0, Kind::Button)
}

#[derive(Clone, Default)]
/// One table row: database `id`, an extra key `skey` (e.g. code of a risk class, line id of a flat row), the drawn
/// `cells` and the `raw` values (one per column).
pub struct RowData {
    pub id: i64,
    pub skey: String,
    pub cells: Vec<Cell>,
    pub raw: Vec<String>,
}

#[derive(Clone, Default)]
/// Everything the program knows about one table:
/// `cols` / `rows` = definition and data; `shown` = indices of the rows that pass the filter, in display (sort)
/// order; `filter` = text of the filter box; `sel` = selected rows (Ctrl+click adds); `cur` = clicked cell
/// (row, column); `edit` = cell being edited and `edit_text` its current text; `choices` = drop-down entries;
/// `sugg` = autocomplete suggestions for the typed text, taken from `all_vals`; `sort` = (column, ascending);
/// `sortable` = header click sorts; `scroll_to` / `seq` = ask the UI to scroll to a row (seq changes each time).
pub struct GridState {
    pub gid: &'static str,
    pub cols: Vec<ColSpec>,
    pub rows: Vec<RowData>,
    pub shown: Vec<usize>,
    pub filter: String,
    pub sel: Vec<usize>,
    pub cur: Option<(usize, usize)>,
    pub edit: Option<(usize, usize)>,
    pub edit_text: String,
    pub choices: Vec<(String, String)>,
    pub sugg: Vec<String>,
    pub all_vals: Vec<String>,
    pub sort: Option<(usize, bool)>,
    pub sortable: bool,
    pub scroll_to: i32,
    pub seq: i32,
}

impl GridState {
    /// Clears data, filter, selection, editing and sorting (when another project is opened).
    pub fn reset(&mut self) {
        self.rows.clear();
        self.shown.clear();
        self.filter.clear();
        self.sel.clear();
        self.cur = None;
        self.edit = None;
        self.sort = None;
    }
    /// Database ids of the selected rows, in table order.
    pub fn selected_ids(&self) -> Vec<i64> {
        let mut v: Vec<usize> = self.sel.clone();
        v.sort();
        v.iter().filter_map(|i| self.rows.get(*i)).map(|r| r.id).collect()
    }
    /// Id of the clicked row, or of the first selected row.
    pub fn current_id(&self) -> Option<i64> {
        self.cur.and_then(|(r, _)| self.rows.get(r)).map(|r| r.id).or_else(|| self.selected_ids().first().copied())
    }
    /// Selects the row with this id, puts the cursor on its first editable column and scrolls it into view.
    pub fn select_id(&mut self, id: i64) {
        if let Some(i) = self.rows.iter().position(|r| r.id == id) {
            self.sel = vec![i];
            self.cur = Some((i, self.cols.iter().position(|c| c.kind != Kind::Button && c.kind != Kind::Calc).unwrap_or(0)));
            self.scroll_to = self.shown.iter().position(|x| *x == i).map(|x| x as i32).unwrap_or(-1);
            self.seq += 1;
        }
    }
    /// Opens the editor on the cell of row `id` in column `key` (used after "+ Add" to start typing at once).
    pub fn start_edit_key(&mut self, id: i64, key: &str) {
        if let (Some(r), Some(ci)) = (self.rows.iter().position(|r| r.id == id), self.cols.iter().position(|c| c.key == key)) {
            self.edit = Some((r, ci));
            self.edit_text = self.rows[r].raw.get(ci).cloned().unwrap_or_default();
        }
    }
    /// Column under the horizontal position x (pixels from the left edge of the table).
    fn col_at(&self, x: f32) -> Option<usize> {
        let mut acc = 0.0;
        for (i, c) in self.cols.iter().enumerate() {
            if x >= acc && x < acc + c.w {
                return Some(i);
            }
            acc += c.w;
        }
        None
    }
    /// Recomputes `shown`: rows whose cell texts contain the filter text (case-insensitive), sorted by the sort column -
    /// numerically if both values are numbers, otherwise alphabetically.
    fn apply_view(&mut self) {
        let f = self.filter.to_lowercase();
        self.shown = (0..self.rows.len()).filter(|i| f.is_empty() || self.rows[*i].cells.iter().any(|c| c.text.to_lowercase().contains(&f))).collect();
        if let Some((col, asc)) = self.sort {
            let rows = &self.rows;
            self.shown.sort_by(|a, b| {
                let (x, y) = (&rows[*a].raw[col], &rows[*b].raw[col]);
                let o = match (x.parse::<f64>(), y.parse::<f64>()) {
                    (Ok(p), Ok(q)) => p.partial_cmp(&q).unwrap_or(std::cmp::Ordering::Equal),
                    _ => x.to_lowercase().cmp(&y.to_lowercase()),
                };
                if asc { o } else { o.reverse() }
            });
        }
    }
}

/// Creates the definitions of all tables of the app (called once at start). The last argument of `add` = sortable.
pub fn make_grids() -> HashMap<&'static str, GridState> {
    use Kind::*;
    let mut m = HashMap::new();
    let mut add = |gid: &'static str, cols: Vec<ColSpec>, sortable: bool| {
        m.insert(gid, GridState { gid, cols, sortable, scroll_to: -1, ..Default::default() });
    };
    add("hazards", vec![del(), c("hid", "ID", 56.0, Calc), c("status", "Status", 82.0, Combo), c("domain", "Domain", 150.0, ECombo),
                        ct("situation", "Hazardous situation", 240.0, "situation"), c("description", "Description", 240.0, Text),
                        ct("harm", "Harm (worst case)", 200.0, "harm"), c("latency", "Latency", 100.0, ECombo), c("severity", "Severity", 150.0, Combo),
                        c("S", "S", 36.0, Calc), c("rationale", "Rationale / reason for removal", 220.0, Text), c("causes", "# Causes", 70.0, Calc),
                        c("ctrls", "# Controls", 76.0, Calc), c("max_pre", "Max RPN before", 100.0, Calc), c("max_post", "Max RPN after", 96.0, Calc),
                        c("worst", "Residual risk", 96.0, Calc)], false);
    add("controls", vec![del(), ct("measure", "Risk control measure", 270.0, "measure"), c("ms", "MS", 52.0, Combo), c("originator", "Originator", 96.0, ECombo),
                         c("observable", "Obs.", 50.0, Combo), c("nh", "NH?", 50.0, Combo), c("alarm", "Alarm", 66.0, ECombo), c("alloc", "Alloc.", 64.0, ECombo),
                         c("rb", "R/B", 46.0, Combo), ct("requirement", "Requirement / comment", 220.0, "requirement"),
                         ct("verification", "Verification", 140.0, "verification"), c("check", "Check", 200.0, Calc)], false);
    add("flat", vec![c("hid", "ID", 48.0, Calc), c("situation", "Hazardous situation", 170.0, Calc), c("S", "S", 30.0, Calc), c("cause", "Hazard cause", 160.0, Calc),
                     c("source", "Technical source", 160.0, Calc), c("pre_l", "L", 30.0, Calc), c("pre_rpn", "RPN", 42.0, Calc), c("pre_risk", "Risk", 58.0, Calc),
                     c("measure", "Risk control measure", 250.0, Calc), c("ms", "MS", 38.0, Calc), c("post_l", "L", 30.0, Calc), c("post_rpn", "RPN", 42.0, Calc),
                     c("post_risk", "Risk", 58.0, Calc), c("rr", "RR", 38.0, Calc), c("alloc", "Alloc.", 54.0, Calc), c("verification", "Verification", 130.0, Calc),
                     c("check", "Check", 220.0, Calc)], false);
    add("checks", vec![c("where", "Where", 560.0, Calc), c("message", "Open point", 280.0, Calc)], true);
    add("rc", vec![c("id", "RC ID", 64.0, Calc), c("measure", "Risk control measure", 320.0, Calc), c("uses", "# Uses", 60.0, Calc), c("first", "First hazard", 86.0, Calc),
                   c("ms", "MS", 44.0, Calc), c("alloc", "Alloc.", 58.0, Calc), c("verification", "Verification", 150.0, Calc)], true);
    add("hc", vec![c("id", "HC ID", 64.0, Calc), c("cause", "Hazard cause", 290.0, Calc), c("hazards", "# Hazards", 76.0, Calc), c("first", "First hazard", 86.0, Calc)], true);
    add("actions", vec![del(), c("aid", "ID", 52.0, Calc), c("raised", "Raised", 96.0, Text), c("ref", "Ref (H- / RC- ...)", 120.0, Text), c("action", "Action", 360.0, Text),
                        c("owner", "Owner", 110.0, Text), c("due", "Due", 96.0, Text), c("status", "Status", 104.0, Combo), c("closed", "Closed", 96.0, Text),
                        c("notes", "Notes", 300.0, Text)], false);
    add("team", vec![del(), c("name", "Team member", 230.0, Text), c("abbr", "Abbr.", 80.0, Text), c("role", "Role / qualification", 420.0, Text)], false);
    add("revs", vec![del(), c("rev", "Rev", 70.0, Text), c("date", "Date (yyyy-mm-dd)", 130.0, Text), c("author", "Author", 130.0, Text),
                     c("description", "Description of change", 480.0, Text)], false);
    add("users", vec![del(), c("grp", "User group", 150.0, Text), c("role", "Role / tasks", 200.0, Text), c("age", "Age", 60.0, Text),
                      c("education", "Education", 130.0, Text), c("experience", "Experience", 130.0, Text), c("training", "Training", 130.0, Text),
                      c("limitations", "Limitations / special needs", 180.0, Text)], false);
    add("refs", vec![del(), c("kind", "Type", 110.0, Combo), c("number", "Number", 190.0, Text), c("title", "Title", 380.0, Text),
                     c("consideration", "Consideration (risks covered by compliance)", 330.0, Text)], false);
    add("chars", vec![del(), c("num", "No.", 44.0, Calc), c("topic", "Characteristic", 210.0, Text), c("question", "Question", 300.0, Calc),
                      c("answer", "Answer / rationale for this device", 380.0, Text), c("relevant", "Relevant", 76.0, Combo)], false);
    add("hzex", vec![del(), c("source", "Source", 150.0, Calc), c("category", "Category", 190.0, Text), c("item", "Hazard / initiating event", 300.0, Text),
                     c("status", "Status", 110.0, Combo), c("note", "Rationale / reference", 280.0, Text)], false);
    add("ep", vec![del(), c("function", "Essential performance (function)", 300.0, Text), c("criteria", "Pass / fail criterion", 320.0, Text),
                   c("alarm", "Alarm", 90.0, ECombo), c("ref", "Risk control / reference", 280.0, Text)], false);
    add("sw", vec![del(), c("name", "Software system", 180.0, Text), c("resides", "Resides on", 140.0, Text), c("version", "Version", 70.0, Text),
                   c("language", "Written in", 90.0, Text), c("soup", "SOUP / OTS", 130.0, Text), c("sclass", "IEC 62304 class", 110.0, Combo),
                   c("rationale", "Highest risk / rationale", 290.0, Text)], false);
    add("lists", vec![del(), c("code", "Code", 80.0, Text), c("name", "Name", 300.0, Text), c("description", "Description", 520.0, Text)], false);
    add("sev", vec![c("level", "Level", 60.0, Calc), c("name", "Name", 220.0, Text), c("definition", "Definition", 760.0, Text)], false);
    add("lik", vec![c("level", "Level", 60.0, Calc), c("name", "Name", 220.0, Text), c("definition", "Definition", 760.0, Text)], false);
    add("classes", vec![c("code", "Code", 70.0, Calc), c("name", "Name", 140.0, Text), c("meaning", "Meaning", 300.0, Text), c("action", "Required action", 420.0, Text)], false);
    add("log", vec![c("at", "When", 150.0, Calc), c("who", "Who", 180.0, Calc), c("what", "What", 760.0, Calc)], true);
    add("pairs", vec![c("a", "Entry A", 420.0, Calc), c("na", "Used", 60.0, Calc), c("b", "Entry B", 420.0, Calc), c("nb", "Used", 60.0, Calc),
                      c("ratio", "Similarity", 86.0, Calc)], true);
    add("spell", vec![c("word", "Word", 180.0, Calc), c("uses", "Uses", 60.0, Calc), c("where", "Found in", 300.0, Calc), c("repl", "Replace with", 240.0, ECombo)], true);
    m
}

// ------------------------------------------------------------------ cell helpers
// Cell helpers: black text colour, transparent background, plain cell, calculated (grey) cell, centred, risk class
// cell (coloured like the risk matrix), red text (open checks), DEL button, optional number as text, row builder.
fn black() -> Color {
    hexcol("#212121")
}
fn tr() -> Color {
    Color::from_argb_u8(0, 0, 0, 0)
}
fn cell(t: &str) -> Cell {
    Cell { text: ss(t), bg: tr(), fg: black(), bold: false, strike: false, center: false, button: false }
}
fn calc(t: &str) -> Cell {
    Cell { bg: hexcol("#FAFAFA"), ..cell(t) }
}
fn ctr(mut x: Cell) -> Cell {
    x.center = true;
    x
}
fn risk(t: &str) -> Cell {
    match risk_colors(t) {
        Some((bg, fg)) => Cell { bg: hexcol(bg), fg: hexcol(fg), bold: true, center: true, ..cell(t) },
        None => ctr(calc(t)),
    }
}
fn red(mut x: Cell) -> Cell {
    x.fg = hexcol("#C62828");
    x
}
fn btn() -> Cell {
    Cell { button: true, ..cell("DEL") }
}
fn o(v: Option<i64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

fn row(id: i64, cells: Vec<Cell>, raw: Vec<String>) -> RowData {
    RowData { id, skey: String::new(), cells, raw }
}

/// plain rows from a table: every column = text cell (raw = value)
// Calc columns are centred and grey; the code column of the risk classes table is coloured like the class.
fn simple_rows(app: &App, gid: &str, sql: &str, params: Vec<V>, keycol: &str) -> Vec<RowData> {
    let g = &app.grids[gid];
    app.db().q(sql, params).iter().map(|r| {
        let mut cells = vec![];
        let mut raw = vec![];
        for col in &g.cols {
            let v = if col.key == "_del" { String::new() } else { r.s(col.key) };
            cells.push(match col.kind {
                Kind::Button => btn(),
                Kind::Calc => {
                    if gid == "classes" && col.key == "code" { risk(&v) } else { ctr(calc(&v)) }
                }
                _ => cell(&v),
            });
            raw.push(v);
        }
        RowData { id: r.i(keycol).unwrap_or(0), skey: r.s(keycol), cells, raw }
    }).collect()
}

impl App {
    /// Reads the data of table `gid` from the database and turns it into rows with formatted cells.
    fn build_rows(&self, gid: &str) -> Vec<RowData> {
        let db = self.db();
        match gid {
            // Hazards: ID H-n, severity shown by name, # causes red if an active hazard has no cause yet, residual risk
            // coloured; dropped hazards grey with the situation struck through.
            "hazards" => {
                let st = logic::hazard_stats(db);
                let sev = logic::severity(db);
                logic::hazard_rows(db).iter().enumerate().map(|(i, h)| {
                    let dropped = h.s("status") == "Dropped";
                    let s = if dropped { None } else { st.get(&h.id()).cloned() };
                    let causes = s.as_ref().map(|x| x.causes).unwrap_or(0);
                    let worst = s.as_ref().map(|x| x.worst.clone()).unwrap_or_default();
                    let sv = h.i("severity").filter(|x| *x > 0);
                    let raw = vec![String::new(), format!("H-{}", i + 1), h.s("status"), h.s("domain"), h.s("situation"), h.s("description"), h.s("harm"),
                                   h.s("latency"), o(sv), o(sv), h.s("rationale"), if dropped { String::new() } else { causes.to_string() },
                                   s.as_ref().map(|x| x.controls.to_string()).unwrap_or_default(), o(s.as_ref().and_then(|x| x.max_pre)),
                                   o(s.as_ref().and_then(|x| x.max_post)), worst.clone()];
                    let mut cells: Vec<Cell> = raw.iter().enumerate().map(|(k, v)| match k {
                        0 => btn(),
                        1 => Cell { bold: true, ..calc(v) },
                        8 => cell(&sv.and_then(|x| sev.get(&x).cloned()).unwrap_or_default()),
                        9 | 12 | 13 | 14 => ctr(calc(v)),
                        11 => {
                            let mut x = ctr(calc(v));
                            if !dropped && causes == 0 { x.bg = hexcol("#FFCDD2"); }
                            x
                        }
                        15 => risk(v),
                        _ => cell(v),
                    }).collect();
                    if dropped {
                        for (k, x) in cells.iter_mut().enumerate() {
                            if k > 0 { x.fg = hexcol("#9E9E9E"); }
                        }
                        cells[4].strike = true;
                    }
                    row(h.id(), cells, raw)
                }).collect()
            }
            // Controls of the selected risk line (empty if no line is selected); the Check column in red.
            "controls" => {
                let lid = match self.line_id { Some(l) => l, None => return vec![] };
                logic::controls(db, lid).iter().map(|r| {
                    let chk = logic::control_checks(r).join("; ");
                    let g = &self.grids["controls"];
                    let raw: Vec<String> = g.cols.iter().map(|c| if c.key == "check" { chk.clone() } else if c.key == "_del" { String::new() } else { r.s(c.key) }).collect();
                    let cells = g.cols.iter().zip(raw.iter()).map(|(c, v)| match c.kind {
                        Kind::Button => btn(),
                        Kind::Calc => red(calc(v)),
                        Kind::Combo | Kind::ECombo => ctr(cell(v)),
                        _ => cell(v),
                    }).collect();
                    row(r.id(), cells, raw)
                }).collect()
            }
            // Flat analysis view (read-only); skey = risk line id, so a double-click can open that line in the tree view.
            "flat" => logic::flat_rows(db, true).iter().enumerate().map(|(i, f)| {
                let raw = vec![f.hid.clone(), f.situation.clone(), o(f.s), f.cause.clone(), f.source.clone(), o(f.pre_l), o(f.pre_rpn), f.pre_risk.clone(),
                               f.measure.clone(), f.ms.clone(), match f.post_s { Some(sv) => format!("{} (S{sv})", o(f.post_l)), None => o(f.post_l) }, o(f.post_rpn), f.post_risk.clone(), o(f.rr), f.alloc.clone(), f.verification.clone(),
                               f.check.clone()];
                let cells = raw.iter().enumerate().map(|(k, v)| match k {
                    0 | 1 => Cell { bold: true, ..cell(v) },
                    2 | 5 | 6 | 9 | 10 | 11 | 13 | 14 => ctr(cell(v)),
                    7 | 12 => if v.is_empty() { cell("") } else { risk(v) },
                    16 => red(cell(v)),
                    _ => cell(v),
                }).collect();
                RowData { id: i as i64, skey: f.line_id.to_string(), cells, raw }
            }).collect(),
            // Checks: skey = "hazard_id|line_id" to jump to the hazard or line on double-click.
            "checks" => logic::all_checks(db, None).iter().enumerate().map(|(i, c)| {
                RowData { id: i as i64, skey: format!("{}|{}", c.hazard_id, c.line_id.map(|x| x.to_string()).unwrap_or_default()),
                          cells: vec![cell(&c.r#where), red(cell(&c.message))], raw: vec![c.r#where.clone(), c.message.clone()] }
            }).collect(),
            "rc" => logic::rc_list(db).iter().enumerate().map(|(i, r)| {
                let raw = vec![r.id.clone(), r.measure.clone(), r.uses.to_string(), r.first.clone(), r.ms.clone(), r.alloc.clone(), r.verification.clone()];
                let cells = raw.iter().enumerate().map(|(k, v)| if k == 0 { Cell { bold: true, ..cell(v) } } else if [2, 3, 4, 5].contains(&k) { ctr(cell(v)) } else { cell(v) }).collect();
                row(i as i64, cells, raw)
            }).collect(),
            "hc" => logic::hc_list(db).iter().enumerate().map(|(i, r)| {
                let raw = vec![r.id.clone(), r.cause.clone(), r.hazards.to_string(), r.first.clone()];
                let cells = raw.iter().enumerate().map(|(k, v)| if k == 0 { Cell { bold: true, ..cell(v) } } else if k >= 2 { ctr(cell(v)) } else { cell(v) }).collect();
                row(i as i64, cells, raw)
            }).collect(),
            // Actions: ID A-n; an overdue due date is shown red on light red.
            "actions" => db.q("SELECT * FROM actions ORDER BY pos, id", p![]).iter().enumerate().map(|(i, a)| {
                let g = &self.grids["actions"];
                let raw: Vec<String> = g.cols.iter().map(|c| match c.key { "_del" => String::new(), "aid" => format!("A-{}", i + 1), k => a.s(k) }).collect();
                let od = logic::overdue(a);
                let cells = g.cols.iter().zip(raw.iter()).map(|(c, v)| match c.kind {
                    Kind::Button => btn(),
                    Kind::Calc => Cell { bold: true, ..calc(v) },
                    _ if c.key == "due" && od => Cell { bg: hexcol("#FFEBEE"), fg: hexcol("#C62828"), ..cell(v) },
                    _ => cell(v),
                }).collect();
                row(a.id(), cells, raw)
            }).collect(),
            "team" => simple_rows(self, gid, "SELECT * FROM team ORDER BY pos, id", p![], "id"),
            "users" => simple_rows(self, gid, "SELECT * FROM user_groups ORDER BY pos, id", p![], "id"),
            "refs" => simple_rows(self, gid, "SELECT * FROM refs ORDER BY CASE kind WHEN 'Methodology' THEN 0 ELSE 1 END, pos, id", p![], "id"),
            "ep" => simple_rows(self, gid, "SELECT * FROM ess_perf ORDER BY pos, id", p![], "id"),
            "sw" => simple_rows(self, gid, "SELECT * FROM software ORDER BY pos, id", p![], "id"),
            // Characteristics: number centred, topic bold, question grey, "Yes" in green.
            "chars" => {
                let mut v = simple_rows(self, gid, "SELECT * FROM characteristics ORDER BY pos, id", p![], "id");
                for r in v.iter_mut() {
                    r.cells[3] = Cell { fg: hexcol("#616161"), ..cell(&r.raw[3]) };
                    r.cells[1] = ctr(calc(&r.raw[1]));
                    r.cells[2] = Cell { bold: true, ..cell(&r.raw[2]) };
                    let rel = r.raw[5].clone();
                    if rel == "Yes" { r.cells[5] = Cell { fg: hexcol("#2E7D32"), bold: true, ..ctr(cell(&rel)) }; }
                    else { r.cells[5] = ctr(cell(&rel)); }
                }
                v
            }
            // Hazard examples: not applicable = grey (item struck through), added = bold blue, applicable = green status.
            "hzex" => {
                let mut v = simple_rows(self, gid, "SELECT * FROM hazard_examples ORDER BY pos, id", p![], "id");
                for r in v.iter_mut() {
                    let st = r.raw[4].clone();
                    for k in 1..r.cells.len() {
                        if k == 0 { continue; }
                        let t = r.raw[k].clone();
                        r.cells[k] = match st.as_str() {
                            "Not applicable" if k == 3 => Cell { fg: hexcol("#9E9E9E"), strike: true, ..cell(&t) },
                            "Not applicable" => Cell { fg: hexcol("#9E9E9E"), ..cell(&t) },
                            "Added" if k == 3 => Cell { bold: true, fg: hexcol("#1565C0"), ..cell(&t) },
                            "Applicable" if k == 4 => Cell { fg: hexcol("#2E7D32"), bold: true, ..cell(&t) },
                            _ if k == 1 => Cell { fg: hexcol("#616161"), ..cell(&t) },
                            _ => cell(&t),
                        };
                    }
                }
                v
            }
            "revs" => simple_rows(self, gid, "SELECT * FROM revisions ORDER BY pos, id", p![], "id"),
            "lists" => simple_rows(self, gid, "SELECT * FROM lists WHERE list=? ORDER BY pos, id", p![LIST_NAMES[self.list_index].0], "id"),
            "sev" => simple_rows(self, gid, "SELECT * FROM severity ORDER BY level", p![], "level"),
            "lik" => simple_rows(self, gid, "SELECT * FROM likelihood ORDER BY level", p![], "level"),
            "classes" => simple_rows(self, gid, "SELECT * FROM risk_classes ORDER BY pos", p![], "code"),
            // Change log: newest 500 entries first.
            "log" => db.q("SELECT * FROM change_log ORDER BY id DESC LIMIT 500", p![]).iter().map(|r| {
                let raw = vec![r.s("at"), r.s("who"), r.s("what")];
                row(r.id(), raw.iter().map(|v| cell(v)).collect(), raw)
            }).collect(),
            // Near-duplicate pairs and spelling issues come from the last scan on the Terms page (kept in App).
            "pairs" => self.pairs.iter().enumerate().map(|(i, d)| {
                let raw = vec![d.a.clone(), d.na.to_string(), d.b.clone(), d.nb.to_string(), format!("{:.0}%", d.ratio * 100.0)];
                let cells = raw.iter().enumerate().map(|(k, v)| if k % 2 == 1 || k == 4 { ctr(cell(v)) } else { cell(v) }).collect();
                row(i as i64, cells, raw)
            }).collect(),
            "spell" => self.issues.iter().enumerate().map(|(i, d)| {
                let rp = self.repl.get(&d.word).cloned().unwrap_or_default();
                let raw = vec![d.word.clone(), d.uses.to_string(), d.r#where.clone(), rp.clone()];
                let cells = vec![Cell { bold: true, ..cell(&d.word) }, ctr(cell(&d.uses.to_string())), cell(&d.r#where),
                                 Cell { fg: hexcol("#2E7D32"), ..cell(&rp) }];
                row(i as i64, cells, raw)
            }).collect(),
            _ => vec![],
        }
    }

    /// Reloads a table from the database, keeps selection and cursor on the same ids, re-applies filter / sort and shows it.
    pub fn refresh_grid(&mut self, gid: &str) {
        if self.db.is_none() {
            return;
        }
        let rows = self.build_rows(gid);
        let g = self.grids.get_mut(gid).unwrap();
        let sel_ids: Vec<i64> = g.sel.iter().filter_map(|i| g.rows.get(*i)).map(|r| r.id).collect();
        let cur = g.cur.and_then(|(r, c)| g.rows.get(r).map(|x| (x.id, c)));
        g.rows = rows;
        g.sel = g.rows.iter().enumerate().filter(|(_, r)| sel_ids.contains(&r.id)).map(|(i, _)| i).collect();
        g.cur = cur.and_then(|(id, c)| g.rows.iter().position(|r| r.id == id).map(|r| (r, c)));
        g.edit = None;
        g.sugg.clear();
        g.apply_view();
        self.push_grid(gid);
    }

    /// Copies the state of a table into the Slint property of that table (column positions, visible rows, edit state,
    /// drop-down entries, suggestions, info line). Slint redraws the table automatically when a property changes.
    pub fn push_grid(&self, gid: &str) {
        let g = &self.grids[gid];
        let mut x = 0.0;
        let cols: Vec<Col> = g.cols.iter().enumerate().map(|(i, c)| {
            let arrow = match g.sort { Some((k, asc)) if k == i => if asc { " ▲" } else { " ▼" }, _ => "" };
            let col = Col { title: ss(&format!("{}{}", c.title, arrow)), x, w: c.w, tip: SharedString::new() };
            x += c.w;
            col
        }).collect();
        let rows: Vec<GRow> = g.shown.iter().map(|i| GRow { cells: vm(g.rows[*i].cells.clone()), selected: g.sel.contains(i) }).collect();
        // Edit state for the UI: row index among the shown rows, column, and editor kind 1 = text, 2 = drop-down, 3 = editable drop-down.
        let (er, ec, ek) = match g.edit {
            Some((r, cidx)) => {
                let kind = match g.cols[cidx].kind { Kind::Text => 1, Kind::Combo => 2, Kind::ECombo => 3, _ => 0 };
                (g.shown.iter().position(|x| *x == r).map(|x| x as i32).unwrap_or(-1), cidx as i32, kind)
            }
            None => (-1, -1, 0),
        };
        // Info line below the table: "Column title:  full text of the clicked cell" (long texts are cut in the cells).
        let info = match g.cur {
            Some((r, cidx)) if g.rows.get(r).is_some() => {
                let t = g.rows[r].cells.get(cidx).map(|c| c.text.to_string()).unwrap_or_default();
                if t.chars().count() > 0 && g.cols[cidx].kind != Kind::Button { format!("{}:  {}", g.cols[cidx].title, t) } else { String::new() }
            }
            _ => String::new(),
        };
        let grid = Grid {
            cols: vm(cols), rows: vm(rows), total_w: x, edit_row: er, edit_col: ec, edit_kind: if er < 0 { 0 } else { ek }, edit_text: ss(&g.edit_text),
            choices: vm(g.choices.iter().map(|(v, l)| Choice { value: ss(v), label: ss(l) }).collect()),
            sugg: vm(g.sugg.iter().map(|s| ss(s)).collect()), info: ss(&info), scroll_to: g.scroll_to, scroll_seq: g.seq,
        };
        let ui = self.ui();
        let s = ui.global::<S>();
        match gid {
            "hazards" => s.set_hazards(grid),
            "controls" => s.set_controls(grid),
            "flat" => s.set_flat(grid),
            "checks" => {
                s.set_checks_count(ss(&format!("{} open point(s)", g.rows.len())));
                s.set_checks(grid)
            }
            "rc" => s.set_rc(grid),
            "hc" => s.set_hc(grid),
            "actions" => s.set_actions(grid),
            "team" => s.set_team(grid),
            "users" => s.set_users(grid),
            "refs" => s.set_refs(grid),
            "chars" => s.set_chars(grid),
            "hzex" => s.set_hzex(grid),
            "ep" => s.set_ep(grid),
            "sw" => s.set_sw(grid),
            "revs" => s.set_revs(grid),
            "lists" => s.set_lists(grid),
            "sev" => s.set_sev(grid),
            "lik" => s.set_lik(grid),
            "classes" => s.set_classes(grid),
            "log" => s.set_log(grid),
            "pairs" => s.set_pairs(grid),
            "spell" => s.set_spell(grid),
            _ => {}
        }
    }

    /// Drop-down entries (stored value, shown label) for a column. An empty first entry allows clearing the cell
    /// (not for spelling replacements). For the spelling table the entries are the suggestions of that word.
    fn choices_for(&self, gid: &str, key: &str, row: usize) -> Vec<(String, String)> {
        let db = self.db();
        let yn = |v: &[&str]| v.iter().map(|x| (x.to_string(), x.to_string())).collect::<Vec<_>>();
        let mut out: Vec<(String, String)> = match (gid, key) {
            ("hazards", "status") => yn(&["Active", "Dropped"]),
            ("hazards", "domain") => logic::list_choices(db, "domain", false),
            ("hazards", "latency") => logic::list_choices(db, "latency", false),
            ("hazards", "severity") => logic::severity_choices(db),
            ("controls", "ms") => logic::list_choices(db, "ms", true),
            ("controls", "originator") => logic::list_choices(db, "originator", false),
            ("controls", "observable") => yn(&["Y", "N"]),
            ("controls", "nh") => yn(&["Y", "N", "-"]),
            ("controls", "alarm") => {
                let mut v = vec![("*".to_string(), "*  alarm / user involvement (alarm not specified)".to_string())];
                v.extend(logic::list_choices(db, "alarm", true));
                v
            }
            ("controls", "alloc") => logic::list_choices(db, "alloc", true),
            ("controls", "rb") => vec![("*".into(), "*  residual risk vs. benefit accepted".into())],
            ("actions", "status") => logic::list_choices(db, "action_status", false),
            ("refs", "kind") => yn(&report::REF_KINDS),
            ("chars", "relevant") => yn(&report::RELEVANT),
            ("hzex", "status") => yn(&report::EX_STATUS),
            ("sw", "sclass") => vec![("A".into(), "A  no injury or damage to health is possible".into()),
                                     ("B".into(), "B  non-serious injury is possible".into()),
                                     ("C".into(), "C  death or serious injury is possible".into())],
            ("ep", "alarm") => logic::list_choices(db, "alarm", true),
            ("spell", "repl") => self.issues.get(self.grids["spell"].rows.get(row).map(|r| r.id as usize).unwrap_or(0))
                .map(|d| d.suggestions.iter().map(|s| (s.clone(), s.clone())).collect()).unwrap_or_default(),
            _ => vec![],
        };
        if gid != "spell" {
            out.insert(0, (String::new(), String::new()));
        }
        out
    }

    /// fill choices / completion values for the active edit
    pub fn prepare_edit(&mut self, gid: &str) {
        let (r, ci) = match self.grids[gid].edit { Some(e) => e, None => return };
        let col = self.grids[gid].cols[ci].clone();
        let choices = if matches!(col.kind, Kind::Combo | Kind::ECombo) { self.choices_for(gid, col.key, r) } else { vec![] };
        let all = col.complete.map(|k| terms::values(self.db(), k)).unwrap_or_default();
        let g = self.grids.get_mut(gid).unwrap();
        g.choices = choices;
        g.all_vals = all;
        g.sugg.clear();
    }
}

// ------------------------------------------------------------------ row add / delete / move (simple tables)
/// Database table behind a simple table id ("" for tables that are not edited row by row here).
fn table_of(gid: &str) -> &'static str {
    match gid {
        "team" => "team",
        "revs" => "revisions",
        "actions" => "actions",
        "lists" => "lists",
        "users" => "user_groups",
        "refs" => "refs",
        "chars" => "characteristics",
        "hzex" => "hazard_examples",
        "ep" => "ess_perf",
        "sw" => "software",
        _ => "",
    }
}

/// "+ Add": inserts a new row at the end with sensible defaults, selects it and opens the first text column for typing.
pub fn add_row(a: &mut App, gid: &'static str) {
    let t = table_of(gid);
    let db = a.db();
    let id = match gid {
        "lists" => {
            let k = LIST_NAMES[a.list_index].0;
            let pos = db.val("SELECT MAX(pos) FROM lists WHERE list=?", p![k]).f().unwrap_or(0.0) + 1.0;
            db.x("INSERT INTO lists(list,pos,name) VALUES(?,?,'new entry')", p![k, pos])
        }
        "actions" => {
            let pos = db.val("SELECT MAX(pos) FROM actions", p![]).f().unwrap_or(0.0) + 1.0;
            db.x("INSERT INTO actions(pos,raised,status,action) VALUES(?,?,'Open','')", p![pos, today()])
        }
        "users" | "refs" | "chars" | "hzex" | "ep" | "sw" => {
            let pos = db.val(&format!("SELECT MAX(pos) FROM {t}"), p![]).f().unwrap_or(0.0) + 1.0;
            match gid {
                "refs" => db.x("INSERT INTO refs(pos,kind,number) VALUES(?,'Compliance','')", p![pos]),
                "chars" => {
                    let n = db.vali("SELECT COUNT(*) FROM characteristics", p![]).unwrap_or(0) + 1;
                    db.x("INSERT INTO characteristics(pos,num,topic,question,answer,relevant) VALUES(?,?,'','(own question)','','')", p![pos, n.to_string()])
                }
                "hzex" => db.x("INSERT INTO hazard_examples(pos,source,category,item,status) VALUES(?,'Device specific','','','Added')", p![pos]),
                _ => db.x(&format!("INSERT INTO {t}(pos) VALUES(?)"), p![pos]),
            }
        }
        "revs" => {
            let pos = db.val("SELECT MAX(pos) FROM revisions", p![]).f().unwrap_or(0.0) + 1.0;
            db.x("INSERT INTO revisions(pos,rev,date) VALUES(?,'',?)", p![pos, today()])
        }
        _ => {
            let pos = db.val(&format!("SELECT MAX(pos) FROM {t}"), p![]).f().unwrap_or(0.0) + 1.0;
            db.x(&format!("INSERT INTO {t}(pos,name) VALUES(?,'')"), p![pos])
        }
    };
    a.refresh_grid(gid);
    let first = a.grids[gid].cols.iter().find(|c| matches!(c.kind, Kind::Text)).map(|c| c.key).unwrap_or("name");
    let g = a.grids.get_mut(gid).unwrap();
    g.select_id(id);
    g.start_edit_key(id, first);
    a.prepare_edit(gid);
    a.push_grid(gid);
}

/// Deletes the given rows (or the selected rows) of a simple table after asking the user.
pub fn delete_rows(ctx: &Ctx, gid: &'static str, ids: Option<Vec<i64>>) {
    let ids = match ids { Some(v) => v, None => { let a = ctx.borrow(); if a.db.is_none() { return; } a.grids[gid].selected_ids() } };
    if ids.is_empty() {
        return;
    }
    if !ask(&format!("Delete {} row(s)?", ids.len())) {
        return;
    }
    let mut a = ctx.borrow_mut();
    let t = table_of(gid);
    for i in &ids {
        a.db().x(&format!("DELETE FROM {t} WHERE id=?"), p![*i]);
    }
    a.grids.get_mut(gid).unwrap().sel.clear();
    a.refresh_grid(gid);
}

/// ▲ / ▼: moves the first selected row one place up (d = -1) or down (+1). List entries move only within their list.
pub fn move_rows(a: &mut App, gid: &'static str, d: i32) {
    let ids = a.grids[gid].selected_ids();
    if let Some(id) = ids.first() {
        let grp = if gid == "lists" { "list" } else { "NULL" };
        logic::move_row(a.db(), table_of(gid), *id, d as i64, grp);
        a.refresh_grid(gid);
        a.grids.get_mut(gid).unwrap().select_id(*id);
        a.push_grid(gid);
    }
}

/// Deletes risk control measures after asking (the question names the measure if only one is deleted).
pub fn delete_controls(ctx: &Ctx, ids: Vec<i64>) {
    if ids.is_empty() {
        return;
    }
    let txt = {
        let a = ctx.borrow();
        if ids.len() == 1 {
            let m = a.db().vals("SELECT measure FROM controls WHERE id=?", p![ids[0]]);
            format!("'{}'", if m.is_empty() { "(empty)".into() } else { m })
        } else {
            format!("{} risk control measures", ids.len())
        }
    };
    if !ask(&format!("Delete risk control measure {txt}?")) {
        return;
    }
    let mut a = ctx.borrow_mut();
    for i in &ids {
        a.db().x("DELETE FROM controls WHERE id=?", p![*i]);
    }
    a.grids.get_mut("controls").unwrap().sel.clear();
    after_control_change(&mut a);
}

/// After a control changed: reload the controls table, the hazard / line tree and the rating chips of the line.
fn after_control_change(a: &mut App) {
    a.refresh_grid("controls");
    a.build_tree();
    if let Some(l) = a.current_line() {
        a.update_chips(&l);
    }
}

// ------------------------------------------------------------------ saving an edited cell
/// Saves an edited cell. First, for texts that are reused (situation, harm, measure, requirement, verification) the user
/// is offered a very similar existing wording (`pick_similar`). A hazardous situation must not be empty or a
/// duplicate. Then the value is written (empty = NULL) to the right table and the table is reloaded.
fn save_cell(ctx: &Ctx, gid: &'static str, id: i64, skey: String, key: &'static str, value: String) {
    // similar-entry prompt (no borrow held across the dialog)
    let value = match (gid, key) {
        ("hazards", "situation") | ("hazards", "harm") | ("controls", "measure") | ("controls", "requirement") | ("controls", "verification") if !value.is_empty() => {
            let a = ctx.borrow();
            pick_similar(a.db(), key, &value)
        }
        _ => value,
    };
    if gid == "hazards" && key == "situation" {
        let a = ctx.borrow();
        let msg = if value.is_empty() { Some("The hazardous situation cannot be empty.") }
                  else if logic::situation_exists(a.db(), &value, Some(id)) { Some("This hazardous situation already exists.") } else { None };
        if let Some(m) = msg {
            drop(a);
            error(m);
            ctx.borrow_mut().refresh_grid(gid);
            return;
        }
    }
    let mut a = ctx.borrow_mut();
    let v = if value.is_empty() { V::N } else { V::S(value.clone()) };
    match gid {
        "hazards" => {
            let v = if key == "severity" { value.parse::<i64>().map(V::I).unwrap_or(V::N) } else { v };
            a.db().x(&format!("UPDATE hazards SET {key}=? WHERE id=?"), vec![v, V::I(id)]);
            a.refresh_grid("hazards");
        }
        "controls" => {
            a.db().x(&format!("UPDATE controls SET {key}=? WHERE id=?"), vec![v, V::I(id)]);
            after_control_change(&mut a);
        }
        "actions" | "team" | "revs" | "lists" | "users" | "refs" | "chars" | "hzex" | "ep" | "sw" => {
            let t = table_of(gid);
            let v = if gid == "lists" && key == "name" && value.is_empty() { V::S("(empty)".into()) } else { v };
            a.db().x(&format!("UPDATE {t} SET {key}=? WHERE id=?"), vec![v, V::I(id)]);
            a.refresh_grid(gid);
        }
        "sev" | "lik" => {
            let t = if gid == "sev" { "severity" } else { "likelihood" };
            if key == "name" && value.is_empty() {
                a.refresh_grid(gid);
                return;
            }
            a.db().x(&format!("UPDATE {t} SET {key}=? WHERE level=?"), vec![v, V::I(id)]);
            a.refresh_grid(gid);
        }
        "classes" => {
            a.db().x(&format!("UPDATE risk_classes SET {key}=? WHERE code=?"), vec![v, V::S(skey)]);
            a.refresh_grid(gid);
        }
        "spell" => {
            if let Some(w) = a.issues.get(id as usize).map(|d| d.word.clone()) {
                a.repl.insert(w, value);
            }
            a.refresh_grid(gid);
        }
        _ => {}
    }
}

/// Turns a table id received from the UI (a SharedString) into the matching `&'static str` ("" if unknown).
pub fn gid_static(g: &str) -> &'static str {
    match g {
        "hazards" => "hazards", "controls" => "controls", "flat" => "flat", "checks" => "checks", "rc" => "rc", "hc" => "hc", "actions" => "actions",
        "team" => "team", "revs" => "revs", "lists" => "lists", "sev" => "sev", "lik" => "lik", "classes" => "classes", "log" => "log",
        "pairs" => "pairs", "spell" => "spell", "users" => "users", "refs" => "refs", "chars" => "chars", "hzex" => "hzex",
        "ep" => "ep", "sw" => "sw", _ => "",
    }
}

/// Connects the callbacks of the generic table component (Bridge global in app.slint) to the code above.
pub fn wire_grids(ctx: &Ctx, ui: &AppWindow) {
    let b = ui.global::<Bridge>();
    {
        let c = ctx.clone();
        // Single click: DEL button -> delete that row (after the borrow is released); otherwise select (Ctrl = add/remove) and set the cursor.
        b.on_grid_click(move |gid, ri, x, ctrl| {
            let gid = gid_static(&gid);
            let action = {
                let mut a = c.borrow_mut();
                if a.db.is_none() || gid.is_empty() { return; }
                let g = a.grids.get_mut(gid).unwrap();
                let r = match g.shown.get(ri as usize) { Some(r) => *r, None => return };
                if let Some((er, _)) = g.edit {
                    if er != r { g.edit = None; }
                }
                let col = g.col_at(x);
                if let Some(ci) = col {
                    if g.cols[ci].kind == Kind::Button {
                        Some(g.rows[r].id)
                    } else {
                        if ctrl {
                            if let Some(p) = g.sel.iter().position(|x| *x == r) { g.sel.remove(p); } else { g.sel.push(r); }
                        } else {
                            g.sel = vec![r];
                        }
                        g.cur = Some((r, ci));
                        a.push_grid(gid);
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(id) = action {
                match gid {
                    "hazards" => {
                        let ok = { let a = c.borrow(); delete_hazard_dialog(a.db(), id) };
                        if ok { c.borrow_mut().refresh_grid("hazards"); }
                    }
                    "controls" => delete_controls(&c, vec![id]),
                    _ => delete_rows(&c, gid, Some(vec![id])),
                }
            }
        });
    }
    {
        let c = ctx.clone();
        // Double-click: flat view / checks -> jump to the line or hazard; editable cell -> start editing.
        b.on_grid_dbl(move |gid, ri, x| {
            let gid = gid_static(&gid);
            let mut a = c.borrow_mut();
            if a.db.is_none() || gid.is_empty() { return; }
            let (r, ci, kind, skey) = {
                let g = &a.grids[gid];
                let r = match g.shown.get(ri as usize) { Some(r) => *r, None => return };
                let ci = match g.col_at(x) { Some(c) => c, None => return };
                (r, ci, g.cols[ci].kind, g.rows[r].skey.clone())
            };
            match gid {
                "flat" => {
                    if let Ok(lid) = skey.parse::<i64>() {
                        a.flat_view = false;
                        a.goto_line(lid);
                    }
                    return;
                }
                "checks" => {
                    let mut it = skey.split('|');
                    let hz: i64 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                    let line: Option<i64> = it.next().and_then(|x| x.parse().ok());
                    match line {
                        Some(l) => { a.go(3); a.goto_line(l); }
                        None => { a.go(2); a.grids.get_mut("hazards").unwrap().select_id(hz); a.push_grid("hazards"); }
                    }
                    return;
                }
                _ => {}
            }
            if matches!(kind, Kind::Calc | Kind::Button) {
                return;
            }
            let g = a.grids.get_mut(gid).unwrap();
            g.edit = Some((r, ci));
            g.edit_text = g.rows[r].raw.get(ci).cloned().unwrap_or_default();
            g.sel = vec![r];
            g.cur = Some((r, ci));
            a.prepare_edit(gid);
            a.push_grid(gid);
        });
    }
    {
        let c = ctx.clone();
        // Typing in a text editor: up to 12 existing values that contain the typed text are offered as suggestions.
        b.on_grid_edited(move |gid, t| {
            let gid = gid_static(&gid);
            let mut a = c.borrow_mut();
            if a.db.is_none() || gid.is_empty() { return; }
            let g = a.grids.get_mut(gid).unwrap();
            if g.edit.is_none() || g.all_vals.is_empty() { return; }
            let tl = t.to_lowercase();
            g.sugg = if tl.trim().is_empty() { vec![] } else {
                g.all_vals.iter().filter(|v| v.to_lowercase().contains(&tl) && v.as_str() != t.as_str()).take(12).cloned().collect()
            };
            g.edit_text = t.to_string();
            a.push_grid(gid);
        });
    }
    {
        let c = ctx.clone();
        // Esc: leave edit mode without saving.
        b.on_grid_cancel(move |gid| {
            let gid = gid_static(&gid);
            let mut a = c.borrow_mut();
            if gid.is_empty() || a.db.is_none() { return; }
            let g = a.grids.get_mut(gid).unwrap();
            g.edit = None;
            g.sugg.clear();
            a.push_grid(gid);
        });
    }
    {
        let c = ctx.clone();
        // Enter / leaving the field: save the value if it changed (outer spaces removed).
        b.on_grid_commit(move |gid, value| {
            let gid = gid_static(&gid);
            let job = {
                let mut a = c.borrow_mut();
                if a.db.is_none() || gid.is_empty() { return; }
                let g = a.grids.get_mut(gid).unwrap();
                let (r, ci) = match g.edit.take() { Some(e) => e, None => return };
                g.sugg.clear();
                let old = g.rows[r].raw.get(ci).cloned().unwrap_or_default();
                let job = (g.rows[r].id, g.rows[r].skey.clone(), g.cols[ci].key, old);
                a.push_grid(gid);
                job
            };
            let value = value.trim().to_string();
            if value == job.3 {
                return;
            }
            save_cell(&c, gid, job.0, job.1, job.2, value);
        });
    }
    {
        let c = ctx.clone();
        // Header click on a sortable table: ascending -> descending -> unsorted.
        b.on_grid_header(move |gid, col| {
            let gid = gid_static(&gid);
            let mut a = c.borrow_mut();
            if a.db.is_none() || gid.is_empty() { return; }
            let g = a.grids.get_mut(gid).unwrap();
            if !g.sortable { return; }
            let col = col as usize;
            g.sort = match g.sort { Some((k, true)) if k == col => Some((k, false)), Some((k, false)) if k == col => None, _ => Some((col, true)) };
            g.apply_view();
            a.push_grid(gid);
        });
    }
    {
        let c = ctx.clone();
        // Filter box above a table: show only rows that contain the text.
        ui.global::<S>().on_filter(move |gid, t| {
            let gid = gid_static(&gid);
            let mut a = c.borrow_mut();
            if a.db.is_none() || gid.is_empty() { return; }
            let g = a.grids.get_mut(gid).unwrap();
            g.filter = t.to_string();
            g.apply_view();
            a.push_grid(gid);
        });
    }
    // (Keeps the `info` import in use.)
    let _ = info;
}
