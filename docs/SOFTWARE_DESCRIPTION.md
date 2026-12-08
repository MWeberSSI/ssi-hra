# SSI HRA - Software Description

**Version described:** 2.4.0 (2026-12-03) - Rust edition
**Document updated:** 2026-12-08 19:30 (UTC+7)
**Owner:** System Safety, Inc. - MIT License - repository <https://github.com/MWeberSSI/ssi-hra>

This document explains how SSI HRA is built so that a developer can find their way around the code, change it safely
and keep it running. It complements the user guide (`docs/SSI_HRA_User_Guide.pdf`, how to *use* the program) and
the detailed comments in every source file (how each function works).

---

## Contents

1. [Purpose and scope](#1-purpose-and-scope)
2. [System overview](#2-system-overview)
3. [Source tree](#3-source-tree)
4. [Architecture](#4-architecture)
5. [Module reference](#5-module-reference)
6. [Data model (the .hra file)](#6-data-model-the-hra-file)
7. [Risk logic and rules](#7-risk-logic-and-rules)
8. [Call structure - main sequences](#8-call-structure---main-sequences)
9. [User interface (Slint)](#9-user-interface-slint)
10. [Input / output formats](#10-input--output-formats)
11. [Dependencies](#11-dependencies)
12. [Build, test, release](#12-build-test-release)
13. [Runtime environment and files on disk](#13-runtime-environment-and-files-on-disk)
14. [Error handling, safety nets, concurrency](#14-error-handling-safety-nets-concurrency)
15. [Maintenance guide - how to make common changes](#15-maintenance-guide---how-to-make-common-changes)
16. [Known limitations and technical debt](#16-known-limitations-and-technical-debt)
17. [Glossary](#17-glossary)

---

## 1. Purpose and scope

SSI HRA is a Windows desktop program for the **hazard and risk analysis (HRA)** of medical devices according to
ISO 14971:2019, ISO/TR 24971:2020 and the EU MDR. The user records hazards, their causes and technical sources, rates
severity and likelihood before and after risk control, lists the risk control measures, and produces the results:

* a **PDF results package** and a **Word report** (`.docx`, the full HRA document with chapters),
* a filled copy of the **Excel HRA template v4.8** (`.xlsm`) and a plain **Excel export** (`.xlsx`),
* dashboards, checks (open points), risk charts, an action list.

It can also **import** existing Excel analyses (template v4.x and two legacy spreadsheet layouts).

A project is **one file** with the extension `.hra` (an SQLite database). Every edit is saved immediately; there is no
"Save" button.

---

## 2. System overview

```mermaid
flowchart LR
    U([User]) -->|mouse / keyboard| GUI["ssi-hra.exe<br/>(GUI, Slint)"]
    CLI["hra-cli<br/>(command line)"]
    GUI --> LIB
    CLI --> LIB
    subgraph LIB["library crate ssi_hra"]
        direction TB
        DB[db] --- LOGIC[logic] --- REP[report]
        OUT["pdf / docx / export /<br/>template_export"]
        IMP[importer]
        TERMS[terms]
    end
    LIB <-->|SQLite| HRA[(project.hra)]
    LIB -->|writes| FILES["PDF, DOCX,<br/>XLSX, XLSM"]
    XL["Excel HRA<br/>(.xlsm/.xlsx)"] -->|import| LIB
    LIB -->|backups| BK[(Backups/*.hra)]
    LIB -->|lock| LK[project.hra.lock]
```

* **One library, two programs.** All functionality is in the library crate `ssi_hra` (`src/lib.rs`). The GUI
  (`src/main.rs` + `src/grids.rs` + `ui/*.slint`) and the command-line tool (`src/bin/hra-cli.rs`) are thin front
  ends on top of it.
* **No server, no network.** Everything runs locally. The `.hra` file may live in a OneDrive folder; a lock file
  warns when two PCs open it at the same time.
* **Self-contained executable.** Fonts, logos, the Excel template, the spelling word list, the license texts and the
  help text are compiled into the `.exe` (`include_bytes!` / `include_str!`). SQLite is compiled in (`bundled`).

---

## 3. Source tree

```text
ssi-hra/
├─ Cargo.toml              package, dependencies, release profile
├─ build.rs                build script: compiles ui/app.slint, embeds the Windows icon
├─ build.ps1               release exe + Inno Setup installer (Windows)
├─ installer.iss           Inno Setup script (per-user install, .hra file association)
├─ src/
│  ├─ lib.rs               library root - declares the modules, architecture overview
│  ├─ main.rs              GUI program: start-up, App state, page logic, callbacks      (1855 lines)
│  ├─ grids.rs             GUI table engine (all editable tables)                        (968)
│  ├─ bin/hra-cli.rs       command-line tool                                             (64)
│  ├─ db.rs                SQLite file: schema, defaults, migrations, backup, lock       (713)
│  ├─ logic.rs             risk logic, checks, statistics, numbering                     (881)
│  ├─ report.rs            report-content tables (users, references, Annex A/C, ...)     (219)
│  ├─ report_defaults.rs   GENERATED default report content                              (108)
│  ├─ pdf.rs               PDF results package (own layout engine on printpdf)           (794)
│  ├─ docx.rs              Word report (writes Office Open XML directly)                 (1229)
│  ├─ export.rs            plain Excel export (rust_xlsxwriter)                          (185)
│  ├─ template_export.rs   fills the Excel template v4.8 (edits the .xlsm XML)           (453)
│  ├─ importer.rs          Excel import (calamine)                                       (641)
│  ├─ terms.rs             autocomplete, near-duplicates, spell check                    (483)
│  └─ help_data.rs         text of the in-app Help page                                  (152)
├─ ui/
│  ├─ app.slint            main window, global S, all pages                              (1080)
│  ├─ common.slint         theme, shared structs, global Bridge, DataGrid, TreeList, ... (460)
│  └─ charts.slint         bubble chart, RR chart, matrix widgets                        (145)
├─ assets/                 app.ico/.png, SSI logos, DejaVu fonts, HRA_Template_v4.8.xlsm,
│                          en.json.gz (word frequencies), LICENSE.txt
├─ demo/Demo_Infusion_Pump.hra   the only project for tests, examples, screenshots
├─ tools/                  release.ps1, dev-setup.ps1, gen_report_defaults.py, report_data.py
├─ docs/                   GitHub Pages site (index.md), user guide + quick reference PDFs,
│  └─ src/                 their Python/reportlab generators, screenshots, shots_linux.sh
├─ .vscode/, ssi-hra.code-workspace   VS Code tasks, debug configs, settings, extensions
├─ CLAUDE.md               instructions for the AI assistant (conventions, gotchas)
└─ README.md, LICENSE, THIRD_PARTY_NOTICES.txt
```

Not in git (`.gitignore`): `target/` (build output), `output/` (installers), `*.log`, `*.hra.lock`, `/SSI HRA/`.

---

## 4. Architecture

### 4.1 Layers

```mermaid
flowchart TB
    subgraph L4["Presentation (binary ssi-hra only)"]
        SL["ui/app.slint, common.slint, charts.slint<br/>(compiled to Rust by build.rs)"]
        MAIN["main.rs<br/>App state, pages, callbacks"]
        GR["grids.rs<br/>table engine"]
    end
    subgraph L3["Input / Output"]
        PDF[pdf.rs] 
        DOCX[docx.rs]
        EXP[export.rs]
        TPL[template_export.rs]
        IMP[importer.rs]
    end
    subgraph L2["Domain"]
        LOGIC[logic.rs]
        REP["report.rs<br/>+ report_defaults.rs"]
        TERMS[terms.rs]
        HELP[help_data.rs]
    end
    subgraph L1["Persistence"]
        DB[db.rs]
    end
    SL <--> MAIN
    MAIN --> GR
    MAIN --> L3
    MAIN --> L2
    GR --> L2
    L3 --> LOGIC
    L3 --> REP
    LOGIC --> DB
    REP --> DB
    TERMS --> DB
    IMP --> DB
    DB -.->|"open() calls report::migrate"| REP
```

Rules that keep the code maintainable:

| Rule | Why |
|---|---|
| **All calculations live in `logic.rs`.** Exporters and UI only *display* `logic::Line`, `logic::Flat`, `logic::Dash` ... | PDF, Word, Excel and screen always show the same numbers. A rule change is made once. |
| **Only `db.rs` (and short SQL in the callers) touches SQLite.** Values travel as `db::V` / `db::Row`. | No SQLite types leak into the rest of the code. |
| **The library has no UI code** (no Slint, no dialogs). | The CLI and tests can use everything without a window. |
| **`report_defaults.rs` is generated.** | The large default texts are maintained as Python data (`tools/report_data.py`). |

### 4.2 Module dependency graph

Arrows mean "uses". Numbers are the count of qualified calls found in the code (e.g. `main.rs` calls `logic::` 57 times).

```mermaid
flowchart LR
    main[main.rs] -->|57| logic
    main -->|23| grids[grids.rs]
    main -->|20| terms
    main -->|9| db
    main -->|5| report
    main --> pdf & docx & export & template_export & importer & help_data
    grids -->|21| logic
    grids -->|3| report
    grids -->|2| terms
    cli[hra-cli.rs] --> db & logic & pdf & docx & export & template_export & importer & terms
    docx -->|28| logic
    pdf -->|18| logic
    export -->|9| logic
    template_export -->|7| logic
    importer -->|5| logic
    docx & pdf & export & template_export & importer --> report
    logic --> db
    report --> db
    terms --> db
    report --> report_defaults
    db -->|migrate| report
```

There is one intentional cycle: `db::Db::open` calls `report::migrate`, and `report` uses `db::Db`. Both are in the
same crate, so Rust allows it; it keeps "opening a file always brings it up to date" in one place.

### 4.3 Runtime structure of the GUI

```mermaid
flowchart LR
    subgraph Slint["Slint runtime (event loop)"]
        W[AppWindow]
        S["global S<br/>(properties + 83 callbacks)"]
        B["global Bridge<br/>(6 table callbacks)"]
    end
    subgraph Rust["Rust side"]
        CTX["Ctx = Rc&lt;RefCell&lt;App&gt;&gt;"]
        APP["App<br/>db, lock, cfg, grids, selection, ..."]
        GS["GridState per table id"]
    end
    W --- S & B
    S -- "callbacks (wire)" --> CTX
    B -- "callbacks (wire_grids)" --> CTX
    CTX --> APP --> GS
    APP -- "set_... properties" --> S
```

* The GUI is **single-threaded**. Long operations (PDF, Word export) run on the UI thread; the status line shows
  "Creating ..." meanwhile.
* All state is in one `App` value shared by all callbacks as `Ctx = Rc<RefCell<App>>`.
* **Borrow rule:** a callback must not hold `ctx.borrow_mut()` while a message box or file dialog is open, because
  those run a nested event loop and another callback could try to borrow again (panic). Typical pattern:

```rust
let path = { let a = c.borrow(); a.db().path.clone() };   // borrow, copy what is needed, release
if ask("Really ...?") {                                    // dialog without borrow
    let mut a = c.borrow_mut();                            // borrow again to change state
    ...
}
```

---

## 5. Module reference

For every module: responsibility, main public items, and who calls it. Line-level details are in the source comments.

### 5.1 `db.rs` - persistence

| Item | Purpose |
|---|---|
| `SCHEMA`, `SCHEMA_VERSION` | `CREATE TABLE IF NOT EXISTS` for all core tables (section 6). |
| `SCOPE_SECTIONS`, `META_FIELDS`, `LIST_NAMES`, `list_defaults()` | Fixed scope sections, project header fields, the 9 pick lists and their defaults. |
| `SEVERITY`, `LIKELIHOOD`, `RISK_CLASSES`, `PROFILES`, `risk_colors()` | Default scales, risk classes, ready-made risk matrices, class colours. |
| `enum V` (N / I / F / S) | Dynamic SQLite value; `s()`, `i()`, `f()` convert on demand. Macro `p![...]` builds parameter lists. |
| `struct Row` | One result row: column name -> `V`; `row.s("col")`, `row.i("col")`, `row.id()`. |
| `struct Db { con, path }` | Connection wrapper. `open(path, create)`, `q` (rows), `q1` (first row), `val/vali/vals` (single value), `x` (execute), `xn` (execute, return changes), `meta/set_meta`, `log`, `begin/commit`, `migrate`, `save_copy`. |
| `backup()`, `backup_tagged()`, `list_backups()`, `backup_folder()`, `copy_db()`, `is_project()` | Automatic / manual backups and restore support (SQLite online-backup API). |
| `struct Lock` | Advisory lock file `<project>.hra.lock` (`holder`, `acquire`, `release`; a lock older than `STALE_HOURS` = 12 h is ignored). |

`Db::open` sequence: check file exists (unless creating) -> open with `foreign_keys=ON`, `journal_mode=DELETE`
-> `init_new` (new file) -> `check` (is it an HRA file, add missing tables) -> column migration (`post_s`, 2.4)
-> `report::migrate`.

### 5.2 `logic.rs` - domain logic

| Group | Items |
|---|---|
| Lists and scales | `list_items`, `list_choices`, `list_names`, `severity`, `likelihood`, `severity_choices`, `likelihood_choices` |
| Risk matrix | `active_profile`, `BASIS`, `basis`, `basis_label`, `classes`, `effective` (EU rule), `matrix`, `risk_class`, `CLASS_ORDER` |
| Hazards | `hazard_rows`, `hazard_numbers` (H-n by position), `hid`, `situation_exists`, `add_hazard`, `delete_hazard`, `normalize_pos`, `hazard_stats` -> `HazardStat` |
| Risk lines | `lines` -> `Vec<Line>` (all calculated values), `line_checks`, `max_likelihood`, `is_software`, `apply_software_rule`, `add_line`, `move_row`, `sort_analysis` |
| Controls | `controls`, `control_checks`, `add_control` |
| Tables for outputs | `flat_rows` -> `Vec<Flat>` (one row per control, classic layout), `rc_list` -> `Rc`, `hc_list` -> `Hc` |
| Statistics | `stats` -> `Stats`, `dashboard` -> `Dash`, `matrix_counts`, `rr_distribution` |
| Checks | `all_checks` -> `Vec<Check>` |
| Report helpers | `doc_info`, `profile_label`, `opt`, `overdue` |

Internal call structure (most important paths):

```mermaid
flowchart LR
    dashboard --> lines & hazard_rows & all_checks & rc_list & hc_list & stats & matrix & classes
    flat_rows --> lines & controls & control_checks & matrix & severity & likelihood
    hazard_stats --> lines & matrix
    all_checks --> lines & controls & control_checks & hazard_rows
    matrix_counts --> lines
    rr_distribution --> lines
    lines --> matrix & risk_class & line_checks & hazard_numbers & is_software & max_likelihood
    matrix --> active_profile & basis & effective
    add_hazard --> situation_exists & normalize_pos & renumber_refs
    delete_hazard --> hazard_numbers & normalize_pos
    apply_software_rule --> is_software & max_likelihood
```

`lines()` is the central function: one SQL query joins risk lines with their hazard and control counts, then
computes RPN, risk class, RR and checks for every line. Almost every view is built from it.

### 5.3 `report.rs` + `report_defaults.rs` - report content

Tables for the descriptive chapters (user groups, references, Annex A characteristics, Annex C hazard examples,
essential performance, software) - see section 6.2. `migrate(db)` creates them and fills defaults once (meta key
`report_v1`), converting the old free-text standards list into the References table. Helpers: `GROUPS` (which text
sections are on which Project tab), `hint`, `shown_sections`, `group_of`, `split_standard`, `standards_lines`,
`user_group_lines`, `import_lines`. Pick-list constants: `REF_KINDS`, `RELEVANT`, `EX_STATUS`, `SW_CLASS`.

`report_defaults.rs` (generated, **do not edit**): `CHARACTERISTICS`, `HAZARD_EXAMPLES`, `DEFAULT_REFS`, `GROUPS`,
`NEW_SECTIONS`, `SECTION_HINTS`, `DEFAULT_TEXT`.

### 5.4 Output modules

| Module | Entry point | Technique |
|---|---|---|
| `pdf.rs` | `make_pdf(db, path)` | `printpdf 0.7` draws text/lines/shapes; own layout engine `Doc` (wrapping with real glyph widths from `ttf-parser`, tables with repeated headers, page breaks, header/footer "Page i of n" drawn last). US Letter landscape, points. |
| `docx.rs` | `export_docx(db, path)` | Writes all Office Open XML parts as text and zips them. Tables (`T`, `C`), styles with numbered headings, TOC field, native Word charts (bubble, column) with a PNG background of the risk matrix drawn with `ab_glyph` + `png`. A4 portrait, twips. |
| `export.rs` | `export_xlsx(db, path)` | `rust_xlsxwriter`: one sheet per table, bold header, freeze pane, autofilter, risk-class colours. |
| `template_export.rs` | `export_template(db, path) -> notes` | Unzips the built-in `HRA_Template_v4.8.xlsm`, edits only the input cells in the sheet XML (keeps styles, formulas, macros, validation), sets `fullCalcOnLoad`, re-zips to `<target>.tmp`, renames. |
| `importer.rs` | `import_workbook(xls, target) -> (Db, kind, messages)` | `calamine` reads the workbook; `detect` decides v4 / v3 / v2; `store_analysis` groups control rows into risk lines. |

### 5.5 `terms.rs` - wording consistency and spelling

`FIELDS` (fields with autocomplete), `values`, `counts`, `ratio`/`seq_ratio` (difflib-compatible similarity),
`similar`, `similar_pairs` -> `Pair`, `merge`, and the speller: `Speller` built once from `assets/en.json.gz` +
`TECH_WORDS` + `%APPDATA%\SSI HRA\dictionary.txt` + project `dictionary` table; `unknown_words`, `suggestions`
(Norvig edit distance 1/2, cached), `check_words`, `check_text`, `spelling_issues` -> `Issue`, `replace_word`,
`add_word`.

### 5.6 `help_data.rs`

`MANUAL: &[(kind, a, b)]` - the Help page text. Kinds `h1`, `h2`, `p`, `kv`, `step`, `warn`.

### 5.7 `main.rs` - GUI program

| Group | Items |
|---|---|
| Helpers | `ss` (string), `hexcol`, `vm` (model), `sv`, `info`, `error`, `ask` (message boxes) |
| Config | `Config` (recent files, window size) in `%APPDATA%\SSI HRA\config_rs.json`: `load_cfg`, `save_cfg`, `config_dir`, `default_dir` |
| State | `App`, `Ctx`, `Node` (tree entry H / C / L), `Dlg` (text-input dialog purpose) |
| Page refresh (`impl App`) | `refresh_page` dispatches to `refresh_dashboard`, `refresh_project`, `refresh_analysis`, `refresh_charts`, `refresh_matrix`, `refresh_terms`, `refresh_settings`, `refresh_backups`, or `refresh_grid(id)` |
| Analysis page | `build_tree`, `goto_line`, `show_hazard`, `load_line`, `update_chips`, `current_line`, `hazard_of` |
| Project files | `open_file`, `new_project`, `open_project`, `import_excel`, `restore_from`, `out_name`, `open_path`, `is_open`, `current_dir` |
| Editing helpers | `pick_similar`, `delete_hazard_dialog`, `ask_text`, `save_lik`, `save_line_text`, `add_ctrl`, `rename_node`, `delete_node`, `software_note`, `replace_in`, `words`, `mcells` |
| Wiring | `main`, `wire` (all `S` callbacks), macro `cb!` |

### 5.8 `grids.rs` - table engine

`Kind` (Calc / Text / Combo / ECombo / Button), `ColSpec`, `RowData`, `GridState` (rows, filter, sort, selection,
edit state, suggestions), `make_grids` (definitions of all 25+ tables), `App::build_rows` (data per table id),
`refresh_grid`, `push_grid`, `prepare_edit`, `choices_for`, `add_row`, `delete_rows`, `move_rows`,
`delete_controls`, `save_cell`, `gid_static`, `wire_grids` (the 6 `Bridge` callbacks + filter).

Table ids: `hazards`, `controls`, `flat`, `checks`, `rc`, `hc`, `actions`, `team`, `revs`, `users`, `refs`, `chars`,
`hzex`, `ep`, `sw`, `lists`, `sev`, `lik`, `classes`, `log`, `pairs`, `spell`.

### 5.9 `bin/hra-cli.rs` - command line

```text
hra-cli import   <excel.xlsm|xlsx> <new.hra>
hra-cli summary  <project.hra>
hra-cli pdf      <project.hra> <out.pdf>
hra-cli docx     <project.hra> <out.docx>
hra-cli xlsx     <project.hra> <out.xlsx>
hra-cli template <project.hra> <out.xlsm>
hra-cli spell    <project.hra>
```

Each command opens the project with `Db::open(path, false)` and calls the same library function as the GUI.
Exit code 0 = OK, 1 = error (message on stderr), 2 = wrong usage. Use it to test exporters and logic changes
against `demo/Demo_Infusion_Pump.hra`.

### 5.10 `build.rs`

Compiles `ui/app.slint` with `slint_build` (style `material`) into Rust code that `slint::include_modules!()`
includes, and on Windows embeds `assets/app.ico` + version info with `winresource`. A failing icon step only prints a
cargo warning.

---

## 6. Data model (the .hra file)

### 6.1 Core tables (`db::SCHEMA`)

```mermaid
erDiagram
    hazards ||--o{ risk_lines : "hazard_id (CASCADE)"
    risk_lines ||--o{ controls : "line_id (CASCADE)"
    profiles ||--|{ profile_cells : "profile_id (CASCADE)"
    hazards {
        int id PK
        real pos "list order -> H-n"
        text status "Active / Dropped"
        text domain
        text situation "NOT NULL, unique (checked in code)"
        text description
        text harm
        text latency
        int severity "1..5"
        text rationale
    }
    risk_lines {
        int id PK
        int hazard_id FK
        real pos
        text cause "hazard cause"
        text source "technical source"
        int pre_l "likelihood before"
        int post_l "likelihood after"
        text bundle_note
        int post_s "severity after (2.4), NULL = same"
    }
    controls {
        int id PK
        int line_id FK
        real pos
        text observable "Y/N"
        text originator
        text ms "mitigation strategy A/M/U/R"
        text measure
        text nh "new hazard Y/N"
        text rb "risk-benefit *"
        text alarm
        text alloc
        text requirement
        text verification
    }
    profiles {
        int id PK
        real pos
        text name
        text rationale
    }
    profile_cells {
        int profile_id PK
        int s PK
        int l PK
        text code "IT/ALARP/AFAP/BA"
    }
```

Other core tables (no foreign keys):

| Table | Content |
|---|---|
| `meta(key, value)` | Project settings: `project`, `device`, `customer`, `doc_no`, `revision`, `date`, `prepared`, `approved`, `standard`, `schema`, `created`, `active_profile`, `reg_basis` (EU / ISO), `alarm_list`, `report_v1` |
| `team`, `revisions` | Title page data |
| `scope(section, pos, text)` | Free-text sections of the Project tabs (fixed `SCOPE_SECTIONS` + report sections) |
| `lists(list, pos, code, name, description)` | The 9 pick lists: domain, originator, ms, alloc, latency, action_status, failure_mode, system_state, alarm |
| `severity`, `likelihood` | Scales, level 1..5 (CHECK constraint) |
| `risk_classes(code, pos, name, meaning, action)` | IT, ALARP, AFAP, BA |
| `actions` | Action items (A-n) |
| `change_log(at, who, what)` | Every change, with `user@computer` |
| `dictionary(word)` | Project spelling dictionary |

Indices: `ix_lines_h(hazard_id, pos)`, `ix_ctrl_l(line_id, pos)`.

### 6.2 Report tables (`report::SCHEMA`, since 2.2)

| Table | Columns |
|---|---|
| `user_groups` | grp, role, age, education, experience, training, limitations |
| `refs` | kind (Methodology / Compliance), number, title, consideration |
| `characteristics` | num, topic, question, answer, relevant (ISO 14971 Annex A / TR 24971) |
| `hazard_examples` | source, category, item, status (Applicable / Not applicable / Added), note |
| `ess_perf` | function, criteria, alarm, ref (IEC 60601-1 essential performance) |
| `software` | name, resides, version, language, soup, sclass (IEC 62304 A/B/C), rationale |

All have `id INTEGER PRIMARY KEY` and `pos REAL`.

### 6.3 Conventions

* **Ordering:** every list table has `pos REAL`. Inserting between two rows uses the mean of their positions, so no
  renumbering is needed; `logic::normalize_pos` renumbers hazards 1, 2, 3 ... when needed.
* **IDs shown to the user** (H-n, A-n, EP-n, RC-n, HC-n) are **not stored** - they follow the current order. When
  hazards are inserted or deleted, `logic` renumbers `H-k` references in the Actions table.
* **Empty values** are stored as NULL (the UI writes NULL for empty text).
* **Journal mode DELETE** (not WAL) so that only one file has to sync through OneDrive.
* **Migrations** are additive: new tables via `IF NOT EXISTS`, new columns via `pragma_table_info` check +
  `ALTER TABLE`, new default data guarded by a `meta` flag. Files from older versions open without user action.

---

## 7. Risk logic and rules

```text
Hazard (situation, harm, severity S)                      H-1, H-2 ...
  └─ Risk line (cause + technical source, L_pre, L_post)  "bundle" of measures
        └─ Control (measure, MS, allocation, verification, ...)   0..n
```

| Rule | Implementation |
|---|---|
| RPN before = S x L_pre, after = S_post x L_post (1..25) | `logic::lines` |
| Risk class = cell (S, L) of the **active profile** matrix | `matrix`, `risk_class` |
| **EU MDR basis:** ALARP and BA are evaluated as AFAP | `effective`, `classes` |
| RR (risk reduction) = RPN before - RPN after | `lines`, `rr_distribution` |
| Severity after control (`post_s`) used only if it differs from the hazard severity | `lines`, UI `on_post_s_selected` |
| **Software rule** (IEC 62304): cause/source mentioning software (`is_software`, whole-word regex) -> L_pre = highest level | `apply_software_rule`, check in `line_checks` |
| Worst residual risk of a hazard = lowest rank in `CLASS_ORDER` | `hazard_stats` |
| Overall verdict YES only if no IT and no unrated residual risk and every active hazard analysed | `dashboard` |
| Unique RC / HC = equal text ignoring case and outer spaces | `rc_list`, `hc_list` |
| Overdue action = due < today and status not Closed/Cancelled | `overdue` |

**Checks** (open points, red on screen, listed on the Checks page):

* Line: cause missing, no measure, pre/post likelihood missing, post > pre, hazard has no severity, residual risk
  intolerable, severity after > before, software rule not applied.
* Control: measure missing, new hazard (NH = Y) to be added, verification missing.
* Hazard: severity missing, not analysed (dropped hazards skipped).

---

## 8. Call structure - main sequences

### 8.1 Program start

```mermaid
sequenceDiagram
    participant OS as Windows
    participant M as main()
    participant UI as AppWindow (Slint)
    participant G as grids
    OS->>M: start (optional .hra argument)
    M->>UI: AppWindow::new()
    M->>M: load_cfg() - window size, recent files
    M->>G: make_grids() - all table definitions
    M->>UI: set version, help (MANUAL), licenses
    M->>M: wire(ctx, ui) - S callbacks
    M->>G: wire_grids(ctx, ui) - Bridge callbacks
    M->>M: start Timer (lock heartbeat every 5 min)
    alt .hra given on command line
        M->>M: open_file(path)
        M->>M: test hooks HRA_PAGE / HRA_TAB / HRA_LINE / HRA_FLAT / HRA_EDIT
    end
    M->>UI: run() - event loop until window closed
    M->>M: release lock
```

### 8.2 Opening a project (`open_file`)

```mermaid
sequenceDiagram
    participant U as User
    participant M as main.rs
    participant L as db::Lock
    participant D as db::Db
    participant R as report
    U->>M: Open / recent file / double-click
    M->>L: holder()
    alt held by another PC (not stale)
        M->>U: ask "Open anyway?"
    end
    M->>D: Db::open(path, false)
    D->>D: pragmas, check(), ALTER post_s if missing
    D->>R: report::migrate()
    M->>D: db::backup(path, keep 10)
    M->>D: db.migrate() (alarm list)
    M->>L: release old lock, acquire new lock
    M->>M: update recent files, reset view state, grids.reset()
    M->>M: go(0) -> refresh_dashboard()
```

### 8.3 Editing a table cell

```mermaid
sequenceDiagram
    participant U as User
    participant S as Slint DataGrid
    participant G as grids.rs
    participant T as terms.rs
    participant DB as db
    U->>S: double-click cell
    S->>G: Bridge.grid-dbl(gid, row, x)
    G->>G: col_at(x), set edit, prepare_edit (choices / autocomplete)
    G->>S: push_grid -> editor shown
    U->>S: types
    S->>G: grid-edited -> suggestions (terms::values)
    U->>S: Enter
    S->>G: grid-commit(gid, value)
    G->>T: pick_similar (similar existing wording?)
    G->>DB: UPDATE table SET col=? WHERE id=?
    G->>G: refresh_grid(gid) -> build_rows -> apply_view -> push_grid
```

### 8.4 Analysis page (tree + line editor)

```mermaid
flowchart TB
    sel["tree_select (S callback)"] --> isL{node type}
    isL -->|"L (line)"| gl[goto_line] --> ra[refresh_analysis]
    isL -->|"H / C"| sh[show_hazard]
    ra --> bt["build_tree<br/>(logic::lines, hazard_rows)"]
    ra --> ll["load_line<br/>(drop-downs, texts)"]
    ll --> uc["update_chips<br/>(S x L = RPN class)"]
    ll --> rg["refresh_grid('controls')"]
    edit["cause / source edited"] --> slt[save_line_text] --> ps[pick_similar] --> asr["logic::apply_software_rule"] --> gl
    lik["likelihood changed"] --> sl[save_lik] --> bt & uc
```

### 8.5 Export (PDF as example; Word, Excel, template identical in structure)

```mermaid
sequenceDiagram
    participant U as User
    participant M as main.rs (on_export_pdf)
    participant P as pdf::make_pdf
    participant L as logic
    U->>M: Create PDF
    M->>M: out_name(db, "pdf") -> FileDialog
    M->>P: make_pdf(db, path)
    P->>L: dashboard, flat_rows, rc_list, hc_list, matrix, matrix_counts, rr_distribution ...
    P->>P: title page, chapters, tables, charts, header/footer
    P-->>M: Ok / Err(message)
    M->>M: db.log("PDF created"), open_path(pdf)
```

### 8.6 Import

```mermaid
flowchart LR
    ie[import_excel] --> fd1[pick workbook] --> fd2[choose new .hra] --> iw[importer::import_workbook]
    iw --> ld[load - calamine] --> dt{detect}
    dt -->|v4| v4[import_v4]
    dt -->|v3 / v2| v3[import_v3]
    v4 & v3 --> sa["store_analysis<br/>(rows -> risk lines + controls)"]
    iw --> of[open_file] --> msg[info: counts per table]
```

### 8.7 Backup / restore

* **Automatic:** every `open_file` -> `db::backup(path, 10)` -> `Backups/<name>_<yyyymmdd_hhmmss>.hra`, newest 10 kept.
* **Manual:** Backup page -> `backup_tagged(path, "manual", 0)` (never deleted automatically).
* **Restore:** `restore_from` -> `is_project(src)` -> confirm -> `backup_tagged(path, "before-restore")` ->
  close DB and lock -> `copy_db(src, path)` -> `open_file(path)` -> log.

---

## 9. User interface (Slint)

### 9.1 Files and components

| File | Content |
|---|---|
| `ui/common.slint` | `Theme` (colours, fonts), shared structs (`Cell`, `GRow`, `Col`, `Choice`, `Grid`, `TreeRow`, `Kpi`, `MCell`, `Block`, `Word`), global `Bridge`, widgets `PButton`, `BarButton`, `Hint`, `Section`, `Chip`, `Card`, `SuggestEdit` (text field with suggestions), `SpellBar`, **`DataGrid`** (generic table), **`TreeList`** (analysis tree) |
| `ui/charts.slint` | `BubbleChart`, `RRChart`, `MatrixMini`, `MatrixGrid` |
| `ui/app.slint` | global **`S`** (all page properties and callbacks), structs `BackupItem`, `ScopeItem`, the pages `WelcomeView`, `DashboardPage`, `ProjectPage`, `HazardsPage`, `AnalysisPage`, `ChecksPage`, `ChartsPage`, `RCHCPage`, `ActionsPage`, `MatrixPage`, `TermsPage`, `SettingsPage`, `HelpPage`, `BackupPage`, `AboutPage`, and `AppWindow` (navigation rail + page switch) |

### 9.2 Pages

| # | Page | Refresh function | Tables (grid ids) |
|---|---|---|---|
| 0 | Dashboard | `refresh_dashboard` | - |
| 1 | Project (tabs: header, intended use, scope, references, characteristics, hazard domains, essential performance, software) | `refresh_project` | team, revs, users, refs, chars, hzex, ep, sw |
| 2 | Hazards | `refresh_grid("hazards")` | hazards |
| 3 | Analysis (tree + line editor, or flat table) | `refresh_analysis` | controls, flat |
| 4 | Checks | `refresh_grid("checks")` | checks |
| 5 | Risk Charts | `refresh_charts` | - |
| 6 | RC / HC | `refresh_grid("rc")`, `("hc")` | rc, hc |
| 7 | Actions | `refresh_grid("actions")` | actions |
| 8 | Risk Matrix | `refresh_matrix` | - |
| 9 | Terms & Spelling | `refresh_terms` | pairs, spell |
| 10 | Settings | `refresh_settings` | lists, sev, lik, classes, log |
| 11 | Backup / Restore | `refresh_backups` | - |
| 12 | Help | (static) | - |
| 13 | About | (static) | - |

Pages are filled **only when shown** (`on_page_changed` -> `refresh_page`), which keeps the program fast.

### 9.3 Communication pattern

* Rust -> UI: `ui.global::<S>().set_xxx(value)` (models via `vm(vec)`); Slint redraws automatically.
* UI -> Rust: `callback xxx(...)` in `S` / `Bridge`, connected in `wire` / `wire_grids` with `s.on_xxx(...)` or the
  `cb!` macro (borrows App mutably, returns if no project is open).
* Sequence counters (`tree_seq`, `line_seq`, `p_seq`, grid `seq`) tell the UI when to scroll or reload an editor.

### 9.4 Test hooks (screenshots / debugging)

Environment variables read in `main()` when a project path is given:
`HRA_PAGE=n` (page), `HRA_TAB=n` (tab of Project / Terms / Settings), `HRA_LINE=1` (select first risk line),
`HRA_FLAT=1` (flat analysis view), `HRA_EDIT=gid:row:x` (open a cell editor). Used by `docs/src/shots_linux.sh`.

---

## 10. Input / output formats

| Format | Direction | Module | Notes |
|---|---|---|---|
| `.hra` (SQLite 3) | read/write | `db` | One file per project, journal mode DELETE, foreign keys ON |
| `.hra.lock` (JSON `{who, at}`) | read/write | `db::Lock` | Advisory, stale after `STALE_HOURS` |
| `Backups/*.hra` | write/read | `db` | SQLite online backup copies |
| `.pdf` | write | `pdf` | US Letter landscape, DejaVu fonts embedded |
| `.docx` | write | `docx` | A4 portrait, Word fields (TOC, PAGE, NUMPAGES) updated on open |
| `.xlsx` | write | `export` | Plain tables for filtering |
| `.xlsm` (template v4.8) | write | `template_export` | Built-in template; fixed row/column positions (constants `HZ0`, `AN0`, `AC0`, ...) |
| `.xlsm` / `.xlsx` / `.xls` | read | `importer` | Template v4.x, legacy v3.1, 2016 layout |
| `config_rs.json` | read/write | `main` | `%APPDATA%\SSI HRA\` |
| `dictionary.txt` | read/write | `terms` | `%APPDATA%\SSI HRA\`, one word per line |

Built-in resources: `assets/DejaVuSans*.ttf` (PDF, chart image), `ssi_logo*.png` (PDF, DOCX), `app.ico`,
`HRA_Template_v4.8.xlsm`, `en.json.gz` (gzip JSON word -> frequency), `LICENSE.txt`, `THIRD_PARTY_NOTICES.txt`.

---

## 11. Dependencies

### 11.1 Rust crates (`Cargo.toml`)

| Crate | Version | Used in | Purpose |
|---|---|---|---|
| `slint` | 1.19 (features: std, compat-1-2, backend-winit, renderer-femtovg, renderer-software, accessibility) | main, grids | UI toolkit |
| `slint-build` | 1.19 (build) | build.rs | Compiles `.slint` to Rust |
| `winresource` | 0.1 (build, Windows) | build.rs | Icon + version info in the exe |
| `rusqlite` | 0.37 (bundled, backup) | db | SQLite incl. compiled-in SQLite and online backup API |
| `calamine` | 0.31 (dates) | importer | Read Excel files |
| `rust_xlsxwriter` | 0.90 | export | Write .xlsx |
| `printpdf` | **=0.7.0 (pinned)** + embedded_images | pdf | PDF drawing - newer versions changed the API |
| `ttf-parser` | 0.25 | pdf | Glyph widths for text wrapping |
| `ab_glyph` | 0.2 | docx | Render class codes into the matrix PNG |
| `png` | 0.17 | docx | Encode the matrix PNG |
| `zip` | 4 (deflate) | docx, template_export | Read/write Office ZIP packages |
| `flate2` | 1 | terms | Unpack `en.json.gz` |
| `regex` | 1 | logic, terms, importer, template_export, main | Patterns (H-n refs, software words, XML cells) |
| `serde`, `serde_json` | 1 | main, db, terms | Config, lock file, word list |
| `chrono` | 0.4 | db, outputs | Dates and time stamps |
| `whoami` | 1 | db | User and computer name (log, lock) |
| `rfd` | 0.15 | main, grids | Native file dialogs and message boxes |

License texts of all third-party components: `THIRD_PARTY_NOTICES.txt` (shown on the About page and installed).

### 11.2 Tools

| Tool | Purpose |
|---|---|
| Rust toolchain (rustup, **GNU** target on Windows: scoop `rustup-gnu` + mingw) | Build |
| Inno Setup 6 (`ISCC.exe`) | Installer (`build.ps1`) |
| Git + Git Credential Manager | Version control; `release.ps1` takes the GitHub token from it |
| Python 3 + reportlab | User guide / quick reference (`docs/src/*.py`), `tools/gen_report_defaults.py` |
| VS Code + rust-analyzer, Slint, CodeLLDB extensions | IDE (`tools/dev-setup.ps1`, `ssi-hra.code-workspace`) |

---

## 12. Build, test, release

```powershell
# first-time setup on a new PC
powershell -ExecutionPolicy Bypass -File tools/dev-setup.ps1

# everyday
cargo build --bins
cargo run --bin ssi-hra -- demo/Demo_Infusion_Pump.hra
cargo test
cargo clippy --bins --lib
cargo doc --no-deps --lib                        # must give 0 warnings

# check outputs against the demo project
cargo run --bin hra-cli -- summary  demo/Demo_Infusion_Pump.hra
cargo run --bin hra-cli -- pdf      demo/Demo_Infusion_Pump.hra out.pdf
cargo run --bin hra-cli -- docx     demo/Demo_Infusion_Pump.hra out.docx
cargo run --bin hra-cli -- template demo/Demo_Infusion_Pump.hra out.xlsm

# release exe + installer only
powershell -ExecutionPolicy Bypass -File build.ps1

# full release (after raising the version in Cargo.toml, installer.iss, src/main.rs and committing)
powershell -ExecutionPolicy Bypass -File tools/release.ps1
```

`release.ps1`: refuses uncommitted changes or an existing tag -> `cargo test` -> `build.ps1` (release exe,
installer `output/SSI_HRA_Rust_Setup_<ver>.exe`) -> tag `v<ver>` and push -> creates the GitHub release and uploads
the installer. Both scripts print a progress line every 10 seconds.

Release profile: `opt-level 3`, `lto = "thin"`, `codegen-units 4`, `strip`. Release builds have no console window
(`windows_subsystem = "windows"`); debug builds keep it for `eprintln!` output.

**Installer** (`installer.iss`): per-user install to `%LOCALAPPDATA%\Programs\SSI HRA Rust` (no admin rights),
Start-menu/desktop icons, optional `.hra` file association under `HKCU\Software\Classes`.

**Tests:** unit tests in `report.rs` (`split_standard`), `db.rs` (`backup_tests`), `logic.rs` (`sw_tests`).
Coverage is small - verify changes with `hra-cli` on the demo project.

**Documentation:** `python docs/src/build_guide.py`, `python docs/src/build_quickref.py` -> `docs/*.pdf`;
GitHub Pages serves `docs/` (`index.md`).

---

## 13. Runtime environment and files on disk

| What | Where |
|---|---|
| Program | `%LOCALAPPDATA%\Programs\SSI HRA Rust\ssi-hra.exe` (+ LICENSE, notices, README) |
| User settings | `%APPDATA%\SSI HRA\config_rs.json` |
| User dictionary | `%APPDATA%\SSI HRA\dictionary.txt` |
| Project | anywhere, e.g. OneDrive: `<name>.hra` |
| Lock | `<name>.hra.lock` next to the project |
| Backups | `Backups\` folder next to the project |
| Exports | default next to the project: `<name>_<yyyymmdd_hhmm>.<ext>` |

Supported OS: Windows 10/11 (x64). The code also builds and runs on Linux (used for screenshots and tests).

---

## 14. Error handling, safety nets, concurrency

* **SQL errors** in `Db::q/x` are printed to stderr and give an empty result - the GUI keeps running. Functions whose
  failure the user must know about return `db::Res<T>` (`Result<T, String>`) and are shown with `error()`.
* **No panics on user data:** values are read through `V` conversions with defaults; the only `expect`s are for
  programming errors (window gone, no project open where one must be).
* **Data safety:** automatic backup on every open (10 kept), manual backups, `before-restore` backup, change log,
  confirmation before every delete, exports write to a temp file and rename (template export).
* **Concurrency:** single-threaded GUI. Multi-PC access is controlled only by the advisory lock (warning, user
  decides); the heartbeat refreshes it every 5 minutes; locks older than `STALE_HOURS` (12 h) are ignored.
* **Foreign keys with CASCADE:** deleting a hazard deletes its lines and controls (the UI says how many before).

---

## 15. Maintenance guide - how to make common changes

| Task | Where / how |
|---|---|
| Change a risk rule, a check or a statistic | `logic.rs` only (all outputs follow). Test with `hra-cli summary` + exports. |
| Add a column to an existing table | `db.rs`: add to `SCHEMA` **and** add a migration in `Db::open` (`pragma_table_info` check + `ALTER TABLE`). Then `logic` / `grids::make_grids` / `build_rows` / `save_cell`, exporters, importer, template export as needed. |
| Add a new table | `SCHEMA` (or `report::SCHEMA`) with `IF NOT EXISTS`; default data guarded by a `meta` flag. |
| Add a pick list | `LIST_NAMES` + `list_defaults` in `db.rs`; existing files need a migration in `Db::migrate`. |
| Add a new editable table to the UI | `grids::make_grids` (columns), `build_rows` (data), `table_of`, `add_row` defaults, a `DataGrid { gid: "..." }` in `app.slint`, refresh call in the page's refresh function. |
| Add a button / page callback | Declare `callback` in `global S` (`app.slint`), use it in the page, connect it in `main.rs::wire`. |
| Change report default texts | `tools/report_data.py`, then `python tools/gen_report_defaults.py` (never edit `report_defaults.rs`). |
| Change the Excel template | Replace `assets/HRA_Template_v4.8.xlsm`; update row/column constants and cell addresses in `template_export.rs` and the reader in `importer::import_v4`. |
| Change help text | `src/help_data.rs`; also README, `docs/index.md`, user guide, quick reference. |
| New version | `Cargo.toml`, `installer.iss` (`AppVersion`), `src/main.rs` (`APP_VERSION`), docs; commit + push; `tools/release.ps1`. |
| Upgrade crates | `cargo update`; **keep `printpdf = "=0.7.0"`**; rebuild, test, check PDF output visually. |

Coding conventions: module description `//!` with update date at the top of every file, `///` for items, `//` inside
function bodies, no `[links]` in `//!` docs (see CLAUDE.md). Commit every logical change with a clear message and push.

---

## 16. Known limitations and technical debt

* Few automated tests (3); exporters and UI are tested manually with the demo project.
* Long exports run on the UI thread (window is unresponsive for a few seconds on large projects).
* The lock is advisory only; simultaneous edits from two PCs can still overwrite each other.
* `main.rs` is large (`wire` alone has ~600 lines of callbacks); splitting it per page would help.
* Template export depends on fixed cell positions of template v4.8.
* `printpdf` pinned to an old version.
* `PAGES` constant in `main.rs` lists 12 names; the UI has 14 pages (Backup / Restore and About were added in the
  `.slint` navigation only).

---

## 17. Glossary

| Term | Meaning |
|---|---|
| HRA | Hazard and risk analysis |
| Hazardous situation | Circumstance in which people are exposed to a hazard (ISO 14971) |
| Hazard cause / technical source | Why the situation occurs / which part of the device is involved |
| Risk line (bundle) | One cause + source with its likelihoods and its group of risk control measures |
| S, L, RPN | Severity, likelihood (1..5), risk priority number S x L |
| RR | Risk reduction = RPN before - RPN after |
| IT / ALARP / AFAP / BA | Intolerable / as low as reasonably practicable / as far as possible / broadly acceptable |
| Profile | A 5 x 5 risk acceptance matrix |
| MS | Mitigation strategy: A avoidance, M mitigation/control, U alarm/user, R residual |
| NH, R/B, O | New hazard created by the measure, risk-benefit confirmed, observable |
| RC / HC | Unique risk control / unique hazard cause lists |
| EP | Essential performance (IEC 60601-1) |
| SOUP | Software of unknown provenance (IEC 62304) |
| Slint | Rust UI toolkit; `.slint` files describe the interface |
