//! SSI HRA - project file (SQLite, extension .hra). Created 2026-11-30 (UTC+7).
//! One file per project; every edit is written immediately. Same file format as the Python version 1.x.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{params_from_iter, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: i64 = 1;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS team (id INTEGER PRIMARY KEY, pos REAL, name TEXT, abbr TEXT, role TEXT);
CREATE TABLE IF NOT EXISTS revisions (id INTEGER PRIMARY KEY, pos REAL, rev TEXT, date TEXT, author TEXT, description TEXT);
CREATE TABLE IF NOT EXISTS scope (section TEXT PRIMARY KEY, pos INTEGER, text TEXT);
CREATE TABLE IF NOT EXISTS lists (id INTEGER PRIMARY KEY, list TEXT NOT NULL, pos REAL, code TEXT, name TEXT NOT NULL, description TEXT);
CREATE TABLE IF NOT EXISTS severity (level INTEGER PRIMARY KEY CHECK(level BETWEEN 1 AND 5), name TEXT NOT NULL, definition TEXT);
CREATE TABLE IF NOT EXISTS likelihood (level INTEGER PRIMARY KEY CHECK(level BETWEEN 1 AND 5), name TEXT NOT NULL, definition TEXT);
CREATE TABLE IF NOT EXISTS risk_classes (code TEXT PRIMARY KEY, pos INTEGER, name TEXT, meaning TEXT, action TEXT);
CREATE TABLE IF NOT EXISTS profiles (id INTEGER PRIMARY KEY, pos REAL, name TEXT NOT NULL, rationale TEXT);
CREATE TABLE IF NOT EXISTS profile_cells (profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
    s INTEGER NOT NULL, l INTEGER NOT NULL, code TEXT NOT NULL, PRIMARY KEY (profile_id, s, l));
CREATE TABLE IF NOT EXISTS hazards (id INTEGER PRIMARY KEY, pos REAL NOT NULL, status TEXT DEFAULT 'Active', domain TEXT,
    situation TEXT NOT NULL, description TEXT, harm TEXT, latency TEXT, severity INTEGER, rationale TEXT);
CREATE TABLE IF NOT EXISTS risk_lines (id INTEGER PRIMARY KEY, hazard_id INTEGER NOT NULL REFERENCES hazards(id) ON DELETE CASCADE,
    pos REAL NOT NULL, cause TEXT, source TEXT, pre_l INTEGER, post_l INTEGER, bundle_note TEXT, post_s INTEGER);
CREATE TABLE IF NOT EXISTS controls (id INTEGER PRIMARY KEY, line_id INTEGER NOT NULL REFERENCES risk_lines(id) ON DELETE CASCADE,
    pos REAL NOT NULL, observable TEXT, originator TEXT, ms TEXT, measure TEXT, nh TEXT, rb TEXT, alarm TEXT, alloc TEXT,
    requirement TEXT, verification TEXT);
CREATE TABLE IF NOT EXISTS actions (id INTEGER PRIMARY KEY, pos REAL, raised TEXT, ref TEXT, action TEXT, owner TEXT, due TEXT,
    status TEXT DEFAULT 'Open', closed TEXT, notes TEXT);
CREATE TABLE IF NOT EXISTS change_log (id INTEGER PRIMARY KEY, at TEXT, who TEXT, what TEXT);
CREATE TABLE IF NOT EXISTS dictionary (word TEXT PRIMARY KEY);
CREATE INDEX IF NOT EXISTS ix_lines_h ON risk_lines(hazard_id, pos);
CREATE INDEX IF NOT EXISTS ix_ctrl_l ON controls(line_id, pos);
";

pub const SCOPE_SECTIONS: [&str; 10] = [
    "Intended use / Indications", "Contraindications", "Known side effects", "Exclusions (out of scope)", "User groups",
    "Use environment", "Operation / duty cycle", "System states", "Interfaces / accessories", "Applicable standards",
];

pub const META_FIELDS: [(&str, &str); 9] = [
    ("project", "Project"), ("device", "Device / System"), ("customer", "Customer"), ("doc_no", "Document No."),
    ("revision", "Revision"), ("date", "Date"), ("prepared", "Prepared by"), ("approved", "Approved by"), ("standard", "Standard"),
];

pub const LIST_NAMES: [(&str, &str); 9] = [
    ("domain", "Domain"), ("originator", "Originator"), ("ms", "Mitigation strategy (MS)"), ("alloc", "Allocation"),
    ("latency", "Hazard latency"), ("action_status", "Action status"), ("failure_mode", "Failure modes (reference)"),
    ("system_state", "System states (reference)"), ("alarm", "Alarms"),
];

pub fn list_defaults(name: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let p = |v: &[&'static str]| v.iter().map(|n| ("", *n, "")).collect::<Vec<_>>();
    match name {
        "domain" => vec![("E", "Energy Hazards", ""), ("B", "Biological Hazards", ""), ("C", "Chemical Hazards", ""),
                         ("O", "Operational Hazards", ""), ("F", "Functional Hazards", ""), ("U", "User Hazards", ""),
                         ("I", "Information Hazards", ""), ("V", "Environmental Hazards", "")],
        "originator" => p(&["Design", "Material", "Process", "MedProf", "Patient", "Software", "Supplier"]),
        "ms" => vec![("A", "Avoidance (inherently safe design)", ""), ("M", "Mitigation / Control (protective measure)", ""),
                     ("U", "Alarm / User intervention", ""), ("R", "Residual risk (information for safety)", "")],
        "alloc" => vec![("HW", "Hardware / Electronics", ""), ("ME", "Mechanical", ""), ("SW", "Software", ""),
                        ("D", "Disposable / Accessory", ""), ("P", "Process / Manufacturing", ""), ("L", "Labeling / IFU / Training", ""),
                        ("E", "External / User environment", "")],
        "latency" => p(&["<< 1 ms", "< 1 ms", "< 10 ms", "< 100 ms", "< 1 second", "< 10 seconds", "< 1 minute", "< 10 minutes",
                         "< 1 hour", "< 1 day", "< 1 week", "< 1 month", "< 1 year", "> 1 year"]),
        "action_status" => p(&["Open", "In progress", "Closed", "Cancelled"]),
        "failure_mode" => p(&["Low Pressure", "High Pressure", "No Pressure", "Low Flow", "High Flow", "No Flow", "Obstruction", "Leak in",
                              "Leak out", "Functional Failure", "Stuck open", "Stuck closed", "Stuck intermediate", "Barrier breach",
                              "Loss of function", "Unintended function", "Wrong timing", "Degraded performance"]),
        "system_state" => p(&["Storage", "Transport", "Setup", "Test", "Treating", "Alarm", "Disconnect", "Service", "Disposal"]),
        "alarm" => vec![
            ("AIR", "Air in line", "High priority - air / bubbles detected in the fluid path"),
            ("OCC", "Occlusion", "High priority - blocked line / outlet, pressure above limit"),
            ("PHI", "Pressure high", "High priority - pressure above upper alarm limit"),
            ("PLO", "Pressure low", "Medium priority - pressure below lower alarm limit / disconnection"),
            ("FLO", "Flow out of range", "High priority - flow deviates from set value"),
            ("TMP", "Temperature out of range", "Medium priority - temperature outside limits"),
            ("PWR", "Mains power failure", "Medium priority - running on battery"),
            ("BAT", "Battery low", "High priority - remaining battery time below minimum"),
            ("SNS", "Sensor failure", "High priority - sensor signal implausible or missing"),
            ("COM", "Communication failure", "Medium priority - loss of internal / external communication"),
            ("SYS", "Technical fault", "High priority - system self-test / watchdog failure, safe state"),
            ("INF", "Information signal", "Low priority / information - reminder, end of therapy")],
        _ => vec![],
    }
}

pub const SEVERITY: [(i64, &str, &str); 5] = [
    (1, "Negligible", "Limited (transient, minor impairment or complaints); symptoms related to temporary discomfort. Condition will resolve itself without treatment or long-term consequences."),
    (2, "Minor", "Reversible without medical intervention; symptoms may temporarily limit activities of daily living. Condition will resolve itself without treatment or long-term consequences."),
    (3, "Intervention necessary", "Necessitates or can be reasonably expected to result in medical or surgical intervention, including hospitalization. Symptoms prevent normal activity."),
    (4, "Permanent", "The outcome results, or can be reasonably expected to result, in permanent impairment of body function or permanent damage to a body structure."),
    (5, "Life-threatening", "Life-threatening (death has or could occur). Threat to life is imminent and requires immediate professional medical intervention."),
];
pub const LIKELIHOOD: [(i64, &str, &str); 5] = [
    (1, "Improbable (O1)", "So remote that the event is not expected to occur during the lifetime of the device."),
    (2, "Remote (O2)", "Unlikely probability of occurrence during product use."),
    (3, "Occasional (O3)", "Occasional probability of occurrence during product use."),
    (4, "Probable (O4)", "Moderate probability of occurrence during product use."),
    (5, "Frequent (O5)", "High probability of occurrence; failure mode is almost certain to occur."),
];
pub const RISK_CLASSES: [(&str, i64, &str, &str, &str); 4] = [
    ("IT", 1, "Intolerable", "Risk is intolerable", "Design change / further risk control required"),
    ("ALARP", 2, "ALARP", "As low as reasonably practicable", "Reduce as far as reasonably practicable"),
    ("AFAP", 3, "AFAP", "Mitigation as far as possible", "Reduce as far as possible (ISO 14971:2019)"),
    ("BA", 4, "Acceptable", "Broadly acceptable", "No further action"),
];

/// (background, text) colour of a risk class
pub fn risk_colors(code: &str) -> Option<(&'static str, &'static str)> {
    match code {
        "IT" => Some(("#D32F2F", "#FFFFFF")),
        "ALARP" => Some(("#FFB74D", "#212121")),
        "AFAP" => Some(("#FFF176", "#212121")),
        "BA" => Some(("#A5D6A7", "#212121")),
        _ => None,
    }
}

/// rows = severity 5..1, columns = likelihood 1..5
pub const PROFILES: [(&str, &str, [&str; 5]); 6] = [
    ("High risk / high benefit",
     "Life-supporting / life-sustaining devices where the clinical benefit outweighs high residual risks (e.g. heart pumps, ventricular assist, ECMO).",
     ["AFAP AFAP IT IT IT", "AFAP AFAP AFAP IT IT", "AFAP AFAP AFAP IT IT", "AFAP AFAP AFAP AFAP IT", "AFAP AFAP AFAP AFAP AFAP"]),
    ("Medium risk / high benefit",
     "Therapeutic or diagnostic devices with significant benefit and moderate hazards (e.g. infusion pumps, dialysis, surgical systems).",
     ["AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "AFAP AFAP AFAP IT IT", "BA AFAP AFAP AFAP IT", "BA BA AFAP AFAP AFAP"]),
    ("Medium risk / low benefit",
     "Devices with limited clinical benefit (comfort, convenience, aesthetic, wellness) - little tolerance for serious harm.",
     ["IT IT IT IT IT", "AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "BA AFAP AFAP IT IT", "BA BA AFAP AFAP IT"]),
    ("High risk / low (no) benefit - donor",
     "Donor applications (apheresis, blood / cell / organ collection): the exposed person has no own medical benefit - strictest acceptance.",
     ["AFAP IT IT IT IT", "AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "AFAP AFAP IT IT IT", "BA AFAP AFAP IT IT"]),
    ("Low risk / medium benefit",
     "Non-invasive, low-energy devices with moderate benefit (e.g. monitoring, measurement, accessories, non-critical software).",
     ["AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "BA AFAP AFAP IT IT", "BA BA AFAP AFAP IT", "BA BA BA AFAP AFAP"]),
    ("Custom", "Project-specific matrix - fill in according to the Risk Management Plan.",
     ["AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "AFAP AFAP AFAP IT IT", "AFAP AFAP AFAP AFAP IT", "AFAP AFAP AFAP AFAP AFAP"]),
];

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
pub fn user_name() -> String {
    whoami::username()
}
pub fn host_user() -> String {
    format!("{}@{}", whoami::username(), whoami::fallible::hostname().unwrap_or_else(|_| "unknown".into()))
}

// ------------------------------------------------------------------ dynamic value
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    N,
    I(i64),
    F(f64),
    S(String),
}

impl V {
    pub fn s(&self) -> String {
        match self {
            V::N => String::new(),
            V::I(i) => i.to_string(),
            V::F(f) => {
                if f.fract() == 0.0 && f.abs() < 1e15 { format!("{}", *f as i64) } else { format!("{}", f) }
            }
            V::S(s) => s.clone(),
        }
    }
    pub fn i(&self) -> Option<i64> {
        match self {
            V::I(i) => Some(*i),
            V::F(f) => Some(*f as i64),
            V::S(s) => s.trim().parse().ok(),
            V::N => None,
        }
    }
    pub fn f(&self) -> Option<f64> {
        match self {
            V::I(i) => Some(*i as f64),
            V::F(f) => Some(*f),
            V::S(s) => s.trim().parse().ok(),
            V::N => None,
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, V::N)
    }
}

impl ToSql for V {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok(match self {
            V::N => ToSqlOutput::Owned(rusqlite::types::Value::Null),
            V::I(i) => ToSqlOutput::from(*i),
            V::F(f) => ToSqlOutput::from(*f),
            V::S(s) => ToSqlOutput::from(s.as_str()),
        })
    }
}
impl FromSql for V {
    fn column_result(v: ValueRef<'_>) -> FromSqlResult<Self> {
        Ok(match v {
            ValueRef::Null => V::N,
            ValueRef::Integer(i) => V::I(i),
            ValueRef::Real(f) => V::F(f),
            ValueRef::Text(t) => V::S(String::from_utf8_lossy(t).into_owned()),
            ValueRef::Blob(b) => V::S(String::from_utf8_lossy(b).into_owned()),
        })
    }
}
impl From<i64> for V { fn from(x: i64) -> V { V::I(x) } }
impl From<i32> for V { fn from(x: i32) -> V { V::I(x as i64) } }
impl From<usize> for V { fn from(x: usize) -> V { V::I(x as i64) } }
impl From<f64> for V { fn from(x: f64) -> V { V::F(x) } }
impl From<&str> for V { fn from(x: &str) -> V { V::S(x.to_string()) } }
impl From<String> for V { fn from(x: String) -> V { V::S(x) } }
impl From<&String> for V { fn from(x: &String) -> V { V::S(x.clone()) } }
impl<T: Into<V>> From<Option<T>> for V {
    fn from(x: Option<T>) -> V {
        match x { Some(v) => v.into(), None => V::N }
    }
}

/// Build a parameter list: p![a, b, c]
#[macro_export]
macro_rules! p {
    () => { Vec::<$crate::db::V>::new() };
    ($($x:expr),+ $(,)?) => { vec![$($crate::db::V::from($x)),+] };
}

/// Query result row (column name -> value)
#[derive(Clone, Debug, Default)]
pub struct Row(pub HashMap<String, V>);

impl Row {
    pub fn v(&self, k: &str) -> V {
        self.0.get(k).cloned().unwrap_or(V::N)
    }
    pub fn s(&self, k: &str) -> String {
        self.0.get(k).map(|v| v.s()).unwrap_or_default()
    }
    pub fn i(&self, k: &str) -> Option<i64> {
        self.0.get(k).and_then(|v| v.i())
    }
    pub fn f(&self, k: &str) -> Option<f64> {
        self.0.get(k).and_then(|v| v.f())
    }
    pub fn id(&self) -> i64 {
        self.i("id").unwrap_or(0)
    }
    pub fn set(&mut self, k: &str, v: V) {
        self.0.insert(k.to_string(), v);
    }
}

// ------------------------------------------------------------------ database
pub struct Db {
    pub con: Connection,
    pub path: String,
}

pub type Res<T> = Result<T, String>;

fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

impl Db {
    pub fn open(path: &str, create: bool) -> Res<Db> {
        if !create && !Path::new(path).exists() {
            return Err(format!("File not found: {path}"));
        }
        let con = Connection::open(path).map_err(e)?;
        con.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = DELETE;").map_err(e)?;
        let db = Db { con, path: path.to_string() };
        if create {
            db.init_new()?;
        }
        db.check()?;
        // 2.4: severity after risk control (rarely different from the hazard severity)
        if db.vali("SELECT COUNT(*) FROM pragma_table_info('risk_lines') WHERE name='post_s'", p![]).unwrap_or(0) == 0 {
            let _ = db.con.execute("ALTER TABLE risk_lines ADD COLUMN post_s INTEGER", []);
        }
        crate::report::migrate(&db);
        Ok(db)
    }

    pub fn q(&self, sql: &str, a: Vec<V>) -> Vec<Row> {
        let mut st = match self.con.prepare(sql) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("SQL error {err}: {sql}");
                return vec![];
            }
        };
        let names: Vec<String> = st.column_names().iter().map(|s| s.to_string()).collect();
        let rows = st.query_map(params_from_iter(a.iter()), |r| {
            let mut m = HashMap::new();
            for (i, n) in names.iter().enumerate() {
                m.insert(n.clone(), r.get::<_, V>(i)?);
            }
            Ok(Row(m))
        });
        match rows {
            Ok(it) => it.filter_map(|r| r.ok()).collect(),
            Err(err) => {
                eprintln!("SQL error {err}: {sql}");
                vec![]
            }
        }
    }
    pub fn q1(&self, sql: &str, a: Vec<V>) -> Option<Row> {
        self.q(sql, a).into_iter().next()
    }
    pub fn val(&self, sql: &str, a: Vec<V>) -> V {
        self.con.query_row(sql, params_from_iter(a.iter()), |r| r.get::<_, V>(0)).unwrap_or(V::N)
    }
    pub fn vali(&self, sql: &str, a: Vec<V>) -> Option<i64> {
        self.val(sql, a).i()
    }
    pub fn vals(&self, sql: &str, a: Vec<V>) -> String {
        self.val(sql, a).s()
    }
    /// execute; returns last insert row id
    pub fn x(&self, sql: &str, a: Vec<V>) -> i64 {
        if let Err(err) = self.con.execute(sql, params_from_iter(a.iter())) {
            eprintln!("SQL error {err}: {sql}");
        }
        self.con.last_insert_rowid()
    }
    /// execute; returns number of changed rows
    pub fn xn(&self, sql: &str, a: Vec<V>) -> usize {
        self.con.execute(sql, params_from_iter(a.iter())).unwrap_or(0)
    }
    pub fn meta(&self, key: &str) -> String {
        self.vals("SELECT value FROM meta WHERE key=?", p![key])
    }
    pub fn meta_or(&self, key: &str, default: &str) -> String {
        match self.val("SELECT value FROM meta WHERE key=?", p![key]) {
            V::N => default.to_string(),
            v => v.s(),
        }
    }
    pub fn set_meta(&self, key: &str, value: &str) {
        self.x("INSERT INTO meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", p![key, value]);
    }
    pub fn log(&self, what: &str) {
        let w: String = what.chars().take(500).collect();
        self.x("INSERT INTO change_log(at,who,what) VALUES(?,?,?)", p![now(), host_user(), w]);
    }
    pub fn begin(&self) {
        let _ = self.con.execute_batch("BEGIN");
    }
    pub fn commit(&self) {
        let _ = self.con.execute_batch("COMMIT");
    }

    fn check(&self) -> Res<()> {
        let n = self.vali("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('hazards','meta')", p![]).unwrap_or(0);
        if n < 2 {
            return Err("This file is not an SSI HRA project file.".into());
        }
        self.con.execute_batch(SCHEMA).map_err(e)?;
        Ok(())
    }

    fn init_new(&self) -> Res<()> {
        self.con.execute_batch(SCHEMA).map_err(e)?;
        self.begin();
        for (k, v) in [("schema", SCHEMA_VERSION.to_string()), ("created", now()),
                       ("standard", "ISO 14971:2019 / ISO/TR 24971:2020".into()), ("revision", "A".into()), ("reg_basis", "EU".into()),
                       ("date", today()), ("alarm_list", "1".into())] {
            self.x("INSERT OR REPLACE INTO meta VALUES(?,?)", p![k, v]);
        }
        for (k, _) in LIST_NAMES.iter() {
            for (i, (code, name, desc)) in list_defaults(k).into_iter().enumerate() {
                self.x("INSERT INTO lists(list,pos,code,name,description) VALUES(?,?,?,?,?)",
                       p![*k, (i + 1) as i64, code, name, if desc.is_empty() { V::N } else { V::from(desc) }]);
            }
        }
        for (l, n, d) in SEVERITY.iter() {
            self.x("INSERT INTO severity VALUES(?,?,?)", p![*l, *n, *d]);
        }
        for (l, n, d) in LIKELIHOOD.iter() {
            self.x("INSERT INTO likelihood VALUES(?,?,?)", p![*l, *n, *d]);
        }
        for (c, p_, n, m, a) in RISK_CLASSES.iter() {
            self.x("INSERT INTO risk_classes VALUES(?,?,?,?,?)", p![*c, *p_, *n, *m, *a]);
        }
        for (i, (name, why, rows)) in PROFILES.iter().enumerate() {
            let pid = self.x("INSERT INTO profiles(pos,name,rationale) VALUES(?,?,?)", p![(i + 1) as i64, *name, *why]);
            for (r, row) in rows.iter().enumerate() {
                for (l, code) in row.split_whitespace().enumerate() {
                    self.x("INSERT INTO profile_cells VALUES(?,?,?,?)", p![pid, 5 - r as i64, (l + 1) as i64, code]);
                }
            }
            if i == 0 {
                self.x("INSERT OR REPLACE INTO meta VALUES('active_profile',?)", p![pid.to_string()]);
            }
        }
        for (i, s) in SCOPE_SECTIONS.iter().enumerate() {
            self.x("INSERT INTO scope VALUES(?,?,?)", p![*s, i as i64, ""]);
        }
        self.x("UPDATE scope SET text=? WHERE section='Exclusions (out of scope)'",
               p!["Deliberate misuse\nIncorrect material\nDevice not built to specification\nUse outside the indicated use"]);
        // standards: default rows of the References table (report::migrate)
        self.x("INSERT INTO revisions(pos,rev,date,author,description) VALUES(1,'A',?,?,'Initial release')", p![today(), user_name()]);
        self.commit();
        Ok(())
    }

    /// Bring older project files up to date (called when a project is opened).
    pub fn migrate(&self) {
        if self.meta("alarm_list").is_empty() {
            if self.vali("SELECT COUNT(*) FROM lists WHERE list='alarm'", p![]).unwrap_or(0) == 0 {
                for (i, (code, name, desc)) in list_defaults("alarm").into_iter().enumerate() {
                    self.x("INSERT INTO lists(list,pos,code,name,description) VALUES(?,?,?,?,?)", p!["alarm", (i + 1) as i64, code, name, desc]);
                }
            }
            self.x("INSERT OR REPLACE INTO meta VALUES('alarm_list','1')", p![]);
        }
    }

    pub fn save_copy(&self, target: &str) -> Res<()> {
        let mut dst = Connection::open(target).map_err(e)?;
        let b = rusqlite::backup::Backup::new(&self.con, &mut dst).map_err(e)?;
        b.run_to_completion(200, std::time::Duration::from_millis(0), None).map_err(e)?;
        Ok(())
    }
}

/// Automatic copy of the project file into <folder>/Backups/<name>_<stamp>.hra; keeps the newest `keep` automatic copies.
pub fn backup(path: &str, keep: usize) -> Res<String> {
    backup_tagged(path, "", keep)
}

/// Backup folder of a project file
pub fn backup_folder(path: &str) -> PathBuf {
    PathBuf::from(path).parent().unwrap_or(Path::new(".")).join("Backups")
}

/// Copy of the project file into <folder>/Backups/<name>_[<tag>_]<stamp>.hra.
/// Untagged (automatic) copies are rotated (newest `keep` kept); tagged copies (manual, before-restore) are never deleted automatically.
pub fn backup_tagged(path: &str, tag: &str, keep: usize) -> Res<String> {
    let p = PathBuf::from(path);
    let folder = backup_folder(path);
    std::fs::create_dir_all(&folder).map_err(e)?;
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let name = if tag.is_empty() { format!("{stem}_{stamp}.hra") } else { format!("{stem}_{tag}_{stamp}.hra") };
    let target = folder.join(name);
    copy_db(path, &target.to_string_lossy())?;
    if tag.is_empty() {
        let pre = format!("{stem}_");
        let mut files: Vec<String> = std::fs::read_dir(&folder)
            .map(|rd| rd.filter_map(|x| x.ok()).map(|x| x.file_name().to_string_lossy().to_string())
                .filter(|f| f.starts_with(&pre) && f.ends_with(".hra") && f[pre.len()..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
                        && f.len() == pre.len() + 19).collect())
            .unwrap_or_default();
        files.sort();
        if files.len() > keep {
            for f in &files[..files.len() - keep] {
                let _ = std::fs::remove_file(folder.join(f));
            }
        }
    }
    Ok(target.to_string_lossy().to_string())
}

/// Consistent copy of an SQLite file (works while the source is open)
pub fn copy_db(src: &str, dst: &str) -> Res<()> {
    let s = Connection::open(src).map_err(e)?;
    let mut d = Connection::open(dst).map_err(e)?;
    let b = rusqlite::backup::Backup::new(&s, &mut d).map_err(e)?;
    b.run_to_completion(200, std::time::Duration::from_millis(0), None).map_err(e)?;
    Ok(())
}

/// Checks read-only that a file is an SSI HRA project (does not modify it)
pub fn is_project(path: &str) -> Res<()> {
    let c = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(e)?;
    let n: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('meta','hazards','risk_lines')", [], |r| r.get(0)).map_err(e)?;
    if n == 3 { Ok(()) } else { Err("not an SSI HRA project (tables missing)".into()) }
}

/// Backups of a project (newest first): (path, file name, modified "yyyy-mm-dd hh:mm", size kB, kind)
pub fn list_backups(path: &str) -> Vec<(PathBuf, String, String, u64, String)> {
    let p = PathBuf::from(path);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let folder = backup_folder(path);
    let mut v: Vec<(PathBuf, String, String, u64, String, std::time::SystemTime)> = std::fs::read_dir(&folder).map(|rd| rd.filter_map(|x| x.ok())
        .filter(|x| { let n = x.file_name().to_string_lossy().to_string(); n.starts_with(&format!("{stem}_")) && n.to_lowercase().ends_with(".hra") })
        .filter_map(|x| {
            let md = x.metadata().ok()?;
            let t = md.modified().ok()?;
            let n = x.file_name().to_string_lossy().to_string();
            let rest = &n[stem.len() + 1..];
            let kind = if rest.starts_with("manual") { "Manual" } else if rest.starts_with("before-restore") { "Before restore" }
                       else if rest.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) { "Automatic (on open)" } else { "Other" };
            let dt: chrono::DateTime<chrono::Local> = t.into();
            Some((x.path(), n, dt.format("%Y-%m-%d %H:%M:%S").to_string(), (md.len() + 1023) / 1024, kind.to_string(), t))
        }).collect()).unwrap_or_default();
    v.sort_by(|a, b| b.5.cmp(&a.5));
    v.into_iter().map(|x| (x.0, x.1, x.2, x.3, x.4)).collect()
}

/// Marks a project file as open (the file may live in OneDrive and be used from several PCs).
pub struct Lock {
    pub file: String,
    pub owned: bool,
}

impl Lock {
    pub const STALE_HOURS: f64 = 12.0;
    pub fn new(path: &str) -> Lock {
        Lock { file: format!("{path}.lock"), owned: false }
    }
    /// (who, hours) of another user holding the file, else None
    pub fn holder(&self) -> Option<(String, f64)> {
        let txt = std::fs::read_to_string(&self.file).ok()?;
        let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
        let who = v.get("who").and_then(|x| x.as_str()).unwrap_or("?").to_string();
        if who == host_user() {
            return None;
        }
        let age = v.get("at").and_then(|x| x.as_str())
            .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok())
            .map(|t| (chrono::Local::now().naive_local() - t).num_seconds() as f64 / 3600.0)
            .unwrap_or(99.0);
        if age > Self::STALE_HOURS { None } else { Some((who, age)) }
    }
    pub fn acquire(&mut self) {
        let v = serde_json::json!({"who": host_user(), "at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()});
        if std::fs::write(&self.file, v.to_string()).is_ok() {
            self.owned = true;
        }
    }
    pub fn release(&mut self) {
        if self.owned {
            let _ = std::fs::remove_file(&self.file);
            self.owned = false;
        }
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;
    #[test]
    fn backup_restore_cycle() {
        let dir = std::env::temp_dir().join(format!("hra_bk_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("P.hra").to_string_lossy().to_string();
        {
            let db = Db::open(&p, true).unwrap();
            db.set_meta("project", "one");
        }
        for _ in 0..3 { backup(&p, 2).unwrap(); std::thread::sleep(std::time::Duration::from_millis(1100)); }
        let m = backup_tagged(&p, "manual", 0).unwrap();
        let l = list_backups(&p);
        assert_eq!(l.iter().filter(|x| x.4.starts_with("Automatic")).count(), 2);
        assert_eq!(l.iter().filter(|x| x.4 == "Manual").count(), 1);
        { let db = Db::open(&p, false).unwrap(); db.set_meta("project", "two"); }
        copy_db(&m, &p).unwrap();
        let db = Db::open(&p, false).unwrap();
        assert_eq!(db.meta("project"), "one");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
