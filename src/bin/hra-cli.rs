//! SSI HRA command line helper: import / summary / pdf / docx / xlsx / template / spell.
//! Created 2026-11-30, updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).
//!
//! # hra-cli - the command-line tool of SSI HRA
//!
//! A second, tiny program next to the desktop app. It uses the same library (`ssi_hra`) and is meant for
//! automation, tests and quick checks - for example to make the demo reports in VS Code (task "Demo reports")
//! or to compare an import with the original Excel file. Usage (from the repository folder):
//!
//! ```text
//! cargo run --bin hra-cli -- import   <workbook.xlsx|.xlsm> <new.hra>   # read an Excel HRA template into a new project
//! cargo run --bin hra-cli -- summary  <file.hra>                        # print the key figures of the Dashboard
//! cargo run --bin hra-cli -- pdf      <file.hra> <out.pdf>              # PDF report (same as "Create PDF")
//! cargo run --bin hra-cli -- docx     <file.hra> <out.docx>             # Word report (same as "Word report")
//! cargo run --bin hra-cli -- xlsx     <file.hra> <out.xlsx>             # plain Excel export
//! cargo run --bin hra-cli -- template <file.hra> <out.xlsm>             # export into the Excel template v4.8
//! cargo run --bin hra-cli -- spell    <file.hra>                        # spelling issues and near-duplicates
//! ```
//!
//! Exit codes: 0 = success, 1 = the command failed (message after "ERROR:"), 2 = wrong usage.
use ssi_hra::{db::Db, export, importer, logic, pdf, template_export, terms};

/// Reads the command line, runs one command and turns an error into exit code 1.
fn main() {
    // a[0] = program name, a[1] = command, a[2] = input file, a[3] = output file (if the command writes one).
    let a: Vec<String> = std::env::args().collect();
    // Every command needs at least a command name and one file - otherwise show the usage text and stop.
    if a.len() < 3 {
        eprintln!("usage: hra-cli import <xlsx> <target.hra> | summary <file.hra> | pdf <file.hra> <out.pdf> | xlsx <file.hra> <out.xlsx> | docx <file.hra> <out.docx> | spell <file.hra>");
        std::process::exit(2);
    }
    // Each command returns Result<(), String>: Ok when it worked, Err(message) when not.
    // Db::open(path, false) opens an existing project (false = do not create a new file).
    let r = match a[1].as_str() {
        // Import: returns (database, detected layout, messages); print the layout and the messages.
        "import" => importer::import_workbook(&a[2], &a[3]).map(|(_, k, m)| println!("{k}\n{}", m.join("\n"))),
        // Summary: the same figures the Dashboard shows - handy to compare two versions of a project.
        "summary" => Db::open(&a[2], false).map(|db| {
            let d = logic::dashboard(&db);
            println!("hazards {} dropped {} lines {} controls {} unique_rc {} unique_hc {} causes {}", d.hazards_active, d.hazards_dropped, d.lines,
                     d.controls, d.unique_controls, d.unique_causes, d.causes);
            println!("pre avg {:?} post avg {:?} rr {:?} it_post {} open_checks {} overall {}", d.pre.avg, d.post.avg, d.rr.avg, d.it_post, d.open_checks, d.overall);
            println!("class_pre {:?}\nclass_post {:?}", d.class_pre, d.class_post);
        }),
        // The report commands simply call the exporter of the library with input and output path.
        "pdf" => Db::open(&a[2], false).and_then(|db| pdf::make_pdf(&db, &a[3])),
        "template" => Db::open(&a[2], false).and_then(|db| template_export::export_template(&db, &a[3])).map(|n| println!("{n:?}")),
        "docx" => Db::open(&a[2], false).and_then(|db| ssi_hra::docx::export_docx(&db, &a[3])),
        "xlsx" => Db::open(&a[2], false).and_then(|db| export::export_xlsx(&db, &a[3])),
        // Spelling: unknown words (first 12 with suggestions) and near-duplicate measures / technical sources.
        "spell" => Db::open(&a[2], false).map(|db| {
            let t = std::time::Instant::now();
            let iss = terms::spelling_issues(&db);
            println!("{} issues in {:?}", iss.len(), t.elapsed());
            for i in iss.iter().take(12) { println!("  {} {} {:?} {}", i.word, i.uses, i.suggestions.iter().take(3).collect::<Vec<_>>(), i.r#where); }
            for k in ["measure", "source"] { for p in terms::similar_pairs(&db, k) { println!("  {:.2} | {} | {}", p.ratio, p.a, p.b); } }
        }),
        // Any other word is not a command.
        _ => Err("unknown command".into()),
    };
    // Report a failure on the error output and end with exit code 1 (scripts can test it).
    if let Err(e) = r { eprintln!("ERROR: {e}"); std::process::exit(1); }
}
