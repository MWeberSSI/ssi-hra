//! SSI HRA - report content: intended use, user groups, references, safe state, characteristics (ISO 14971 Annex A),
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! hazard domains (ISO 14971 Annex C), essential performance, software systems. Created 2026-12-01 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # Report content of the Project page (since 2.2)
//!
//! Besides the analysis itself an HRA document needs descriptive chapters. They are stored in extra tables
//! (`SCHEMA`) and in additional sections of the `scope` table:
//!
//! * `user_groups` - who uses the device (role, age, education, experience, training, limitations)
//! * `refs` - referenced standards; kind "Methodology" (how the analysis is done) or "Compliance"
//! * `characteristics` - the ISO 14971 Annex A / ISO/TR 24971 questions with answer and "relevant" flag
//! * `hazard_examples` - checklist of example hazards (ISO 14971 Annex C ...) with status Applicable / Not applicable / Added
//! * `ess_perf` - essential performance (IEC 60601-1) with pass/fail criterion and alarm
//! * `software` - software systems with IEC 62304 safety class
//!
//! The default rows (questions, hazard examples, references, hints) are generated data in `report_defaults.rs`
//! and re-exported from here. `migrate` creates the tables and fills the defaults once per project file.
use crate::db::Db;
use crate::p;
pub use crate::report_defaults::*;

/// Tables of the report content (all `IF NOT EXISTS`, so running it again is harmless).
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

/// Pick list values for the References table (column `kind`).
pub const REF_KINDS: [&str; 2] = ["Methodology", "Compliance"];
/// Pick list values for the Characteristics table (column `relevant`).
pub const RELEVANT: [&str; 3] = ["Yes", "No", "n/a"];
/// Pick list values for the Hazard domains table (column `status`).
pub const EX_STATUS: [&str; 3] = ["Applicable", "Not applicable", "Added"];
/// IEC 62304 software safety classes A / B / C (Software table).
pub const SW_CLASS: [&str; 3] = ["A", "B", "C"];

/// Help text shown below a text section on the Project page (default: "One item per line").
pub fn hint(section: &str) -> &'static str {
    SECTION_HINTS.iter().find(|(k, _)| *k == section).map(|x| x.1).unwrap_or("One item per line")
}

/// all text sections shown in the Project tabs, in display order
pub fn shown_sections() -> Vec<&'static str> {
    GROUPS.iter().flat_map(|(_, s)| s.iter().copied()).collect()
}

/// Name of the Project tab a text section belongs to ("" if none).
pub fn group_of(section: &str) -> &'static str {
    GROUPS.iter().find(|(_, s)| s.contains(&section)).map(|x| x.0).unwrap_or("")
}

/// "IEC 60601-1:2005 + A1:2012 Medical electrical equipment" -> ("IEC 60601-1:2005 + A1:2012", "Medical electrical equipment")
///
/// How it works: the line is split into words. Leading words belong to the *number* as long as they contain a digit
/// ("14971:2019"), are an all-capitals code before the first digit ("EN", "ISO", "IEC") or are a "+" followed by an
/// amendment ("+ A1:2012"). The rest is the *title*; a leading "-", "–" or ":" is dropped. Without any digit, or
/// without a title, the whole line is returned as the number.
pub fn split_standard(line: &str) -> (String, String) {
    let toks: Vec<&str> = line.split_whitespace().collect();
    // digit(t): word contains a digit.  code(t): word has letters and all letters are capitals.
    let digit = |t: &str| t.chars().any(|c| c.is_ascii_digit());
    let code = |t: &str| t.chars().any(|c| c.is_alphabetic()) && t.chars().all(|c| !c.is_alphabetic() || c.is_uppercase());
    // n = number of words that belong to the number; seen = a word with a digit was found.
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

/// Fills the Characteristics and Hazard domains tables with the default rows - only if the table is still empty.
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
///
/// Returns true if the defaults were added now, false if the file already had them (meta key `report_v1`).
/// Steps: add the new scope sections with their default text, fill the default tables, then build the References
/// table - the old free-text "Applicable standards" list of files from 1.x/2.1 is converted line by line into
/// Compliance rows (lines that duplicate a Methodology standard are skipped) and the old text is cleared.
pub fn migrate(db: &Db) -> bool {
    // Always make sure the tables exist (cheap), then stop if the defaults were already filled once.
    let _ = db.con.execute_batch(SCHEMA);
    if !db.meta("report_v1").is_empty() {
        return false;
    }
    db.begin();
    // New text sections are appended after the existing ones.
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
        // Compare standard numbers without spaces and case ("ISO 14971:2019" == "iso14971:2019").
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
/// The References table as "number title" lines, followed by any remaining old free-text lines.
pub fn standards_lines(db: &Db) -> Vec<String> {
    let mut v: Vec<String> = db.q("SELECT * FROM refs ORDER BY pos, id", p![]).iter()
        .map(|r| [r.s("number"), r.s("title")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" "))
        .filter(|x| !x.is_empty()).collect();
    let old = db.vals("SELECT text FROM scope WHERE section='Applicable standards'", p![]);
    v.extend(old.lines().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()));
    v
}

/// user groups as single lines (table + free text)
/// Each user group as "group - role; training" (the extra part only if filled), then any free-text lines.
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
/// Only "Applicable standards" is handled: the template's list replaces the default (empty-consideration)
/// Compliance rows; lines with several standards separated by "; " are split; numbers already present are skipped.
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
/// Unit tests of `split_standard` (run with `cargo test`).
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
