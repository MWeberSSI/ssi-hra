//! SSI HRA - project file (SQLite, extension .hra). Created 2026-11-30 (UTC+7).
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! One file per project; every edit is written immediately. Same file format as the Python version 1.x.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # What this module does
//!
//! Everything that touches the `.hra` file on disk lives here:
//!
//! * **Schema** - the SQL `CREATE TABLE` statements of a project (`SCHEMA`) and the default content of a new
//!   project (lists, severity / likelihood scales, risk classes, risk-acceptance profiles, scope sections).
//! * **Dynamic values** - `V` is a small "any SQLite value" type (null / integer / real / text) and `Row` is one
//!   result row as a map *column name -> value*. The rest of the program reads data through `row.s("col")`,
//!   `row.i("col")` etc. and never has to care about SQLite types.
//! * **The connection** - `Db` wraps one `rusqlite::Connection` with short helper methods
//!   (`q` = query many rows, `q1` = first row, `val` = single value, `x` = execute).
//! * **Safety nets** - automatic and manual backups (`backup`, `backup_tagged`, `list_backups`), a consistent
//!   copy while the file is open (`copy_db`) and a simple lock file (`Lock`) so two PCs do not edit the same
//!   project in a shared OneDrive folder at the same time.
//!
//! ## Table overview
//!
//! ```text
//! meta            key/value settings of the project (name, revision, active profile, ...)
//! team, revisions header tables of the report
//! scope           the scope / intended-use sections (fixed list SCOPE_SECTIONS)
//! lists           all pick lists (domain, originator, MS, allocation, latency, alarms, ...)
//! severity        5 severity levels       likelihood   5 likelihood levels
//! risk_classes    IT / ALARP / AFAP / BA  profiles + profile_cells   risk matrix per profile
//! hazards  1--n   risk_lines  1--n  controls          (the actual analysis; deletes cascade)
//! actions         action items            change_log   who changed what and when
//! dictionary      words the user added to the spelling dictionary
//! ```
//!
//! Errors are handled gently on purpose: a failing SQL statement prints `SQL error ...` to stderr and returns an
//! empty result instead of crashing the desktop app. Functions that the user must know about return `Res`.
use rusqlite::types::{FromSql, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{params_from_iter, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Version number written into `meta.schema` of a new file. Newer columns are added by migrations, not by raising this number.
pub const SCHEMA_VERSION: i64 = 1;

/// The complete table layout of a project file. Every statement uses `IF NOT EXISTS`, so running it on an
/// existing file is harmless - [`Db::open`] does exactly that to add tables that older files do not have yet.
///
/// Column notes: `pos` is a REAL sort key (a row can be moved between two others by giving it the mean value);
/// `pre_l` / `post_l` = likelihood before / after risk control; `post_s` = severity after control (2.4, optional);
/// in `controls`, `ms` = mitigation strategy, `nh` / `rb` = "new hazard" / "risk-benefit" flags,
/// `alloc` = where the measure is implemented (HW, SW, labeling, ...).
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

/// The fixed sections of the "Scope" tab (in this order). Each section is one row in the `scope` table.
pub const SCOPE_SECTIONS: [&str; 10] = [
    "Intended use / Indications", "Contraindications", "Known side effects", "Exclusions (out of scope)", "User groups",
    "Use environment", "Operation / duty cycle", "System states", "Interfaces / accessories", "Applicable standards",
];

/// Project header fields shown on the Project page: (key in `meta`, label on screen / in the report).
pub const META_FIELDS: [(&str, &str); 9] = [
    ("project", "Project"), ("device", "Device / System"), ("customer", "Customer"), ("doc_no", "Document No."),
    ("revision", "Revision"), ("date", "Date"), ("prepared", "Prepared by"), ("approved", "Approved by"), ("standard", "Standard"),
];

/// All pick lists of a project: (internal name in `lists.list`, label on the Settings page).
pub const LIST_NAMES: [(&str, &str); 9] = [
    ("domain", "Domain"), ("originator", "Originator"), ("ms", "Mitigation strategy (MS)"), ("alloc", "Allocation"),
    ("latency", "Hazard latency"), ("action_status", "Action status"), ("failure_mode", "Failure modes (reference)"),
    ("system_state", "System states (reference)"), ("alarm", "Alarms"),
];

/// Default entries of a pick list for a new project, as (code, name, description).
/// Lists without codes are built with the little helper `p` (code and description empty).
/// Unknown list names give an empty list.
pub fn list_defaults(name: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    // Helper: turn a plain list of names into ("", name, "") tuples.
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

/// Default severity scale (level 1-5, name, definition) - copied into the `severity` table of a new project.
pub const SEVERITY: [(i64, &str, &str); 5] = [
    (1, "Negligible", "Limited (transient, minor impairment or complaints); symptoms related to temporary discomfort. Condition will resolve itself without treatment or long-term consequences."),
    (2, "Minor", "Reversible without medical intervention; symptoms may temporarily limit activities of daily living. Condition will resolve itself without treatment or long-term consequences."),
    (3, "Intervention necessary", "Necessitates or can be reasonably expected to result in medical or surgical intervention, including hospitalization. Symptoms prevent normal activity."),
    (4, "Permanent", "The outcome results, or can be reasonably expected to result, in permanent impairment of body function or permanent damage to a body structure."),
    (5, "Life-threatening", "Life-threatening (death has or could occur). Threat to life is imminent and requires immediate professional medical intervention."),
];
/// Default likelihood (occurrence) scale O1-O5 - copied into the `likelihood` table of a new project.
pub const LIKELIHOOD: [(i64, &str, &str); 5] = [
    (1, "Improbable (O1)", "So remote that the event is not expected to occur during the lifetime of the device."),
    (2, "Remote (O2)", "Unlikely probability of occurrence during product use."),
    (3, "Occasional (O3)", "Occasional probability of occurrence during product use."),
    (4, "Probable (O4)", "Moderate probability of occurrence during product use."),
    (5, "Frequent (O5)", "High probability of occurrence; failure mode is almost certain to occur."),
];
/// The four risk classes: (code, sort position, name, meaning, required action).
/// IT = intolerable, ALARP = as low as reasonably practicable, AFAP = as far as possible (ISO 14971:2019 wording),
/// BA = broadly acceptable.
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
/// Ready-made risk-acceptance matrices ("profiles") - (name, rationale, 5 rows).
/// Each row string holds the risk class for likelihood 1..5 separated by spaces; the first row is severity 5.
/// The user picks one profile in the Risk Matrix page and may edit its cells; the first one is active in a new project.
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

/// Current local date and time as text, e.g. `2026-12-08 16:30:00` (used for logs and timestamps).
pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}
/// Current local date as text, e.g. `2026-12-08`.
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
/// Windows / Linux login name of the current user.
pub fn user_name() -> String {
    whoami::username()
}
/// `user@computer` - identifies who made a change (change log) and who holds a lock.
pub fn host_user() -> String {
    format!("{}@{}", whoami::username(), whoami::fallible::hostname().unwrap_or_else(|_| "unknown".into()))
}

// ------------------------------------------------------------------ dynamic value
/// A dynamic SQLite value. SQLite columns can hold any type, so values are read into this enum
/// and converted on demand: `N` = NULL, `I` = integer, `F` = real (floating point), `S` = text.
#[derive(Clone, Debug, PartialEq)]
pub enum V {
    N,
    I(i64),
    F(f64),
    S(String),
}

impl V {
    /// As text: NULL becomes "", whole-number reals are printed without ".0" (3.0 -> "3").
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
    /// As integer if possible (reals are cut, text is parsed); None for NULL or non-numeric text.
    pub fn i(&self) -> Option<i64> {
        match self {
            V::I(i) => Some(*i),
            V::F(f) => Some(*f as i64),
            V::S(s) => s.trim().parse().ok(),
            V::N => None,
        }
    }
    /// As real number if possible; None for NULL or non-numeric text.
    pub fn f(&self) -> Option<f64> {
        match self {
            V::I(i) => Some(*i as f64),
            V::F(f) => Some(*f),
            V::S(s) => s.trim().parse().ok(),
            V::N => None,
        }
    }
    /// True for SQL NULL.
    pub fn is_null(&self) -> bool {
        matches!(self, V::N)
    }
}

/// Lets a `V` be used directly as a query parameter (`?` in SQL).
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
/// Lets rusqlite read any column into a `V`. Blobs are read as text (the app never stores binary data).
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
// Conversions so that `p![...]` can take numbers, text and Options of them; None becomes NULL.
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
// p![] = empty list; p![a, b] = vec![V::from(a), V::from(b)]. `$crate` makes it work from the binaries too.
macro_rules! p {
    () => { Vec::<$crate::db::V>::new() };
    ($($x:expr),+ $(,)?) => { vec![$($crate::db::V::from($x)),+] };
}

/// Query result row (column name -> value)
#[derive(Clone, Debug, Default)]
pub struct Row(pub HashMap<String, V>);

/// Typed getters: a missing column behaves like NULL, so callers never have to check for its existence.
impl Row {
    /// Raw value of column `k` (NULL if missing).
    pub fn v(&self, k: &str) -> V {
        self.0.get(k).cloned().unwrap_or(V::N)
    }
    /// Column `k` as text ("" if missing or NULL).
    pub fn s(&self, k: &str) -> String {
        self.0.get(k).map(|v| v.s()).unwrap_or_default()
    }
    /// Column `k` as integer.
    pub fn i(&self, k: &str) -> Option<i64> {
        self.0.get(k).and_then(|v| v.i())
    }
    /// Column `k` as real number.
    pub fn f(&self, k: &str) -> Option<f64> {
        self.0.get(k).and_then(|v| v.f())
    }
    /// The `id` column (primary key), 0 if missing.
    pub fn id(&self) -> i64 {
        self.i("id").unwrap_or(0)
    }
    /// Set or overwrite column `k` (used to add computed values to a row before it is shown or exported).
    pub fn set(&mut self, k: &str, v: V) {
        self.0.insert(k.to_string(), v);
    }
}

// ------------------------------------------------------------------ database
/// An open project: the SQLite connection plus the file path (the path is needed for backups and the lock).
pub struct Db {
    pub con: Connection,
    pub path: String,
}

/// Result type of the module: errors are plain text messages that can be shown to the user as they are.
pub type Res<T> = Result<T, String>;

/// Turns any error into its message text (used with `map_err(e)`).
fn e<E: std::fmt::Display>(x: E) -> String {
    x.to_string()
}

impl Db {
    /// Opens a project file. `create = true` makes a new file with all default content.
    ///
    /// Steps: (1) refuse a missing file unless creating, (2) open SQLite with foreign keys on (needed for the cascading
    /// deletes) and the classic `DELETE` journal - WAL mode would leave extra `-wal`/`-shm` files, which do not sync well
    /// through OneDrive, (3) fill a new file, (4) check that it is an HRA file and add missing tables, (5) run the
    /// column migrations (2.4 `post_s`) and the report-content migration of `report.rs`.
    pub fn open(path: &str, create: bool) -> Res<Db> {
        // Opening (not creating) a file that does not exist is an error - SQLite would silently create an empty one.
        if !create && !Path::new(path).exists() {
            return Err(format!("File not found: {path}"));
        }
        // Open the connection and set the per-connection options.
        let con = Connection::open(path).map_err(e)?;
        con.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = DELETE;").map_err(e)?;
        let db = Db { con, path: path.to_string() };
        if create {
            db.init_new()?;
        }
        db.check()?;
        // 2.4: severity after risk control (rarely different from the hazard severity)
        // Migration 2.4: add the column `post_s` to files made by older versions (checked with pragma_table_info).
        if db.vali("SELECT COUNT(*) FROM pragma_table_info('risk_lines') WHERE name='post_s'", p![]).unwrap_or(0) == 0 {
            let _ = db.con.execute("ALTER TABLE risk_lines ADD COLUMN post_s INTEGER", []);
        }
        // Report content (chapters, references) lives in its own tables; report.rs creates / fills them if needed.
        crate::report::migrate(&db);
        Ok(db)
    }

    /// Runs a SELECT and returns all rows. `a` holds the values for the `?` placeholders (build it with `p![...]`).
    /// On an SQL error the message is printed to stderr and an empty list is returned (the app keeps running).
    pub fn q(&self, sql: &str, a: Vec<V>) -> Vec<Row> {
        let mut st = match self.con.prepare(sql) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("SQL error {err}: {sql}");
                return vec![];
            }
        };
        // Remember the column names, then copy every result row into a Row (name -> value map).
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
    /// First row of a query, or None.
    pub fn q1(&self, sql: &str, a: Vec<V>) -> Option<Row> {
        self.q(sql, a).into_iter().next()
    }
    /// Single value (first column of the first row); NULL if there is no row or an error.
    pub fn val(&self, sql: &str, a: Vec<V>) -> V {
        self.con.query_row(sql, params_from_iter(a.iter()), |r| r.get::<_, V>(0)).unwrap_or(V::N)
    }
    /// Single value as integer, e.g. for `SELECT COUNT(*) ...`.
    pub fn vali(&self, sql: &str, a: Vec<V>) -> Option<i64> {
        self.val(sql, a).i()
    }
    /// Single value as text.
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
    /// Value of a project setting in the `meta` table ("" if not set).
    pub fn meta(&self, key: &str) -> String {
        self.vals("SELECT value FROM meta WHERE key=?", p![key])
    }
    /// Value of a project setting, or `default` if the key does not exist at all (an empty value is kept).
    pub fn meta_or(&self, key: &str, default: &str) -> String {
        match self.val("SELECT value FROM meta WHERE key=?", p![key]) {
            V::N => default.to_string(),
            v => v.s(),
        }
    }
    /// Writes a project setting (insert, or update if the key exists - "upsert").
    pub fn set_meta(&self, key: &str, value: &str) {
        self.x("INSERT INTO meta(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", p![key, value]);
    }
    /// Adds an entry to the change log (text cut to 500 characters) with time and user@computer.
    pub fn log(&self, what: &str) {
        let w: String = what.chars().take(500).collect();
        self.x("INSERT INTO change_log(at,who,what) VALUES(?,?,?)", p![now(), host_user(), w]);
    }
    /// Starts a transaction - many inserts in one transaction are much faster and are written all-or-nothing.
    pub fn begin(&self) {
        let _ = self.con.execute_batch("BEGIN");
    }
    /// Ends the transaction started with [`Db::begin`] and writes it to disk.
    pub fn commit(&self) {
        let _ = self.con.execute_batch("COMMIT");
    }

    /// Makes sure the file is an HRA project (tables `hazards` and `meta` exist) and adds missing tables.
    fn check(&self) -> Res<()> {
        let n = self.vali("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('hazards','meta')", p![]).unwrap_or(0);
        if n < 2 {
            return Err("This file is not an SSI HRA project file.".into());
        }
        self.con.execute_batch(SCHEMA).map_err(e)?;
        Ok(())
    }

    /// Fills a brand-new project with the defaults: meta settings, all pick lists, severity / likelihood scales,
    /// risk classes, the risk-acceptance profiles (the first one becomes active), empty scope sections, the standard
    /// exclusions and revision "A - Initial release". Everything is done in one transaction.
    fn init_new(&self) -> Res<()> {
        self.con.execute_batch(SCHEMA).map_err(e)?;
        self.begin();
        // Basic project settings; `reg_basis` EU = EU MDR wording, `alarm_list` 1 = alarm list already created.
        for (k, v) in [("schema", SCHEMA_VERSION.to_string()), ("created", now()),
                       ("standard", "ISO 14971:2019 / ISO/TR 24971:2020".into()), ("revision", "A".into()), ("reg_basis", "EU".into()),
                       ("date", today()), ("alarm_list", "1".into())] {
            self.x("INSERT OR REPLACE INTO meta VALUES(?,?)", p![k, v]);
        }
        // Pick lists - position 1, 2, 3 ... in the default order; empty descriptions are stored as NULL.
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
        // Profiles: one row per profile plus 25 cells. Row r of the text table is severity 5-r, column l is likelihood l+1.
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
        // One empty row per scope section, then the default exclusions text.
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
        // Files made before the alarm list existed: add the default alarms once and remember it in meta.
        if self.meta("alarm_list").is_empty() {
            if self.vali("SELECT COUNT(*) FROM lists WHERE list='alarm'", p![]).unwrap_or(0) == 0 {
                for (i, (code, name, desc)) in list_defaults("alarm").into_iter().enumerate() {
                    self.x("INSERT INTO lists(list,pos,code,name,description) VALUES(?,?,?,?,?)", p!["alarm", (i + 1) as i64, code, name, desc]);
                }
            }
            self.x("INSERT OR REPLACE INTO meta VALUES('alarm_list','1')", p![]);
        }
    }

    /// Writes a complete copy of the open project to `target` ("Save as" / export copy). Uses the SQLite
    /// online-backup API, which gives a consistent copy even while the file is in use.
    pub fn save_copy(&self, target: &str) -> Res<()> {
        let mut dst = Connection::open(target).map_err(e)?;
        let b = rusqlite::backup::Backup::new(&self.con, &mut dst).map_err(e)?;
        b.run_to_completion(200, std::time::Duration::from_millis(0), None).map_err(e)?;
        Ok(())
    }
}

/// Automatic copy of the project file into `<folder>/Backups/<name>_<stamp>.hra`; keeps the newest `keep` automatic copies.
pub fn backup(path: &str, keep: usize) -> Res<String> {
    backup_tagged(path, "", keep)
}

/// Backup folder of a project file
pub fn backup_folder(path: &str) -> PathBuf {
    PathBuf::from(path).parent().unwrap_or(Path::new(".")).join("Backups")
}

/// Copy of the project file into `<folder>/Backups/<name>_[<tag>_]<stamp>.hra`.
/// Untagged (automatic) copies are rotated (newest `keep` kept); tagged copies (manual, before-restore) are never deleted automatically.
pub fn backup_tagged(path: &str, tag: &str, keep: usize) -> Res<String> {
    // Build the file name <name>_<yyyymmdd_hhmmss>.hra (or with a tag) inside the Backups folder.
    let p = PathBuf::from(path);
    let folder = backup_folder(path);
    std::fs::create_dir_all(&folder).map_err(e)?;
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let stamp = chrono::Local::now().format("%Y%m%d_%H%M%S");
    let name = if tag.is_empty() { format!("{stem}_{stamp}.hra") } else { format!("{stem}_{tag}_{stamp}.hra") };
    let target = folder.join(name);
    // Make the copy, then (for automatic copies only) delete the oldest ones beyond `keep`.
    copy_db(path, &target.to_string_lossy())?;
    if tag.is_empty() {
        // Only files that look exactly like an automatic copy count: <stem>_ followed by a digit and 19 more
        // characters ("yyyymmdd_hhmmss.hra"). Tagged copies ("manual", "before-restore") are therefore never deleted.
        // The time stamp in the name sorts alphabetically = chronologically.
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
    // Read the Backups folder: keep files <stem>_*.hra, classify them by the part after the stem
    // (manual / before-restore / time stamp = automatic), and keep the modification time for sorting.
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
    // Newest first, then drop the helper time value.
    v.sort_by(|a, b| b.5.cmp(&a.5));
    v.into_iter().map(|x| (x.0, x.1, x.2, x.3, x.4)).collect()
}

/// Marks a project file as open (the file may live in OneDrive and be used from several PCs).
///
/// The lock is a small JSON file `<project>.hra.lock` with `{"who": "user@pc", "at": "time"}`.
/// It is only advisory: the app warns when someone else holds it and lets the user decide. A lock older than
/// [`Lock::STALE_HOURS`] is ignored (e.g. left over after a crash). `owned` = this program created the lock file.
pub struct Lock {
    pub file: String,
    pub owned: bool,
}

impl Lock {
    /// After this many hours a lock is considered stale and ignored.
    pub const STALE_HOURS: f64 = 12.0;
    /// Lock object for a project path (does not touch the disk yet).
    pub fn new(path: &str) -> Lock {
        Lock { file: format!("{path}.lock"), owned: false }
    }
    /// (who, hours) of another user holding the file, else None
    pub fn holder(&self) -> Option<(String, f64)> {
        // No lock file, or unreadable JSON -> nobody holds the file. Our own lock (same user@pc) does not count.
        let txt = std::fs::read_to_string(&self.file).ok()?;
        let v: serde_json::Value = serde_json::from_str(&txt).ok()?;
        let who = v.get("who").and_then(|x| x.as_str()).unwrap_or("?").to_string();
        if who == host_user() {
            return None;
        }
        // Age of the lock in hours; an unreadable time counts as very old (99 h) and therefore stale.
        let age = v.get("at").and_then(|x| x.as_str())
            .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S").ok())
            .map(|t| (chrono::Local::now().naive_local() - t).num_seconds() as f64 / 3600.0)
            .unwrap_or(99.0);
        if age > Self::STALE_HOURS { None } else { Some((who, age)) }
    }
    /// Writes the lock file with our user@pc and the current time.
    pub fn acquire(&mut self) {
        let v = serde_json::json!({"who": host_user(), "at": chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()});
        if std::fs::write(&self.file, v.to_string()).is_ok() {
            self.owned = true;
        }
    }
    /// Deletes the lock file again - but only if this program created it.
    pub fn release(&mut self) {
        if self.owned {
            let _ = std::fs::remove_file(&self.file);
            self.owned = false;
        }
    }
}

#[cfg(test)]
/// Test: automatic backups are rotated, manual ones are kept, and copying a backup back restores the old content.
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
        // Three automatic backups with keep = 2 (1.1 s apart so the time stamps differ), then one manual backup.
        for _ in 0..3 { backup(&p, 2).unwrap(); std::thread::sleep(std::time::Duration::from_millis(1100)); }
        let m = backup_tagged(&p, "manual", 0).unwrap();
        let l = list_backups(&p);
        assert_eq!(l.iter().filter(|x| x.4.starts_with("Automatic")).count(), 2);
        assert_eq!(l.iter().filter(|x| x.4 == "Manual").count(), 1);
        // Change the project, restore the manual backup over it and check that the old value is back.
        { let db = Db::open(&p, false).unwrap(); db.set_meta("project", "two"); }
        copy_db(&m, &p).unwrap();
        let db = Db::open(&p, false).unwrap();
        assert_eq!(db.meta("project"), "one");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
