//! SSI HRA - Hazard & Risk Analysis (Rust / Slint). Created 2026-11-30, updated 2026-12-08 16:30 (UTC+7).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).
//!
//! # The library crate `ssi_hra`
//!
//! Everything that does not draw windows lives in this library. Two programs use it:
//! * `ssi-hra` (`src/main.rs`) - the Windows desktop application with the Slint user interface, and
//! * `hra-cli` (`src/bin/hra-cli.rs`) - a small command-line tool for imports, reports and tests.
//!
//! Keeping the logic here means both programs compute exactly the same ratings, checks and reports.
//!
//! ## How the modules fit together
//! ```text
//!   .hra project file (SQLite)
//!          │
//!        db.rs  ── open, create, migrate, backup / restore, lock file
//!          │
//!      logic.rs ── risk ratings, bundles, checks, statistics, RC / HC lists   ◄── report.rs (report content tabs)
//!          │                                                                     report_defaults.rs (generated defaults)
//!   ┌──────┼───────────┬──────────────┬───────────────┐
//! pdf.rs  docx.rs   export.rs   template_export.rs   (outputs: PDF, Word, Excel, Excel template v4.8)
//!
//! importer.rs ── reads Excel HRA templates (v4.x and older layouts) into a new project file
//! terms.rs    ── autocomplete, near-duplicate finder, offline spell checker
//! help_data.rs── text of the in-app Help page
//! ```
//!
//! Rule of thumb: a change to *how risk is calculated or checked* belongs in `logic.rs`;
//! the exporters only format what `logic.rs` / `report.rs` deliver.

/// Project database: SQLite schema, default lists and scales, migrations, backups, restore and the project lock.
pub mod db;
/// Word report (.docx) in the classic HRA report layout, including native Word charts.
pub mod docx;
/// Plain Excel export (.xlsx) of all tables of a project.
pub mod export;
/// Text of the in-app Help page (chapters, steps, key/value rows).
pub mod help_data;
/// Import of Excel HRA templates (v4.x and legacy layouts) into a new project.
pub mod importer;
/// Risk logic: ratings, bundles, risk classes, checks, statistics, RC / HC lists, software rule.
pub mod logic;
/// PDF report with its own small layout engine on top of `printpdf`.
pub mod pdf;
/// Report content tabs (intended use, references, characteristics, hazard domains, essential performance, software).
pub mod report;
/// Generated default content for `report` (ISO 14971 Annex A questions, Annex C examples ...). Do not edit by hand.
pub mod report_defaults;
/// Export into the original Excel HRA template v4.8 (macros, charts and formulas are kept).
pub mod template_export;
/// Terms and spelling: autocomplete lists, near-duplicate finder, offline spell checker.
pub mod terms;
