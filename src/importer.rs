//! SSI HRA - import an Excel hazard analysis into a new project file.
//! Supports the HRA template v4.x (.xlsm/.xlsx), the legacy spreadsheet v3.1 and the 2016 layout (v2). Created 2026-11-30 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

use crate::db::{Db, SCOPE_SECTIONS, V};
use crate::logic;
use crate::p;
use calamine::{open_workbook_auto, Data, Range, Reader};
use regex::Regex;
use std::collections::{BTreeMap, HashMap};

pub struct Sheet {
    r: Range<Data>,
}

impl Sheet {
    fn raw(&self, row: u32, col: u32) -> Option<&Data> {
        if row == 0 || col == 0 {
            return None;
        }
        self.r.get_value((row - 1, col - 1))
    }
    /// cell text (1-based row / column), trimmed; error values -> ""
    pub fn c(&self, row: u32, col: u32) -> String {
        match self.raw(row, col) {
            None | Some(Data::Empty) | Some(Data::Error(_)) => String::new(),
            Some(Data::String(s)) => clean(s),
            Some(Data::Int(i)) => i.to_string(),
            Some(Data::Float(f)) => if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", *f as i64) } else { format!("{}", f) },
            Some(Data::Bool(b)) => if *b { "TRUE".into() } else { "FALSE".into() },
            Some(Data::DateTime(d)) => d.as_datetime().map(|x| x.format("%Y-%m-%d").to_string()).unwrap_or_default(),
            Some(Data::DateTimeIso(s)) => s.chars().take(10).collect(),
            Some(Data::DurationIso(s)) => s.clone(),
        }
    }
    pub fn is_number(&self, row: u32, col: u32) -> Option<i64> {
        match self.raw(row, col) {
            Some(Data::Int(i)) => Some(*i),
            Some(Data::Float(f)) => Some(*f as i64),
            _ => None,
        }
    }
    /// cell by reference, e.g. "B5"
    pub fn a(&self, r: &str) -> String {
        let (col, row) = parse_ref(r);
        self.c(row, col)
    }
    pub fn max_row(&self) -> u32 {
        self.r.end().map(|(r, _)| r + 1).unwrap_or(0)
    }
}

fn clean(s: &str) -> String {
    let t = s.trim();
    if t.starts_with('#') && (t.ends_with('!') || t.ends_with('?') || t.ends_with('A')) && t.len() < 9 { String::new() } else { t.to_string() }
}

fn parse_ref(r: &str) -> (u32, u32) {
    let letters: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits: String = r.chars().skip_while(|c| c.is_ascii_alphabetic()).collect();
    let mut col = 0u32;
    for ch in letters.to_ascii_uppercase().chars() {
        col = col * 26 + (ch as u32 - 'A' as u32 + 1);
    }
    (col, digits.parse().unwrap_or(0))
}

fn normz(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

struct Book {
    sheets: HashMap<String, Sheet>,
    names: Vec<String>,
}

impl Book {
    fn has(&self, n: &str) -> bool {
        self.sheets.contains_key(n)
    }
    fn s(&self, n: &str) -> &Sheet {
        &self.sheets[n]
    }
}

fn load(path: &str) -> Result<Book, String> {
    let mut wb = open_workbook_auto(path).map_err(|e| format!("Cannot read the workbook: {e}"))?;
    let names = wb.sheet_names().to_vec();
    let mut sheets = HashMap::new();
    for n in &names {
        if let Ok(r) = wb.worksheet_range(n) {
            sheets.insert(n.clone(), Sheet { r });
        }
    }
    Ok(Book { sheets, names })
}

fn detect(b: &Book) -> Result<&'static str, String> {
    if b.has("Analysis") && b.s("Analysis").a("A6") == "Hazard ID" {
        return Ok("v4");
    }
    if b.has("Analysis") && b.has("Hazards") && b.s("Analysis").a("A6") == "Hazardous situation" && b.s("Analysis").a("E7") == "Technical Source" {
        return Ok("v2");
    }
    if b.has("Analysis") && b.has("Hazards") && (b.s("Analysis").a("A7") == "HAZ#" || b.names.iter().any(|n| n == "Cluster Help")) {
        return Ok("v3");
    }
    Err("The workbook is not an HRA spreadsheet (template v4.x or legacy v2 / v3.1).".into())
}

/// Import; returns (db, kind, messages)
pub fn import_workbook(xls: &str, target: &str) -> Result<(Db, String, Vec<String>), String> {
    let book = load(xls)?;
    let kind = detect(&book)?;
    let db = Db::open(target, true)?;
    let mut msgs = vec![];
    db.begin();
    let r = if kind == "v4" { import_v4(&book, &db, &mut msgs) } else { import_v3(&book, &db, &mut msgs, kind == "v2") };
    db.commit();
    r?;
    db.log(&format!("Imported from {xls} ({kind})"));
    Ok((db, kind.to_string(), msgs))
}

// ------------------------------------------------------------------ helpers
fn set_list(db: &Db, name: &str, items: Vec<(String, String)>) {
    let items: Vec<_> = items.into_iter().filter(|(_, n)| !n.is_empty()).collect();
    if items.is_empty() {
        return;
    }
    db.x("DELETE FROM lists WHERE list=?", p![name]);
    for (i, (c, n)) in items.iter().enumerate() {
        db.x("INSERT INTO lists(list,pos,code,name) VALUES(?,?,?,?)", p![name, (i + 1) as i64, c.clone(), n.clone()]);
    }
}

fn set_scale(db: &Db, table: &str, rows: Vec<(i64, String, String)>) {
    for (lv, name, d) in rows {
        if !name.is_empty() {
            db.x(&format!("UPDATE {table} SET name=?, definition=? WHERE level=?"), p![name, d, lv]);
        }
    }
}

fn level(scale: &BTreeMap<i64, String>, text: &str) -> Option<i64> {
    let t = normz(text);
    if t.is_empty() {
        return None;
    }
    for (lv, name) in scale {
        if normz(name) == t {
            return Some(*lv);
        }
    }
    Regex::new(r"\(o(\d)\)").unwrap().captures(&t).and_then(|c| c[1].parse().ok())
}

/// grid[s][l] -> code (s, l = 1..5)
fn add_profile(db: &Db, name: &str, rationale: &str, grid: &HashMap<(i64, i64), String>, activate: bool) -> i64 {
    let pid = db.x("INSERT INTO profiles(pos,name,rationale) VALUES((SELECT COALESCE(MAX(pos),0)+1 FROM profiles),?,?)", p![name, rationale]);
    for s in 1..=5 {
        for l in 1..=5 {
            let c = grid.get(&(s, l)).cloned().filter(|x| !x.is_empty()).unwrap_or_else(|| "AFAP".into());
            db.x("INSERT INTO profile_cells VALUES(?,?,?,?)", p![pid, s, l, c]);
        }
    }
    if activate {
        db.set_meta("active_profile", &pid.to_string());
    }
    pid
}

#[derive(Default, Clone)]
struct ARow {
    hz: String,
    cause: String,
    source: String,
    pre: String,
    post: String,
    observable: String,
    originator: String,
    ms: String,
    measure: String,
    nh: String,
    rb: String,
    alarm: String,
    alloc: String,
    requirement: String,
    verification: String,
}

fn nz(s: &str) -> V {
    if s.is_empty() { V::N } else { V::S(s.to_string()) }
}

/// consecutive rows with equal (hz, cause, source) = one risk line
fn store_analysis(db: &Db, rows: &[ARow], hz_map: &HashMap<String, i64>, msgs: &mut Vec<String>) {
    let lik = logic::likelihood(db);
    let mut cur: Option<(i64, String, String)> = None;
    let mut line_id = 0;
    let (mut n_lines, mut n_ctrl) = (0, 0);
    for r in rows {
        let hz = match hz_map.get(&r.hz) { Some(h) => *h, None => continue };
        let key = (hz, r.cause.clone(), r.source.clone());
        if cur.as_ref() != Some(&key) {
            line_id = logic::add_line(db, hz, &r.cause, &r.source, None);
            cur = Some(key);
            n_lines += 1;
        }
        if let Some(pre) = level(&lik, &r.pre) {
            db.x("UPDATE risk_lines SET pre_l=COALESCE(pre_l, ?) WHERE id=?", p![pre, line_id]);
        }
        if let Some(post) = level(&lik, &r.post) {
            db.x("UPDATE risk_lines SET post_l=COALESCE(post_l, ?) WHERE id=?", p![post, line_id]);
        }
        if [&r.measure, &r.originator, &r.ms, &r.verification, &r.requirement].iter().any(|x| !x.is_empty()) {
            let pos = db.val("SELECT MAX(pos) FROM controls WHERE line_id=?", p![line_id]).f().unwrap_or(0.0) + 1.0;
            db.x("INSERT INTO controls(line_id,pos,observable,originator,ms,measure,nh,rb,alarm,alloc,requirement,verification) VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
                 vec![V::I(line_id), V::F(pos), nz(&r.observable), nz(&r.originator), V::S(r.ms.trim().to_string()), nz(&r.measure), nz(&r.nh),
                      nz(&r.rb), nz(&r.alarm), nz(&r.alloc), nz(&r.requirement), nz(&r.verification)]);
            n_ctrl += 1;
        }
    }
    msgs.push(format!("Analysis: {n_lines} risk lines, {n_ctrl} risk control measures"));
}

/// Fill blank hazard / cause / source from the row above (older sheets left repeats empty).
fn inherit(rows: &mut [ARow]) {
    let (mut pa, mut pe, mut pf) = (String::new(), String::new(), String::new());
    for r in rows.iter_mut() {
        if r.hz.is_empty() {
            r.hz = pa.clone();
        }
        if r.hz != pa {
            pe.clear();
            pf.clear();
        }
        if !r.cause.is_empty() {
            if r.cause != pe {
                pf.clear();
            }
        } else {
            r.cause = pe.clone();
        }
        if r.source.is_empty() {
            r.source = pf.clone();
        }
        pa = r.hz.clone();
        pe = r.cause.clone();
        pf = r.source.clone();
    }
}

// ------------------------------------------------------------------ template v4.x
fn import_v4(b: &Book, db: &Db, msgs: &mut Vec<String>) -> Result<(), String> {
    let t = b.s("Title");
    for (i, key) in ["project", "device", "customer", "doc_no", "revision", "date", "prepared", "approved", "standard"].iter().enumerate() {
        let v = t.c(4 + i as u32, 2);
        if !v.is_empty() && !v.starts_with('[') {
            db.set_meta(key, &v);
        }
    }
    db.x("DELETE FROM team", p![]);
    for r in 27..60 {
        let name = t.c(r, 1);
        if !name.is_empty() {
            db.x("INSERT INTO team(pos,name,abbr,role) VALUES(?,?,?,?)", p![r as i64, name, t.c(r, 2), t.c(r, 3)]);
        }
    }
    if b.has("Revisions") {
        let rv = b.s("Revisions");
        db.x("DELETE FROM revisions", p![]);
        for r in 5..200 {
            let vals: Vec<String> = (1..5).map(|c| rv.c(r, c)).collect();
            if vals.iter().any(|x| !x.is_empty()) {
                db.x("INSERT INTO revisions(pos,rev,date,author,description) VALUES(?,?,?,?,?)",
                     p![r as i64, vals[0].clone(), vals[1].clone(), vals[2].clone(), vals[3].clone()]);
            }
        }
    }
    if b.has("Scope") {
        let s = b.s("Scope");
        let mut cur: Option<String> = None;
        let mut acc: Vec<(String, Vec<String>)> = vec![];
        for r in 1..=s.max_row() {
            let v = s.c(r, 1);
            if SCOPE_SECTIONS.contains(&v.as_str()) {
                cur = Some(v.clone());
                acc.push((v, vec![]));
            } else if cur.is_some() && !v.is_empty() && !v.starts_with('[') {
                acc.last_mut().unwrap().1.push(v);
            }
        }
        for (sec, items) in acc {
            if sec == "Applicable standards" {
                crate::report::import_lines(db, &sec, &items);
            } else {
                db.x("UPDATE scope SET text=? WHERE section=?", p![items.join("\n"), sec]);
            }
        }
    }
    msgs.push("Title, team, revisions, scope imported".into());

    let l = b.s("Settings");
    let col = |c: &str, r0: u32, r1: u32| -> Vec<String> { (r0..=r1).map(|r| l.a(&format!("{c}{r}"))).collect() };
    let zip = |a: Vec<String>, b: Vec<String>| a.into_iter().zip(b).collect::<Vec<_>>();
    let names = |v: Vec<String>| v.into_iter().map(|n| (String::new(), n)).collect::<Vec<_>>();
    set_list(db, "domain", zip(col("B", 5, 24), col("A", 5, 24)));
    set_list(db, "originator", names(col("Q", 5, 24)));
    set_list(db, "ms", zip(col("S", 5, 12), col("T", 5, 12)));
    set_list(db, "alloc", zip(col("V", 5, 16), col("W", 5, 16)));
    set_list(db, "latency", names(col("Y", 5, 24)));
    set_list(db, "action_status", names(col("AH", 5, 24)));
    set_list(db, "failure_mode", names(col("AJ", 5, 34)));
    set_list(db, "system_state", names(col("AL", 5, 24)));
    let lvl = |c: &str, r: u32| -> i64 { l.a(&format!("{c}{r}")).parse::<f64>().map(|x| x as i64).unwrap_or(r as i64 - 4) };
    set_scale(db, "severity", (5..10).map(|r| (lvl("E", r), l.a(&format!("D{r}")), l.a(&format!("F{r}")))).collect());
    set_scale(db, "likelihood", (5..10).map(|r| (lvl("I", r), l.a(&format!("H{r}")), l.a(&format!("J{r}")))).collect());
    for r in 5..9 {
        let code = l.a(&format!("L{r}"));
        if !code.is_empty() {
            db.x("UPDATE risk_classes SET name=?, meaning=?, action=? WHERE code=?",
                 p![l.a(&format!("M{r}")), l.a(&format!("N{r}")), l.a(&format!("O{r}")), code]);
        }
    }

    let m = b.s("Risk Matrix");
    let rb = m.a("C4");
    db.set_meta("reg_basis", if rb.to_uppercase().starts_with("ISO") { "ISO" } else { "EU" });
    if !m.a("J6").is_empty() {
        db.x("DELETE FROM profiles", p![]);
        let active = m.a("C3");
        let mut k = 0;
        while !m.c(6 + k, 10).is_empty() && k < 20 {
            let (name, why) = (m.c(6 + k, 10), m.c(6 + k, 11));
            let br = 22 + k * 10;
            let mut grid = HashMap::new();
            for i in 0..5u32 {
                for lv in 0..5u32 {
                    grid.insert((5 - i as i64, lv as i64 + 1), m.c(br + 2 + i, 3 + lv));
                }
            }
            add_profile(db, &name, &why, &grid, name == active);
            k += 1;
        }
    } else {
        let mut grid = HashMap::new();
        for i in 0..5u32 {
            for lv in 0..5u32 {
                grid.insert((5 - i as i64, lv as i64 + 1), m.c(6 + i, 3 + lv));
            }
        }
        add_profile(db, "Imported matrix", "Risk matrix imported from the spreadsheet.", &grid, true);
    }
    msgs.push("Settings and risk matrix imported".into());

    let h = b.s("Hazards");
    let sev = logic::severity(db);
    let mut hz_map = HashMap::new();
    let mut n = 0;
    for r in 7..=h.max_row() {
        let situ = h.c(r, 4);
        if situ.is_empty() {
            continue;
        }
        n += 1;
        let hid_txt = { let x = h.c(r, 1); if x.is_empty() { format!("H-{n}") } else { x } };
        let st = { let x = h.c(r, 2); if x.is_empty() { "Active".to_string() } else { x } };
        let id = db.x("INSERT INTO hazards(pos,status,domain,situation,description,harm,latency,severity,rationale) VALUES(?,?,?,?,?,?,?,?,?)",
                      p![n as i64, st, h.c(r, 3), situ, h.c(r, 5), h.c(r, 6), h.c(r, 7), level(&sev, &h.c(r, 8)), h.c(r, 10)]);
        hz_map.insert(hid_txt, id);
    }
    msgs.push(format!("Hazards: {n}"));

    let a = b.s("Analysis");
    let mut rows = vec![];
    for r in 7..=a.max_row() {
        let v = |c: u32| a.c(r, c);
        if [1, 5, 6, 14].iter().all(|c| v(*c).is_empty()) {
            continue;
        }
        rows.push(ARow { hz: v(1), cause: v(5), source: v(6), pre: v(7), observable: v(11), originator: v(12), ms: v(13), measure: v(14),
                         nh: v(15), post: v(16), rb: v(21), alarm: v(22), alloc: v(23), requirement: v(24), verification: v(25) });
    }
    inherit(&mut rows);
    store_analysis(db, &rows, &hz_map, msgs);

    if b.has("Actions") {
        let x = b.s("Actions");
        for r in 5..=x.max_row() {
            if !x.c(r, 4).is_empty() {
                let mut vals = vec![V::I(r as i64)];
                vals.extend((2..10).map(|c| V::S(x.c(r, c))));
                db.x("INSERT INTO actions(pos,raised,ref,action,owner,due,status,closed,notes) VALUES(?,?,?,?,?,?,?,?,?)", vals);
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ legacy spreadsheet v3.1 / v2 (2016)
fn import_v3(b: &Book, db: &Db, msgs: &mut Vec<String>, legacy2: bool) -> Result<(), String> {
    if b.has("Title") {
        let t = b.s("Title");
        let mut team = false;
        db.x("DELETE FROM team", p![]);
        for r in 1..=t.max_row() {
            let a = t.c(r, 1);
            if a.to_lowercase().starts_with("team member") {
                team = true;
                continue;
            }
            if team && !a.is_empty() {
                db.x("INSERT INTO team(pos,name,abbr,role) VALUES(?,?,?,?)", p![r as i64, a, t.c(r, 2), t.c(r, 3)]);
            }
        }
    }
    if b.has("Scope") {
        let s = b.s("Scope");
        let heads = [("indications", "Intended use / Indications"), ("intended", "Intended use / Indications"), ("contraindications", "Contraindications"),
                     ("known side effects", "Known side effects"), ("exclusions", "Exclusions (out of scope)"), ("user groups", "User groups"),
                     ("operation", "Operation / duty cycle")];
        let mut cur: Option<String> = None;
        let mut acc: Vec<(String, Vec<String>)> = vec![];
        for r in 1..=s.max_row() {
            let (a, bb) = (s.c(r, 1), s.c(r, 2));
            let hb = heads.iter().find(|(k, _)| bb.to_lowercase().starts_with(k)).map(|x| x.1);
            let ha = heads.iter().find(|(k, _)| a.to_lowercase() == *k).map(|x| x.1);
            if let Some(h) = hb.or(ha) {
                cur = Some(h.to_string());
                if !acc.iter().any(|x| x.0 == h) {
                    acc.push((h.to_string(), vec![]));
                }
                continue;
            }
            if let Some(c) = &cur {
                if !a.is_empty() {
                    acc.iter_mut().find(|x| &x.0 == c).unwrap().1.push(a);
                }
            }
        }
        for (sec, items) in acc {
            if sec == "Applicable standards" {
                crate::report::import_lines(db, &sec, &items);
            } else {
                db.x("UPDATE scope SET text=? WHERE section=?", p![items.join("\n"), sec]);
            }
        }
    }
    if b.has("Lists") {
        let l = b.s("Lists");
        let g = |r: &str| l.a(r);
        set_list(db, "domain", (5..13).map(|r| (g(&format!("B{r}")), g(&format!("A{r}")))).collect());
        set_scale(db, "severity", (17..22).map(|r| (r - 16, g(&format!("A{r}")), g(&format!("C{r}")))).collect());
        set_scale(db, "likelihood", (25..30).map(|r| (r - 24, g(&format!("A{r}")), g(&format!("C{r}")))).collect());
        set_list(db, "latency", (46..60).map(|r| (String::new(), g(&format!("A{r}")))).collect());
        set_list(db, "ms", (62..66).map(|r| (g(&format!("A{r}")), g(&format!("B{r}")))).collect());
        set_list(db, "failure_mode", (73..87).map(|r| (String::new(), g(&format!("A{r}")))).collect());
        set_list(db, "system_state", (73..79).map(|r| (String::new(), g(&format!("F{r}")))).collect());
    }
    set_list(db, "originator", ["MedProf", "Design", "Patient", "Material", "Process"].iter().map(|n| (String::new(), n.to_string())).collect());
    set_list(db, "alloc", vec![("P".into(), "Pump".into()), ("C".into(), "Controller".into()), ("O".into(), "Process (alarm / user intervention)".into()),
                               ("E".into(), "External".into())]);
    if b.has("Risk Table") {
        let rt = b.s("Risk Table");
        let mut grid = HashMap::new();
        for s in 1..=5u32 {
            for l in 1..=5u32 {
                grid.insert((s as i64, l as i64), rt.c(5 + s, 2 + l));
            }
        }
        add_profile(db, "Imported matrix (legacy)", "Risk rating table of the original spreadsheet.", &grid, true);
    }
    msgs.push("Title, scope, lists and risk table imported".into());

    let h = b.s("Hazards");
    let sev = logic::severity(db);
    let re = Regex::new(r"^H-(\d+)$").unwrap();
    let mut found: BTreeMap<i64, (String, String, String, String, String, Option<i64>)> = BTreeMap::new();
    let mut dropped: Vec<(String, String, String)> = vec![];
    let mut in_drop = false;
    for r in 4..=h.max_row() {
        let (a, bb, c) = (h.c(r, 1), h.c(r, 2), h.c(r, 3));
        if a.to_lowercase().starts_with("the follow") && a.to_lowercase().contains("dropped") {
            in_drop = true;
            continue;
        }
        if in_drop {
            if !c.is_empty() && c.to_lowercase() != "potential hazardous situations" {
                dropped.push((bb, c, h.c(r, 4)));
            }
            continue;
        }
        if let Some(m) = re.captures(&a) {
            if !c.is_empty() {
                let n: i64 = m[1].parse().unwrap_or(0);
                found.insert(n, (bb, c, h.c(r, 4), h.c(r, 5), h.c(r, 6), level(&sev, &h.c(r, 7))));
            }
        }
    }
    let mut hz_map: HashMap<String, i64> = HashMap::new();
    let top = found.keys().max().copied().unwrap_or(0);
    for n in 1..=top {
        let id = if let Some((bb, c, d, e, f, s)) = found.get(&n) {
            db.x("INSERT INTO hazards(pos,status,domain,situation,description,harm,latency,severity) VALUES(?,?,?,?,?,?,?,?)",
                 p![n, "Active", bb.clone(), c.clone(), d.clone(), e.clone(), f.clone(), *s])
        } else {
            db.x("INSERT INTO hazards(pos,status,situation,rationale) VALUES(?, 'Dropped', ?, ?)",
                 p![n, format!("(H-{n} not defined in the original)"), "Placeholder to keep the original numbering"])
        };
        hz_map.insert(n.to_string(), id);
    }
    for (i, (bb, c, why)) in dropped.iter().enumerate() {
        if !logic::situation_exists(db, c, None) {
            db.x("INSERT INTO hazards(pos,status,domain,situation,rationale) VALUES(?, 'Dropped', ?, ?, ?)",
                 p![top + 1 + i as i64, bb.clone(), c.clone(), if why.is_empty() { "dropped in the original".to_string() } else { why.clone() }]);
        }
    }
    msgs.push(format!("Hazards: {} active, {} dropped / placeholders", found.len(), top as usize - found.len() + dropped.len()));

    let a = b.s("Analysis");
    let mut rows = vec![];
    if legacy2 {
        // 2016 layout: A situation, B severity, C S, D cause, E source, F pre, J obs, K originator, L MS, M control, N NH?,
        // O post, T R/B, U verification, V risk/benefit, W comment; the hazard is identified by its situation text
        let mut by_text: HashMap<String, String> = HashMap::new();
        for (n, id) in &hz_map {
            by_text.insert(normz(&db.vals("SELECT situation FROM hazards WHERE id=?", p![*id])), n.clone());
        }
        let mut cur: Option<String> = None;
        let mut unknown = std::collections::BTreeSet::new();
        for r in 8..=a.max_row() {
            let v = |c: u32| a.c(r, c);
            let c3 = normz(&v(3)).replace(' ', "");
            if c3 == "nh?" || c3 == "r/b=*" || c3 == "ms" || normz(&v(4)).starts_with("does the risk mitigation") {
                break;
            }
            if !v(1).is_empty() {
                cur = by_text.get(&normz(&v(1))).cloned();
                if cur.is_none() {
                    unknown.insert(v(1));
                }
            }
            if [4, 5, 6, 13, 15].iter().all(|c| v(*c).is_empty()) || cur.is_none() {
                continue;
            }
            let note = [v(22), v(23)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("; ");
            rows.push(ARow { hz: cur.clone().unwrap(), cause: v(4), source: v(5), pre: v(6), observable: v(10).to_uppercase(), originator: v(11),
                             ms: v(12), measure: v(13), nh: v(14).to_uppercase(), post: v(15), rb: v(20), verification: v(21), requirement: note,
                             ..Default::default() });
        }
        if !unknown.is_empty() {
            msgs.push(format!("Analysis rows of unknown hazardous situations skipped: {}", unknown.into_iter().collect::<Vec<_>>().join(", ")));
        }
        inherit(&mut rows);
        store_analysis(db, &rows, &hz_map, msgs);
        return Ok(());
    }
    for r in 8..=a.max_row() {
        let n = match a.is_number(r, 1) { Some(n) => n, None => continue };
        let v = |c: u32| a.c(r, c);
        rows.push(ARow { hz: n.to_string(), cause: v(5), source: v(6), pre: v(7), observable: v(11), originator: v(12), ms: v(13), measure: v(14),
                         nh: v(15), post: v(16), rb: v(21), alarm: v(22), alloc: v(23), requirement: v(24), ..Default::default() });
    }
    inherit(&mut rows);
    store_analysis(db, &rows, &hz_map, msgs);
    Ok(())
}
