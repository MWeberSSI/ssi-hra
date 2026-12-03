//! SSI HRA - autocomplete values, near-duplicate detection and spell checking. Created 2026-11-30 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

use crate::db::{Db, V};
use crate::p;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Read;
use std::sync::{Mutex, OnceLock};

/// key -> (table, column, label)
pub const FIELDS: [(&str, &str, &str, &str); 7] = [
    ("cause", "risk_lines", "cause", "Hazard causes"),
    ("source", "risk_lines", "source", "Technical sources"),
    ("measure", "controls", "measure", "Risk control measures"),
    ("requirement", "controls", "requirement", "Requirements / comments"),
    ("verification", "controls", "verification", "Verification references"),
    ("situation", "hazards", "situation", "Hazardous situations"),
    ("harm", "hazards", "harm", "Harms"),
];

pub fn field(key: &str) -> (&'static str, &'static str, &'static str) {
    let f = FIELDS.iter().find(|f| f.0 == key).unwrap_or(&FIELDS[0]);
    (f.1, f.2, f.3)
}

pub const SPELL_FIELDS: [(&str, &str, &str); 11] = [
    ("hazards", "situation", "situation"), ("hazards", "description", "description"), ("hazards", "harm", "harm"),
    ("hazards", "rationale", "rationale"), ("risk_lines", "cause", "cause"), ("risk_lines", "source", "source"),
    ("risk_lines", "bundle_note", "bundle note"), ("controls", "measure", "measure"), ("controls", "requirement", "requirement"),
    ("scope", "text", "scope"), ("actions", "action", "action"),
];
pub const SIMILAR: f64 = 0.86;

pub const TECH_WORDS: &str = "
aberrant ablation accessor actuator adhesion aerosol airway alarm alarms algorithm ambulatory anaesthesia anesthesia anastomosis
anticoagulant anticoagulants anticoagulation antithrombotic aortic apheresis arrhythmia arrhythmias arterial arteriovenous aseptic
atrial autoclave autoclaving backflow backup bedside bioburden biocompatibility biocompatible biofilm biohazard bloodstream
bolus boluses calibrate calibration cannula cannulae cannulas cannulation cannulations cardiopulmonary cardiotomy catheter catheters
cavitation centrifugal checksum coagulation comorbidities connector connectors contraindication contraindications crosstalk cybersecurity
deairing de-airing deairation debubbler decannulation decarboxylation defibrillation defibrillator degas degassing depriming
desaturation dialysate dialyser dialyzer disinfectant disinfection disposables dongle drivetrain dysfunction electrocautery electrostatic
embolism embolization embolus emboli endotoxin endotoxins exsanguination extracorporeal extractables failsafe fibrillation firmware
flowmeter flowrate glucose hematocrit hemocompatibility hemodilution hemodynamic hemodynamics hemolysis hemorrhage hemorrhagic heparin
heparinization hyperoxia hypertension hyperthermia hypervolemia hypotension hypothermia hypovolemia hypoxemia hypoxia infusion
interlock interlocks interoperability intraoperative intravascular intravenous ischaemia ischemia ischemic leachables lumen luer
malfunction microbubbles microcontroller misconnection misconnections misuse monitoring myocardial neonatal neonate occlusion
occlusions oxygenation oxygenator oxygenators pacemaker pathogen perfusion perfusionist peripheral pediatric paediatric pharmacological
plausibility postoperative precondition preconditions preoperative pressurization priming pyrogen pyrogenic recirculation redundancy
redundant reprocessing reusability safeguard sensorless septic setpoint setpoints sterile sterilisation sterilization sterilize
subsystem subsystems thrombi thrombogenic thrombogenicity thrombosis thrombus transfusion tubing ultrafiltration usability vasculature
venous ventricular watchdog workflow thrombocytopenia thrombocytes thrombocyte antegrade retrograde
mitigations etc incl pre post reusables turbulences fibres fibers backflows hemolytic bloodstream biocompatibility
";

pub fn norm(t: &str) -> String {
    let t = t.to_lowercase();
    let cleaned: String = t.chars().map(|c| if c.is_alphanumeric() || c == '_' || c.is_whitespace() || "/+-".contains(c) { c } else { ' ' }).collect();
    cleaned.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ------------------------------------------------------------------ values / autocomplete
pub fn values(db: &Db, key: &str) -> Vec<String> {
    let (t, c, _) = field(key);
    db.q(&format!("SELECT {c} AS v FROM {t} WHERE trim(coalesce({c},''))<>'' GROUP BY {c} ORDER BY lower({c})"), p![])
        .iter().map(|r| r.s("v")).collect()
}

pub fn counts(db: &Db, key: &str) -> BTreeMap<String, usize> {
    let (t, c, _) = field(key);
    db.q(&format!("SELECT {c} AS v, COUNT(*) AS n FROM {t} WHERE trim(coalesce({c},''))<>'' GROUP BY {c}"), p![])
        .iter().map(|r| (r.s("v"), r.i("n").unwrap_or(0) as usize)).collect()
}

/// difflib.SequenceMatcher(None, a, b).ratio() (no junk heuristics - texts are short)
pub fn seq_ratio(a: &[char], b: &[char]) -> f64 {
    let la = a.len();
    let lb = b.len();
    if la + lb == 0 {
        return 1.0;
    }
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    let longest = |alo: usize, ahi: usize, blo: usize, bhi: usize| -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut newj2len: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = b2j.get(&a[i]) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = if j > 0 { j2len.get(&(j - 1)).copied().unwrap_or(0) } else { 0 } + 1;
                    newj2len.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = newj2len;
        }
        (besti, bestj, bestsize)
    };
    let mut queue = vec![(0usize, la, 0usize, lb)];
    let mut matches = 0usize;
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(alo, ahi, blo, bhi);
        if k > 0 {
            matches += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    2.0 * matches as f64 / (la + lb) as f64
}

pub fn ratio(a: &str, b: &str) -> f64 {
    let (a, b) = (norm(a), norm(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    if a == b {
        return 1.0;
    }
    seq_ratio(&a.chars().collect::<Vec<_>>(), &b.chars().collect::<Vec<_>>())
}

/// Closest existing entry that differs from text but is very similar (spelling / case / punctuation), else None.
pub fn similar(db: &Db, key: &str, text: &str) -> Option<(String, usize)> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let vals = counts(db, key);
    if vals.contains_key(text) {
        return None;
    }
    let mut best: Option<(String, usize)> = None;
    let mut br = 0.0;
    for (v, n) in &vals {
        let r = ratio(text, v);
        if r > br {
            br = r;
            best = Some((v.clone(), *n));
        }
    }
    if br >= SIMILAR { best } else { None }
}

#[derive(Clone, Debug)]
pub struct Pair {
    pub a: String,
    pub na: usize,
    pub b: String,
    pub nb: usize,
    pub ratio: f64,
}

pub fn similar_pairs(db: &Db, key: &str) -> Vec<Pair> {
    let mut items: Vec<(String, usize)> = counts(db, key).into_iter().collect();
    items.sort_by_key(|x| x.0.to_lowercase());
    let normed: Vec<Vec<char>> = items.iter().map(|x| norm(&x.0).chars().collect()).collect();
    let mut out = vec![];
    for i in 0..items.len() {
        for j in i + 1..items.len() {
            let r = if normed[i].is_empty() || normed[j].is_empty() { 0.0 } else if normed[i] == normed[j] { 1.0 } else { seq_ratio(&normed[i], &normed[j]) };
            if r >= SIMILAR {
                let (mut a, mut b) = (items[i].clone(), items[j].clone());
                if b.1 > a.1 {
                    std::mem::swap(&mut a, &mut b);
                }
                out.push(Pair { a: a.0, na: a.1, b: b.0, nb: b.1, ratio: r });
            }
        }
    }
    out.sort_by(|x, y| y.ratio.partial_cmp(&x.ratio).unwrap());
    out
}

pub fn merge(db: &Db, key: &str, old: &str, new: &str) -> usize {
    let (t, c, label) = field(key);
    let n = db.xn(&format!("UPDATE {t} SET {c}=? WHERE {c}=?"), p![new, old]);
    db.log(&format!("Merged {label}: '{old}' -> '{new}' ({n}x)"));
    n
}

// ------------------------------------------------------------------ spelling
pub struct Speller {
    pub freq: HashMap<String, u64>,
}

static SPELL: OnceLock<Mutex<Option<Speller>>> = OnceLock::new();
static EN_DICT: &[u8] = include_bytes!("../assets/en.json.gz");

pub fn user_dict_file() -> std::path::PathBuf {
    let base = std::env::var("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(|_| dirs_home());
    base.join("SSI HRA").join("dictionary.txt")
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(std::path::PathBuf::from).unwrap_or_else(|_| ".".into())
}

fn load_user_words() -> HashSet<String> {
    std::fs::read_to_string(user_dict_file()).map(|t| t.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect()).unwrap_or_default()
}

fn build_speller() -> Option<Speller> {
    let mut gz = flate2::read::GzDecoder::new(EN_DICT);
    let mut txt = String::new();
    gz.read_to_string(&mut txt).ok()?;
    let mut freq: HashMap<String, u64> = serde_json::from_str(&txt).ok()?;
    for w in TECH_WORDS.split_whitespace() {
        *freq.entry(w.to_lowercase()).or_insert(0) += 1;
    }
    for w in load_user_words() {
        *freq.entry(w).or_insert(0) += 1;
    }
    Some(Speller { freq })
}

pub fn with_speller<R>(f: impl FnOnce(&mut Speller) -> R) -> Option<R> {
    let m = SPELL.get_or_init(|| Mutex::new(build_speller()));
    let mut g = m.lock().ok()?;
    g.as_mut().map(f)
}

pub fn speller_ok() -> bool {
    with_speller(|_| ()).is_some()
}

pub fn project_words(db: &Db) -> HashSet<String> {
    db.q("SELECT word FROM dictionary", p![]).iter().map(|r| r.s("word")).collect()
}

/// (byte position, word) of the words to check: >= 3 letters, no ALL-CAPS, no digits, no CamelCase
pub fn tokens(text: &str) -> Vec<(usize, String)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    static CAMEL: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[A-Za-z][A-Za-z']*[A-Za-z]|[A-Za-z]").unwrap());
    let camel = CAMEL.get_or_init(|| Regex::new(r"[a-z][A-Z]").unwrap());
    re.find_iter(text).filter_map(|m| {
        let w = m.as_str();
        if w.chars().count() < 3 || w.chars().all(|c| !c.is_lowercase()) || camel.is_match(w) {
            return None;
        }
        Some((m.start(), w.to_string()))
    }).collect()
}

pub fn unknown_words(text: &str, extra: &HashSet<String>) -> Vec<(usize, String)> {
    let toks = tokens(text);
    with_speller(|sp| {
        toks.into_iter().filter(|(_, w)| {
            let lw = w.to_lowercase().trim_matches('\'').to_string();
            !extra.contains(&lw) && !sp.freq.contains_key(&lw)
        }).collect()
    }).unwrap_or_default()
}

const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz";

fn edits1(w: &str) -> HashSet<String> {
    let chars: Vec<char> = w.chars().collect();
    let mut out = HashSet::new();
    for i in 0..=chars.len() {
        let (l, r) = chars.split_at(i);
        let ls: String = l.iter().collect();
        if !r.is_empty() {
            out.insert(format!("{}{}", ls, r[1..].iter().collect::<String>()));
        }
        if r.len() > 1 {
            out.insert(format!("{}{}{}{}", ls, r[1], r[0], r[2..].iter().collect::<String>()));
        }
        for c in LETTERS.chars() {
            if !r.is_empty() {
                out.insert(format!("{}{}{}", ls, c, r[1..].iter().collect::<String>()));
            }
            out.insert(format!("{}{}{}", ls, c, r.iter().collect::<String>()));
        }
    }
    out
}

static SUGG: OnceLock<Mutex<HashMap<(String, usize), Vec<String>>>> = OnceLock::new();

pub fn suggestions(word: &str, n: usize) -> Vec<String> {
    let cache = SUGG.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = cache.lock().ok().and_then(|c| c.get(&(word.to_string(), n)).cloned()) {
        return v;
    }
    let lw = word.to_lowercase();
    let res = with_speller(|sp| {
        let e1 = edits1(&lw);
        let mut cands: HashSet<String> = e1.iter().filter(|w| sp.freq.contains_key(*w)).cloned().collect();
        if cands.is_empty() && lw.chars().count() <= 14 {
            for w in &e1 {
                for w2 in edits1(w) {
                    if sp.freq.contains_key(&w2) {
                        cands.insert(w2);
                    }
                }
            }
        }
        let mut v: Vec<String> = cands.into_iter().filter(|c| *c != lw).collect();
        v.sort_by(|a, b| sp.freq.get(b).cmp(&sp.freq.get(a)).then(a.cmp(b)));
        v.truncate(n);
        v
    }).unwrap_or_default();
    let res: Vec<String> = if word.chars().next().map_or(false, |c| c.is_uppercase()) {
        res.into_iter().map(|c| { let mut ch = c.chars(); ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default() }).collect()
    } else {
        res
    };
    if let Ok(mut c) = cache.lock() {
        c.insert((word.to_string(), n), res.clone());
    }
    res
}

/// [(word, first suggestion)] of unknown words in text (unique)
pub fn check_words(db: &Db, text: &str) -> Vec<(String, String)> {
    let extra = project_words(db);
    let mut seen = HashSet::new();
    unknown_words(text, &extra).into_iter().filter(|(_, w)| seen.insert(w.clone()))
        .map(|(_, w)| { let s = suggestions(&w, 1).into_iter().next().unwrap_or_default(); (w, s) }).collect()
}

/// 'exessive (excessive?), pheripheral (peripheral?)' or ''
pub fn check_text(db: &Db, text: &str) -> String {
    check_words(db, text).iter().map(|(w, s)| if s.is_empty() { w.clone() } else { format!("{w} ({s}?)") }).collect::<Vec<_>>().join(", ")
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub word: String,
    pub uses: usize,
    pub r#where: String,
    pub suggestions: Vec<String>,
}

pub fn spelling_issues(db: &Db) -> Vec<Issue> {
    let extra = project_words(db);
    let mut found: BTreeMap<String, (String, usize, std::collections::BTreeSet<String>)> = BTreeMap::new();
    for (t, c, label) in SPELL_FIELDS {
        for r in db.q(&format!("SELECT {c} AS v FROM {t} WHERE trim(coalesce({c},''))<>''"), p![]) {
            for (_, w) in unknown_words(&r.s("v"), &extra) {
                let e = found.entry(w.to_lowercase()).or_insert((w.clone(), 0, Default::default()));
                e.1 += 1;
                e.2.insert(label.to_string());
            }
        }
    }
    let mut out: Vec<Issue> = found.into_values().map(|(w, n, wh)| Issue {
        suggestions: suggestions(&w, 6), word: w, uses: n, r#where: wh.into_iter().collect::<Vec<_>>().join(", "),
    }).collect();
    out.sort_by(|a, b| b.uses.cmp(&a.uses).then(a.word.to_lowercase().cmp(&b.word.to_lowercase())));
    out
}

/// Replace a whole word (case-insensitive) in all text fields; keeps a leading capital.
pub fn replace_word(db: &Db, word: &str, repl: &str) -> usize {
    let pat = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(word))).unwrap();
    let mut n = 0;
    db.begin();
    for (t, c, _) in SPELL_FIELDS {
        let key = if t == "scope" { "section" } else { "id" };
        for r in db.q(&format!("SELECT {key} AS k, {c} AS v FROM {t} WHERE {c} LIKE ?"), p![format!("%{word}%")]) {
            let src = r.s("v");
            let mut k = 0;
            let out = pat.replace_all(&src, |cap: &regex::Captures| {
                k += 1;
                let orig = &cap[0];
                if orig.chars().next().map_or(false, |c| c.is_uppercase()) {
                    let mut ch = repl.chars();
                    ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
                } else {
                    repl.to_string()
                }
            }).to_string();
            if k > 0 {
                db.x(&format!("UPDATE {t} SET {c}=? WHERE {key}=?"), vec![V::S(out), r.v("k")]);
                n += k;
            }
        }
    }
    db.commit();
    db.log(&format!("Spelling: '{word}' -> '{repl}' ({n}x)"));
    n
}

pub fn add_word(db: &Db, word: &str) {
    let w = word.trim().to_lowercase();
    db.x("INSERT OR IGNORE INTO dictionary(word) VALUES(?)", p![w.clone()]);
    let f = user_dict_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if !load_user_words().contains(&w) {
        use std::io::Write;
        if let Ok(mut fh) = std::fs::OpenOptions::new().create(true).append(true).open(&f) {
            let _ = writeln!(fh, "{w}");
        }
    }
    with_speller(|sp| { sp.freq.entry(w.clone()).or_insert(1); });
    if let Some(c) = SUGG.get() {
        if let Ok(mut c) = c.lock() { c.clear(); }
    }
}
