//! SSI HRA command line helper: import / summary / pdf / xlsx. Created 2026-11-30 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).
use ssi_hra::{db::Db, export, importer, logic, pdf, template_export, terms};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("usage: hra-cli import <xlsx> <target.hra> | summary <file.hra> | pdf <file.hra> <out.pdf> | xlsx <file.hra> <out.xlsx> | docx <file.hra> <out.docx> | spell <file.hra>");
        std::process::exit(2);
    }
    let r = match a[1].as_str() {
        "import" => importer::import_workbook(&a[2], &a[3]).map(|(_, k, m)| println!("{k}\n{}", m.join("\n"))),
        "summary" => Db::open(&a[2], false).map(|db| {
            let d = logic::dashboard(&db);
            println!("hazards {} dropped {} lines {} controls {} unique_rc {} unique_hc {} causes {}", d.hazards_active, d.hazards_dropped, d.lines,
                     d.controls, d.unique_controls, d.unique_causes, d.causes);
            println!("pre avg {:?} post avg {:?} rr {:?} it_post {} open_checks {} overall {}", d.pre.avg, d.post.avg, d.rr.avg, d.it_post, d.open_checks, d.overall);
            println!("class_pre {:?}\nclass_post {:?}", d.class_pre, d.class_post);
        }),
        "pdf" => Db::open(&a[2], false).and_then(|db| pdf::make_pdf(&db, &a[3])),
        "template" => Db::open(&a[2], false).and_then(|db| template_export::export_template(&db, &a[3])).map(|n| println!("{n:?}")),
        "docx" => Db::open(&a[2], false).and_then(|db| ssi_hra::docx::export_docx(&db, &a[3])),
        "xlsx" => Db::open(&a[2], false).and_then(|db| export::export_xlsx(&db, &a[3])),
        "spell" => Db::open(&a[2], false).map(|db| {
            let t = std::time::Instant::now();
            let iss = terms::spelling_issues(&db);
            println!("{} issues in {:?}", iss.len(), t.elapsed());
            for i in iss.iter().take(12) { println!("  {} {} {:?} {}", i.word, i.uses, i.suggestions.iter().take(3).collect::<Vec<_>>(), i.r#where); }
            for k in ["measure", "source"] { for p in terms::similar_pairs(&db, k) { println!("  {:.2} | {} | {}", p.ratio, p.a, p.b); } }
        }),
        _ => Err("unknown command".into()),
    };
    if let Err(e) = r { eprintln!("ERROR: {e}"); std::process::exit(1); }
}
