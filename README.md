# SSI HRA – Hazard & Risk Analysis for Medical Devices

*Updated 2026-12-08 19:30 (UTC+7) · Version 2.4.0*

**SSI HRA** is a free Windows desktop application for the **hazard and risk analysis (HRA)** of medical devices according to
**ISO 14971:2019** and **ISO/TR 24971:2020** – including the EU MDR "as far as possible" (AFAP) interpretation. It replaces large Excel
risk-management spreadsheets with a guided, checked and always-consistent project file, and produces the complete HRA report as PDF,
Word document and Excel workbook.

📥 **[Download the installer (Windows 10/11, 12 MB)](https://github.com/MWeberSSI/ssi-hra/releases/latest)** ·
📖 **[User Guide (PDF)](docs/SSI_HRA_User_Guide.pdf)** · 🧾 **[Quick Reference (PDF)](docs/SSI_HRA_Quick_Reference.pdf)** ·
🌐 **[Project page](https://mweberssi.github.io/ssi-hra/)**

![Dashboard](docs/img/dashboard.png)

## Features

| Area | What you get |
|---|---|
| **Project & report content** | Intended use with user-group table, scope, references, safe state, ISO 14971 Annex A characteristics questionnaire (41 questions), Annex C hazard-domain checklist, essential performance (IEC 60601-1), software systems with IEC 62304 class |
| **Hazards** | Hazard list with domain, hazardous situation, harm, severity, latency; drop / reactivate with rationale |
| **Analysis** | Tree of hazard → cause → technical source; risk rating before / after risk control; **bundles** of risk control measures rated together; mitigation strategy (A/M/U/R), observability, new-hazard flag, alarms, allocation, verification |
| **Automatic rules** | Software causes (software, firmware, program, app, code …) get the highest likelihood automatically (IEC 62304: failure probability 100 %); a changed severity after risk control is allowed but warned (rare) |
| **Risk matrix profiles** | ISO 14971 (BA / ALARP / IT) or EU MDR (BA / AFAP / IT); several acceptability profiles with rationale |
| **Checks** | Missing ratings, intolerable residual risks, missing verification, new hazards not analysed, software likelihood, … |
| **Charts & statistics** | Risk distribution before / after, risk reduction distribution, RPN statistics, risk classes |
| **Reports** | PDF report; **Word report** in the classic HRA report layout (chapters 1–21, metrics, native Word charts, yellow placeholders for project-specific text); Excel export; export into the Excel HRA template v4.8 |
| **Import** | Excel HRA template v4.x and legacy layouts |
| **Quality of input** | Autocomplete from existing entries, near-duplicate finder, offline spell checker with personal dictionary |
| **Safety net** | Automatic backups on every open, manual backups, restore with undo; project lock for shared (OneDrive) folders; change log |

## Screenshots

| | |
|---|---|
| ![Analysis](docs/img/analysis_line.png) **Analysis** – tree, bundle rating, measures | ![Analysis table](docs/img/analysis_table.png) **Analysis table** – classic layout |
| ![Hazard domains](docs/img/proj_domains.png) **Hazard domains** – ISO 14971 Annex C checklist | ![Characteristics](docs/img/proj_chars.png) **Characteristics** – Annex A questions |
| ![Risk charts](docs/img/risk_charts.png) **Risk charts** | ![Risk matrix](docs/img/risk_matrix.png) **Risk matrix profiles** |
| ![Word report](docs/img/word_analysis.png) **Word report** – risk analysis table | ![Word charts](docs/img/word_cluster.png) **Word report** – risk cluster metrics |
| ![Backup](docs/img/backup.png) **Backup / Restore** | ![About](docs/img/about.png) **About** |

All screenshots show the included demo project *Demo Infusion Pump* (`demo/Demo_Infusion_Pump.hra`).

## Install

1. Download `SSI_HRA_Rust_Setup_2.4.0.exe` from the **[latest release](https://github.com/MWeberSSI/ssi-hra/releases/latest)**.
2. Double-click it › *Next* › *Install*. No administrator rights are needed (installs for the current user).
   Windows SmartScreen may warn because the installer is not code-signed: *More info › Run anyway*.
3. Start **SSI HRA** from the Start menu or desktop, click **Open** and choose `demo/Demo_Infusion_Pump.hra` to explore, or **New** for your own project.

Silent install: `SSI_HRA_Rust_Setup_2.4.0.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART`

## Build from source

Requirements: Windows 10/11, [Rust](https://rustup.rs) (stable; GNU or MSVC toolchain), [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the installer.

```powershell
git clone https://github.com/MWeberSSI/ssi-hra.git
cd ssi-hra
cargo run --release --bin ssi-hra                       # run the app
cargo test                                              # unit tests
powershell -ExecutionPolicy Bypass -File build.ps1      # release exe + installer in .\output
```

The command-line tool `hra-cli` converts and reports without the user interface:
`cargo run --bin hra-cli -- pdf demo/Demo_Infusion_Pump.hra out.pdf` (commands: `import`, `summary`, `pdf`, `xlsx`, `docx`, `template`, `spell`).

### Develop in VS Code

1. Install [VS Code](https://code.visualstudio.com), [Rust](https://rustup.rs) and [Git](https://git-scm.com); clone the repository.
2. Run `powershell -ExecutionPolicy Bypass -File tools/dev-setup.ps1` once (installs rust-src and the extensions Claude Code, rust-analyzer, Slint, CodeLLDB, Even Better TOML, Dependi, Error Lens, GitLens, GitHub Pull Requests, PowerShell, markdownlint).
3. Open **`ssi-hra.code-workspace`** (File › Open Workspace from File). The AI assistant of this workspace is **Claude** (Claude Code extension); project instructions for Claude are in [`CLAUDE.md`](CLAUDE.md).
4. **F5** debugs the app (configurations: app, app with demo project, Analysis page, `hra-cli` Word report, unit tests).
   **Ctrl+Shift+B** builds; *Terminal › Run Task* offers: run, test, clippy, demo reports, release exe + installer, publish GitHub release.
5. Slint UI files (`ui/*.slint`) have a live preview: open a `.slint` file › *Show Preview*.
6. Commits are pushed to GitHub automatically (`git.postCommitCommand`). A new version: raise the version in `Cargo.toml`, `installer.iss`
   and `src/main.rs` (`APP_VERSION`), commit, then run the task **Publish GitHub release**.

### Source layout

| Folder / file | Content |
|---|---|
| `src/db.rs` | project file (SQLite schema, defaults, migrations, backup / restore, lock) |
| `src/logic.rs` | risk calculation, bundles, checks, statistics, RC / HC lists, software rule |
| `src/report.rs`, `src/report_defaults.rs` | report content tables (intended use, references, Annex A / C defaults) |
| `src/pdf.rs`, `src/docx.rs`, `src/export.rs`, `src/template_export.rs` | PDF report, Word report, Excel export, template v4.8 export |
| `src/importer.rs` | Excel import (template v4.x, legacy layouts) |
| `src/terms.rs` | autocomplete, near-duplicates, offline spell checker |
| `src/main.rs`, `src/grids.rs` | application logic of all pages, editable tables |
| `ui/*.slint` | user interface ([Slint](https://slint.dev), Material style) |
| `src/bin/hra-cli.rs` | command-line tool |
| `assets/` | Excel template v4.8, fonts, word list, icons |
| `docs/` | user guide, quick reference, screenshots, project page |
| `installer.iss`, `build.ps1` | Inno Setup script, build script |
| `tools/release.ps1`, `tools/dev-setup.ps1` | publish a GitHub release; developer setup |
| `ssi-hra.code-workspace`, `.vscode/` | VS Code workspace, tasks, debug configurations |
| `CLAUDE.md` | project instructions for Claude (AI assistant of this workspace) |
| `docs/src/` | sources of the user guide and quick reference (Python / reportlab), screenshots |
| `docs/SOFTWARE_DESCRIPTION.md` | software description for developers: architecture, call structure, data model, dependencies, maintenance guide |

## Disclaimer

SSI HRA is a tool. It does not replace the judgement of a qualified risk-management team, and its results must be reviewed and
approved under the manufacturer's quality management system. The software is provided "as is", without warranty of any kind (see LICENSE).
If the tool is used for regulated work, validate it for its intended use (e.g. ISO 13485 clause 4.1.6 / IEC 80002-2).

## License

Copyright © 2026 System Safety, Inc. — released under the **MIT License** (see [LICENSE](LICENSE)).
Third-party components keep their own licenses — see [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).
Made with [Slint](https://slint.dev).
