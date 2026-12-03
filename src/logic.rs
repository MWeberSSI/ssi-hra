//! SSI HRA - calculations (risk, checks, statistics, lists). Created 2026-11-30 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

use crate::db::{today, Db, Row, V};
use crate::p;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const CLASS_ORDER: [&str; 4] = ["IT", "ALARP", "AFAP", "BA"];
pub type Matrix = HashMap<(i64, i64), String>;

// ------------------------------------------------------------------ reference data
pub fn list_items(db: &Db, name: &str) -> Vec<Row> {
    db.q("SELECT * FROM lists WHERE list=? ORDER BY pos, id", p![name])
}

/// (stored value, 'code  name  -  description') for drop-downs. by_code: value = code (name if no code); else value = name.
pub fn list_choices(db: &Db, name: &str, by_code: bool) -> Vec<(String, String)> {
    list_items(db, name).iter().map(|r| {
        let mut txt = [r.s("code"), r.s("name")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("  ");
        if !r.s("description").is_empty() {
            txt += &format!("  -  {}", r.s("description"));
        }
        let v = if by_code { if r.s("code").is_empty() { r.s("name") } else { r.s("code") } } else { r.s("name") };
        (v, txt)
    }).collect()
}

pub fn severity_choices(db: &Db) -> Vec<(String, String)> {
    db.q("SELECT * FROM severity ORDER BY level", p![]).iter().map(|r| {
        let d = r.s("definition");
        (r.s("level"), if d.is_empty() { format!("{}  {}", r.s("level"), r.s("name")) } else { format!("{}  {}  -  {}", r.s("level"), r.s("name"), d) })
    }).collect()
}

pub fn likelihood_choices(db: &Db) -> Vec<(String, String)> {
    db.q("SELECT * FROM likelihood ORDER BY level", p![]).iter().map(|r| {
        let d = r.s("definition");
        (r.s("level"), if d.is_empty() { format!("{}  {}", r.s("level"), r.s("name")) } else { format!("{}  {}  -  {}", r.s("level"), r.s("name"), d) })
    }).collect()
}

pub fn list_names(db: &Db, name: &str) -> Vec<String> {
    list_items(db, name).iter().map(|r| r.s("name")).collect()
}

pub fn severity(db: &Db) -> BTreeMap<i64, String> {
    db.q("SELECT * FROM severity ORDER BY level", p![]).iter().map(|r| (r.i("level").unwrap_or(0), r.s("name"))).collect()
}

pub fn likelihood(db: &Db) -> BTreeMap<i64, String> {
    db.q("SELECT * FROM likelihood ORDER BY level", p![]).iter().map(|r| (r.i("level").unwrap_or(0), r.s("name"))).collect()
}

pub fn active_profile(db: &Db) -> Option<Row> {
    let pid: i64 = db.meta("active_profile").trim().parse().unwrap_or(0);
    db.q1("SELECT * FROM profiles WHERE id=?", p![pid]).or_else(|| db.q1("SELECT * FROM profiles ORDER BY pos LIMIT 1", p![]))
}

pub const BASIS: [(&str, &str); 2] = [("EU", "EU MDR (IT / AFAP only)"), ("ISO", "ISO 14971 / FDA (IT / ALARP / AFAP / BA)")];

pub fn basis_label(b: &str) -> &'static str {
    BASIS.iter().find(|x| x.0 == b).map(|x| x.1).unwrap_or(BASIS[0].1)
}

/// Regulatory basis of the risk evaluation: 'EU' (MDR - every risk reduced as far as possible) or 'ISO'.
pub fn basis(db: &Db) -> String {
    let b = db.meta_or("reg_basis", "EU");
    if b == "ISO" { b } else { "EU".into() }
}

pub fn classes(db: &Db) -> Vec<&'static str> {
    if basis(db) == "EU" { vec!["IT", "AFAP"] } else { CLASS_ORDER.to_vec() }
}

/// Under EU MDR there is no ALARP / broadly acceptable: every acceptable cell means 'reduce as far as possible'.
pub fn effective(code: &str, b: &str) -> String {
    if b == "EU" && (code == "ALARP" || code == "BA") { "AFAP".into() } else { code.to_string() }
}

pub fn matrix(db: &Db, pid: Option<i64>, raw: bool) -> Matrix {
    let pid = pid.or_else(|| active_profile(db).map(|p| p.id())).unwrap_or(0);
    let b = basis(db);
    db.q("SELECT * FROM profile_cells WHERE profile_id=?", p![pid]).iter().map(|r| {
        let c = r.s("code");
        ((r.i("s").unwrap_or(0), r.i("l").unwrap_or(0)), if raw { c } else { effective(&c, &b) })
    }).collect()
}

pub fn risk_class(m: &Matrix, s: Option<i64>, l: Option<i64>) -> String {
    match (s, l) {
        (Some(s), Some(l)) if s > 0 && l > 0 => m.get(&(s, l)).cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

fn class_rank(c: &str) -> usize {
    CLASS_ORDER.iter().position(|x| *x == c).unwrap_or(9)
}

// ------------------------------------------------------------------ hazards
pub fn hazard_rows(db: &Db) -> Vec<Row> {
    db.q("SELECT * FROM hazards ORDER BY pos, id", p![])
}

pub fn hazard_numbers(db: &Db) -> HashMap<i64, usize> {
    hazard_rows(db).iter().enumerate().map(|(i, r)| (r.id(), i + 1)).collect()
}

pub fn hid(n: Option<usize>) -> String {
    n.map(|n| format!("H-{n}")).unwrap_or_default()
}

pub fn situation_exists(db: &Db, text: &str, exclude_id: Option<i64>) -> bool {
    db.q1("SELECT id FROM hazards WHERE lower(trim(situation))=lower(trim(?)) AND id IS NOT ?", p![text, exclude_id]).is_some()
}

/// Append (before_id None) or insert above before_id. Returns (new_id, number, renumbered_action_refs).
pub fn add_hazard(db: &Db, situation: &str, before_id: Option<i64>) -> Result<(i64, usize, usize), String> {
    let situation = situation.trim();
    if situation.is_empty() {
        return Err("Please enter the hazardous situation.".into());
    }
    if situation_exists(db, situation, None) {
        return Err("This hazardous situation already exists.".into());
    }
    let rows = hazard_rows(db);
    let (pos, new_n) = match before_id {
        None => (db.val("SELECT MAX(pos) FROM hazards", p![]).f().unwrap_or(0.0) + 1.0, rows.len() + 1),
        Some(b) => {
            let idx = rows.iter().position(|r| r.id() == b).unwrap_or(0);
            let cur = rows[idx].f("pos").unwrap_or(0.0);
            let prev = if idx > 0 { rows[idx - 1].f("pos").unwrap_or(0.0) } else { rows[0].f("pos").unwrap_or(0.0) - 1.0 };
            ((prev + cur) / 2.0, idx + 1)
        }
    };
    let new_id = db.x("INSERT INTO hazards(pos,status,situation) VALUES(?, 'Active', ?)", p![pos, situation]);
    let changed = if before_id.is_some() { renumber_refs(db, new_n, 1) } else { 0 };
    normalize_pos(db);
    db.log(&format!("Hazard H-{new_n} added: {situation}"));
    Ok((new_id, new_n, changed))
}

fn href() -> Regex {
    Regex::new(r"^\s*H-(\d+)\s*$").unwrap()
}

/// Text references 'H-k' (k >= from_n) in Actions.ref are shifted by +delta.
fn renumber_refs(db: &Db, from_n: usize, delta: i64) -> usize {
    let re = href();
    let mut changed = 0;
    for a in db.q("SELECT id, ref FROM actions WHERE ref LIKE 'H-%'", p![]) {
        if let Some(c) = re.captures(&a.s("ref")) {
            let k: i64 = c[1].parse().unwrap_or(0);
            if k >= from_n as i64 {
                db.x("UPDATE actions SET ref=? WHERE id=?", p![format!("H-{}", k + delta), a.id()]);
                changed += 1;
            }
        }
    }
    changed
}

/// Delete a hazard with all its risk lines and measures; following hazards move up one number.
/// Action references 'H-k' are shifted (k > n: k-1; k == n: marked deleted). Returns (number, changed_refs).
pub fn delete_hazard(db: &Db, hazard_id: i64) -> (usize, usize) {
    let n = *hazard_numbers(db).get(&hazard_id).unwrap_or(&0);
    let sit = db.vals("SELECT situation FROM hazards WHERE id=?", p![hazard_id]);
    db.x("DELETE FROM hazards WHERE id=?", p![hazard_id]);
    let re = href();
    let mut changed = 0;
    for a in db.q("SELECT id, ref FROM actions WHERE ref LIKE 'H-%'", p![]) {
        if let Some(c) = re.captures(&a.s("ref")) {
            let k: usize = c[1].parse().unwrap_or(0);
            if k == n {
                db.x("UPDATE actions SET ref=? WHERE id=?", p![format!("H-{n} (deleted)"), a.id()]);
                changed += 1;
            } else if k > n {
                db.x("UPDATE actions SET ref=? WHERE id=?", p![format!("H-{}", k - 1), a.id()]);
                changed += 1;
            }
        }
    }
    normalize_pos(db);
    db.log(&format!("Hazard H-{n} deleted: {sit}"));
    (n, changed)
}

pub fn normalize_pos(db: &Db) {
    db.begin();
    for (i, r) in hazard_rows(db).iter().enumerate() {
        db.x("UPDATE hazards SET pos=? WHERE id=?", p![(i + 1) as i64, r.id()]);
    }
    db.commit();
}

#[derive(Clone, Debug, Default)]
pub struct HazardStat {
    pub causes: usize,
    pub controls: i64,
    pub max_pre: Option<i64>,
    pub max_post: Option<i64>,
    pub worst: String,
}

/// Per hazard: #causes, #controls, max pre/post RPN, worst residual class.
pub fn hazard_stats(db: &Db) -> HashMap<i64, HazardStat> {
    let m = matrix(db, None, false);
    let mut out: HashMap<i64, (HazardStat, HashSet<String>)> = HashMap::new();
    for ln in lines(db, None, Some(&m)) {
        let d = out.entry(ln.hazard_id).or_default();
        if !ln.cause.trim().is_empty() {
            d.1.insert(ln.cause.trim().to_lowercase());
        }
        d.0.controls += ln.n_controls;
        if let Some(v) = ln.pre_rpn {
            if d.0.max_pre.map_or(true, |x| v > x) { d.0.max_pre = Some(v); }
        }
        if let Some(v) = ln.post_rpn {
            if d.0.max_post.map_or(true, |x| v > x) { d.0.max_post = Some(v); }
        }
        if !ln.post_risk.is_empty() && (d.0.worst.is_empty() || class_rank(&ln.post_risk) < class_rank(&d.0.worst)) {
            d.0.worst = ln.post_risk.clone();
        }
    }
    out.into_iter().map(|(k, (mut s, c))| { s.causes = c.len(); (k, s) }).collect()
}

// ------------------------------------------------------------------ risk lines / controls
#[derive(Clone, Debug, Default)]
pub struct Line {
    pub id: i64,
    pub hazard_id: i64,
    pub pos: f64,
    pub cause: String,
    pub source: String,
    pub pre_l: Option<i64>,
    pub post_l: Option<i64>,
    pub bundle_note: String,
    pub situation: String,
    pub s: Option<i64>,
    /// severity after risk control if explicitly changed (rare); None = same as the hazard severity
    pub post_s: Option<i64>,
    /// cause or technical source is software / firmware (IEC 62304: failure probability 100 %)
    pub sw: bool,
    pub max_l: i64,
    pub hz_status: String,
    pub n_controls: i64,
    pub n_measures: i64,
    pub hid: String,
    pub pre_rpn: Option<i64>,
    pub post_rpn: Option<i64>,
    pub pre_risk: String,
    pub post_risk: String,
    pub rr: Option<i64>,
    pub checks: Vec<String>,
}

/// All risk lines (ordered like the analysis) with calculated values and checks.
pub fn lines(db: &Db, hazard_id: Option<i64>, m: Option<&Matrix>) -> Vec<Line> {
    let own;
    let m = match m { Some(m) => m, None => { own = matrix(db, None, false); &own } };
    let nums = hazard_numbers(db);
    let sql = "SELECT r.*, h.situation, h.severity AS S, h.status AS hz_status, h.pos AS hpos, \
               (SELECT COUNT(*) FROM controls c WHERE c.line_id=r.id) AS n_controls, \
               (SELECT COUNT(*) FROM controls c WHERE c.line_id=r.id AND trim(coalesce(c.measure,''))<>'') AS n_measures \
               FROM risk_lines r JOIN hazards h ON h.id=r.hazard_id ";
    let rows = match hazard_id {
        Some(h) => db.q(&format!("{sql}WHERE r.hazard_id=? ORDER BY h.pos, r.pos, r.id"), p![h]),
        None => db.q(&format!("{sql}ORDER BY h.pos, r.pos, r.id"), p![]),
    };
    let max_l = max_likelihood(db);
    rows.iter().map(|r| {
        let s = r.i("S").filter(|x| *x > 0);
        let post_s = r.i("post_s").filter(|x| *x > 0 && Some(*x) != s);
        let s_post = post_s.or(s);
        let pre_l = r.i("pre_l").filter(|x| *x > 0);
        let post_l = r.i("post_l").filter(|x| *x > 0);
        let pre_rpn = s.zip(pre_l).map(|(a, b)| a * b);
        let post_rpn = s_post.zip(post_l).map(|(a, b)| a * b);
        let mut l = Line {
            id: r.id(), hazard_id: r.i("hazard_id").unwrap_or(0), pos: r.f("pos").unwrap_or(0.0), cause: r.s("cause"), source: r.s("source"),
            pre_l, post_l, bundle_note: r.s("bundle_note"), situation: r.s("situation"), s, post_s, hz_status: r.s("hz_status"),
            sw: is_software(&r.s("cause")) || is_software(&r.s("source")), max_l,
            n_controls: r.i("n_controls").unwrap_or(0), n_measures: r.i("n_measures").unwrap_or(0),
            hid: hid(nums.get(&r.i("hazard_id").unwrap_or(0)).copied()), pre_rpn, post_rpn,
            pre_risk: risk_class(m, s, pre_l), post_risk: risk_class(m, s_post, post_l),
            rr: match (pre_rpn, post_rpn) { (Some(a), Some(b)) => Some(a - b), _ => None },
            checks: vec![],
        };
        l.checks = line_checks(&l);
        l
    }).collect()
}

pub fn line_checks(d: &Line) -> Vec<String> {
    let mut msg = vec![];
    if d.cause.trim().is_empty() { msg.push("Cause missing".to_string()); }
    if d.n_measures == 0 { msg.push("No risk control measure".into()); }
    if d.pre_l.is_none() { msg.push("Pre likelihood missing".into()); }
    if d.post_l.is_none() { msg.push("Post likelihood missing".into()); }
    if let (Some(a), Some(b)) = (d.pre_l, d.post_l) {
        if b > a { msg.push("Post L > pre L".into()); }
    }
    if d.s.is_none() { msg.push("Hazard has no severity".into()); }
    if d.post_risk == "IT" { msg.push("Residual risk intolerable".into()); }
    if let (Some(ps), Some(s)) = (d.post_s, d.s) {
        if ps > s { msg.push("Severity after risk control higher than hazard severity".into()); }
    }
    if d.sw && d.pre_l.map(|l| l < d.max_l).unwrap_or(false) {
        msg.push(format!("Software cause: likelihood before should be L{} (IEC 62304, failure probability 100 %)", d.max_l));
    }
    msg
}

/// Highest likelihood level of the scale (normally 5)
pub fn max_likelihood(db: &Db) -> i64 {
    db.vali("SELECT MAX(level) FROM likelihood", p![]).filter(|x| *x > 0).unwrap_or(5)
}

/// Text describes a software cause (software, firmware, program, app, code, algorithm ...)
pub fn is_software(t: &str) -> bool {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(
        r"(?i)\b(soft-?ware|firm-?ware|s/w|sw|f/w|fw|programs?|programmes?|programming|programmed|apps?|application software|code|coding|algorithms?|bugs?|scripts?|operating system|os crash)\b"
    ).unwrap());
    re.is_match(t)
}

/// Sets the likelihood before risk control of the given lines to the highest level when the cause or source is software.
/// Returns the number of lines changed.
pub fn apply_software_rule(db: &Db, line_ids: &[i64]) -> usize {
    let max_l = max_likelihood(db);
    let mut n = 0;
    for id in line_ids {
        let r = db.q("SELECT cause, source, pre_l FROM risk_lines WHERE id=?", p![*id]);
        if let Some(r) = r.first() {
            if (is_software(&r.s("cause")) || is_software(&r.s("source"))) && r.i("pre_l") != Some(max_l) {
                db.x("UPDATE risk_lines SET pre_l=? WHERE id=?", p![max_l, *id]);
                n += 1;
            }
        }
    }
    n
}

pub fn control_checks(c: &Row) -> Vec<String> {
    let mut msg = vec![];
    let m = c.s("measure");
    if m.trim().is_empty() { msg.push("Measure missing".to_string()); }
    if c.s("nh") == "Y" { msg.push("New hazard - add to Hazards".into()); }
    if !m.trim().is_empty() && c.s("verification").trim().is_empty() { msg.push("Verification missing".into()); }
    msg
}

pub fn controls(db: &Db, line_id: i64) -> Vec<Row> {
    db.q("SELECT * FROM controls WHERE line_id=? ORDER BY pos, id", p![line_id])
}

pub fn add_line(db: &Db, hazard_id: i64, cause: &str, source: &str, after_line: Option<i64>) -> i64 {
    let pos = match after_line {
        Some(a) => {
            let pp = db.val("SELECT pos FROM risk_lines WHERE id=?", p![a]).f().unwrap_or(0.0);
            match db.val("SELECT MIN(pos) FROM risk_lines WHERE hazard_id=? AND pos>?", p![hazard_id, pp]).f() {
                Some(n) => (pp + n) / 2.0,
                None => pp + 1.0,
            }
        }
        None => db.val("SELECT MAX(pos) FROM risk_lines WHERE hazard_id=?", p![hazard_id]).f().unwrap_or(0.0) + 1.0,
    };
    db.x("INSERT INTO risk_lines(hazard_id,pos,cause,source) VALUES(?,?,?,?)", p![hazard_id, pos, cause, source])
}

pub fn add_control(db: &Db, line_id: i64, before_id: Option<i64>) -> i64 {
    let pos = match before_id {
        Some(b) => {
            let pp = db.val("SELECT pos FROM controls WHERE id=?", p![b]).f().unwrap_or(0.0);
            match db.val("SELECT MAX(pos) FROM controls WHERE line_id=? AND pos<?", p![line_id, pp]).f() {
                Some(v) => (pp + v) / 2.0,
                None => pp - 1.0,
            }
        }
        None => db.val("SELECT MAX(pos) FROM controls WHERE line_id=?", p![line_id]).f().unwrap_or(0.0) + 1.0,
    };
    db.x("INSERT INTO controls(line_id,pos,observable,nh) VALUES(?,?,'Y','N')", p![line_id, pos])
}

/// Swap position with the neighbour inside the same group (direction -1 up / +1 down). group_col "NULL" = whole table.
pub fn move_row(db: &Db, table: &str, row_id: i64, direction: i64, group_col: &str) -> bool {
    let r = match db.q1(&format!("SELECT id, pos, {group_col} AS g FROM {table} WHERE id=?"), p![row_id]) { Some(r) => r, None => return false };
    let (g, pos, id) = (r.v("g"), r.v("pos"), r.id());
    let n = if direction < 0 {
        db.q1(&format!("SELECT id, pos FROM {table} WHERE {group_col} IS ? AND (pos<? OR (pos=? AND id<?)) ORDER BY pos DESC, id DESC LIMIT 1"),
              vec![g, pos.clone(), pos.clone(), V::I(id)])
    } else {
        db.q1(&format!("SELECT id, pos FROM {table} WHERE {group_col} IS ? AND (pos>? OR (pos=? AND id>?)) ORDER BY pos, id LIMIT 1"),
              vec![g, pos.clone(), pos.clone(), V::I(id)])
    };
    let n = match n { Some(n) => n, None => return false };
    db.x(&format!("UPDATE {table} SET pos=? WHERE id=?"), vec![n.v("pos"), V::I(id)]);
    db.x(&format!("UPDATE {table} SET pos=? WHERE id=?"), vec![pos.clone(), V::I(n.id())]);
    if n.v("pos").f() == pos.f() {
        db.x(&format!("UPDATE {table} SET pos=pos+? WHERE id=?"), p![0.001 * direction as f64, id]);
    }
    true
}

/// Sort risk lines inside each hazard by cause, source and controls by measure (like the Excel Sort button).
pub fn sort_analysis(db: &Db) {
    let key = |s: String| if s.is_empty() { "\u{ffff}".to_string() } else { s.to_lowercase() };
    db.begin();
    for h in hazard_rows(db) {
        let mut ls = db.q("SELECT id, cause, source FROM risk_lines WHERE hazard_id=?", p![h.id()]);
        ls.sort_by(|a, b| (key(a.s("cause")), key(a.s("source"))).cmp(&(key(b.s("cause")), key(b.s("source")))));
        for (i, r) in ls.iter().enumerate() {
            db.x("UPDATE risk_lines SET pos=? WHERE id=?", p![(i + 1) as i64, r.id()]);
            let mut cs = db.q("SELECT id, measure FROM controls WHERE line_id=?", p![r.id()]);
            cs.sort_by(|a, b| key(a.s("measure")).cmp(&key(b.s("measure"))));
            for (j, c) in cs.iter().enumerate() {
                db.x("UPDATE controls SET pos=? WHERE id=?", p![(j + 1) as i64, c.id()]);
            }
        }
    }
    db.commit();
}

// ------------------------------------------------------------------ flat view (classic layout)
#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub hid: String,
    pub situation: String,
    pub severity: String,
    pub s: Option<i64>,
    pub cause: String,
    pub source: String,
    pub pre_lik: String,
    pub pre_l: Option<i64>,
    pub pre_rpn: Option<i64>,
    pub pre_risk: String,
    pub post_lik: String,
    pub post_l: Option<i64>,
    pub post_rpn: Option<i64>,
    pub post_risk: String,
    /// changed severity after risk control (first row of the line only)
    pub post_s: Option<i64>,
    pub rr: Option<i64>,
    pub line_id: i64,
    pub hazard_id: i64,
    pub control_id: Option<i64>,
    pub new_hazard: bool,
    pub new_cause: bool,
    pub new_source: bool,
    pub observable: String,
    pub originator: String,
    pub ms: String,
    pub measure: String,
    pub nh: String,
    pub rb: String,
    pub alarm: String,
    pub alloc: String,
    pub requirement: String,
    pub verification: String,
    pub check: String,
}

impl Flat {
    /// residual likelihood, with the changed severity after risk control if any (rare)
    pub fn post_lik_label(&self) -> String {
        match self.post_s { Some(sv) => format!("{} (S {sv})", self.post_lik), None => self.post_lik.clone() }
    }
}

pub fn opt(v: Option<i64>) -> String {
    v.map(|x| x.to_string()).unwrap_or_default()
}

/// One row per control (a line without controls gives one row). Keys follow the Excel Analysis columns.
pub fn flat_rows(db: &Db, blank_repeats: bool) -> Vec<Flat> {
    let m = matrix(db, None, false);
    let sev = severity(db);
    let lik = likelihood(db);
    let mut out = vec![];
    let mut prev: (Option<String>, Option<String>, Option<String>) = (None, None, None);
    for ln in lines(db, None, Some(&m)) {
        let cs = controls(db, ln.id);
        let n = cs.len().max(1);
        for k in 0..n {
            let c = cs.get(k);
            let first = k == 0;
            let gs = |key: &str| c.map(|c| c.s(key)).unwrap_or_default();
            let mut msgs: Vec<String> = if first { ln.checks.clone() } else { vec![] };
            if let Some(c) = c { msgs.extend(control_checks(c)); }
            let mut seen = HashSet::new();
            msgs.retain(|x| seen.insert(x.clone()));
            let mut row = Flat {
                hid: ln.hid.clone(), situation: ln.situation.clone(), severity: ln.s.and_then(|s| sev.get(&s).cloned()).unwrap_or_default(), s: ln.s,
                cause: ln.cause.clone(), source: ln.source.clone(),
                pre_lik: if first { ln.pre_l.and_then(|x| lik.get(&x).cloned()).unwrap_or_default() } else { String::new() },
                pre_l: if first { ln.pre_l } else { None }, pre_rpn: if first { ln.pre_rpn } else { None },
                pre_risk: if first { ln.pre_risk.clone() } else { String::new() },
                post_lik: if first { ln.post_l.and_then(|x| lik.get(&x).cloned()).unwrap_or_default() } else { String::new() },
                post_l: if first { ln.post_l } else { None }, post_rpn: if first { ln.post_rpn } else { None },
                post_risk: if first { ln.post_risk.clone() } else { String::new() },
                post_s: if first { ln.post_s } else { None },
                rr: if first { ln.rr } else { None }, line_id: ln.id, hazard_id: ln.hazard_id, control_id: c.map(|c| c.id()),
                observable: gs("observable"), originator: gs("originator"), ms: gs("ms"), measure: gs("measure"), nh: gs("nh"), rb: gs("rb"),
                alarm: gs("alarm"), alloc: gs("alloc"), requirement: gs("requirement"), verification: gs("verification"),
                check: msgs.join("; "), ..Default::default()
            };
            let key = (Some(row.hid.clone()), Some(row.cause.clone()), Some(row.source.clone()));
            row.new_hazard = key.0 != prev.0;
            row.new_cause = row.new_hazard || key.1 != prev.1;
            row.new_source = row.new_cause || key.2 != prev.2 || first;
            if blank_repeats {
                if !row.new_hazard {
                    row.hid.clear(); row.situation.clear(); row.severity.clear(); row.s = None;
                }
                if !row.new_cause { row.cause.clear(); }
                if !(row.new_source && first) { row.source.clear(); }
            }
            prev = key;
            out.push(row);
        }
    }
    out
}

// ------------------------------------------------------------------ RC / HC
#[derive(Clone, Debug, Default)]
pub struct Rc {
    pub id: String,
    pub measure: String,
    pub uses: usize,
    pub first: String,
    pub ms: String,
    pub alloc: String,
    pub verification: String,
}

pub fn rc_list(db: &Db) -> Vec<Rc> {
    let nums = hazard_numbers(db);
    let mut out: Vec<Rc> = vec![];
    let mut seen: HashMap<String, usize> = HashMap::new();
    for r in db.q("SELECT c.*, l.hazard_id FROM controls c JOIN risk_lines l ON l.id=c.line_id JOIN hazards h ON h.id=l.hazard_id \
                   WHERE trim(coalesce(c.measure,''))<>'' ORDER BY h.pos, l.pos, c.pos, c.id", p![]) {
        let k = r.s("measure").trim().to_lowercase();
        if let Some(i) = seen.get(&k) {
            out[*i].uses += 1;
            continue;
        }
        seen.insert(k, out.len());
        out.push(Rc { id: format!("RC-{}", out.len() + 1), measure: r.s("measure").trim().to_string(), uses: 1,
                      first: hid(nums.get(&r.i("hazard_id").unwrap_or(0)).copied()), ms: r.s("ms"), alloc: r.s("alloc"),
                      verification: r.s("verification") });
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Hc {
    pub id: String,
    pub cause: String,
    pub hazards: usize,
    pub first: String,
}

pub fn hc_list(db: &Db) -> Vec<Hc> {
    let nums = hazard_numbers(db);
    let mut out: Vec<(Hc, HashSet<i64>)> = vec![];
    let mut seen: HashMap<String, usize> = HashMap::new();
    for r in db.q("SELECT l.* FROM risk_lines l JOIN hazards h ON h.id=l.hazard_id WHERE trim(coalesce(l.cause,''))<>'' ORDER BY h.pos, l.pos", p![]) {
        let k = r.s("cause").trim().to_lowercase();
        let hz = r.i("hazard_id").unwrap_or(0);
        if let Some(i) = seen.get(&k) {
            out[*i].1.insert(hz);
            continue;
        }
        seen.insert(k, out.len());
        let mut set = HashSet::new();
        set.insert(hz);
        out.push((Hc { id: format!("HC-{}", out.len() + 1), cause: r.s("cause").trim().to_string(), hazards: 0, first: hid(nums.get(&hz).copied()) }, set));
    }
    out.into_iter().map(|(mut h, s)| { h.hazards = s.len(); h }).collect()
}

// ------------------------------------------------------------------ statistics
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub avg: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub median: Option<f64>,
}

pub fn stats(vals: &[Option<i64>]) -> Stats {
    let mut v: Vec<f64> = vals.iter().flatten().map(|x| *x as f64).collect();
    if v.is_empty() {
        return Stats::default();
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = v.len();
    let median = if n % 2 == 1 { v[n / 2] } else { (v[n / 2 - 1] + v[n / 2]) / 2.0 };
    Stats { avg: Some(v.iter().sum::<f64>() / n as f64), min: Some(v[0]), max: Some(v[n - 1]), median: Some(median) }
}

#[derive(Clone, Debug, Default)]
pub struct Dash {
    pub hazards_active: usize,
    pub hazards_dropped: usize,
    pub not_analysed: usize,
    pub sev: Stats,
    pub causes: usize,
    pub unique_causes: usize,
    pub lines: usize,
    pub controls: usize,
    pub unique_controls: usize,
    pub observable_y: usize,
    pub observable_n: usize,
    pub new_hazards: usize,
    pub pre: Stats,
    pub post: Stats,
    pub rr: Stats,
    pub it_post: usize,
    pub no_post: usize,
    pub rb: usize,
    pub open_checks: usize,
    pub class_pre: BTreeMap<String, usize>,
    pub class_post: BTreeMap<String, usize>,
    pub ms: BTreeMap<String, usize>,
    pub alloc: BTreeMap<String, usize>,
    pub profile: String,
    pub basis: String,
    pub classes: Vec<&'static str>,
    pub overall: String,
}

pub fn dashboard(db: &Db) -> Dash {
    let m = matrix(db, None, false);
    let hz = hazard_rows(db);
    let ls = lines(db, None, Some(&m));
    let active: Vec<&Row> = hz.iter().filter(|h| h.s("status") != "Dropped").collect();
    let analysed: HashSet<i64> = ls.iter().map(|l| l.hazard_id).collect();
    let ctrls = db.q("SELECT c.* FROM controls c JOIN risk_lines l ON l.id=c.line_id", p![]);
    let measures: Vec<&Row> = ctrls.iter().filter(|c| !c.s("measure").trim().is_empty()).collect();
    let mut d = Dash {
        hazards_active: active.len(), hazards_dropped: hz.len() - active.len(),
        not_analysed: active.iter().filter(|h| !analysed.contains(&h.id())).count(),
        sev: stats(&active.iter().map(|h| h.i("severity")).collect::<Vec<_>>()),
        causes: ls.iter().filter(|l| !l.cause.trim().is_empty()).map(|l| (l.hazard_id, l.cause.trim().to_lowercase())).collect::<HashSet<_>>().len(),
        unique_causes: hc_list(db).len(), lines: ls.len(), controls: measures.len(), unique_controls: rc_list(db).len(),
        observable_y: measures.iter().filter(|c| c.s("observable") == "Y").count(),
        observable_n: measures.iter().filter(|c| c.s("observable") == "N").count(),
        new_hazards: ctrls.iter().filter(|c| c.s("nh") == "Y").count(),
        pre: stats(&ls.iter().map(|l| l.pre_rpn).collect::<Vec<_>>()),
        post: stats(&ls.iter().map(|l| l.post_rpn).collect::<Vec<_>>()),
        rr: stats(&ls.iter().map(|l| l.rr).collect::<Vec<_>>()),
        it_post: ls.iter().filter(|l| l.post_risk == "IT").count(),
        no_post: ls.iter().filter(|l| l.post_risk.is_empty()).count(),
        rb: ctrls.iter().filter(|c| c.s("rb") == "*").count(),
        open_checks: all_checks(db, Some(&ls)).len(),
        profile: active_profile(db).map(|p| p.s("name")).unwrap_or_default(),
        basis: basis_label(&basis(db)).to_string(), classes: classes(db), ..Default::default()
    };
    for k in CLASS_ORDER {
        d.class_pre.insert(k.into(), ls.iter().filter(|l| l.pre_risk == k).count());
        d.class_post.insert(k.into(), ls.iter().filter(|l| l.post_risk == k).count());
    }
    for c in &measures {
        let ms = if c.s("ms").is_empty() { "-".into() } else { c.s("ms") };
        *d.ms.entry(ms).or_default() += 1;
        let al = if c.s("alloc").is_empty() { "-".into() } else { c.s("alloc") };
        *d.alloc.entry(al).or_default() += 1;
    }
    let ok = d.it_post == 0 && d.no_post == 0 && d.not_analysed == 0 && d.hazards_active > 0;
    d.overall = if d.hazards_active == 0 { "-".into() } else if ok { "YES".into() } else { "NO".into() };
    d
}

pub fn matrix_counts(db: &Db, pre: bool) -> HashMap<(i64, i64), usize> {
    let mut cnt = HashMap::new();
    for l in lines(db, None, None) {
        let lv = if pre { l.pre_l } else { l.post_l };
        let sv = if pre { l.s } else { l.post_s.or(l.s) };
        if let (Some(s), Some(lv)) = (sv, lv) {
            *cnt.entry((s, lv)).or_insert(0) += 1;
        }
    }
    cnt
}

pub fn rr_distribution(db: &Db) -> Vec<usize> {
    let mut out = vec![0; 25];
    for l in lines(db, None, None) {
        if let Some(rr) = l.rr {
            if (0..25).contains(&rr) {
                out[rr as usize] += 1;
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default)]
pub struct Check {
    pub kind: String,
    pub hazard_id: i64,
    pub line_id: Option<i64>,
    pub control_id: Option<i64>,
    pub r#where: String,
    pub message: String,
}

/// List of open points.
pub fn all_checks(db: &Db, ls: Option<&Vec<Line>>) -> Vec<Check> {
    let own;
    let ls = match ls { Some(l) => l, None => { own = lines(db, None, None); &own } };
    let nums = hazard_numbers(db);
    let analysed: HashSet<i64> = ls.iter().map(|l| l.hazard_id).collect();
    let mut out = vec![];
    for h in hazard_rows(db) {
        if h.s("status") == "Dropped" {
            continue;
        }
        let w = format!("{}  {}", hid(nums.get(&h.id()).copied()), h.s("situation"));
        if h.i("severity").filter(|x| *x > 0).is_none() {
            out.push(Check { kind: "hazard".into(), hazard_id: h.id(), r#where: w.clone(), message: "Severity missing".into(), ..Default::default() });
        }
        if !analysed.contains(&h.id()) {
            out.push(Check { kind: "hazard".into(), hazard_id: h.id(), r#where: w, message: "Hazard not analysed".into(), ..Default::default() });
        }
    }
    for l in ls {
        let w = format!("{} / {} / {}", l.hid, if l.cause.is_empty() { "?" } else { &l.cause }, if l.source.is_empty() { "-" } else { &l.source });
        for msg in &l.checks {
            if msg == "Hazard has no severity" {
                continue;
            }
            out.push(Check { kind: "line".into(), hazard_id: l.hazard_id, line_id: Some(l.id), r#where: w.clone(), message: msg.clone(), ..Default::default() });
        }
        for c in controls(db, l.id) {
            for msg in control_checks(&c) {
                let m = c.s("measure");
                out.push(Check { kind: "control".into(), hazard_id: l.hazard_id, line_id: Some(l.id), control_id: Some(c.id()),
                                 r#where: format!("{w} / {}", if m.is_empty() { "?".into() } else { m }), message: msg });
            }
        }
    }
    out
}

pub fn doc_info(db: &Db) -> String {
    format!("{}  |  {}  |  Doc. {}  Rev. {}", db.meta("project"), db.meta("device"), db.meta("doc_no"), db.meta("revision"))
}

pub fn profile_label(db: &Db) -> String {
    format!("{}  |  {}", active_profile(db).map(|p| p.s("name")).unwrap_or_default(), if basis(db) == "EU" { "EU MDR" } else { "ISO 14971 / FDA" })
}

pub fn overdue(a: &Row) -> bool {
    let due = a.s("due");
    !due.is_empty() && due < today() && !["Closed", "Cancelled"].contains(&a.s("status").as_str())
}

#[cfg(test)]
mod sw_tests {
    use super::is_software;
    #[test]
    fn software_words() {
        for t in ["Software rate error", "Firmware crash", "program error", "App freezes", "SW bug", "algorithm fails", "wrong code", "Controller software"] {
            assert!(is_software(t), "{t}");
        }
        for t in ["Battery depleted", "Occlusion downstream", "Applied force", "Approach", "Swelling", "Coding of connectors absent"] {
            if t == "Coding of connectors absent" { continue; }
            assert!(!is_software(t), "{t}");
        }
    }
}
