---
layout: default
title: SSI HRA – Hazard & Risk Analysis
---

*Updated 2026-12-03 11:30 (UTC+7) · Version 2.4.0*

**SSI HRA** is a free Windows desktop application for the **hazard and risk analysis** of medical devices according to
**ISO 14971:2019** and **ISO/TR 24971:2020**, including the EU MDR "as far as possible" (AFAP) interpretation.
One project file holds the whole analysis; the program checks it continuously and writes the complete HRA report as PDF, Word and Excel.

[Download for Windows](https://github.com/MWeberSSI/ssi-hra/releases/latest){: .btn} [User Guide (PDF)](SSI_HRA_User_Guide.pdf){: .btn} [Quick Reference](SSI_HRA_Quick_Reference.pdf){: .btn} [Source code](https://github.com/MWeberSSI/ssi-hra){: .btn}

![Dashboard](img/dashboard.png)

## Why SSI HRA

- **Guided ISO 14971 workflow** – intended use, characteristics (Annex A), hazard domains (Annex C), hazards, causes, technical sources, risk control, residual risk, benefit-risk.
- **Bundles of risk control measures** – measures that act together are rated together, with a rationale; mitigation hierarchy A › M › U › R.
- **Always consistent** – unique risk-control and hazard-cause IDs, autocomplete, near-duplicate finder and spell checker keep the wording clean.
- **Built-in checks** – missing ratings, intolerable residual risk, missing verification, new hazards, software causes (IEC 62304: likelihood = highest level automatically).
- **Reports in minutes** – PDF report, Word report in the classic HRA layout with metrics and native Word charts, Excel export, Excel template v4.8.
- **Safe** – automatic and manual backups, restore with undo, project lock for shared folders, change log.

## Tour

### Analysis – one risk line, one bundle of measures
![Analysis](img/analysis_line.png)
Hazard › cause › technical source on the left; on the right the likelihood **before** and **after** the whole bundle of measures,
the resulting risk classes and the risk reduction. In rare cases a measure really limits the harm – then the **severity after** can be changed (with a warning).

### Classic table view
![Analysis table](img/analysis_table.png)

### Report content – ISO 14971 Annex A and Annex C
![Characteristics](img/proj_chars.png)
![Hazard domains](img/proj_domains.png)

### Risk matrix profiles and charts
![Risk matrix](img/risk_matrix.png)
![Risk charts](img/risk_charts.png)

### Word report in the classic HRA layout
<img src="img/word_cover.png" width="32%"> <img src="img/word_analysis.png" width="32%"> <img src="img/word_cluster.png" width="32%">

Cover page, revision record, signatures, table of contents, chapters 1–21, risk metrics and native Word charts;
project-specific text that the program does not hold is left as yellow placeholders.

### Backup / Restore and About
![Backup](img/backup.png)

## Install

1. Download **SSI_HRA_Rust_Setup_2.4.0.exe** from the [latest release](https://github.com/MWeberSSI/ssi-hra/releases/latest).
2. Double-click › *Next* › *Install* (no administrator rights needed). SmartScreen: *More info › Run anyway* (installer not code-signed).
3. Start **SSI HRA**, click **Open** and try the demo project *Demo_Infusion_Pump.hra* (in the repository folder `demo`).

## License

Copyright © 2026 System Safety, Inc. – [MIT License](https://github.com/MWeberSSI/ssi-hra/blob/main/LICENSE).
Third-party components: [notices](https://github.com/MWeberSSI/ssi-hra/blob/main/THIRD_PARTY_NOTICES.txt). Made with [Slint](https://slint.dev).

SSI HRA is a tool; results must be reviewed and approved by a qualified risk-management team. Provided "as is", without warranty.
