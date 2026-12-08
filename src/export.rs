//! SSI HRA - export to Excel (.xlsx). Created 2026-11-30 (UTC+7).
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # Plain Excel export ("Export Excel" button, `hra-cli xlsx`)
//!
//! Writes the whole project into a new `.xlsx` workbook with one simple table per sheet: Info, Texts,
//! User groups, References, Characteristics, Hazard domains, Essential performance, Software, Hazards,
//! Analysis (one row per hazard cause x control), RC, HC and Actions.
//!
//! This export is meant for filtering, sorting and further processing in Excel - every sheet has a bold
//! header row, frozen first row and an autofilter. It is *not* the formatted Excel template v4.8; that one is
//! written by `template_export.rs`. All numbers (RPN, risk class, IDs) come from `logic.rs`, so the export
//! always shows exactly what the app shows.
use crate::db::{risk_colors, Db};
use crate::logic::{self, opt};
use crate::p;
use rust_xlsxwriter::{Color, Format, FormatAlign, Workbook, Worksheet};

/// One cell value to write: `S` = text, `N` = number, `E` = empty (the cell is left untouched).
/// Numbers are written as real Excel numbers so that sorting and formulas work.
#[derive(Clone)]
pub enum C {
    S(String),
    N(f64),
    E,
}

/// Text cell; an empty string becomes an empty cell.
fn cs(s: impl Into<String>) -> C {
    let s = s.into();
    if s.is_empty() { C::E } else { C::S(s) }
}
/// Number cell from an optional integer; None becomes an empty cell.
fn ci(v: Option<i64>) -> C {
    v.map(|x| C::N(x as f64)).unwrap_or(C::E)
}

/// "#RRGGBB" -> Excel colour (white if the text is not a valid hex colour).
fn hex(c: &str) -> Color {
    Color::RGB(u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0xFFFFFF))
}

/// Adds one worksheet: `title` = sheet name, `headers` = first row, `rows` = data, `widths` = column widths
/// (Excel character units), `risk_cols` = column numbers whose text is a risk class code (IT / ALARP / AFAP / BA)
/// and gets the matching background colour.
fn sheet(wb: &mut Workbook, title: &str, headers: &[&str], rows: &[Vec<C>], widths: &[f64], risk_cols: &[u16]) -> Result<(), String> {
    // Short error converter: xlsx error -> message text (used with `?`).
    let e = |x: rust_xlsxwriter::XlsxError| x.to_string();
    let ws: &mut Worksheet = wb.add_worksheet();
    ws.set_name(title).map_err(e)?;
    // Header format: bold white text on dark blue-grey, wrapped, vertically centred.
    let hf = Format::new().set_bold().set_font_color(Color::White).set_background_color(hex("#37474F")).set_text_wrap()
        .set_align(FormatAlign::VerticalCenter);
    for (i, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, i as u16, *h, &hf).map_err(e)?;
    }
    // Data starts in Excel row 1 (row 0 is the header). Risk class cells get their colour, other text is plain.
    for (r, row) in rows.iter().enumerate() {
        for (c, v) in row.iter().enumerate() {
            let (rr, cc) = (r as u32 + 1, c as u16);
            match v {
                C::S(s) => {
                    if risk_cols.contains(&cc) {
                        if let Some((bg, _)) = risk_colors(s) {
                            ws.write_string_with_format(rr, cc, s, &Format::new().set_background_color(hex(bg))).map_err(e)?;
                            continue;
                        }
                    }
                    ws.write_string(rr, cc, s).map_err(e)?;
                }
                C::N(n) => {
                    ws.write_number(rr, cc, *n).map_err(e)?;
                }
                C::E => {}
            }
        }
    }
    // Column widths, frozen header row and an autofilter over the whole table.
    for (i, w) in widths.iter().enumerate() {
        ws.set_column_width(i as u16, *w).map_err(e)?;
    }
    ws.set_freeze_panes(1, 0).map_err(e)?;
    if !headers.is_empty() {
        ws.autofilter(0, 0, rows.len() as u32, headers.len() as u16 - 1).map_err(e)?;
    }
    Ok(())
}

/// Writes the complete project to `path` (an existing file is overwritten).
pub fn export_xlsx(db: &Db, path: &str) -> Result<(), String> {
    let e = |x: rust_xlsxwriter::XlsxError| x.to_string();
    let mut wb = Workbook::new();
    {
        // Sheet "Info": export time, the project header fields, active risk profile and regulatory basis.
        let ws = wb.add_worksheet();
        ws.set_name("Info").map_err(e)?;
        ws.write_string(0, 0, "Hazard and Risk Analysis - export").map_err(e)?;
        ws.write_string(0, 1, chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()).map_err(e)?;
        let mut r = 1;
        for k in ["project", "device", "customer", "doc_no", "revision", "date", "prepared", "approved", "standard"] {
            ws.write_string(r, 0, k).map_err(e)?;
            ws.write_string(r, 1, db.meta(k)).map_err(e)?;
            r += 1;
        }
        ws.write_string(r, 0, "risk profile").map_err(e)?;
        ws.write_string(r, 1, logic::active_profile(db).map(|p| p.s("name")).unwrap_or_default()).map_err(e)?;
        ws.write_string(r + 1, 0, "regulatory basis").map_err(e)?;
        ws.write_string(r + 1, 1, logic::basis_label(&logic::basis(db))).map_err(e)?;
        ws.set_column_width(0, 18).map_err(e)?;
        ws.set_column_width(1, 60).map_err(e)?;
    }
    // ---- report content (Project tabs)
    // Helper: run a query and turn each row into text cells of the given columns (in this order).
    let tab = |sql: &str, keys: &[&str]| -> Vec<Vec<C>> {
        db.q(sql, p![]).iter().map(|r| keys.iter().map(|k| cs(r.s(k))).collect()).collect()
    };
    // Sheet "Texts": all free-text sections of the Project tabs (tab, section, text).
    let texts: Vec<Vec<C>> = crate::report::shown_sections().iter().map(|sec| vec![cs(crate::report::group_of(sec)), cs(*sec),
        cs(db.vals("SELECT text FROM scope WHERE section=?", p![*sec]))]).collect();
    sheet(&mut wb, "Texts", &["Tab", "Section", "Text"], &texts, &[14., 28., 100.], &[])?;
    sheet(&mut wb, "User groups", &["User group", "Role / tasks", "Age", "Education", "Experience", "Training", "Limitations / special needs"],
          &tab("SELECT * FROM user_groups ORDER BY pos, id", &["grp", "role", "age", "education", "experience", "training", "limitations"]),
          &[20., 32., 8., 20., 20., 20., 30.], &[])?;
    sheet(&mut wb, "References", &["Type", "Number", "Title", "Consideration"],
          &tab("SELECT * FROM refs ORDER BY CASE kind WHEN 'Methodology' THEN 0 ELSE 1 END, pos, id", &["kind", "number", "title", "consideration"]),
          &[13., 28., 60., 50.], &[])?;
    sheet(&mut wb, "Characteristics", &["No.", "Characteristic", "Question", "Answer / rationale", "Relevant"],
          &tab("SELECT * FROM characteristics ORDER BY pos, id", &["num", "topic", "question", "answer", "relevant"]), &[5., 30., 50., 60., 9.], &[])?;
    sheet(&mut wb, "Hazard domains", &["Source", "Category", "Hazard / initiating event", "Status", "Rationale / reference"],
          &tab("SELECT * FROM hazard_examples ORDER BY pos, id", &["source", "category", "item", "status", "note"]), &[26., 30., 50., 14., 40.], &[])?;
    // Essential performance gets running IDs EP-1, EP-2 ... in front (the IDs are not stored, they follow the order).
    let mut ep = tab("SELECT * FROM ess_perf ORDER BY pos, id", &["function", "criteria", "alarm", "ref"]);
    for (i, r) in ep.iter_mut().enumerate() { r.insert(0, C::S(format!("EP-{}", i + 1))); }
    sheet(&mut wb, "Essential performance", &["ID", "Essential performance", "Pass / fail criterion", "Alarm", "Risk control / reference"], &ep,
          &[7., 40., 50., 8., 30.], &[])?;
    sheet(&mut wb, "Software", &["Software system", "Resides on", "Version", "Written in", "SOUP / OTS", "IEC 62304 class", "Highest risk / rationale"],
          &tab("SELECT * FROM software ORDER BY pos, id", &["name", "resides", "version", "language", "soup", "sclass", "rationale"]),
          &[28., 22., 9., 12., 20., 10., 45.], &[])?;
    // Sheet "Hazards": one row per hazard with ID H-n (by position), severity name and number, and the
    // statistics of its risk lines (number of causes / controls, highest RPN before / after, worst residual risk).
    // Hazards without risk lines get empty statistic cells instead of zeros. Column 14 (residual risk) is coloured.
    let sev = logic::severity(db);
    let st = logic::hazard_stats(db);
    let hz: Vec<Vec<C>> = logic::hazard_rows(db).iter().enumerate().map(|(i, h)| {
        let s = st.get(&h.id()).cloned().unwrap_or_default();
        let has = st.contains_key(&h.id());
        vec![C::S(format!("H-{}", i + 1)), cs(h.s("status")), cs(h.s("domain")), cs(h.s("situation")), cs(h.s("description")), cs(h.s("harm")),
             cs(h.s("latency")), cs(h.i("severity").and_then(|x| sev.get(&x).cloned()).unwrap_or_default()), ci(h.i("severity")), cs(h.s("rationale")),
             if has { C::N(s.causes as f64) } else { C::E }, if has { C::N(s.controls as f64) } else { C::E }, ci(s.max_pre), ci(s.max_post), cs(s.worst)]
    }).collect();
    sheet(&mut wb, "Hazards", &["ID", "Status", "Domain", "Hazardous situation", "Description", "Harm", "Latency", "Severity", "S", "Rationale",
                                "# Causes", "# Controls", "Max RPN pre", "Max RPN post", "Residual risk"],
          &hz, &[7., 9., 18., 30., 40., 28., 12., 18., 4., 30., 8., 8., 8., 8., 10.], &[14])?;
    // Sheet "Analysis": the flat analysis table - one row per control measure (or per cause without controls),
    // with the hazard columns repeated. Columns 9 and 18 (risk before / after) are coloured. `Check` = open check text.
    let flat: Vec<Vec<C>> = logic::flat_rows(db, false).iter().map(|r| vec![
        cs(&r.hid), cs(&r.situation), cs(&r.severity), ci(r.s), cs(&r.cause), cs(&r.source), cs(&r.pre_lik), ci(r.pre_l), ci(r.pre_rpn), cs(&r.pre_risk),
        cs(&r.observable), cs(&r.originator), cs(&r.ms), cs(&r.measure), cs(&r.nh), cs(&r.post_lik_label()), ci(r.post_l), ci(r.post_rpn), cs(&r.post_risk),
        ci(r.rr), cs(&r.rb), cs(&r.alarm), cs(&r.alloc), cs(&r.requirement), cs(&r.verification), cs(&r.check)]).collect();
    sheet(&mut wb, "Analysis", &["Hazard ID", "Hazardous situation", "Severity", "S", "Hazard cause", "Technical source", "Likelihood pre", "L pre",
                                 "RPN pre", "Risk pre", "Observable", "Originator", "MS", "Risk control measure", "NH?", "Likelihood post", "L post",
                                 "RPN post", "Risk post", "RR", "R/B", "Alarm", "Allocation", "Requirement / comment", "Verification", "Check"],
          &flat, &[7., 26., 16., 4., 24., 24., 15., 5., 6., 7., 6., 10., 5., 36., 5., 15., 5., 6., 7., 5., 5., 6., 7., 30., 18., 30.], &[9, 18])?;
    // Sheets "RC" and "HC": the unique risk control measures and hazard causes with their IDs and use counts.
    let rc: Vec<Vec<C>> = logic::rc_list(db).into_iter().map(|r| vec![cs(r.id), cs(r.measure), C::N(r.uses as f64), cs(r.first), cs(r.ms), cs(r.alloc),
                                                                       cs(r.verification)]).collect();
    sheet(&mut wb, "RC", &["RC ID", "Risk control measure", "# Uses", "First hazard", "MS", "Allocation", "Verification"], &rc,
          &[8., 50., 8., 10., 6., 10., 24.], &[])?;
    let hc: Vec<Vec<C>> = logic::hc_list(db).into_iter().map(|r| vec![cs(r.id), cs(r.cause), C::N(r.hazards as f64), cs(r.first)]).collect();
    sheet(&mut wb, "HC", &["HC ID", "Hazard cause", "# Hazards", "First hazard"], &hc, &[8., 50., 10., 10.], &[])?;
    // Sheet "Actions": action items with running IDs A-1, A-2 ...
    let ac: Vec<Vec<C>> = db.q("SELECT * FROM actions ORDER BY pos, id", p![]).iter().enumerate().map(|(i, a)| {
        let mut v = vec![C::S(format!("A-{}", i + 1))];
        v.extend(["raised", "ref", "action", "owner", "due", "status", "closed", "notes"].iter().map(|k| cs(a.s(k))));
        v
    }).collect();
    sheet(&mut wb, "Actions", &["ID", "Raised", "Ref", "Action", "Owner", "Due", "Status", "Closed", "Notes"], &ac,
          &[6., 11., 12., 50., 14., 11., 11., 11., 30.], &[])?;
    // (Keeps the `opt` import in use; it has no effect.)
    let _ = opt(None);
    wb.save(path).map_err(e)?;
    Ok(())
}
