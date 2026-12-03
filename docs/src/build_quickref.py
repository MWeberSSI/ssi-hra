"""SSI HRA - Quick Start & Quick Reference (2 pages). Created 2026-11-30 16:15 (UTC+7).
Copyright (c) 2026 System Safety, Inc. - MIT License.
"""
import os
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
FONT_R = os.path.join(ROOT, "assets", "DejaVuSans.ttf")
FONT_B = os.path.join(ROOT, "assets", "DejaVuSans-Bold.ttf")
FONT_I = os.path.join(HERE, "fonts", "DejaVuSans-Oblique.ttf")
from reportlab.lib import colors
from reportlab.lib.pagesizes import landscape, letter
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import inch
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import BaseDocTemplate, Frame, FrameBreak, NextPageTemplate, PageTemplate, Paragraph, Spacer, Table, TableStyle

OUT = os.path.join(ROOT, "docs", "SSI_HRA_Quick_Reference.pdf")
STAMP = "2026-12-03 09:50"
pdfmetrics.registerFont(TTFont("R", FONT_R))
pdfmetrics.registerFont(TTFont("B", FONT_B))
pdfmetrics.registerFont(TTFont("I", FONT_I))
pdfmetrics.registerFontFamily("R", normal="R", bold="B", italic="I", boldItalic="B")
PRIMARY, DARK, LIGHT, ACCENT, DIV, MUTED = (colors.HexColor(c) for c in ("#37474F", "#263238", "#ECEFF1", "#D32F2F", "#CFD8DC", "#616161"))
W, H = landscape(letter)
M = 0.45 * inch
GAP = 0.22 * inch
COLW = (W - 2 * M - 2 * GAP) / 3

st = {
    "h": ParagraphStyle("h", fontName="B", fontSize=10.5, leading=13, textColor=colors.white, backColor=PRIMARY, borderPadding=(3, 4, 3, 4),
                        spaceBefore=4, spaceAfter=6),
    "b": ParagraphStyle("b", fontName="R", fontSize=7.7, leading=9.7, spaceAfter=2),
    "c": ParagraphStyle("c", fontName="R", fontSize=7.2, leading=8.8),
    "cb": ParagraphStyle("cb", fontName="B", fontSize=7.2, leading=8.8),
    "s": ParagraphStyle("s", fontName="R", fontSize=7.9, leading=10.2),
}


def head(t):
    return Paragraph(t, st["h"])


def para(t):
    return Paragraph(t, st["b"])


def steps(items):
    rows = [[Paragraph(f"<font color='#D32F2F'><b>{i + 1}</b></font>", st["s"]), Paragraph(t, st["s"])] for i, t in enumerate(items)]
    t = Table(rows, colWidths=[0.2 * inch, COLW - 0.2 * inch])
    t.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("ALIGN", (0, 0), (0, -1), "RIGHT"), ("LEFTPADDING", (0, 0), (-1, -1), 2),
                           ("BOTTOMPADDING", (0, 0), (-1, -1), 2.2), ("TOPPADDING", (0, 0), (-1, -1), 0.8)]))
    return [t, Spacer(1, 4)]


def kv(rows, w0=0.33, styles=None):
    data = [[Paragraph(a, st["cb"]), Paragraph(b, st["c"])] for a, b in rows]
    t = Table(data, colWidths=[COLW * w0, COLW * (1 - w0)])
    s = [("VALIGN", (0, 0), (-1, -1), "TOP"), ("LINEBELOW", (0, 0), (-1, -1), 0.4, DIV), ("LEFTPADDING", (0, 0), (-1, -1), 2),
         ("TOPPADDING", (0, 0), (-1, -1), 1.8), ("BOTTOMPADDING", (0, 0), (-1, -1), 1.8)]
    t.setStyle(TableStyle(s + (styles or [])))
    return [t, Spacer(1, 5)]


def deco(c, d):
    c.saveState()
    c.setFillColor(PRIMARY); c.rect(0, H - 0.62 * inch, W, 0.62 * inch, stroke=0, fill=1)
    c.setFillColor(ACCENT); c.rect(0, H - 0.66 * inch, W, 0.04 * inch, stroke=0, fill=1)
    try:
        c.drawImage(os.path.join(ROOT, "assets", "ssi_logo_white.png"), M, H - 0.57 * inch, 0.53 * inch, 0.48 * inch, mask="auto")
    except Exception:
        pass
    c.setFillColor(colors.white); c.setFont("B", 15)
    c.drawString(M + 0.6 * inch, H - 0.38 * inch, "SSI HRA  -  " + ("Quick Start" if d.page == 1 else "Quick Reference"))
    c.setFont("R", 8.5); c.drawRightString(W - M, H - 0.3 * inch, "Hazard & Risk Analysis for Windows 11  |  program 2.4.0  |  Excel template 4.8")
    c.drawRightString(W - M, H - 0.46 * inch, f"updated {STAMP}")
    c.setFillColor(MUTED); c.setFont("R", 7)
    c.drawString(M, 0.28 * inch, "© 2026 System Safety, Inc. - MIT License. Details: SSI HRA User Guide (PDF) and the page Help in the program.")
    c.drawRightString(W - M, 0.28 * inch, f"Page {d.page} of 2")
    c.restoreState()


frames = [Frame(M + i * (COLW + GAP), 0.45 * inch, COLW, H - 0.62 * inch - 0.55 * inch, id=f"c{i}", leftPadding=0, rightPadding=0, topPadding=4,
                bottomPadding=0) for i in range(3)]
doc = BaseDocTemplate(OUT, pagesize=(W, H), title="SSI HRA - Quick Start & Quick Reference", author="System Safety, Inc.",
                      leftMargin=M, rightMargin=M, topMargin=0.7 * inch, bottomMargin=0.45 * inch)
doc.addPageTemplates([PageTemplate("p", frames, onPage=deco)])
RISK = {"IT": "#D32F2F", "ALARP": "#FFB74D", "AFAP": "#FFF176", "BA": "#A5D6A7"}
s = []

# ======================================================================= page 1 - quick start
s.append(head("1  Install (once per PC)"))
s += steps(["Double-click <b>SSI_HRA_Rust_Setup_2.4.0.exe</b> (no admin rights needed). SmartScreen warning: <b>More info › Run anyway</b>.",
            "Keep <b>Desktop shortcut</b> and <b>Open .hra files with SSI HRA</b> ticked › <b>Install</b> › <b>Finish</b>.",
            "Start from the Start menu, the desktop icon or by double-clicking an <b>.hra</b> project file."])
s += kv([["Silent install", "<font size=6.8>SSI_HRA_Rust_Setup_2.4.0.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS=\"desktopicon,assoc\"</font>"],
         ["Uninstall", "Settings › Apps › SSI HRA (Rust edition) › Uninstall; also remove the old Python edition 1.4.x (projects stay)"]], 0.27)
s.append(head("2  Create or open a project"))
s += kv([["New project", "Choose folder + file name › empty project (<b>.hra</b>) with default lists, scales and profiles"],
         ["Open project", "Select an <b>.hra</b> file, or double-click it in Explorer"],
         ["Import Excel", "HRA template v4.x (.xlsm / .xlsx) or legacy spreadsheet v3.1 › saved as a new .hra project"]], 0.3)
s.append(para("One file per project. <b>Every change is saved immediately</b>. A backup is written to the folder <b>Backups</b> next to the project each time "
              "it is opened (newest 10). Work on <b>one PC at a time</b> - a lock warning shows who has the project open."))
s.append(head("3  Set the criteria (Risk Matrix)"))
s += steps(["<b>Regulatory basis</b>: <b>EU MDR</b> (IT / AFAP only - every risk reduced as far as possible) or <b>ISO 14971 / FDA</b> (IT / ALARP / AFAP / BA).",
            "<b>Active risk profile</b>: choose the matrix that fits the benefit of the device (see page 2).",
            "Record basis and profile with their justification in the Risk Management Plan."])
s.append(FrameBreak())
s.append(head("4  Describe the project"))
s += steps(["<b>Settings › Lists</b>: adapt domains, originators, allocation (e.g. HW / SW / ME or P / C), latency.",
            "<b>Project › General</b>: project, device, document no., revision, date, prepared / approved by.",
            "<b>Project › Team / Revisions / Intended use / Scope / References / Safe state</b>: team, revisions, user groups, boundaries, assumptions, standards.",
            "<b>Characteristics</b> (Annex A answers) and <b>Hazard domains</b> (Annex C: applicable / not applicable) › feed the hazard list."])
s.append(head("5  Identify hazards (Hazards)"))
s += steps(["<b>+ Add hazard</b> › type the hazardous situation › ID <b>H-n</b> is set automatically.",
            "Fill Status, Domain, Description, <b>Harm (worst case)</b>, <b>Latency</b>, <b>Severity</b> (S 1-5).",
            "In between: select a hazard › <b>Insert hazard above</b> (renumbers, links stay intact).",
            "Remove: <b>Drop / reactivate</b> + reason (stays documented) or red <b>DEL</b> (deletes; following IDs move up)."])
s.append(head("6  Analyse and control risks (Analysis)"))
s += steps(["Select the hazard in the tree › <b>+ First risk line</b> (or <b>+ Risk line</b> / <b>+ Cause</b>).",
            "Enter <b>Hazard cause</b> and <b>Technical source</b> (= risk line) - pick suggested existing wording.",
            "<b>Likelihood before</b> (O1-O5) › chip shows S × L = RPN and the class.",
            "<b>+ Measure</b> for every risk control: measure, MS, originator, Obs., NH?, alarm, allocation, requirement, <b>verification</b>.",
            "<b>Likelihood after (whole bundle)</b> for all measures together + <b>bundle rationale</b>.",
            "After review set <b>R/B = *</b>. <b>Table view</b> = classic layout; <b>Sort</b> = cause / source / measure.",
            "Software cause → L before = highest level (auto). <b>Severity after</b>: rarely changes.",
            "<b>Project › Ess. performance</b> (function, pass / fail, alarm, RC-n) and <b>Software</b> (IEC 62304 class A / B / C)."])
s.append(FrameBreak())
s.append(head("7  Check completeness"))
s += steps(["Open <b>Checks</b> - every open point; double-click jumps to it.",
            "Track open work on <b>Actions</b> (+ Add; overdue = red due date).",
            "<b>Dashboard</b>: aim for <b>0 not analysed</b>, <b>0 intolerable residual risks</b>, overall result <b>YES</b>."])
s.append(head("8  Produce the results"))
s += kv([["Create PDF", "Full HRA report: title, intended use, scope, references, definitions, characteristics, hazard domains, hazards, analysis, RC / HC, consensus standards, essential performance, software, 3 charts"],
         ["Export Excel", "Report tables + Hazards, Analysis, RC, HC, Actions as plain .xlsx"],
         ["Backup / Restore", "Backup now; select › Restore (current state saved first)"], ["About", "Version, author, ©, licenses"],
         ["Word report", "Full HRA report (.docx) in the classic template layout incl. metrics + charts; fill the yellow placeholders, update fields (Yes)"],
         ["Excel template v4.8", "Entire project into the HRA template (.xlsm): formulas, Dashboard, charts and macro buttons work; Excel recalculates on opening"],
         ["Save copy as", "Frozen copy of a released revision"]], 0.3)
s.append(head("9  Release a revision"))
s += steps(["Resolve or justify all Checks; close or plan Actions.",
            "Update Revision, Date, Approved by; add a row in Revisions.",
            "<b>Create PDF</b> › file it in the risk management file.",
            "<b>Save copy as</b> e.g. <i>Project_HRA_RevB.hra</i>."])
s.append(head("Excel template (alternative)"))
s.append(para("<b>HRA_Template_v4.8.xlsm</b> - same structure without installation; created from a project with <b>Excel template v4.8</b>. Enable macros (<b>Enable Content</b>). Yellow cells = input, grey = calculated. "
              "Buttons: Insert / Delete rows, Sort, Create report, Create PDF. Regulatory basis in Risk Matrix!C4, profile in C3. Manual on the Instructions sheet."))

# ======================================================================= page 2 - quick reference
s.append(FrameBreak())
s.append(head("Pages"))
s += kv([["Dashboard", "Key figures, matrices before / after, class counts, overall result"],
         ["Project", "General, team, revisions, intended use, scope, references, safe state, characteristics, hazard domains, ess. performance, software"],
         ["Hazards", "Hazard register (H-n), severity, latency, drop / insert"],
         ["Analysis", "Tree + risk line editor + measure table; table view"],
         ["Checks", "Open points, double-click to jump"],
         ["Risk Charts", "Bubble charts before / after, risk reduction histogram"],
         ["RC / HC", "Unique risk controls / hazard causes with IDs"],
         ["Actions", "Action list A-n"],
         ["Risk Matrix", "Regulatory basis, active profile, profile library"],
         ["Terms &amp; Spelling", "Merge near-duplicate wording; spelling for the whole project"],
         ["Settings", "Lists (incl. alarms), scales, risk classes, change log"],
         ["Help", "Manual and license"]], 0.27)
s.append(head("Structure and calculation"))
s.append(para("<b>Hazard</b> (situation, severity S) › <b>Hazard cause</b> › <b>Technical source</b> = <b>risk line / bundle</b> (likelihood L before / after) › "
              "<b>risk control measures</b>."))
s += kv([["RPN", "S × L (1-25) - ranking only"], ["RR", "RPN before − RPN after"],
         ["Risk class", "From the active matrix - decides acceptability"]], 0.27)
s.append(head("Severity (S) / Likelihood (L)"))
s += kv([["1", "Negligible  /  Improbable (O1)"], ["2", "Minor  /  Remote (O2)"], ["3", "Intervention necessary  /  Occasional (O3)"],
         ["4", "Permanent  /  Probable (O4)"], ["5", "Life-threatening  /  Frequent (O5)"]], 0.1)
s.append(FrameBreak())
s.append(head("Risk classes and regulatory basis"))
rc = [["IT", "Intolerable - further control or documented benefit-risk"], ["AFAP", "Reduced as far as possible - document why no further measure"],
      ["ALARP", "As low as reasonably practicable (ISO / FDA basis only)"], ["BA", "Broadly acceptable (ISO / FDA basis only)"]]
s += kv(rc, 0.2, [("BACKGROUND", (0, i), (0, i), colors.HexColor(RISK[c[0]])) for i, c in enumerate(rc)] + [("TEXTCOLOR", (0, 0), (0, 0), colors.white)])
s.append(para("<b>EU MDR</b>: only IT and AFAP - ALARP / BA cells of a profile count as AFAP. <b>ISO 14971 / FDA</b>: all four classes."))
s.append(head("Risk profiles (IT cells)"))
s += kv([["High risk / high benefit", "Life-supporting devices (8)"], ["Medium risk / high benefit", "Infusion, dialysis, surgical (10)"],
         ["Medium risk / low benefit", "Comfort, aesthetic, wellness (15)"], ["High risk / no benefit - donor", "Apheresis, donation (16)"],
         ["Low risk / medium benefit", "Monitoring, accessories (10)"], ["Custom", "Project-specific"]], 0.45)
s.append(head("Codes in the measure table"))
s += kv([["MS", "A avoidance (design) · M mitigation / protective · U alarm / user · R residual / information for safety"],
         ["Obs.", "Y / N - failure observable by the user"], ["NH?", "Y / N / - - measure creates a new hazard"],
         ["Alarm", "Alarm code from Settings › Lists › Alarms (e.g. AIR, OCC); * = alarm not specified"], ["R/B", "* = residual risk accepted vs. benefit"]], 0.17)
s.append(FrameBreak())
s.append(head("Bundling - rating several measures together"))
s += kv([["Same time / state", "Combine only measures active together in the system state of the source; otherwise split the source per state"],
         ["Layers", "Supplemental measures (primary + backup) may lower L more than each alone"],
         ["Independence", "Only independent layers count; common cause = one layer"],
         ["Hierarchy", "A before M before R; U (alarms) limited credit"],
         ["Latency / verification", "Alarm only if reaction < latency; each credited measure verified"],
         ["Rule of thumb", "≈ 1 L level per independent verified layer; R alone ≤ 1 level; never below O1 (define in the RM plan)"]], 0.31)
s.append(head("Check messages"))
s += kv([["Severity missing / not analysed", "Hazards: set S / Analysis: + First risk line"],
         ["Cause missing / no measure", "Enter cause / + Measure (or justify)"],
         ["Pre / post likelihood missing", "Rate the risk line"], ["Post L > pre L", "Check the entries"],
         ["Residual risk intolerable", "More measures or benefit-risk + R/B"], ["New hazard - add", "Add the NH hazard and analyse it"],
         ["Verification missing", "Enter test report / requirement ID"]], 0.42)
s.append(head("Tables"))
s.append(para("Double-click to edit · <b>Enter</b> saves · <b>Esc</b> cancels · grey columns are calculated · filter box above tables · "
              "drop-downs show code + explanation · text fields suggest existing entries · red <b>DEL</b> deletes a row / tree line · "
              "Analysis tree: double-click or F2 renames hazard, cause or source · 'very similar entry' prompt avoids duplicates."))

doc.build(s)
print("written", OUT)
