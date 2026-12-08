//! SSI HRA - export a project into the Excel HRA template v4.8 (.xlsm, with macros, formulas and charts).
//! The input cells are written directly into the workbook XML, so VBA, buttons, charts, formulas, data validation and
//! formatting stay untouched. Excel recalculates everything when the file is opened (fullCalcOnLoad).
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! Created 2026-11-30 (UTC+7). Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # How it works (for beginners)
//!
//! An `.xlsm` file is a ZIP archive of XML files. Each worksheet is one file such as `xl/worksheets/sheet3.xml`
//! with a `<sheetData>` element that holds `<row>` elements, which hold `<c>` (cell) elements. Instead of using an
//! Excel library (which would lose macros, charts and validation), this module:
//!
//! 1. unpacks the template that is built into the program (`TEMPLATE`) into memory,
//! 2. finds the XML file of each needed sheet by name (`workbook.xml` + its relationship file),
//! 3. changes only the *input* cells with a tiny cell writer (`Sheet`) - every cell keeps its style (`s="..."`),
//!    the text is written as an inline string, all other rows and cells are copied byte for byte,
//! 4. sets `fullCalcOnLoad="1"` in `workbook.xml` so Excel recalculates all formulas on opening,
//! 5. zips everything again into `<target>.tmp` and renames it to the target (so a failed export never leaves a
//!    half-written file).
//!
//! The fixed row / column positions below match the template v4.8. If the template layout changes, these
//! constants and the cell addresses in `fill` must be updated together.
use crate::db::Db;
use crate::logic;
use crate::p;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::sync::OnceLock;

/// Compiles a regular expression once and keeps it (OnceLock) - the sheet functions call this many thousand times.
fn rx(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}
// Cached regular expressions: whole row, one row split into attributes / content, one cell, style attribute, `spans`.
static RE_ROW: OnceLock<Regex> = OnceLock::new();
static RE_ROW1: OnceLock<Regex> = OnceLock::new();
static RE_CELL: OnceLock<Regex> = OnceLock::new();
static RE_STYLE: OnceLock<Regex> = OnceLock::new();
static RE_SPANS: OnceLock<Regex> = OnceLock::new();

/// The Excel template v4.8, built into the program at compile time (so no extra file has to be installed).
pub static TEMPLATE: &[u8] = include_bytes!("../assets/HRA_Template_v4.8.xlsm");

/// Rows of the Hazards sheet: HZ0..HZN (200 hazards), Analysis sheet: AN0..ANN (1000 rows),
/// Actions sheet: AC0..ACN (200 actions); NPROF = number of risk-profile blocks on the Risk Matrix sheet.
/// SCOPE_ROWS = the scope sections of the Scope sheet with the number of lines available for each.
const HZ0: u32 = 7;
const HZN: u32 = 206;
const AN0: u32 = 7;
const ANN: u32 = 1006;
const AC0: u32 = 5;
const ACN: u32 = 204;
const NPROF: usize = 6;
const SCOPE_ROWS: [(&str, u32); 10] = [("Intended use / Indications", 8), ("Contraindications", 5), ("Known side effects", 5), ("Exclusions (out of scope)", 5),
                                        ("User groups", 4), ("Use environment", 4), ("Operation / duty cycle", 4), ("System states", 4),
                                        ("Interfaces / accessories", 4), ("Applicable standards", 5)];

/// Column letters -> number: A = 1, Z = 26, AA = 27, AH = 34 ...
fn col_index(l: &str) -> u32 {
    l.chars().fold(0, |n, c| n * 26 + (c.to_ascii_uppercase() as u32 - 64))
}
/// Column number -> letters (the reverse of `col_index`).
fn col_letters(mut n: u32) -> String {
    let mut s = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (65 + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}
/// Makes text safe for XML: removes control characters that XML does not allow (and \r) and escapes & < >.
fn esc(s: &str) -> String {
    s.chars().filter(|c| !matches!(*c as u32, 0..=8 | 11 | 12 | 14..=31) && *c != '\r')
        .collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// minimal cell writer for one worksheet XML
///
/// `head` / `tail` = XML before and after `<sheetData>` (column widths, merged cells, validation ... - kept as is);
/// `raw` = the original XML of every row, by row number; `rows` = rows that were changed, parsed into
/// (row attributes, cells by column number). Only changed rows are rebuilt when the sheet is written back.
struct Sheet {
    head: String,
    tail: String,
    raw: BTreeMap<u32, String>,
    rows: HashMap<u32, (String, BTreeMap<u32, String>)>,
}

impl Sheet {
    /// Splits a worksheet XML into head, rows and tail. An empty sheet has `<sheetData/>` instead of a pair of tags.
    fn new(xml: &str) -> Sheet {
        let (head, body, tail) = match (xml.find("<sheetData>"), xml.find("</sheetData>")) {
            (Some(a), Some(b)) => (xml[..a].to_string(), xml[a + 11..b].to_string(), xml[b + 12..].to_string()),
            _ => {
                let a = xml.find("<sheetData/>").unwrap_or(xml.len());
                (xml[..a].to_string(), String::new(), xml[(a + 12).min(xml.len())..].to_string())
            }
        };
        // Remember every <row r="n" ...>...</row> (or empty <row .../>) by its row number.
        let re = rx(&RE_ROW, r#"(?s)<row r="(\d+)"[^>]*?(?:/>|>.*?</row>)"#);
        let raw = re.captures_iter(&body).map(|c| (c[1].parse().unwrap_or(0), c[0].to_string())).collect();
        Sheet { head, tail, raw, rows: HashMap::new() }
    }
    /// Row `r` for editing: parsed from `raw` the first time it is needed (or created empty if the template has no such row).
    fn row(&mut self, r: u32) -> &mut (String, BTreeMap<u32, String>) {
        if !self.rows.contains_key(&r) {
            let parsed = match self.raw.get(&r) {
                None => (String::new(), BTreeMap::new()),
                Some(src) => {
                    let rre = rx(&RE_ROW1, r#"(?s)^<row r="\d+"([^>]*?)(?:/>|>(.*?)</row>)$"#);
                    let cre = rx(&RE_CELL, r#"(?s)<c r="([A-Z]+)\d+"[^>]*?(?:/>|>.*?</c>)"#);
                    let c = rre.captures(src).unwrap();
                    let attrs = c.get(1).map(|m| m.as_str().to_string()).unwrap_or_default();
                    let cells = c.get(2).map(|m| cre.captures_iter(m.as_str()).map(|x| (col_index(&x[1]), x[0].to_string())).collect()).unwrap_or_default();
                    (attrs, cells)
                }
            };
            self.rows.insert(r, parsed);
        }
        self.rows.get_mut(&r).unwrap()
    }
    /// Writes text into cell `rf` (e.g. "B12"). The style of the existing cell is kept; an empty value leaves an empty,
    /// styled cell. Values are always written as text (`inlineStr`) - the template's formulas convert where needed.
    fn set(&mut self, rf: &str, value: &str) {
        // Split "B12" into the column letters "B" and the row number 12.
        let letters: String = rf.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        let r: u32 = rf[letters.len()..].parse().unwrap_or(0);
        let c = col_index(&letters);
        let sre = rx(&RE_STYLE, r#"\ss="(\d+)""#);
        let row = self.row(r);
        let style = row.1.get(&c).and_then(|old| sre.captures(old).map(|m| format!(" s=\"{}\"", &m[1]))).unwrap_or_default();
        let xml = if value.is_empty() {
            format!("<c r=\"{rf}\"{style}/>")
        } else {
            format!("<c r=\"{rf}\"{style} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", esc(value))
        };
        row.1.insert(c, xml);
    }
    /// Builds the worksheet XML again: head, all rows in ascending order (changed rows rebuilt, others copied),
    /// tail. The `spans` attribute of changed rows is removed because it may no longer be correct (Excel recomputes it).
    fn text(&self) -> String {
        let spans = rx(&RE_SPANS, r#"\sspans="[^"]*""#);
        let mut keys: Vec<u32> = self.raw.keys().copied().collect();
        keys.extend(self.rows.keys().copied());
        keys.sort();
        keys.dedup();
        let mut out = String::with_capacity(self.head.len() + self.tail.len() + 1_000_000);
        out.push_str(&self.head);
        out.push_str("<sheetData>");
        for r in keys {
            match self.rows.get(&r) {
                Some((attrs, cells)) => {
                    out.push_str(&format!("<row r=\"{r}\"{}>", spans.replace_all(attrs, "")));
                    for x in cells.values() {
                        out.push_str(x);
                    }
                    out.push_str("</row>");
                }
                None => out.push_str(&self.raw[&r]),
            }
        }
        out.push_str("</sheetData>");
        out.push_str(&self.tail);
        out
    }
}

/// Map sheet name -> file inside the ZIP (e.g. "Hazards" -> "xl/worksheets/sheet4.xml").
/// `workbook.xml` lists the sheets with a relationship id (r:id); `workbook.xml.rels` maps that id to the file.
fn sheet_paths(files: &HashMap<String, Vec<u8>>) -> HashMap<String, String> {
    let wb = String::from_utf8_lossy(&files["xl/workbook.xml"]).to_string();
    let rels = String::from_utf8_lossy(&files["xl/_rels/workbook.xml.rels"]).to_string();
    let rel_re = Regex::new(r#"<Relationship [^>]*>"#).unwrap();
    let id_re = Regex::new(r#"Id="([^"]+)""#).unwrap();
    let tg_re = Regex::new(r#"Target="([^"]+)""#).unwrap();
    let mut rid = HashMap::new();
    for m in rel_re.find_iter(&rels) {
        if let (Some(i), Some(t)) = (id_re.captures(m.as_str()), tg_re.captures(m.as_str())) {
            rid.insert(i[1].to_string(), t[1].to_string());
        }
    }
    let sh_re = Regex::new(r#"<sheet [^>]*?name="([^"]+)"[^>]*?r:id="([^"]+)""#).unwrap();
    sh_re.captures_iter(&wb).filter_map(|c| {
        let t = rid.get(&c[2])?.trim_start_matches('/').to_string();
        Some((c[1].replace("&amp;", "&"), if t.starts_with("xl/") { t } else { format!("xl/{t}") }))
    }).collect()
}

/// Write the project into a copy of the HRA template v4.8. Returns notes (e.g. truncations).
pub fn export_template(db: &Db, target: &str) -> Result<Vec<String>, String> {
    // 1. Read all files of the template ZIP into memory, keeping their original order in `names`.
    let mut zin = zip::ZipArchive::new(Cursor::new(TEMPLATE)).map_err(|e| e.to_string())?;
    let mut names = vec![];
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..zin.len() {
        let mut f = zin.by_index(i).map_err(|e| e.to_string())?;
        let mut buf = vec![];
        f.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        names.push(f.name().to_string());
        files.insert(f.name().to_string(), buf);
    }
    // 2. Load the eight sheets that receive data; a missing sheet means a wrong template.
    let paths = sheet_paths(&files);
    let mut sheets: HashMap<String, Sheet> = HashMap::new();
    for n in ["Title", "Revisions", "Scope", "Hazards", "Analysis", "Actions", "Risk Matrix", "Settings"] {
        let p = paths.get(n).ok_or(format!("Template sheet '{n}' missing"))?;
        sheets.insert(n.to_string(), Sheet::new(&String::from_utf8_lossy(&files[p])));
    }
    // 3. Write the project data into the sheets (notes collect "did not fit" messages).
    let mut notes = vec![];
    fill(db, &mut sheets, &mut notes)?;
    // 4. Write a new ZIP: changed sheets as rebuilt XML, workbook.xml with fullCalcOnLoad, all other files unchanged.
    let tmp = format!("{target}.tmp");
    {
        let f = std::fs::File::create(&tmp).map_err(|e| format!("The file could not be written ({e}) - is it open in Excel?"))?;
        let mut zw = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let calc_re = Regex::new(r"<calcPr([^>]*?)/>").unwrap();
        let full_re = Regex::new(r#"\sfullCalcOnLoad="[^"]*""#).unwrap();
        for n in &names {
            let data: Vec<u8> = if let Some((sn, _)) = paths.iter().find(|(k, v)| *v == n && sheets.contains_key(*k)) {
                sheets[sn].text().into_bytes()
            } else if n == "xl/workbook.xml" {
                let x = String::from_utf8_lossy(&files[n]).to_string();
                calc_re.replace(&x, |c: &regex::Captures| format!("<calcPr{} fullCalcOnLoad=\"1\"/>", full_re.replace_all(&c[1], ""))).into_owned().into_bytes()
            } else {
                files[n].clone()
            };
            zw.start_file(n.as_str(), opt).map_err(|e| e.to_string())?;
            zw.write_all(&data).map_err(|e| e.to_string())?;
        }
        zw.finish().map_err(|e| e.to_string())?;
    }
    // 5. Replace the target by the finished file (rename; copy + delete if rename fails, e.g. across drives).
    std::fs::rename(&tmp, target).or_else(|_| { std::fs::copy(&tmp, target).map(|_| ()).and_then(|_| std::fs::remove_file(&tmp)) })
        .map_err(|e| format!("The file could not be written ({e}) - is it open in Excel?"))?;
    db.log(&format!("Excel template export: {target}"));
    Ok(notes)
}

/// Writes all project data into the loaded template sheets. All rows of a block are written - rows without data
/// are cleared - so that the example content of the template never remains. Too much data for a block gives a
/// note (team, revisions, lists, profiles, actions) or an error (hazards, analysis - cutting those would be unsafe).
fn fill(db: &Db, s: &mut HashMap<String, Sheet>, notes: &mut Vec<String>) -> Result<(), String> {
    // ---- title, team, revisions
    {
        // Title sheet: header fields in B4..B12, team (max. 12) in A27:C38.
        let t = s.get_mut("Title").unwrap();
        for (i, k) in ["project", "device", "customer", "doc_no", "revision", "date", "prepared", "approved", "standard"].iter().enumerate() {
            t.set(&format!("B{}", 4 + i), &db.meta(k));
        }
        let team = db.q("SELECT * FROM team ORDER BY pos, id", p![]);
        if team.len() > 12 {
            notes.push(format!("Team: only the first 12 of {} members fit into the template.", team.len()));
        }
        for i in 0..12 {
            for (c, k) in ["A", "B", "C"].iter().zip(["name", "abbr", "role"]) {
                t.set(&format!("{c}{}", 27 + i), &team.get(i).map(|r| r.s(k)).unwrap_or_default());
            }
        }
    }
    {
        // Revisions sheet: max. 36 revisions in A5:D40.
        let rv = s.get_mut("Revisions").unwrap();
        let revs = db.q("SELECT * FROM revisions ORDER BY pos, id", p![]);
        if revs.len() > 36 {
            notes.push(format!("Revisions: only the first 36 of {} fit into the template.", revs.len()));
        }
        for i in 0..36 {
            for (c, k) in ["A", "B", "C", "D"].iter().zip(["rev", "date", "author", "description"]) {
                rv.set(&format!("{c}{}", 5 + i), &revs.get(i).map(|r| r.s(k)).unwrap_or_default());
            }
        }
    }
    // ---- scope
    {
        // Scope sheet: one block per section (heading row + n lines + 1 blank row). If there are more items than lines, the
        // last line takes all remaining items joined with "; " so nothing is lost.
        let sc = s.get_mut("Scope").unwrap();
        let mut r = 4;
        for (sec, n) in SCOPE_ROWS {
            let mut items: Vec<String> = match sec {
                "User groups" => crate::report::user_group_lines(db),
                "Applicable standards" => crate::report::standards_lines(db),
                _ => db.vals("SELECT text FROM scope WHERE section=?", p![sec]).lines().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
            };
            if items.len() > n as usize {
                let rest = items.split_off(n as usize - 1).join("; ");
                items.push(rest);
            }
            for i in 0..n {
                sc.set(&format!("A{}", r + 1 + i), items.get(i as usize).map(|x| x.as_str()).unwrap_or(""));
            }
            r += n + 2;
        }
    }
    // ---- settings
    {
        // Settings sheet: the pick lists, scales and risk classes.
        let l = s.get_mut("Settings").unwrap();
        // put(columns, list, first row, last row, by_code): writes one pick list. by_code = the first column holds the code
        // (name if there is no code) and the second the name; otherwise the first column holds the name (and the second the code).
        let mut put = |cols: &[&str], name: &str, r0: u32, r1: u32, by_code: bool, notes: &mut Vec<String>| {
            let items = logic::list_items(db, name);
            for (i, rr) in (r0..=r1).enumerate() {
                let it = items.get(i);
                let code = it.map(|x| x.s("code")).unwrap_or_default();
                let nm = it.map(|x| x.s("name")).unwrap_or_default();
                if by_code {
                    l.set(&format!("{}{rr}", cols[0]), if code.is_empty() { &nm } else { &code });
                    l.set(&format!("{}{rr}", cols[1]), &nm);
                } else {
                    l.set(&format!("{}{rr}", cols[0]), &nm);
                    if cols.len() > 1 {
                        l.set(&format!("{}{rr}", cols[1]), &code);
                    }
                }
            }
            if items.len() as u32 > r1 - r0 + 1 {
                notes.push(format!("List '{name}': only the first {} of {} entries fit into the template.", r1 - r0 + 1, items.len()));
            }
        };
        put(&["A", "B"], "domain", 5, 24, false, notes);
        put(&["Q"], "originator", 5, 24, false, notes);
        put(&["S", "T"], "ms", 5, 12, true, notes);
        put(&["V", "W"], "alloc", 5, 16, true, notes);
        put(&["Y"], "latency", 5, 24, false, notes);
        put(&["AH"], "action_status", 5, 24, false, notes);
        put(&["AJ"], "failure_mode", 5, 34, false, notes);
        put(&["AL"], "system_state", 5, 24, false, notes);
        // Severity / likelihood level n goes to row 4+n: name in D / H, definition in F / J.
        for (t, c0, c2) in [("severity", "D", "F"), ("likelihood", "H", "J")] {
            for r in db.q(&format!("SELECT * FROM {t} ORDER BY level"), p![]) {
                let row = 4 + r.i("level").unwrap_or(1);
                l.set(&format!("{c0}{row}"), &r.s("name"));
                l.set(&format!("{c2}{row}"), &r.s("definition"));
            }
        }
        // Risk classes in the fixed order IT, ALARP, AFAP, BA from row 5: name, meaning, action.
        for r in db.q("SELECT * FROM risk_classes", p![]) {
            if let Some(k) = ["IT", "ALARP", "AFAP", "BA"].iter().position(|x| *x == r.s("code")) {
                let row = 5 + k;
                l.set(&format!("M{row}"), &r.s("name"));
                l.set(&format!("N{row}"), &r.s("meaning"));
                l.set(&format!("O{row}"), &r.s("action"));
            }
        }
    }
    // ---- risk matrix
    {
        // Risk Matrix sheet: regulatory basis (C4), active profile (C3), profile names / rationales (J6.., K6..).
        let m = s.get_mut("Risk Matrix").unwrap();
        m.set("C4", logic::basis_label(&logic::basis(db)));
        let mut profs = db.q("SELECT * FROM profiles ORDER BY pos, id", p![]);
        let act = logic::active_profile(db);
        let act_id = act.as_ref().map(|a| a.id()).unwrap_or(0);
        // Only 6 profile blocks: keep the active profile first, then the next five.
        if profs.len() > NPROF {
            notes.push(format!("Risk profiles: only {NPROF} of {} fit into the template (the active one is included).", profs.len()));
            let mut v: Vec<_> = profs.iter().filter(|p| p.id() == act_id).cloned().collect();
            v.extend(profs.iter().filter(|p| p.id() != act_id).take(NPROF - 1).cloned());
            profs = v;
        }
        for (k, pr) in profs.iter().enumerate() {
            m.set(&format!("J{}", 6 + k), &pr.s("name"));
            m.set(&format!("K{}", 6 + k), &pr.s("rationale"));
            let cells: HashMap<(i64, i64), String> = db.q("SELECT * FROM profile_cells WHERE profile_id=?", p![pr.id()]).iter()
                .map(|c| ((c.i("s").unwrap_or(0), c.i("l").unwrap_or(0)), c.s("code"))).collect();
            // Matrix block k starts at row 22 + 10k; grid rows br+2..br+6 = severity 5..1, columns C..G = likelihood 1..5.
            let br = 22 + k as u32 * 10;
            for i in 0..5u32 {
                for j in 0..5u32 {
                    m.set(&format!("{}{}", col_letters(3 + j), br + 2 + i), cells.get(&(5 - i as i64, j as i64 + 1)).map(|x| x.as_str()).unwrap_or("AFAP"));
                }
            }
        }
        m.set("C3", &act.map(|a| a.s("name")).unwrap_or_default());
    }
    // ---- hazards
    {
        // Hazards sheet: one row per hazard from row 7 (B status, C domain, D situation ... H severity name, J rationale).
        let h = s.get_mut("Hazards").unwrap();
        let sev = logic::severity(db);
        let hz = logic::hazard_rows(db);
        if hz.len() as u32 > HZN - HZ0 + 1 {
            return Err(format!("The project has {} hazards - the template has room for {}.", hz.len(), HZN - HZ0 + 1));
        }
        for i in 0..=(HZN - HZ0) {
            let r = HZ0 + i;
            let x = hz.get(i as usize);
            let g = |k: &str| x.map(|h| h.s(k)).unwrap_or_default();
            let st = x.map(|h| if h.s("status").is_empty() { "Active".to_string() } else { h.s("status") }).unwrap_or_default();
            let sv = x.and_then(|h| h.i("severity")).and_then(|v| sev.get(&v).cloned()).unwrap_or_default();
            for (c, v) in [("B", st), ("C", g("domain")), ("D", g("situation")), ("E", g("description")), ("F", g("harm")), ("G", g("latency")),
                           ("H", sv), ("J", g("rationale"))] {
                h.set(&format!("{c}{r}"), &v);
            }
        }
    }
    // ---- analysis
    {
        // Analysis sheet: the flat analysis rows from row 7. The likelihoods (G pre, P post) are only written on the first
        // row of a risk line - the template's formulas take them from there. A bundle note is appended to the requirement
        // text of that first row as "[Bundle] ...". The other columns (RPN, risk class ...) are template formulas.
        let a = s.get_mut("Analysis").unwrap();
        let flat = logic::flat_rows(db, false);
        if flat.len() as u32 > ANN - AN0 + 1 {
            return Err(format!("The analysis has {} rows - the template has room for {}.", flat.len(), ANN - AN0 + 1));
        }
        let bundle: HashMap<i64, String> = db.q("SELECT id, bundle_note FROM risk_lines", p![]).iter().map(|r| (r.id(), r.s("bundle_note").trim().to_string())).collect();
        let mut seen = HashSet::new();
        for i in 0..=(ANN - AN0) {
            let r = AN0 + i;
            let vals: Vec<(&str, String)> = match flat.get(i as usize) {
                Some(f) => {
                    let first = seen.insert(f.line_id);
                    let mut req = f.requirement.clone();
                    if first {
                        if let Some(b) = bundle.get(&f.line_id).filter(|b| !b.is_empty()) {
                            req = if req.is_empty() { format!("[Bundle] {b}") } else { format!("{req} | [Bundle] {b}") };
                        }
                    }
                    vec![("A", f.hid.clone()), ("E", f.cause.clone()), ("F", f.source.clone()), ("G", if first { f.pre_lik.clone() } else { String::new() }),
                         ("K", f.observable.clone()), ("L", f.originator.clone()), ("M", f.ms.clone()), ("N", f.measure.clone()), ("O", f.nh.clone()),
                         ("P", if first { f.post_lik.clone() } else { String::new() }), ("U", f.rb.clone()), ("V", f.alarm.clone()), ("W", f.alloc.clone()),
                         ("X", req), ("Y", f.verification.clone())]
                }
                None => ["A", "E", "F", "G", "K", "L", "M", "N", "O", "P", "U", "V", "W", "X", "Y"].iter().map(|c| (*c, String::new())).collect(),
            };
            for (c, v) in vals {
                a.set(&format!("{c}{r}"), &v);
            }
        }
    }
    // ---- actions
    {
        // Actions sheet: max. 200 actions from row 5, columns B..I.
        let x = s.get_mut("Actions").unwrap();
        let acts = db.q("SELECT * FROM actions ORDER BY pos, id", p![]);
        if acts.len() as u32 > ACN - AC0 + 1 {
            notes.push(format!("Actions: only the first {} of {} fit into the template.", ACN - AC0 + 1, acts.len()));
        }
        for i in 0..=(ACN - AC0) {
            for (c, k) in ["B", "C", "D", "E", "F", "G", "H", "I"].iter().zip(["raised", "ref", "action", "owner", "due", "status", "closed", "notes"]) {
                x.set(&format!("{c}{}", AC0 + i), &acts.get(i as usize).map(|a| a.s(k)).unwrap_or_default());
            }
        }
    }
    Ok(())
}
