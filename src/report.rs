//! SSI HRA - report content: intended use, user groups, references, safe state, characteristics (ISO 14971 Annex A),
//! hazard domains (ISO 14971 Annex C), essential performance, software systems. Created 2026-12-01 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

use crate::db::Db;
use crate::p;
pub use crate::report_defaults::*;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS user_groups (id INTEGER PRIMARY KEY, pos REAL, grp TEXT, role TEXT, age TEXT, education TEXT,
  experience TEXT, training TEXT, limitations TEXT);
CREATE TABLE IF NOT EXISTS refs (id INTEGER PRIMARY KEY, pos REAL, kind TEXT, number TEXT, title TEXT, consideration TEXT);
CREATE TABLE IF NOT EXISTS characteristics (id INTEGER PRIMARY KEY, pos REAL, num TEXT, topic TEXT, question TEXT, answer TEXT, relevant TEXT);
CREATE TABLE IF NOT EXISTS hazard_examples (id INTEGER PRIMARY KEY, pos REAL, source TEXT, category TEXT, item TEXT, status TEXT, note TEXT);
CREATE TABLE IF NOT EXISTS ess_perf (id INTEGER PRIMARY KEY, pos REAL, function TEXT, criteria TEXT, alarm TEXT, ref TEXT);
CREATE TABLE IF NOT EXISTS software (id INTEGER PRIMARY KEY, pos REAL, name TEXT, resides TEXT, version TEXT, language TEXT,
  soup TEXT, sclass TEXT, rationale TEXT);
";

pub const REF_KINDS: [&str; 2] = ["Methodology", "Compliance"];
pub const RELEVANT: [&str; 3] = ["Yes", "No", "n/a"];
pub const EX_STATUS: [&str; 3] = ["Applicable", "Not applicable", "Added"];
pub const SW_CLASS: [&str; 3] = ["A", "B", "C"];

pub fn hint(section: &str) -> &'static str {
    SECTION_HINTS.iter().find(|(k, _)| *k == section).map(|x| x.1).unwrap_or("One item per line")
}

/// all text sections shown in the Project tabs, in display order
pub fn shown_sections() -> Vec<&'static str> {
    GROUPS.iter().flat_map(|(_, s)| s.iter().copied()).collect()
}

pub fn group_of(section: &str) -> &'static str {
    GROUPS.iter().find(|(_, s)| s.contains(&section)).map(|x| x.0).unwrap_or("")
}

/// "IEC 60601-1:2005 + A1:2012 Medical electrical equipment" -> ("IEC 60601-1:2005 + A1:2012", "Medical electrical equipment")
pub fn split_standard(line: &str) -> (String, String) {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let digit = |t: &str| t.chars().any(|c| c.is_ascii_digit());
    let code = |t: &str| t.chars().any(|c| c.is_alphabetic()) && t.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
    let (mut n, mut seen) = (0usize, false);
    while n < toks.len() {
        let t = toks[n];
        let ok = digit(t) || (!seen && code(t)) || (t == "+" && toks.get(n + 1).map(|x| digit(x)).unwrap_or(false));
        if !ok {
            break;
        }
        seen |= digit(t);
        n += 1;
    }
    if !seen || n >= toks.len() {
        return (line.trim().to_string(), String::new());
    }
    let mut rest = &toks[n..];
    if matches!(rest.first(), Some(&"-") | Some(&"–") | Some(&":")) {
        rest = &rest[1..];
    }
    (toks[..n].join(" "), rest.join(" "))
}

fn fill_defaults(db: &Db) {
    if db.vali("SELECT COUNT(*) FROM characteristics", p![]).unwrap_or(0) == 0 {
        for (i, (t, q)) in CHARACTERISTICS.iter().enumerate() {
            db.x("INSERT INTO characteristics(pos,num,topic,question,answer,relevant) VALUES(?,?,?,?,'','')",
                 p![(i + 1) as i64, (i + 1).to_string(), *t, *q]);
        }
    }
    if db.vali("SELECT COUNT(*) FROM hazard_examples", p![]).unwrap_or(0) == 0 {
        let mut n = 0i64;
        for (src, cat, items) in HAZARD_EXAMPLES.iter() {
            for it in items.iter() {
                n += 1;
                db.x("INSERT INTO hazard_examples(pos,source,category,item,status,note) VALUES(?,?,?,?,'','')", p![n, *src, *cat, *it]);
            }
        }
    }
}

/// Create the report tables and fill the defaults once (meta key report_v1).
pub fn migrate(db: &Db) -> bool {
    let _ = db.con.execute_batch(SCHEMA);
    if !db.meta("report_v1").is_empty() {
        return false;
    }
    db.begin();
    let mut pos = db.vali("SELECT COALESCE(MAX(pos),0) FROM scope", p![]).unwrap_or(0);
    for s in NEW_SECTIONS.iter() {
        if db.vali("SELECT COUNT(*) FROM scope WHERE section=?", p![*s]).unwrap_or(0) == 0 {
            pos += 1;
            let t = DEFAULT_TEXT.iter().find(|(k, _)| k == s).map(|x| x.1).unwrap_or("");
            db.x("INSERT INTO scope VALUES(?,?,?)", p![*s, pos, t]);
        }
    }
    fill_defaults(db);
    if db.vali("SELECT COUNT(*) FROM refs", p![]).unwrap_or(0) == 0 {
        let txt = db.vals("SELECT text FROM scope WHERE section='Applicable standards'", p![]);
        let has_old = !txt.trim().is_empty();
        let mut n = 0i64;
        // an existing standards list replaces the default compliance rows
        for (k, num, t, c) in DEFAULT_REFS.iter().filter(|r| !has_old || r.0 == "Methodology") {
            n += 1;
            db.x("INSERT INTO refs(pos,kind,number,title,consideration) VALUES(?,?,?,?,?)", p![n, *k, *num, *t, *c]);
        }
        let norm = |s: &str| s.replace(' ', "").to_lowercase();
        for line in txt.lines().filter(|l| !l.trim().is_empty()) {
            let (num, title) = split_standard(line);
            if DEFAULT_REFS.iter().any(|r| r.0 == "Methodology" && norm(r.1) == norm(&num)) {
                continue;
            }
            n += 1;
            db.x("INSERT INTO refs(pos,kind,number,title,consideration) VALUES(?,'Compliance',?,?,'')", p![n, num, title]);
        }
        db.x("UPDATE scope SET text='' WHERE section='Applicable standards'", p![]);
    }
    db.set_meta("report_v1", "1");
    db.commit();
    true
}

/// standards as single lines (for the Excel template Scope sheet)
pub fn standards_lines(db: &Db) -> Vec<String> {
    let mut v: Vec<String> = db.q("SELECT * FROM refs ORDER BY pos, id", p![]).iter()
        .map(|r| [r.s("number"), r.s("title")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" "))
        .filter(|x| !x.is_empty()).collect();
    let old = db.vals("SELECT text FROM scope WHERE section='Applicable standards'", p![]);
    v.extend(old.lines().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()));
    v
}

/// user groups as single lines (table + free text)
pub fn user_group_lines(db: &Db) -> Vec<String> {
    let mut v: Vec<String> = db.q("SELECT * FROM user_groups ORDER BY pos, id", p![]).iter().map(|r| {
        let extra: Vec<String> = [r.s("role"), r.s("training")].into_iter().filter(|x| !x.is_empty()).collect();
        if extra.is_empty() { r.s("grp") } else { format!("{} - {}", r.s("grp"), extra.join("; ")) }
    }).filter(|x| !x.trim().is_empty()).collect();
    let txt = db.vals("SELECT text FROM scope WHERE section='User groups'", p![]);
    v.extend(txt.lines().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()));
    v
}

/// Import standards / user groups lines from a template into the tables (importer).
pub fn import_lines(db: &Db, section: &str, lines: &[String]) {
    match section {
        "Applicable standards" => {
            // the template's list replaces the default compliance rows
            db.x("DELETE FROM refs WHERE kind='Compliance' AND COALESCE(consideration,'')=''", p![]);
            let mut n = db.val("SELECT MAX(pos) FROM refs", p![]).f().unwrap_or(0.0);
            let lines: Vec<String> = lines.iter().flat_map(|l| l.split("; ").map(|x| x.trim().to_string()).collect::<Vec<_>>()).filter(|x| !x.is_empty()).collect();
            for l in &lines {
                let (num, title) = split_standard(l);
                if db.vali("SELECT COUNT(*) FROM refs WHERE replace(lower(number),' ','')=?", p![num.replace(' ', "").to_lowercase()]).unwrap_or(0) > 0 {
                    continue;
                }
                n += 1.0;
                db.x("INSERT INTO refs(pos,kind,number,title,consideration) VALUES(?,'Compliance',?,?,'')", p![n, num, title]);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split() {
        assert_eq!(split_standard("IEC 62304 Medical device software").0, "IEC 62304");
        assert_eq!(split_standard("ISO 14971:2019 Medical devices - Application").1, "Medical devices - Application");
        assert_eq!(split_standard("EN ISO 10993-1:2009 Biological evaluation").0, "EN ISO 10993-1:2009");
        assert_eq!(split_standard("IEC 60601-1:2005 + A1:2012 Medical electrical equipment").0, "IEC 60601-1:2005 + A1:2012");
        assert_eq!(split_standard("Just some text").1, "");
    }
}
