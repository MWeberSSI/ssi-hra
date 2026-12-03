"""SSI HRA - User Guide (PDF). Created 2026-11-30 (UTC+7)."""
import datetime as dt
import os

import os
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
FONT_R = os.path.join(ROOT, "assets", "DejaVuSans.ttf")
FONT_B = os.path.join(ROOT, "assets", "DejaVuSans-Bold.ttf")
FONT_I = os.path.join(HERE, "fonts", "DejaVuSans-Oblique.ttf")
from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER
from reportlab.lib.pagesizes import letter
from reportlab.lib.styles import ParagraphStyle
from reportlab.lib.units import inch
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (BaseDocTemplate, CondPageBreak, Frame, Image, KeepTogether, NextPageTemplate, PageBreak,
                                PageTemplate, Paragraph, Spacer, Table, TableStyle)
from reportlab.platypus.tableofcontents import TableOfContents

IMG = os.path.join(HERE, "img")
OUT = os.path.join(ROOT, "docs", "SSI_HRA_User_Guide.pdf")
STAMP = "2026-12-03 09:40"
VERSION = "2.4.0"
LOGO = os.path.join(ROOT, "assets", "ssi_logo.png")
LOGO_W = os.path.join(ROOT, "assets", "ssi_logo_white.png")

pdfmetrics.registerFont(TTFont("R", FONT_R))
pdfmetrics.registerFont(TTFont("B", FONT_B))
pdfmetrics.registerFont(TTFont("I", FONT_I))
pdfmetrics.registerFontFamily("R", normal="R", bold="B", italic="I", boldItalic="B")

PRIMARY = colors.HexColor("#37474F"); DARK = colors.HexColor("#263238"); LIGHT = colors.HexColor("#ECEFF1")
ACCENT = colors.HexColor("#D32F2F"); DIV = colors.HexColor("#CFD8DC"); MUTED = colors.HexColor("#616161")
RISK = {"IT": ("#D32F2F", "#FFFFFF"), "ALARP": ("#FFB74D", "#212121"), "AFAP": ("#FFF176", "#212121"), "BA": ("#A5D6A7", "#212121")}

S = {
    "body": ParagraphStyle("body", fontName="R", fontSize=9.6, leading=13.4, spaceAfter=5),
    "h1": ParagraphStyle("h1", fontName="B", fontSize=17, leading=21, textColor=DARK, spaceBefore=4, spaceAfter=10),
    "h2": ParagraphStyle("h2", fontName="B", fontSize=12.2, leading=16, textColor=PRIMARY, spaceBefore=10, spaceAfter=5),
    "h3": ParagraphStyle("h3", fontName="B", fontSize=10.2, leading=13.5, textColor=PRIMARY, spaceBefore=7, spaceAfter=3),
    "cell": ParagraphStyle("cell", fontName="R", fontSize=8.4, leading=10.8),
    "cellb": ParagraphStyle("cellb", fontName="B", fontSize=8.4, leading=10.8),
    "hd": ParagraphStyle("hd", fontName="B", fontSize=8.4, leading=10.8, textColor=colors.white),
    "cap": ParagraphStyle("cap", fontName="I", fontSize=8.2, leading=10.5, textColor=MUTED, alignment=TA_CENTER, spaceBefore=3, spaceAfter=10),
    "step": ParagraphStyle("step", fontName="R", fontSize=9.6, leading=13.2),
    "toc1": ParagraphStyle("toc1", fontName="B", fontSize=10.5, leading=17, leftIndent=0),
    "toc2": ParagraphStyle("toc2", fontName="R", fontSize=9.2, leading=13, leftIndent=18),
}
W, H = letter
CW = W - 1.7 * inch


class Doc(BaseDocTemplate):
    def __init__(self, fn):
        super().__init__(fn, pagesize=letter, leftMargin=0.85 * inch, rightMargin=0.85 * inch, topMargin=0.8 * inch, bottomMargin=0.75 * inch,
                         title="SSI HRA - User Guide", author="System Safety, Inc.", subject="Installation and use of SSI HRA")
        fr = Frame(self.leftMargin, self.bottomMargin, self.width, self.height, id="f")
        self.addPageTemplates([PageTemplate("cover", [fr], onPage=self.cover), PageTemplate("body", [fr], onPage=self.frame)])

    def afterFlowable(self, f):
        if isinstance(f, Paragraph) and getattr(f, "toc_level", None) is not None:
            key = f"h{id(f)}"
            self.canv.bookmarkPage(key)
            self.canv.addOutlineEntry(f.getPlainText(), key, level=f.toc_level, closed=f.toc_level > 0)
            self.notify("TOCEntry", (f.toc_level, f.getPlainText(), self.page, key))

    def cover(self, c, d):
        c.saveState()
        c.setFillColor(PRIMARY); c.rect(0, H - 3.7 * inch, W, 3.7 * inch, stroke=0, fill=1)
        c.setFillColor(ACCENT); c.rect(0, H - 3.78 * inch, W, 0.08 * inch, stroke=0, fill=1)
        try:
            c.drawImage(LOGO_W, 0.85 * inch, H - 1.98 * inch, 1.05 * inch, 0.954 * inch, mask="auto")
        except Exception:
            pass
        c.setFillColor(colors.white); c.setFont("B", 30); c.drawString(2.0 * inch, H - 1.55 * inch, "SSI HRA")
        c.setFont("R", 14); c.drawString(2.0 * inch, H - 1.9 * inch, "Hazard & Risk Analysis for Windows 11")
        c.setFont("B", 22); c.drawString(0.85 * inch, H - 2.85 * inch, "User Guide")
        c.setFont("R", 11); c.drawString(0.85 * inch, H - 3.2 * inch, "Installation  ·  Risk management principles  ·  Step-by-step use  ·  Results")
        c.setFillColor(DARK); c.setFont("R", 10)
        y = 2.2 * inch
        for k, v in (("Program version", VERSION), ("Guide updated", STAMP + " (UTC+7)"), ("Publisher", "System Safety, Inc."),
                     ("Standard basis", "ISO 14971:2019, ISO/TR 24971:2020")):
            c.setFont("B", 9.5); c.drawString(0.85 * inch, y, k); c.setFont("R", 9.5); c.drawString(2.4 * inch, y, v); y -= 0.24 * inch
        c.setStrokeColor(DIV); c.line(0.85 * inch, 1.0 * inch, W - 0.85 * inch, 1.0 * inch)
        c.setFont("R", 7.5); c.setFillColor(MUTED)
        c.drawString(0.85 * inch, 0.84 * inch, "This guide explains the software and general risk management practice.")
        c.drawString(0.85 * inch, 0.7 * inch, "It does not replace the standards, your Risk Management Plan or your quality system.")
        c.drawString(0.85 * inch, 0.55 * inch, "© 2026 System Safety, Inc.  Software and guide released under the MIT License (see Appendix E).")
        c.restoreState()

    def frame(self, c, d):
        c.saveState()
        c.setFont("R", 7.5); c.setFillColor(MUTED)
        c.drawImage(LOGO, 0.85 * inch, H - 0.53 * inch, 0.24 * inch, 0.218 * inch, mask="auto")
        c.drawString(1.15 * inch, H - 0.5 * inch, "SSI HRA - User Guide")
        c.drawRightString(W - 0.85 * inch, H - 0.5 * inch, f"Version {VERSION}  |  updated {STAMP}")
        c.setStrokeColor(DIV); c.line(0.85 * inch, H - 0.56 * inch, W - 0.85 * inch, H - 0.56 * inch)
        c.line(0.85 * inch, 0.55 * inch, W - 0.85 * inch, 0.55 * inch)
        c.drawString(0.85 * inch, 0.38 * inch, "© 2026 System Safety, Inc. - MIT License")
        c.drawRightString(W - 0.85 * inch, 0.38 * inch, f"Page {d.page}")
        c.restoreState()


story = []


def h1(t):
    story.append(CondPageBreak(3 * inch))
    p = Paragraph(t, S["h1"]); p.toc_level = 0
    story.append(p)


def h2(t):
    story.append(CondPageBreak(2.4 * inch))
    p = Paragraph(t, S["h2"]); p.toc_level = 1
    story.append(p)


def h3(t):
    story.append(CondPageBreak(1.6 * inch))
    story.append(Paragraph(t, S["h3"]))


def p(t):
    story.append(Paragraph(t, S["body"]))


def bullets(items):
    for it in items:
        story.append(Paragraph("•&nbsp;&nbsp;" + it, ParagraphStyle("bl", parent=S["body"], leftIndent=14, firstLineIndent=-10, spaceAfter=2.5)))
    story.append(Spacer(1, 3))


def steps(items, start=1):
    rows = [[Paragraph(f"<font color='#D32F2F'><b>{i + start}</b></font>", S["step"]), Paragraph(t, S["step"])] for i, t in enumerate(items)]
    t = Table(rows, colWidths=[0.32 * inch, CW - 0.32 * inch])
    t.setStyle(TableStyle([("VALIGN", (0, 0), (-1, -1), "TOP"), ("ALIGN", (0, 0), (0, -1), "RIGHT"),
                           ("BOTTOMPADDING", (0, 0), (-1, -1), 3.5), ("TOPPADDING", (0, 0), (-1, -1), 1.5)]))
    story.extend([t, Spacer(1, 5)])


def box(kind, text):
    bg, lab, col = {"note": ("#E3F2FD", "Note", "#1565C0"), "warn": ("#FFEBEE", "Important", "#C62828"),
                    "tip": ("#E8F5E9", "Tip", "#2E7D32")}[kind]
    t = Table([[Paragraph(f"<font color='{col}'><b>{lab}</b></font>", S["cell"]), Paragraph(text, S["cell"])]],
              colWidths=[0.8 * inch, CW - 0.8 * inch])
    t.setStyle(TableStyle([("BACKGROUND", (0, 0), (-1, -1), colors.HexColor(bg)), ("VALIGN", (0, 0), (-1, -1), "TOP"),
                           ("LEFTPADDING", (0, 0), (-1, -1), 7), ("TOPPADDING", (0, 0), (-1, -1), 6), ("BOTTOMPADDING", (0, 0), (-1, -1), 6)]))
    story.extend([Spacer(1, 2), t, Spacer(1, 7)])


def table(header, rows, widths, zebra=True, styles=None):
    data = [[Paragraph(h, S["hd"]) for h in header]] + [[c if not isinstance(c, str) else Paragraph(c, S["cellb"] if j == 0 else S["cell"])
                                                       for j, c in enumerate(r)] for r in rows]
    t = Table(data, colWidths=[w * CW for w in widths], repeatRows=1)
    st = [("BACKGROUND", (0, 0), (-1, 0), PRIMARY), ("VALIGN", (0, 0), (-1, -1), "TOP"), ("LINEBELOW", (0, 1), (-1, -1), 0.4, DIV),
          ("TOPPADDING", (0, 0), (-1, -1), 4), ("BOTTOMPADDING", (0, 0), (-1, -1), 4)]
    if zebra:
        st += [("BACKGROUND", (0, i), (-1, i), colors.HexColor("#FAFAFA")) for i in range(2, len(data), 2)]
    t.setStyle(TableStyle(st + (styles or [])))
    story.extend([t, Spacer(1, 8)])


def img(name, caption, width=CW, maxh=4.6 * inch):
    from PIL import Image as PI
    path = os.path.join(IMG, name)
    w, h = PI.open(path).size
    sc = min(width / w, maxh / h)
    im = Image(path, w * sc, h * sc)
    fr = Table([[im]], colWidths=[w * sc + 4]); fr.setStyle(TableStyle([("BOX", (0, 0), (-1, -1), 0.6, DIV), ("LEFTPADDING", (0, 0), (-1, -1), 2),
                                                                       ("RIGHTPADDING", (0, 0), (-1, -1), 2), ("TOPPADDING", (0, 0), (-1, -1), 2),
                                                                       ("BOTTOMPADDING", (0, 0), (-1, -1), 2)]))
    story.append(KeepTogether([fr, Paragraph(caption, S["cap"])]))


def matrix_table(rows, title):
    sev = ["5 Life-threatening", "4 Permanent", "3 Intervention necessary", "2 Minor", "1 Negligible"]
    data = [[Paragraph("<b>S \\ L</b>", S["cell"])] + [Paragraph(f"<b>{l}</b>", S["cell"]) for l in ("1 Improbable", "2 Remote", "3 Occasional", "4 Probable", "5 Frequent")]]
    st = [("GRID", (0, 0), (-1, -1), 1.2, colors.white), ("BACKGROUND", (0, 0), (-1, 0), LIGHT), ("BACKGROUND", (0, 1), (0, -1), LIGHT),
          ("ALIGN", (1, 1), (-1, -1), "CENTER"), ("VALIGN", (0, 0), (-1, -1), "MIDDLE"), ("FONT", (1, 1), (-1, -1), "B", 8)]
    for i, r in enumerate(rows):
        codes = r.split()
        data.append([Paragraph(sev[i], S["cell"])] + codes)
        for j, c in enumerate(codes):
            bg, fg = RISK[c]
            st += [("BACKGROUND", (j + 1, i + 1), (j + 1, i + 1), colors.HexColor(bg)), ("TEXTCOLOR", (j + 1, i + 1), (j + 1, i + 1), colors.HexColor(fg))]
    t = Table(data, colWidths=[1.55 * inch] + [0.86 * inch] * 5, rowHeights=[0.3 * inch] * 6)
    t.setStyle(TableStyle(st))
    story.append(KeepTogether([Paragraph(title, S["h3"]), t, Spacer(1, 8)]))


# =========================================================================== content
story.append(NextPageTemplate("body")); story.append(PageBreak())
p("© 2026 System Safety, Inc. SSI HRA, the Excel HRA template and this guide are released under the MIT License (full text in Appendix E). "
  "They are provided 'as is', without warranty of any kind. Product names of third parties are used for identification only.")
story.append(Paragraph("Contents", S["h1"]))
toc = TableOfContents(); toc.levelStyles = [S["toc1"], S["toc2"]]; toc.dotsMinLevel = 0
story.extend([toc, PageBreak()])

# ---------------------------------------------------------------- 1
h1("1  Introduction")
h2("1.1  Purpose of this guide")
p("This guide explains how to install SSI HRA, the principles of medical device risk management that the program supports, how to carry out a "
  "complete hazard and risk analysis step by step, and how to generate and interpret the results. It is written for engineers, project managers, "
  "quality and regulatory staff and reviewers - no previous experience with the program is assumed.")
h2("1.2  What SSI HRA does")
p("SSI HRA is a Windows 11 desktop application for hazard and risk analyses (HRA) of medical devices and similar safety-relevant systems. It follows "
  "the risk management process of ISO 14971:2019 and replaces the Excel template 'HRA v4.x', with the same structure and the same results:")
bullets(["a <b>hazard register</b> with automatic hazard IDs, severity, latency and harm,",
         "the <b>analysis</b> of each hazard by cause and technical source, with the likelihood before and after risk control and the risk control measures (bundles),",
         "selectable <b>risk acceptability profiles</b> (risk matrices) for different benefit / risk situations, evaluated under the "
         "<b>EU MDR</b> (IT / AFAP only) or <b>ISO 14971 / FDA</b> (IT / ALARP / AFAP / BA) regulatory basis,",
         "automatic <b>checks</b>, statistics, risk matrices and charts,",
         "lists of unique <b>risk controls (RC)</b> and <b>hazard causes (HC)</b> for traceability,",
         "an <b>action list</b>,",
         "the <b>report content</b> of a complete HRA document: intended use and user groups, scope, references, safe state, the ISO 14971 Annex A "
         "characteristics questionnaire, the Annex C hazard-domain checklist, essential performance and software systems, and",
         "a complete <b>PDF HRA report</b> and an Excel export for the risk management file."])
h2("1.3  Conventions")
table(["Notation", "Meaning"],
      [["<b>Bold text</b>", "A button, page, field or menu of the program, e.g. <b>Create PDF</b>."],
       ["Page › Item", "Navigation path, e.g. <b>Settings › Lists</b>."],
       ["Numbered red steps", "Actions to carry out in the given order."],
       ["Note / Tip / Important boxes", "Additional information, shortcuts, and points that must not be missed."],
       ["H-n, RC-n, HC-n, A-n", "Identifiers of hazards, risk controls, hazard causes and actions."]], [0.3, 0.7])

# ---------------------------------------------------------------- 2
h1("2  Risk management background and principles")
h2("2.1  Why risk management")
p("Manufacturers of medical devices must show that the risks associated with their devices are reduced as far as possible and are acceptable "
  "when weighed against the benefits. The internationally recognised method is <b>ISO 14971:2019</b> <i>Medical devices - Application of risk "
  "management to medical devices</i>, with guidance in <b>ISO/TR 24971:2020</b>. Regulations refer to it: the EU MDR (Regulation (EU) 2017/745, "
  "Annex I, general safety and performance requirements 1-9), the harmonised European version EN ISO 14971:2019+A11:2021, and the U.S. FDA, which "
  "recognises ISO 14971 as a consensus standard. Risk management is a life-cycle activity: it starts with the first concept and continues through "
  "production and post-market surveillance.")
h2("2.2  The ISO 14971 process and where SSI HRA supports it")
table(["Process step (ISO 14971:2019 clause)", "What has to be done", "Where in SSI HRA"],
      [["Risk management plan (4.4)", "Scope, responsibilities, criteria for risk acceptability (incl. when the probability of harm cannot be estimated), "
        "verification activities, criteria for overall residual risk.", "<b>Risk Matrix</b> (profile), <b>Settings</b> (scales); plan itself is a separate document."],
       ["Intended use, reasonably foreseeable misuse (5.2)", "Describe intended use, users, environment and foreseeable misuse.", "<b>Project › Intended use</b>, <b>Scope</b>"],
       ["Characteristics related to safety (5.3)", "Identify qualitative and quantitative characteristics that could affect safety.", "<b>Project › Characteristics</b> (Annex A questions), <b>Settings › Lists</b>"],
       ["Hazards and hazardous situations (5.4)", "Identify known and foreseeable hazards and the sequences of events leading to hazardous situations.", "<b>Project › Hazard domains</b> (Annex C), <b>Hazards</b>; causes and sources in <b>Analysis</b>"],
       ["Risk estimation (5.5)", "Estimate severity of harm and probability of occurrence for each hazardous situation.", "Severity in <b>Hazards</b>; likelihood before in <b>Analysis</b>"],
       ["Risk evaluation (6)", "Compare each estimated risk with the acceptability criteria.", "Risk class (IT / ALARP / AFAP / BA) from the active matrix"],
       ["Risk control option analysis (7.1)", "Choose measures in the priority: inherent safety by design, protective measures, information for safety.", "<b>MS</b> column (A / M / U / R), bundle rationale"],
       ["Implementation and verification (7.2)", "Implement each measure; verify implementation and effectiveness.", "<b>Verification</b> column, <b>Checks</b>, <b>Actions</b>"],
       ["Residual risk evaluation (7.3)", "Evaluate the risk after risk control with the same criteria.", "Likelihood after (bundle), residual risk class"],
       ["Benefit-risk analysis (7.4)", "If a residual risk is not acceptable, decide whether the benefit outweighs it.", "<b>R/B</b> column, bundle rationale, profile choice"],
       ["Risks from risk control measures (7.5)", "Check whether measures introduce new hazards or affect other risks.", "<b>NH?</b> column, check 'New hazard - add to Hazards'"],
       ["Completeness of risk control (7.6)", "Ensure all identified hazardous situations have been considered.", "<b>Checks</b>, Dashboard 'not analysed', overall result"],
       ["Overall residual risk (8)", "Evaluate the overall residual risk against the criteria of the plan.", "<b>Dashboard</b>, <b>Risk Charts</b>, PDF"],
       ["Risk management review (9) and file (4.5)", "Review the results before release; keep records traceable.", "<b>Create PDF</b>, revisions, change log, backups"],
       ["Production and post-production (10)", "Collect and review production and post-market information; update the analysis.", "New revision of the project, new hazards / likelihoods"]],
      [0.27, 0.43, 0.30])
h2("2.3  How a risk arises - from hazard to harm")
p("ISO 14971 describes risk as the combination of the <b>probability of occurrence of harm</b> and the <b>severity</b> of that harm. Harm does not arise "
  "directly from a hazard: a <b>sequence of events</b> (here: a hazard cause with its technical source) leads to a <b>hazardous situation</b> in which "
  "people are exposed to the hazard, and the hazardous situation can lead to <b>harm</b>. Conceptually the probability of harm is the product of "
  "the probability that the hazardous situation occurs (P1) and the probability that it leads to harm (P2).")
table(["Element", "Example (cardiac assist pump)"],
      [["Hazard", "Loss of energy to the pump motor"], ["Sequence of events (cause / technical source)", "Pump stop - supply loss: cable breaks"],
       ["Hazardous situation", "Loss of hemodynamic support for the patient"], ["Harm", "Death (worst case)"],
       ["Severity", "5 Life-threatening"], ["Likelihood before risk control", "Probable (O4)"],
       ["Risk control measures (bundle)", "Redundant power sources; power interlock; redundancy loss alarm"],
       ["Likelihood after risk control", "Remote (O2)"]], [0.38, 0.62])
p("In SSI HRA the <b>severity</b> belongs to the hazardous situation (worst-case harm, sheet Hazards) and the <b>likelihood</b> is estimated per "
  "technical source (risk line) and stands for the probability that this source leads to the harm (P1 × P2 combined). Likelihood is rated on a "
  "5-level semi-quantitative scale (O1 improbable ... O5 frequent).")
h2("2.4  Risk acceptability and the benefit of the device")
p("Whether a risk is acceptable is decided with the <b>criteria of the risk management plan</b>. SSI HRA expresses these criteria as a "
  "<b>risk matrix</b> (severity × likelihood → risk class). Because the acceptable risk depends on the benefit of the device, the program offers several "
  "<b>risk acceptability profiles</b> (see chapter 6.2 and Appendix B). A life-sustaining device may justify more residual risk than a comfort device, "
  "and a device used on healthy donors (no own benefit) needs the strictest criteria.")
table(["Class", "Name", "Meaning", "Required action"],
      [["IT", "Intolerable", "Risk is not acceptable.", "Further risk control or design change; otherwise a documented benefit-risk analysis."],
       ["ALARP", "As low as reasonably practicable", "Acceptable only after reduction as far as reasonably practicable.", "Reduce; justify where further reduction is not practicable."],
       ["AFAP", "As far as possible", "Acceptable after reduction as far as possible without adversely affecting the benefit-risk ratio (EU MDR approach).", "Apply all possible measures; document why no further measure is possible."],
       ["BA", "Broadly acceptable", "Risk is so low that it is accepted without further action.", "No further action; still monitor in post-production."]],
      [0.09, 0.2, 0.36, 0.35],
      styles=[("BACKGROUND", (0, i + 1), (0, i + 1), colors.HexColor(RISK[c][0])) for i, c in enumerate(["IT", "ALARP", "AFAP", "BA"])] +
             [("TEXTCOLOR", (0, 1), (0, 1), colors.white)])
h3("Regulatory basis: EU MDR or ISO 14971 / FDA")
p("The EU MDR (Annex I, GSPR 1, 2, 4 and 8) requires every risk to be reduced <b>as far as possible</b> without adversely affecting the benefit-risk "
  "ratio. Economic 'as low as reasonably practicable' arguments are not accepted, and no risk may be dismissed as 'broadly acceptable' without "
  "applying risk control. ISO 14971 itself and the U.S. FDA allow the manufacturer to define acceptability criteria that can include ALARP and "
  "broadly acceptable regions. SSI HRA therefore offers one <b>Regulatory basis</b> switch (page <b>Risk Matrix</b>; Excel: cell C4 of the sheet Risk Matrix):")
table(["Regulatory basis", "Classes used", "Effect"],
      [["EU MDR (default)", "IT, AFAP", "ALARP and BA cells of the active profile are evaluated as <b>AFAP</b>: every risk line must receive risk control measures, and the "
        "residual risk is either intolerable (IT) or reduced as far as possible (AFAP). Use for devices placed on the EU market."],
       ["ISO 14971 / FDA", "IT, ALARP, AFAP, BA", "All four classes are used exactly as defined in the profile. Use when the Risk Management Plan defines ALARP / broadly acceptable regions (e.g. U.S.-only devices)."]],
      [0.22, 0.18, 0.6])
box("note", "One project can be evaluated under both bases: the switch does not change the stored profiles, it only changes how ALARP / BA cells are evaluated. "
            "The basis is printed on the PDF title page and in every page header. Record the chosen basis in the Risk Management Plan.")
h2("2.5  Risk control - order of priority")
p("ISO 14971:2019 clause 7.1 requires risk control options to be applied in this order of priority:")
table(["Priority", "Option", "MS code in SSI HRA", "Examples"],
      [["1", "Inherent safety by design and manufacture", "A (avoidance)", "Lower energy, biocompatible material, connector that cannot be mis-connected"],
       ["2", "Protective measures in the device or the manufacturing process", "M (mitigation / control)", "Redundant power, monitoring with safe state, design margin, process validation"],
       ["3", "Information for safety and, where appropriate, training", "R (residual risk / information)", "Warnings in IFU and on labels, training of users"],
       ["-", "Alarms and user intervention (part of protective measures)", "U (alarm / user)", "Alarm with defined user reaction"]], [0.1, 0.35, 0.22, 0.33])
p("Information for safety alone is usually given only limited credit, because its effectiveness depends on users reading and following it. Alarms "
  "work only if the user can recognise them and react before the harm occurs (compare the <b>hazard latency</b>).")
h2("2.6  Verification, residual risk and benefit-risk")
bullets(["<b>Verification of implementation</b>: each measure is present in the released design (requirement, drawing, software item).",
         "<b>Verification of effectiveness</b>: the measure actually reduces the risk as assumed (test, analysis, usability study).",
         "<b>Residual risk</b>: the risk remaining after all measures; it is evaluated with the same matrix.",
         "<b>Benefit-risk analysis</b>: if a residual risk remains intolerable and further control is not possible, the team documents whether "
         "the medical benefit outweighs it (in SSI HRA: R/B = * plus rationale). Without a positive benefit-risk conclusion the risk is not acceptable.",
         "<b>Overall residual risk</b>: all residual risks together are evaluated against the benefit, and significant residual risks are disclosed "
         "in the accompanying documentation."])
h2("2.7  The RPN in this program")
p("SSI HRA calculates a <b>risk priority number RPN = S × L</b> (1-25) and the <b>risk reduction RR = RPN before − RPN after</b>. The RPN is used for "
  "ranking and for statistics only. <b>Acceptability is always decided by the risk matrix</b>, because equal RPN values can represent very different "
  "risks (S5 × L1 = 5 is not the same as S1 × L5 = 5).")
h2("2.8  Traceability and the risk management file")
p("Each hazard keeps a stable ID, each risk line links hazard, cause, source, likelihoods and measures, and each measure carries its verification "
  "reference. RC and HC lists give unique IDs for requirements tracing. Released results are kept as PDF (with date, revision and risk profile on "
  "every page) together with the project file, its backups and the change log.")

h2("2.9  Methodology of the analysis")
p("The hazard and risk analysis is based on the methodology of <b>ISO 14971:2019</b> with the guidance of <b>ISO/TR 24971:2020</b> (enter both on "
  "<b>Project › References</b> as type <i>Methodology</i>; they are printed as {R1}, {R2} ... in the report). The analysis covers the process steps from "
  "the intended use to the evaluation of the overall residual risk (steps 1 to 11 of the ISO 14971 flow chart: intended use → characteristics → hazards → "
  "risk estimation → risk evaluation → risk control → residual risk → benefit-risk → risks from risk control measures → completeness → overall residual risk). "
  "Production and post-production information (clause 10) is fed back by new revisions of the project.")
p("Typical wording for the report: <i>\"This document identifies the possible hazards to patient, operator or bystander that could occur if a component "
  "or subsystem of the device fails to provide adequate safety. It estimates the risk by the probability of occurrence and the severity of the harm, "
  "determines the risk reduction necessary to make the risk acceptable, identifies risk control measures and estimates the resulting residual risk. "
  "Any use of the device in an unforeseeable or unintended way is not covered.\"</i> The PDF prints this purpose automatically on the title page.")
h2("2.10  Responsibility")
p("Write the responsibilities into the report (and the Risk Management Plan). Typical wording: <i>\"The project manager is responsible for developing "
  "and maintaining this document. All members of the hazard analysis team (or replacements with comparable knowledge) assist by providing the "
  "necessary clinical and technical input.\"</i> The team is listed on <b>Project › Team</b> with abbreviation and qualification - ISO 14971 clause 4.3 "
  "requires that the persons performing risk management tasks are qualified (clinical, technical, regulatory and safety knowledge).")

# ---------------------------------------------------------------- 3
h1("3  Definitions of terms")
p("Definitions of ISO 14971:2019 terms are given in simplified wording - consult the standard for the normative text.")
terms = [
    ("Benefit", "Positive impact or desirable outcome of using the device on the health of a person, or a positive impact on patient management or public health."),
    ("Benefit-risk analysis", "Weighing the residual risk against the expected benefit of the intended use."),
    ("Harm", "Injury or damage to the health of people, or damage to property or the environment."),
    ("Hazard", "Potential source of harm (e.g. electrical energy, toxic material, loss of function)."),
    ("Hazardous situation", "Circumstance in which people, property or the environment are exposed to one or more hazards."),
    ("Intended use", "Use for which the device is intended according to the manufacturer's specifications, instructions and information."),
    ("Reasonably foreseeable misuse", "Use not intended by the manufacturer but resulting from readily predictable human behaviour."),
    ("Residual risk", "Risk remaining after risk control measures have been implemented."),
    ("Risk", "Combination of the probability of occurrence of harm and the severity of that harm."),
    ("Risk analysis", "Systematic use of information to identify hazards and to estimate the risk."),
    ("Risk control", "Process of making decisions and implementing measures to reduce risks to, or maintain them within, specified levels."),
    ("Risk estimation", "Assigning values to the probability of occurrence of harm and the severity of that harm."),
    ("Risk evaluation", "Comparing the estimated risk against the given risk criteria to determine its acceptability."),
    ("Risk management file", "Records and other documents produced by risk management."),
    ("Severity", "Measure of the possible consequences of a hazard."),
    ("Verification", "Confirmation, through objective evidence, that specified requirements have been fulfilled."),
]
table(["Term (ISO 14971)", "Meaning"], [[t, d] for t, d in terms], [0.28, 0.72])
h2("3.1  Terms specific to SSI HRA")
table(["Term", "Meaning in SSI HRA"],
      [["Hazard ID (H-n)", "Automatic number of a hazardous situation in table order. Inserting a hazard renumbers the following ones; links remain intact."],
       ["Hazard cause", "Event or failure that leads to the hazardous situation (e.g. 'Pump stop')."],
       ["Technical source", "Technical origin of the cause (e.g. 'Supply loss', 'Software', 'User intervention')."],
       ["Risk line / bundle", "One technical source with its likelihood before and after risk control and all its risk control measures; the unit that is rated and counted."],
       ["Risk control measure", "One measure that reduces the probability or severity (one row in the measure table)."],
       ["S / L", "Severity level (1-5) of the hazard / likelihood level (1-5) of the risk line."],
       ["RPN / RR", "Risk priority number S × L / risk reduction RPN before − RPN after."],
       ["Risk class", "IT, ALARP, AFAP or BA - result of the active risk matrix."],
       ["Risk profile", "A named risk matrix with rationale (risk acceptability criteria); one profile is active."],
       ["Regulatory basis", "EU MDR (classes IT / AFAP; ALARP / BA cells count as AFAP) or ISO 14971 / FDA (IT / ALARP / AFAP / BA)."],
       ["MS", "Mitigation strategy: A avoidance, M mitigation / protective measure, U alarm / user intervention, R residual risk / information for safety."],
       ["Originator", "Who or what provides the measure (Design, Material, Process, MedProf, Patient ...)."],
       ["Allocation", "Where the measure is implemented (e.g. Hardware, Software, Pump, Controller)."],
       ["Observable", "Y if the failure can be noticed by the user."],
       ["NH?", "Y if the measure introduces a new hazard (must be added and analysed)."],
       ["R/B", "* if the team accepted the residual risk against the benefit."],
       ["Alarm", "* if an alarm or user action is part of the measure (input for alarm priority)."],
       ["Latency", "Time from the hazardous situation to the harm (<< 1 ms ... > 1 year)."],
       ["RC-n / HC-n", "Numbered unique risk control / hazard cause (order of first appearance)."],
       ["Check", "Automatic message about missing or questionable data."],
       ["Project file (.hra)", "One file per project containing all data of the analysis."],
       ["Safe state", "Defined state the device enters (or keeps) when a fault is detected, e.g. therapy stopped, no free flow, alarm annunciated."],
       ["Essential performance", "Performance of a clinical function, other than basic safety, whose loss or degradation beyond specified limits results in an unacceptable risk (IEC 60601-1, 3.27)."],
       ["Software safety class", "A, B or C according to IEC 62304, based on the worst harm a software failure can contribute to."],
       ["SOUP / OTS", "Software of unknown provenance / off-the-shelf software used in the device (e.g. an operating system kernel)."]], [0.24, 0.76])

# ---------------------------------------------------------------- 4
h1("4  Installation")
h2("4.1  System requirements")
table(["Item", "Requirement"],
      [["Operating system", "Windows 11 (64-bit); Windows 10 64-bit also works"], ["Rights", "Normal user account - no administrator rights needed"],
       ["Disk space", "about 30 MB for the program, plus the project files"], ["Screen", "1280 × 800 or larger recommended (smaller screens open maximised)"],
       ["Other software", "None. A PDF viewer to open the PDF results; Excel (optional) for the Excel import / export"]], [0.25, 0.75])
h2("4.2  Install step by step")
steps(["Copy <b>SSI_HRA_Rust_Setup_2.4.0.exe</b> to the PC and double-click it.",
       "If Windows SmartScreen shows 'Windows protected your PC', click <b>More info</b> › <b>Run anyway</b> (the installer is not code-signed).",
       "On the page <b>Select Additional Tasks</b> tick <b>Create a desktop shortcut</b> and <b>Open .hra project files with SSI HRA</b>. Click <b>Next</b>.",
       "Click <b>Install</b>. The program is installed for the current user in <i>%LOCALAPPDATA%\\Programs\\SSI HRA Rust</i>.",
       "Leave <b>Start SSI HRA now</b> ticked and click <b>Finish</b>."])
box("tip", "Silent installation for IT / several PCs: <font face='R'>SSI_HRA_Rust_Setup_2.4.0.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TASKS=\"desktopicon,assoc\"</font>")
h2("4.3  Start, update and uninstall")
bullets(["<b>Start</b>: Start menu › <b>SSI HRA (Rust edition)</b>, the desktop icon (SSI logo), or double-click any <b>.hra</b> project file in Explorer.",
         "<b>Update</b>: run the newer setup file; it replaces the program and keeps all projects and settings.",
         "<b>Uninstall</b>: Windows Settings › Apps › Installed apps › <b>SSI HRA (Rust edition)</b> › ⋯ › Uninstall. Project files are not deleted."])
h2("4.4  Where files are stored")
table(["What", "Location"],
      [["Program", "%LOCALAPPDATA%\\Programs\\SSI HRA Rust"], ["Personal settings (recent projects, window size)", "%APPDATA%\\SSI HRA\\config_rs.json"],
       ["Personal dictionary", "%APPDATA%\\SSI HRA\\dictionary.txt"],
       ["Project files", "Wherever you save them, e.g. a OneDrive project folder"],
       ["Automatic backups", "Sub-folder <b>Backups</b> next to the project file (newest 10 per project)"],
       ["Lock marker while a project is open", "<i>&lt;project&gt;.hra.lock</i> next to the project file (removed on exit)"]], [0.42, 0.58])
h2("4.5  Several PCs and OneDrive")
p("Project files can be kept in OneDrive and opened from several PCs - but by <b>one person at a time</b>. When a project is open, SSI HRA writes a lock "
  "marker. If somebody opens the same file on another PC, a warning shows who has it open. Close the program on the other PC first; only choose "
  "'open anyway' if you are sure the other session has ended (e.g. after a crash; the marker expires after 12 hours).")

h2("4.6  Previous Python edition (discontinued)")
p("SSI HRA 2.x is built in the Rust language with the Slint user interface (11 MB installer, fast start). The earlier Python edition (1.4.x) is "
  "<b>discontinued</b>. It opens the same <b>.hra</b> files, but it does not show the report tabs added in 2.2 (intended use table, references, "
  "characteristics, hazard domains, essential performance, software) - uninstall it (Apps › SSI HRA › Uninstall) to avoid editing with the old version.")
table(["Item", "SSI HRA 2.x"],
      [["Tables", "Double-click a cell to edit (typing alone does not start editing); the full text of the clicked cell is shown below the table"],
       ["Spelling", "An orange line 'Spelling?' below the bundle rationale and below each text box lists unknown words - "
                    "click 'word → correction' to correct, '+' to add the word to the dictionary"],
       ["Source code", "hra_rust_src.zip - open the folder in VS Code (rust-analyzer, Slint, CodeLLDB); F5 runs the program, build.ps1 builds the installer"]],
      [0.22, 0.78])

# ---------------------------------------------------------------- 5
h1("5  Getting started")
h2("5.1  Welcome screen")
img("welcome.png", "Figure 1 - Welcome screen (recent projects are listed below the buttons)", width=4.0 * inch)
steps(["<b>New project</b> - choose folder and file name; an empty project with the default lists, scales and risk profiles is created.",
       "<b>Open project</b> - select an existing <b>.hra</b> file.",
       "<b>Import Excel</b> - convert an Excel analysis (HRA template v4.x <i>.xlsm / .xlsx</i>, or the legacy spreadsheet v3.1) into a new project file. "
       "A summary lists what was imported.",
       "Double-click a <b>recent project</b> to open it again."])
box("note", "Import details: title data, team, revisions, scope, lists, severity / likelihood scales, risk profiles (or the single matrix of older files), "
            "hazards, analysis and actions are taken over. Hazard numbers that are missing in old files are created as 'Dropped' placeholders, "
            "so the numbering stays identical to the Excel file. Rows that left hazard / cause / source empty (merged-cell style) are filled from the row above.")
h2("5.2  The main window")
img("dashboard.png", "Figure 2 - Main window: navigation (left), top bar with project actions, page content (here: Dashboard)")
table(["Area", "Function"],
      [["Navigation (left)", "Dashboard, Project, Hazards, Analysis, Checks, Risk Charts, RC / HC, Actions, Risk Matrix, Terms &amp; Spelling, Settings, Backup / Restore (5.4), Help, About (5.5)."],
       ["Top bar", "Page name and project name; <b>New</b>, <b>Open</b>, <b>Import Excel</b>, <b>Save copy as</b>, <b>Export Excel</b>, <b>Excel template v4.8</b>, <b>Word report</b>, <b>Create PDF</b>."],
       ["Page content", "Tables, forms and charts of the selected page."]], [0.25, 0.75])
h2("5.3  Working with tables")
bullets(["<b>Edit</b> a cell: double-click it. <b>Enter</b> saves, <b>Esc</b> cancels. The full text of the clicked cell is shown below the table.",
         "Cells with fixed values open a <b>drop-down list</b> at once; some lists also accept free text (e.g. Domain, Originator, Alarm). "
         "The list is as wide as needed and shows code, name and explanation (e.g. 'AIR  Air in line  -  High priority ...'); the cell keeps the short code.",
         "Text cells such as hazard cause, technical source, measure, requirement, verification, hazardous situation and harm <b>suggest existing entries</b> "
         "while you type (see 6.9).",
         "The red <b>DEL</b> button at the start of a row deletes that row after a confirmation (hazards, measures, team, revisions, actions, list entries and all Project tables).",
         "<b>Grey / light columns</b> are calculated and cannot be edited.",
         "Use the <b>Filter</b> box above a table to show only rows containing a text.",
         "Every change is <b>saved immediately</b> in the project file - there is no Save button. To keep a frozen state use <b>Save copy as</b>."])

h2("5.4  Backup and restore")
img("backup.png", "Figure 2a - Backup / Restore", maxh=3.4 * inch)
p("A backup is a complete copy of the project file in the sub-folder <b>Backups</b> next to the project file. Three kinds exist:")
table(["Kind", "Made when", "Kept"],
      [["Automatic (on open)", "Every time the project is opened", "The newest 10 per project; older ones are deleted automatically"],
       ["Manual", "Click <b>Create backup now</b> - e.g. before a big change or a review meeting", "Never deleted automatically"],
       ["Before restore", "Automatically, just before a restore replaces the project content", "Never deleted automatically - a restore can always be undone"]], [0.2, 0.42, 0.38])
steps(["Open <b>Backup / Restore</b> in the navigation on the left. The list shows all backups of the open project, newest first (date / time, kind, size, file name).",
       "<b>Create backup now</b> makes a manual backup immediately.",
       "To go back to an older state, click the backup in the list and <b>Restore selected backup</b> (or double-click it). Confirm the question. "
       "The current state is saved as a 'before-restore' backup, the project is replaced by the selected backup and opened again.",
       "<b>Restore from file ...</b> restores from any .hra file (e.g. a copy on a USB stick or an older released revision). The file must be an SSI HRA project.",
       "<b>Open backup folder</b> shows the folder in Windows Explorer (to copy or archive backups)."])
box("tip", "Undo a restore: restore the newest 'Before restore' backup.")
h2("5.5  Help and About")
bullets(["<b>Help</b> (navigation) contains the complete short manual of the program.",
         "<b>About</b> shows the version, author, copyright, the MIT license of SSI HRA and the licenses of the third-party components (Slint, SQLite and others)."])
img("about.png", "Figure 2b - About", maxh=3.0 * inch)
# ---------------------------------------------------------------- 6
h1("6  Step-by-step: carrying out an analysis")
p("The recommended order follows the ISO 14971 process: define criteria and lists first, then describe the device, identify hazards, analyse and "
  "control risks, check completeness and finally produce the results.")
h2("6.1  Settings - adapt lists and scales")
img("settings.png", "Figure 3 - Settings › Lists: drop-down lists of the project")
steps(["Open <b>Settings</b>. On the tab <b>Lists</b> choose a list in the field <b>List</b> (Domain, Originator, Mitigation strategy, Allocation, Hazard latency, Action status, "
       "Alarms, reference lists).",
       "Edit <b>Code</b>, <b>Name</b> and <b>Description</b> in the table. <b>+ Add</b> adds an entry, <b>Delete</b> removes it, ▲ ▼ change the order.",
       "Adapt <b>Allocation</b> to your system architecture (e.g. P Pump, C Controller, SW Software).",
       "<b>Alarms</b>: the alarms of the device with code, name and priority / explanation (12 typical alarms are pre-filled, e.g. AIR Air in line, OCC Occlusion). "
       "They are offered in the column <b>Alarm</b> of the measures.",
       "Check the tabs <b>Severity scale</b> and <b>Likelihood scale</b>: names and definitions can be changed, the levels 1-5 are fixed. Use the definitions of your Risk Management Plan.",
       "Tab <b>Risk classes</b>: names, meanings and required actions of IT / ALARP / AFAP / BA."])
box("note", "Renaming a list entry does not change values already used in hazards or the analysis. The tab <b>Change log</b> records important changes (who, when, what).")
h2("6.2  Risk Matrix - choose the risk acceptability profile")
img("risk_matrix.png", "Figure 4 - Risk Matrix: active profile (top) and profile library with editor (bottom)")
steps(["Open <b>Risk Matrix</b> and select the <b>Regulatory basis</b>: <b>EU MDR (IT / AFAP only)</b> for devices placed on the EU market, or "
       "<b>ISO 14971 / FDA</b> to use all four classes (see 2.4). The hint below the selection explains the effect.",
       "Select the <b>Active risk profile</b> that matches the benefit of the device (see the table below and Appendix B).",
       "Read the rationale shown below the selection and check the active matrix.",
       "To adapt a profile, select it in the <b>Profile library</b>, click a cell of the grid and choose a class (EU MDR: IT / AFAP; ISO: IT / ALARP / AFAP / BA). Edit name and rationale above the grid.",
       "For a project-specific matrix select a profile and click <b>+ Copy</b>, then edit the copy and make it active.",
       "Document the chosen profile and its justification in the Risk Management Plan."])
table(["Profile", "Typical devices", "Red (IT) cells"],
      [["High risk / high benefit", "Life-supporting / life-sustaining: heart pumps, VAD, ECMO", "8"],
       ["Medium risk / high benefit", "Therapeutic / diagnostic with significant benefit: infusion pumps, dialysis, surgical systems", "10"],
       ["Medium risk / low benefit", "Comfort, convenience, aesthetic, wellness devices", "15"],
       ["High risk / low (no) benefit - donor", "Apheresis, blood / cell / organ collection on healthy donors", "16"],
       ["Low risk / medium benefit", "Non-invasive monitoring, measurement, accessories, non-critical software", "10"],
       ["Custom", "Project-specific matrix according to the Risk Management Plan", "-"]], [0.32, 0.55, 0.13])
box("warn", "Changing the regulatory basis or the active profile re-rates every risk line of the project immediately. Agree the profile before the analysis starts and record any change in the revision history.")
h2("6.3  Project data and report content")
p("The page <b>Project</b> holds everything the HRA report needs besides the analysis table. Its tabs follow the chapters of a typical HRA document; "
  "the PDF prints them in the same order (7.1). Text boxes take one item per line (several lines are printed as bullets); tables work like all other tables "
  "(<b>+ Add</b>, <b>Delete</b>, ▲ ▼, red <b>DEL</b>, double-click to edit).")
table(["Tab", "Report chapter", "Content"],
      [["General", "Title page", "Project, device, customer, document no., revision, date, prepared / approved by, standard"],
       ["Team", "Hazard analysis team", "Name, abbreviation, qualification of each member"],
       ["Revisions", "Revision history", "One row per revision"],
       ["Intended use", "Intended purpose / intended use", "User groups table; indications, contraindications, side effects, use environment, duty cycle"],
       ["Scope", "Scope", "System boundaries, exclusions, analysis assumptions, system states, interfaces / accessories"],
       ["References", "References; Risks evaluated in consensus standards", "Methodology and compliance standards, consideration per standard"],
       ["Safe state", "Definitions", "Safe state, operating environment"],
       ["Characteristics", "Qualitative and quantitative characteristics", "ISO 14971 / ISO/TR 24971 Annex A questions with answers"],
       ["Hazard domains", "Examples of hazards and hazard domains", "ISO 14971 Annex C checklist: applicable / not applicable / added"],
       ["Ess. performance", "Essential performance", "Functions, pass / fail criteria, alarm, protecting risk control"],
       ["Software", "Software description", "Description and software systems with IEC 62304 class"]], [0.17, 0.33, 0.5])
h3("6.3.1  General, team and revisions")
img("project.png", "Figure 5 - Project › General (file path blurred)", maxh=3.6 * inch)
steps(["<b>General</b>: enter Project, Device / System, Customer, Document No., Revision, Date (yyyy-mm-dd), Prepared by, Approved by and Standard. "
       "The device name is used in the purpose text of the PDF.",
       "<b>Team</b>: add each member of the hazard analysis team with abbreviation and qualification (e.g. 'Clinical expert', 'Software engineer', 'Safety and regulatory expert'). "
       "The abbreviations can be used in actions and comments.",
       "<b>Revisions</b>: one row per document revision with date, author and description."])
h3("6.3.2  System description")
p("<b>[Placeholder - to be completed per project.]</b> The report contains a chapter <i>System description</i> with a short functional description of the "
  "device and its main subsystems (block diagram, energy and fluid paths, user interface, software). SSI HRA does not hold this chapter; write it in the "
  "report document (or the design description that the report references). Keep the subsystem names identical to the <b>System boundaries</b> on the tab "
  "<b>Scope</b> and to the <b>Allocation</b> list (Settings), so that measures can be traced to the architecture.")
h3("6.3.3  Intended use and user groups")
img("proj_intended.png", "Figure 5a - Project › Intended use: user groups table and the intended-use text boxes", maxh=3.6 * inch)
steps(["Click <b>+ Add</b> above the user-group table and enter each user group (e.g. nurse, physician, service technician) with role / tasks, age, education, experience, "
       "training and limitations or special needs. These user characteristics are the basis of the use-related hazards (IEC 62366-1).",
       "Fill <b>Intended use / Indications</b> (medical purpose, patient population, body part, principle of operation), <b>Contraindications</b>, <b>Known side effects</b>, "
       "<b>Use environment</b> (e.g. ICU, transport, home) and <b>Operation / duty cycle</b> (duration of use, continuous / intermittent).",
       "Describe treatment situations that differ in supervision, e.g. <i>attended</i> (a trained person can react within 30 s) and <i>unattended</i> (reaction within 60 s) - "
       "the reaction time decides whether an alarm can be credited as a risk control (hazard latency, 6.6).",
       "The text box <b>User groups</b> below takes additional notes; the table is the main record."])
h3("6.3.4  Scope, exclusions and assumptions")
img("proj_scope.png", "Figure 5b - Project › Scope", maxh=3.4 * inch)
bullets(["<b>System boundaries</b>: the components and subsystems inside the analysis (e.g. pump, controller, disposable set, software). Components outside "
         "(e.g. commercially available cannulae) are listed under exclusions.",
         "<b>Exclusions (out of scope)</b>: e.g. property damage, illegal or deliberate misuse, sabotage, faults induced by unauthorised external devices.",
         "<b>Analysis assumptions</b>: e.g. the device is set up, operated and serviced by trained personnel; the facility provides the specified operating conditions; "
         "the device is used within its indications; sterile components are not compromised; all components meet their specification.",
         "<b>System states</b> and <b>Interfaces / accessories</b>: used to split technical sources by state (6.6) and to identify connection hazards."])
h3("6.3.5  References and consensus standards")
img("proj_refs.png", "Figure 5c - Project › References", maxh=3.2 * inch)
steps(["Keep the two rows of type <b>Methodology</b> (ISO 14971:2019, ISO/TR 24971:2020) or adapt them to the edition used.",
       "Add every applicable standard as type <b>Compliance</b> with number (incl. edition and amendments) and title, e.g. IEC 60601-1, IEC 60601-1-2, -1-6, -1-8, "
       "IEC 62304, IEC 62366-1, ISO 10993-1, the particular standard of the device (IEC 60601-2-xx) and packaging / sterilisation standards.",
       "Fill <b>Consideration</b> for the standards whose risks are handled by compliance instead of single rows of the risk table, e.g. "
       "'Alarms defined as risk control measures', 'Usability risk analysis in the usability engineering file', 'Biological risk assessment by experts'. "
       "These rows form the report chapter <b>Risks evaluated in consensus standards</b>."])
box("note", "Projects of earlier versions are converted automatically when opened: the old scope section 'Applicable standards' becomes rows of type Compliance.")
h3("6.3.6  Safe state and operating environment")
img("proj_safe.png", "Figure 5d - Project › Safe state", maxh=2.6 * inch)
p("Define the <b>safe state</b> that protective measures bring the device into, e.g. <i>'flow between 1 and 3 l/min and / or alarm if the safe state cannot be "
  "maintained'</i> or <i>'infusion stopped, no free flow, high-priority alarm'</i>. Measures with MS = M often refer to it. The <b>operating environment</b> "
  "describes who operates the device and how the user interface and instructions prevent misunderstanding and foreseeable misuse.")
h3("6.3.7  Qualitative and quantitative characteristics (ISO 14971 Annex A)")
img("proj_chars.png", "Figure 5e - Project › Characteristics: the Annex A questions with answers", maxh=3.6 * inch)
p("ISO 14971 clause 5.3 requires the identification of the characteristics of the device that could affect safety; ISO/TR 24971 Annex A gives the questions. "
  "The tab lists 41 questions (intended use, implant, patient contact, materials, energy, substances, sterility, cleaning, measurements, software, shelf life, "
  "single use, training, human factors and user interface, alarms, misuse, data, mobility, essential performance ...).")
steps(["Double-click <b>Answer / rationale</b> and describe the device in one or two sentences (e.g. 'Blood-contacting parts are supplied sterile (EO)').",
       "Set <b>Relevant</b>: <b>Yes</b> = the characteristic can affect safety - it must lead to hazards on the page Hazards; <b>No</b> = not applicable; <b>n/a</b> = not assessed.",
       "Add device-specific questions with <b>+ Add</b> (type the topic in <b>Characteristic</b>)."])
h3("6.3.8  Hazard domains (ISO 14971 Annex C)")
img("proj_domains.png", "Figure 5f - Project › Hazard domains: not applicable items are greyed and struck through", maxh=3.6 * inch)
p("ISO 14971:2019 Annex C lists examples of <b>hazards</b> (Table C.1: energy, biological / chemical, performance-related) and of <b>initiating events and "
  "circumstances</b> (Table C.2: requirements, manufacturing, transport and storage, environment, cleaning / sterilisation, disposal, formulation, use error / "
  "human factors, failure modes). The tab contains both lists as a checklist.")
steps(["Set <b>Status</b> of every row: <b>Applicable</b> (the hazard exists in the device and is analysed on the page Hazards) or <b>Not applicable</b> (excluded by the design "
       "and function of the device - give the reason in <b>Rationale / reference</b>, e.g. 'no source of ionising radiation').",
       "Hazards covered by a consensus standard: Applicable with the reference in the rationale (e.g. 'IEC 60601-1 leakage current').",
       "Click <b>+ Add</b> for device-specific hazards that the annex does not list (status <b>Added</b>; printed in bold)."])
box("tip", "In the PDF not-applicable items are struck through and additions are bold - the same convention as in classic HRA reports.")

h2("6.4  Hazard identification")
img("hazards.png", "Figure 6 - Hazards: the hazard register with calculated columns")
steps(["Open <b>Hazards</b> and click <b>+ Add hazard</b>. Type the hazardous situation (e.g. 'Loss of hemodynamic support') and click OK. The ID H-n is assigned automatically.",
       "Fill <b>Status</b> (Active), <b>Domain</b>, <b>Description</b>, <b>Harm (worst case)</b>, <b>Latency</b> and <b>Severity</b> in the row. Column <b>S</b> shows the severity level used in all calculations.",
       "Use <b>Rationale</b> for justifications or references (e.g. 'see usability analysis').",
       "To insert a hazard between existing ones, select the hazard below the desired position and click <b>Insert hazard above</b>. All following IDs move up by one; "
       "the analysis keeps its links and action references such as 'H-5' are renumbered.",
       "A hazard that no longer applies: select it and click <b>Drop / reactivate</b> and give the reason in <b>Rationale</b> - it stays documented (recommended after release). "
       "A hazard entered by mistake can be removed completely with the red <b>DEL</b> button of its row: its risk lines and measures are deleted as well, the following hazards move up one number "
       "and action references are adjusted."])
p("Sources for hazard identification: the tabs <b>Characteristics</b> and <b>Hazard domains</b> (6.3), the scope, "
  "complaint and incident data of similar devices, applicable product standards, FMEA / FTA results and usability analysis.")
h3("Hazard identification methodology")
p("Hazards can be described on several hierarchical levels, and each event can be regarded either as a hazard or as the cause of a hazard. To use one uniform "
  "definition, the analysis takes the <b>lowest clinical event</b> as the hazard (hazardous situation) and the <b>highest technical event</b> as the hazard cause / "
  "technical source. Rules to state in the report:")
bullets(["Commonly identified hazards and hazards mitigated by compliance with consensus standards are not repeated in the risk table; compliance is assumed to provide "
         "sufficient risk control. They are listed on <b>Project › References</b> with their consideration. Where a standard is used instead of a risk item, its "
         "requirements are evaluated for applicability and sufficient risk reduction.",
         "The unmitigated risk is based on engineering and clinical judgement, because data for unmitigated hazards are usually not available.",
         "The probability rating refers to one stated time frame (per treatment, per device, per day or for the whole deployed base) - state which one, and use it consistently.",
         "User interaction is a valid risk control only if the impending hazard is <b>observable</b> (column Obs.) and the <b>hazard latency</b> (time a hazardous situation can exist "
         "without causing harm) is longer than detection plus reaction time.",
         "If several measures are bundled, the combined risk reduction of the bundle is rated (6.6). The difference between unmitigated and mitigated risk shows the "
         "necessary <b>safety integrity</b> of the measure or bundle; its reliability and availability must match it."])
h3("Hazards and hazard sources")
p("A hazardous event can be described with different granularity, and often no clear border between event and root cause exists. In this analysis a hazard is "
  "the <b>highest clinical result</b> of a hazardous event (column <i>Hazardous situation</i>, with its worst-case harm and severity), and the source of a hazard is the "
  "<b>highest technical level</b> of the event (columns <i>Hazard cause</i> and <i>Technical source</i> on the page Analysis). This convention levels the granularity "
  "of the hazard list and makes it easier to find risk control measures for each technical cause.")
h3("Mitigation strategies")
p("Risk control measures are chosen in this order of priority; the next lower level is used only when the higher one is exhausted or not feasible "
  "(column <b>MS</b>, see also 2.5):")
table(["Priority", "Strategy", "MS"],
      [["1", "Inherently safe design / risk avoidance - alternative technology, alternative implementation", "A"],
       ["2", "Risk control / protective measures in the device - redundancy, active and passive protective measures, safe state", "M"],
       ["3", "Protective measures requiring human intervention, including alarms", "U"],
       ["4", "Information for safety: user information about residual risks, training", "R"]], [0.1, 0.78, 0.12])
box("note", "The same hazardous situation cannot be entered twice. A pink '# Causes' cell means the hazard is not analysed yet.")
h2("6.5  Risk analysis and risk control")
h3("Risk assessment method")
p("Because sound quantitative data for the probability of hazards are usually not available, the analysis uses a <b>semi-quantitative</b> approach "
  "(ISO 14971 Annex C / ISO/TR 24971: qualitative methods are sufficient where suitable data are missing). The <b>severity</b> of each hazardous situation and the "
  "<b>likelihood</b> of each technical source are rated on the 5-level scales of <b>Settings</b> (Appendix A). The <b>risk class</b> follows from the active risk "
  "matrix (Risk Matrix page), and the RPN = S × L is calculated for ranking. Each risk line is rated twice:")
bullets(["<b>Before risk control</b> - assuming that none of the measures of the line is applied. This shows the necessary risk reduction and the necessary integrity of the measures.",
         "<b>After risk control</b> - with the whole bundle of measures. This is the residual risk of the line.",
         "Rating both with the same matrix shows the effectiveness of the measures (RR) and makes the residual risk transparent.",
         "Typical rule for the report: <i>'The device shall not generate a risk greater than AFAP under normal and single-fault conditions. Any hazard associated with likely death "
         "is unacceptable regardless of its likelihood unless reduced by risk control.'</i>"])
img("analysis_line.png", "Figure 7 - Analysis: tree (left), risk line editor with likelihood before / after, severity after and measure table (right)")
p("The page <b>Analysis</b> has the structure <b>Hazard › Hazard cause › Technical source (risk line) › Risk control measures</b>. The tree on the left shows "
  "the structure; the column <b>Risk</b> shows the class before → after risk control of each risk line, red text marks lines with open checks.")
steps(["Select a hazard in the tree and click <b>+ First risk line</b> (or <b>+ Risk line</b>). For a further cause of the same hazard use <b>+ Cause</b>.",
       "<b>Hazard cause</b>: type the cause - matching causes of the whole project are suggested; pick one to keep the wording identical.",
       "<b>Technical source</b>: the technical origin of the cause (component, function, use step).",
       "<b>Likelihood before</b>: choose O1-O5 for the situation without the measures of this line. The first chip shows S × L = RPN and the risk class. "
       "If the hazard cause or technical source is <b>software</b> (words such as software, firmware, program, app, code, algorithm), the program sets the likelihood "
       "before risk control automatically to the <b>highest level</b> (IEC 62304: the probability of a software failure is assumed to be 100 %, see 6.11); a status line confirms it. "
       "If you lower it afterwards, the page Checks reports it.",
       "Add the measures: <b>+ Measure</b>, then fill <b>Risk control measure</b>, <b>MS</b>, <b>Originator</b>, <b>Obs.</b>, <b>NH?</b>, <b>Alarm</b> (pick the alarm from the alarm list, "
       "* = alarm not specified), <b>Alloc.</b>, <b>Requirement / comment</b> and <b>Verification</b>. Use <b>Insert above</b>, <b>Delete</b> / <b>DEL</b> and ▲ ▼ to organise them.",
       "<b>Likelihood after (whole bundle)</b>: choose the likelihood that remains when all measures of the line act together (6.6). The second chip shows the residual risk, the third the risk reduction RR.",
       "<b>Severity after (rarely changes)</b>: normally leave it at 'same as hazard'. Risk control measures reduce the <b>probability</b> of harm, not its severity. "
       "Only in rare cases a measure really limits the possible harm (e.g. a hardware limiter that caps the delivered energy, dose or pressure) - then choose the lower "
       "severity; the program asks for confirmation, marks the field orange and uses this severity for the residual RPN, risk class and charts. Give the reason in the bundle rationale.",
       "<b>Bundle rationale</b>: explain why the measures may be combined (independence, system state, reaction time).",
       "If the residual risk is accepted after review, set <b>R/B</b> = * on the measures concerned.",
       "Next technical source of the same cause: select the line and click <b>+ Risk line</b> (the cause is taken over). Move lines with ▲ ▼, to another hazard with the field <b>Hazard</b>, or delete them with <b>Delete risk line</b>.",
       "<b>Edit in the tree</b>: double-click a hazard, cause or technical source (or select it and press F2), change the text, Enter. Renaming a cause changes it in all risk lines of the hazard. "
       "Every tree line has a red <b>DEL</b> button: hazard (with everything below), cause (all its risk lines) or technical source (one risk line) - a question shows what will be deleted."])
img("analysis_table.png", "Figure 8 - Analysis › Table view: classic one-row-per-measure layout with filter")
p("<b>Table view</b> shows the whole analysis in the classic layout of the Excel template (repeated hazard, cause and source left blank). Use the filter to "
  "find a text, double-click a row to edit it in the tree. <b>Sort</b> orders risk lines by cause and source and the measures by name.")
h2("6.6  Bundling risk control measures (combined rating)")
p("All measures of one risk line form a <b>bundle</b>. The likelihood after risk control is entered <b>once per risk line</b> and rates the combined "
  "effect of all measures. Dashboard and charts therefore count risk lines (bundles), while 'risk control measures' counts the single measures. "
  "Apply these rules:")
table(["Rule", "Explanation"],
      [["1  Same time / same system state", "Measures may only be combined if they are active at the same time, in the system state in which the source occurs. A start-up "
        "self-test (Setup) does not protect against a failure during treatment - split the source into one risk line per state, e.g. 'Supply loss - during setup' / 'Supply loss - during treatment'."],
       ["2  Supplemental (layered) measures", "A supplemental measure catches what the primary one misses (redundant power + loss-of-redundancy alarm). Harm requires all layers to fail together, "
        "so the bundle can be rated lower than each measure alone."],
       ["3  Independence", "Combined credit only for independent layers (different channel, sensor, power supply, processor or person). Measures with a common cause count as one layer."],
       ["4  Effectiveness hierarchy", "Inherent safety by design (A) before protective measures (M) before information for safety (R). Alarms / user actions (U) get limited credit."],
       ["5  Reaction time vs. latency", "An alarm or user action counts only if detection + alarm + reaction is faster than the hazard latency."],
       ["6  Verification", "Every measure the credit relies on needs its own verification reference; without it the bundle rating is not valid."],
       ["7  Rule of thumb (example)", "Define it in the Risk Management Plan, e.g. one likelihood level per independent, effective, verified layer; information for safety alone at most one level; "
        "dependent measures together one layer; never below O1."]], [0.27, 0.73])
img("analysis_sev.png", "Figure 8a - Severity after risk control changed (rare): orange field, residual chip uses the changed severity", maxh=2.2 * inch)
box("warn", "Severity after risk control: ISO 14971 allows risk reduction by lowering the probability and / or the severity of harm, but in practice "
            "almost all measures act on the probability. A changed severity must be justified by a measure that physically limits the harm in every case; "
            "the PDF and Word reports show it as 'S x' next to the residual likelihood.")
box("tip", "Example: Supply loss, O4, S = 5 → RPN 20, IT. Bundle during Treating: redundant power sources (M, HW) + power interlock (M, ME) + independent redundancy loss alarm (U, SW) "
           "→ two independent protective layers plus an alarm → O2 → RPN 10, AFAP. The battery self-test at start-up is a separate risk line for 'Setup'.")
h2("6.7  Actions")
img("actions.png", "Figure 9 - Actions with an overdue open item (red due date)")
steps(["Open <b>Actions</b> and click <b>+ Add</b>. The ID A-n is assigned automatically.",
       "Fill <b>Raised</b>, <b>Ref</b> (e.g. H-12, RC-8), <b>Action</b>, <b>Owner</b>, <b>Due</b>, <b>Status</b>, <b>Closed</b> and <b>Notes</b>. Dates as yyyy-mm-dd.",
       "Overdue open actions show a red due date. Close actions by setting Status = Closed and the closing date."])
h2("6.8  Checks - completeness before release")
img("checks.png", "Figure 10 - Checks: all open points; double-click jumps to the place")
p("The page <b>Checks</b> lists everything that is still missing or questionable. Work through it until only accepted points remain (see 8.6 for the meaning of each message).")
h2("6.9  Consistent wording - autocomplete, similar entries and spelling")
p("The same hazard cause, technical source or measure often occurs in several risk lines. RC / HC numbering, counts and the PDF treat every different spelling "
  "as a different entry, so use one identical wording each time. Three functions help:")
table(["Function", "How it works"],
      [["Autocomplete", "While you type a hazard cause, technical source, measure, requirement, verification, hazardous situation or harm, matching existing entries of the "
                        "whole project are listed (match anywhere in the text, upper / lower case ignored). Pick one with the mouse or arrow keys + Enter."],
       ["Similar entry", "If new text is almost identical to an existing entry (e.g. 'Air in bloodline' / 'air in blood line.'), a message shows both: "
                         "<b>Use existing</b> takes the existing wording, <b>Keep my text</b> keeps yours."],
       ["Spelling", "Offline English dictionary plus a medical / technical word list. Below the bundle rationale and below every text box of the page Project an orange line "
                    "'Spelling?' lists unknown words: click 'word → correction' to correct it, '+' to add the word to the dictionary."]],
      [0.2, 0.8])
img("terms_&_spelling.png", "Figure 10a - Terms &amp; Spelling: merge near-duplicates and correct spelling for the whole project")
steps(["Open <b>Terms &amp; Spelling</b>, tab <b>Similar entries</b>, and choose the field (e.g. Risk control measures). Each row is a pair of almost identical entries with the number of uses.",
       "Check the pair (spelling-similar is not always meaning-similar), select it and click <b>Keep A</b> or <b>Keep B</b> - every use of the other wording is replaced.",
       "Tab <b>Spelling</b>: all unknown words with uses and location. Choose the correction in <b>Replace with</b> and click <b>Replace everywhere</b> (whole words, a leading capital is kept).",
       "Correct technical terms, abbreviations and names: select them and click <b>Add to dictionary</b> (stored in the project and in %APPDATA%\\SSI HRA\\dictionary.txt)."])

h2("6.10  Essential performance")
img("proj_ep.png", "Figure 10b - Project › Ess. performance", maxh=2.8 * inch)
p("IEC 60601-1 (3.27) defines <b>essential performance</b> as the performance of a clinical function, other than that related to basic safety, where loss or "
  "degradation beyond the limits specified by the manufacturer results in an unacceptable risk. It is easiest understood by asking whether its absence or "
  "degradation would result in an unacceptable risk. Not every function is essential performance - only those whose failure leads to unacceptable risk.")
bullets(["The assessment assumes that the function has been lost or degraded and considers the probability that harm then occurs (often 100 %) and its severity. "
         "Risk management then ensures that the probability of the loss is low enough for an acceptable residual risk.",
         "Essential performance can also be derived from the analysis: all <b>active risk control measures</b> that must be maintained to keep hazardous situations at an "
         "acceptable residual risk, in addition to life-supporting or life-sustaining functions (e.g. 'maintain blood flow above 1 l/min', 'low-flow alarm', 'occlusion alarm').",
         "A problem with essential performance exists when the function is absent or degraded so far that the device is no longer suitable for its intended use."])
steps(["On <b>Project › Ess. performance</b> click <b>+ Add</b> and enter the function.",
       "Enter a measurable <b>Pass / fail criterion</b> (used in the IEC 60601-1, -1-2 and particular-standard tests, e.g. 'flow accuracy within ±5 %').",
       "Pick the <b>Alarm</b> that announces the loss (alarm list of Settings) and the protecting measure in <b>Risk control / reference</b> (RC-n of the page RC / HC).",
       "The PDF prints the list as EP-1, EP-2 ... with the definition above."])
h2("6.11  Software - FDA and IEC 62304 considerations")
img("proj_sw.png", "Figure 10c - Project › Software", maxh=2.8 * inch)
steps(["Write a short <b>Software description</b>: number of software systems, processors, function (e.g. 'monitors the analog and discrete signals of the pump and annunciates "
       "acoustic and optical alarms; monitors the battery charge'), whether SOUP / OTS components are used.",
       "Add each <b>software system</b> with the hardware it resides on, version, programming language, SOUP / OTS, the <b>IEC 62304 class</b> and the highest risk it can "
       "contribute to (rationale)."])
box("note", "SSI HRA applies the 100 % assumption automatically: a hazard cause or technical source describing software (software, firmware, program, app, code, algorithm ...) "
            "gets the highest likelihood before risk control (5.3 / 6.5).")
h3("IEC 62304 software safety classification")
p("The manufacturer assigns each software system a safety class according to the possible effect on patient, operator or other people of a hazard to which the "
  "software system can contribute:")
table(["Class", "Criterion"], [["A", "No injury or damage to health is possible"], ["B", "Non-serious injury is possible"], ["C", "Death or serious injury is possible"]], [0.12, 0.88])
bullets(["If the hazard can arise from a failure of the software system to behave as specified, the probability of that failure is assumed to be <b>100 %</b>.",
         "If the risk of death or serious injury from a software failure is reduced to an acceptable level by a <b>hardware</b> risk control measure (outside the software system), "
         "the class may be reduced from C to B; likewise from B to A for non-serious injury.",
         "<b>Serious injury</b>: injury or illness that is life-threatening, results in permanent impairment of a body function or permanent damage to a body structure, or "
         "necessitates medical or surgical intervention to prevent such permanent impairment or damage.",
         "A safety (monitoring) software that cannot itself cause a hazardous situation but controls situations in which death or serious injury can occur "
         "<b>inherits the class of the hazard it controls</b>."])
h3("FDA software documentation level")
p("The FDA guidance <i>Content of Premarket Submissions for Device Software Functions</i> (June 2023) replaced the former three <b>Levels of Concern</b> "
  "(Major / Moderate / Minor) with two <b>documentation levels</b>: <b>Enhanced</b> - a failure or latent flaw of the device software function could present a "
  "probable risk of death or serious injury before risk control (directly or indirectly, e.g. through incorrect or delayed information or through the action "
  "of a care provider); otherwise <b>Basic</b>. Typical questions for the decision (formerly the Major LOC questionnaire): Is the software device a blood "
  "establishment computer software? Is it used in combination with a drug or biologic? Is it an accessory to a device of higher concern? Could a failure "
  "result in death or serious injury before mitigation? Does it control a life-supporting or life-sustaining function, the delivery of potentially harmful "
  "energy, or the delivery of treatment? Does it provide diagnostic information that directly drives treatment? Does it provide vital-sign monitoring and "
  "alarms for potentially life-threatening situations? One 'yes' leads to the Enhanced level (formerly Major LOC). Document the answers and the conclusion in "
  "the software documentation; the documentation level is not entered in SSI HRA.")
box("note", "Check the current FDA guidance before a submission - documentation requirements change over time. For older submissions the Level of Concern "
            "terminology may still be requested.")

# ---------------------------------------------------------------- 7
h1("7  Generating the results")
h2("7.1  PDF results package")
steps(["Click <b>Create PDF</b> in the top bar.",
       "Confirm or change the proposed file name (project file name + date and time) and click <b>Save</b>.",
       "The PDF is created and opens automatically in the PDF viewer."])
table(["Section", "Content"],
      [["Title page", "Project data, purpose, risk acceptability profile with rationale, team, revision history"],
       ["Intended purpose / intended use", "Intended-use sections and the user characteristics table"],
       ["Scope", "System boundaries, exclusions, assumptions, system states, interfaces"],
       ["References, Definitions", "Methodology {R1} ... and compliance standards; safe state and operating environment"],
       ["Qualitative and quantitative characteristics", "Annex A questions with answers (printed when at least one answer is filled)"],
       ["Examples of hazards and hazard domains", "Annex C checklist; not applicable struck through, additions bold (printed when a status is set)"],
       ["Hazards", "Hazard register with status, domain, situation, description, harm, latency, severity, rationale, number of causes, highest residual RPN and residual class"],
       ["Hazard and Risk Analysis", "Classic layout: one row per measure, hazard / cause / source printed once per group, risk classes coloured, heavy line at each new hazard"],
       ["RC / HC", "Unique risk controls and hazard causes with IDs"],
       ["Risks evaluated in consensus standards", "Compliance standards with a filled 'Consideration'"],
       ["Essential performance", "Definition and the list EP-1 ... with criteria, alarm and protecting measure"],
       ["Software description", "Description, software systems with IEC 62304 class and the class definitions"],
       ["Charts", "Unmitigated and mitigated risk distribution and risk reduction distribution - one chart per page"]], [0.26, 0.74])
p("Every page shows project, document number, revision and risk profile at the top, and creation time and page number ('Page x of y') at the bottom.")
img("res1-01.png", "Figure 11 - PDF: title page", width=3.3 * inch, maxh=4.3 * inch)
img("res5-05.png", "Figure 12 - PDF: analysis in the classic layout", maxh=4.3 * inch)
img("res9-09.png", "Figure 13 - PDF: risk distribution chart (one chart per page)", maxh=4.0 * inch)
img("res_intended.png", "Figure 13c - PDF: intended purpose with the user characteristics table", maxh=4.0 * inch)
img("res_domains.png", "Figure 13d - PDF: hazard domains (not applicable struck through, device-specific additions bold)", maxh=4.0 * inch)
img("res_ep.png", "Figure 13e - PDF: essential performance", maxh=4.0 * inch)
h2("7.2  Excel export and copies")
bullets(["<b>Export Excel</b> writes the sheets Info, Texts, User groups, References, Characteristics, Hazard domains, Essential performance, Software, Hazards, Analysis "
         "(all rows complete, risk classes coloured), RC, HC and Actions to a plain .xlsx file - useful for filtering, pivot tables or exchange.",
         "<b>Excel template v4.8</b> writes the entire project into the HRA spreadsheet template (7.3).",
         "<b>Word report</b> writes the complete HRA report as an editable Word document in the classic report layout (7.4).",
         "<b>Save copy as</b> stores a complete copy of the project file, e.g. as the frozen state of a released revision.",
         "Older states are restored on the page <b>Backup / Restore</b> (5.4)."])
h2("7.3  Export into the Excel HRA template v4.8")
p("<b>Excel template v4.8</b> (top bar) creates a complete HRA workbook in the format of the original Excel template: all sheets, formulas, checks, "
  "Dashboard, RC-HC lists, risk charts and macro buttons (insert line, sort, structured report, Create PDF) work exactly as in the template, filled with the project data. "
  "Use it to hand the analysis to customers or partners who work with Excel, or as an Excel copy of a released revision.")
steps(["Click <b>Excel template v4.8</b> and confirm or change the proposed file name (<i>project_date_time_HRA_v4.8.xlsm</i>).",
       "The workbook is created (about a second) and opens in Excel. Click <b>Enable Content</b> if Excel asks - the macros of the template need it. "
       "Excel recalculates all formulas when the file is opened.",
       "If something did not fit into the template (see limits below), a message lists it before the workbook opens."])
img("xl_analysis.png", "Figure 13a - Exported template: sheet Analysis (one row per risk control, formulas and checks active)", maxh=3.2 * inch)
img("xl_dashboard.png", "Figure 13b - Exported template: sheet Dashboard calculated by Excel (same results as the program)", width=3.6 * inch, maxh=4.2 * inch)
table(["Template sheet", "Filled from SSI HRA"],
      [["Title", "Project data B4:B12 (project, device, customer, document no., revision, date, prepared, approved, standard); team rows 27-38"],
       ["Revisions, Scope", "Revision history; scope items one per row (extra items of a section are joined into its last row); user groups and standards from the Project tables. "
                            "The other report tabs (characteristics, hazard domains, essential performance, software) have no place in template v4.8 - use Export Excel or the PDF."],
       ["Settings", "Lists (domain, originator, MS, allocation, latency, action status, failure modes, system states), severity / likelihood names and definitions, risk class texts"],
       ["Risk Matrix", "Regulatory basis, active profile, up to 6 profiles of the library with their matrices"],
       ["Hazards", "Status, domain, situation, description, harm, latency, severity, rationale - IDs H-n and calculated columns by the template formulas"],
       ["Analysis", "One row per measure: hazard ID, cause, source, likelihood before / after (first row of each risk line), observable, originator, MS, measure, NH?, "
                    "R/B, alarm, allocation, requirement / comment, verification. The bundle rationale is added to the comment as [Bundle] ..."],
       ["Actions", "All action items"]], [0.2, 0.8])
box("note", "Template limits: 200 hazards, 1000 analysis rows, 12 team members, 36 revisions, 200 actions, 6 risk profiles (the active one is always included). "
            "The exported workbook can be read back with <b>Import Excel</b> (round trip tested: identical results).")
h2("7.4  Word report (classic HRA report layout)")
p("<b>Word report</b> (top bar) creates the complete hazard and risk analysis report as a Microsoft Word document (<i>.docx</i>) with the outline, format and "
  "statistics of the classic HRA report template. Use it when the report must be filed as an editable controlled document (e.g. in a document management "
  "system with its own cover page, signatures and DCO), or when parts of the text must be written in Word.")
steps(["Click <b>Word report</b> and confirm or change the proposed file name (<i>project_date_time.docx</i>).",
       "The document is created (about a second) and opens in Word. Word asks <i>'This document contains fields that may refer to other files. Update the fields?'</i> - "
       "click <b>Yes</b>: the table of contents and 'Page x of y' are filled in.",
       "Search for the <b>yellow highlighted</b> placeholders (Ctrl+H › Format › Highlight, or just scroll): they mark project-specific text the program does not hold "
       "(system description and block diagram, clinical context and benefit, probability time frame, comments on the charts, significant residual risks, "
       "risk-benefit summary, attachments). Write the text and remove the highlight.",
       "Replace the logo in the header and on the cover if the report is issued under the customer's name (right-click the picture › Change Picture).",
       "Save the document under your document number. Later changes in the program require a new export - copy your own text over or keep it in the program "
       "(Project tabs) so that it is exported automatically."])
table(["Report chapter", "Filled from"],
      [["Cover, revision record, signatures", "Project › General (document no., revision, prepared / approved by), Revisions; DCO numbers, dates, functions and signatures are left blank"],
       ["1  Purpose (scope, objectives, context, team)", "Standard text with the device name; active risk profile and its rationale; Team. Clinical context = placeholder"],
       ["2  System description", "Placeholder for text and block diagram"],
       ["3  Intended purpose / intended use", "Project › Intended use (indication, contraindications, user characteristics table, use environment)"],
       ["4  Scope", "Project › Scope (boundaries, system states, interfaces, exclusions, assumptions)"],
       ["5  References", "Project › References: {R1} ... methodology, compliance references table"],
       ["6  Definitions", "Project › Safe state (operating environment, safe state); standard definitions and abbreviations"],
       ["7  Responsibility", "Standard text"],
       ["8  Qualitative and quantitative characteristics", "Project › Characteristics (questions / answers table; empty answers are highlighted)"],
       ["9  Hazard identification", "Standard method text (9.1-9.3); 9.4 Project › Hazard domains (not applicable struck through, additions bold / underlined)"],
       ["10  Risk assessment method", "Settings › severity and likelihood scales; Risk Matrix (coloured matrix, class definitions)"],
       ["11  Hazard analysis", "Hazards (dropped hazards struck through)"],
       ["12  Risk analysis", "Column legend; Analysis in the template layout (merged hazard / cause / source cells, coloured risk classes); bundle rationales; HC and RC lists"],
       ["13  Risk metrics", "13.1 hazardous situations, 13.2 / 13.3 RPN before / after, 13.4 mitigations, 13.5 hazard causes, 13.6 risk reduction, 13.7 risk classes"],
       ["14  Risk cluster metrics", "Word charts: unmitigated and mitigated risk distribution (bubbles on the active risk matrix), risk reduction distribution with data table"],
       ["15  Risks evaluated in consensus standards", "Project › References (rows with a Consideration)"],
       ["16  Essential performance", "Standard text; Project › Ess. performance"],
       ["17 / 18  Software description, IEC 62304", "Project › Software; standard IEC 62304 text"],
       ["19 / 20  Residual risk, risk-benefit", "Standard text with the results of the analysis (open IT lines are listed); summary = placeholder"],
       ["21  Attachments", "Placeholder"]], [0.33, 0.67])
img("word_cover.png", "Figure 13f - Word report: cover page", width=3.0 * inch, maxh=4.2 * inch)
img("word_analysis.png", "Figure 13g - Word report: risk analysis table in the template layout", maxh=6.4 * inch)
img("word_metrics.png", "Figure 13h - Word report: risk metrics", width=3.2 * inch, maxh=4.4 * inch)
img("word_cluster.png", "Figure 13i - Word report: risk cluster metrics (Word charts)", width=3.6 * inch, maxh=5.0 * inch)
box("note", "The charts are real Word charts: right-click › Format to change colours or sizes. Their numbers are stored in the document (no link to Excel); "
            "'Edit Data' is not available - export again after changes. The matrix behind the bubbles is the active risk profile.")

h2("7.5  Releasing a revision")
steps(["Resolve or accept all points on <b>Checks</b>; close or plan all <b>Actions</b>.",
       "Update <b>Project › General</b> (Revision, Date, Approved by) and add a row in <b>Revisions</b>.",
       "Click <b>Create PDF</b> and file the PDF in the risk management file / design history file - or click <b>Word report</b>, complete the placeholders and release the Word document through your document control.",
       "Click <b>Save copy as</b> to keep the project file of the released revision (e.g. 'Project_HRA_RevB.hra')."])

# ---------------------------------------------------------------- 8
h1("8  Interpreting the results")
h2("8.1  Dashboard")
table(["Figure", "Meaning", "Target / what to do"],
      [["Hazards (active)", "Active hazardous situations; dropped and not analysed hazards in the small text", "0 'not analysed' before release"],
       ["Risk lines (bundles)", "Number of technical sources with rated risk; causes and unique causes below", "Each active hazard has at least one line"],
       ["Risk control measures", "Number of measures; unique measures; measures creating new hazards", "New hazards must be added and analysed"],
       ["Average RPN before / after", "Mean S × L over all risk lines with min / median / max", "After clearly lower than before; trend between revisions"],
       ["Intolerable residual risks", "Risk lines whose residual class is IT; lines without residual rating below", "0 - otherwise further control or documented benefit-risk"],
       ["Open checks", "Number of open points on page Checks", "As low as possible; remaining points justified"],
       ["Overall residual risk acceptable?", "YES only if no line is IT after control, every line has a residual rating and every active hazard is analysed", "YES before release (supports ISO 14971 clause 8)"],
       ["Risk matrices", "Number of risk lines per severity / likelihood cell before and after control, on the colours of the active profile", "Counts move to the left / green after control"],
       ["Risk class per risk line", "Counts of IT / ALARP / AFAP / BA before and after", "IT after = 0"],
       ["Mitigation strategy / Allocation", "Number of measures per MS code and allocation", "Preference for A and M; few measures relying only on R"]], [0.24, 0.44, 0.32])
h2("8.2  Risk charts")
img("risk_charts.png", "Figure 14 - Risk Charts page")
bullets(["<b>Bubble charts</b>: rows = severity (5 at the top), columns = likelihood (1 left). Each bubble shows the number of risk lines in that cell; its area grows with the number. "
         "The background is the active risk matrix. Compare left (before) and right (after): bubbles should move <b>to the left</b> (lower likelihood) and out of the red cells.",
         "Severity normally does not change through risk control in SSI HRA (it is a property of the hazardous situation); measures that reduce severity are documented in the rationale or by a separate hazardous situation.",
         "<b>Risk reduction histogram</b>: how many risk lines improved by how many RPN points. Lines at RR = 0 had no improvement - check whether this is justified (e.g. already broadly acceptable) "
         "or whether measures are missing. Large values identify the most effective bundles."])
h2("8.3  Hazards table")
bullets(["<b># Causes / # Controls</b>: analysis depth per hazard - very few causes for a severe hazard can indicate an incomplete analysis.",
         "<b>Max RPN before / after</b> and <b>Residual risk</b>: worst risk line of the hazard - use it to prioritise reviews."])
h2("8.4  RC / HC lists")
p("The RC list is the checklist for requirements and verification: every RC should be traced to a requirement and have a verification. "
  "'# Uses' shows measures that protect against several hazards (high importance). The HC list shows causes that affect several hazards (common causes). "
  "RC / HC numbers follow the order of the analysis - quote them only from a released PDF.")
h2("8.5  What to do with each residual risk class")
p("With the regulatory basis <b>EU MDR</b> only IT and AFAP occur; ALARP and BA appear only with the basis ISO 14971 / FDA.")
table(["Residual class", "Interpretation", "Action"],
      [["IT", "Not acceptable", "Add / improve measures (design first), re-estimate; if impossible, documented benefit-risk analysis and R/B = *; otherwise the design cannot be released."],
       ["ALARP", "Acceptable after reduction as far as reasonably practicable", "Document why further reduction is not practicable (not accepted under EU MDR for economic reasons)."],
       ["AFAP", "Acceptable after reduction as far as possible", "Document that all possible measures are applied without adversely affecting the benefit-risk ratio; disclose significant residual risks in the IFU."],
       ["BA", "Broadly acceptable", "No action; keep under post-market surveillance."]], [0.15, 0.3, 0.55],
      styles=[("BACKGROUND", (0, i + 1), (0, i + 1), colors.HexColor(RISK[c][0])) for i, c in enumerate(["IT", "ALARP", "AFAP", "BA"])] + [("TEXTCOLOR", (0, 1), (0, 1), colors.white)])
h2("8.6  Messages on the page Checks")
table(["Message", "Meaning", "How to fix"],
      [["Severity missing", "Active hazard without severity", "Hazards: choose the severity"],
       ["Hazard not analysed", "Active hazard without risk line", "Analysis: + First risk line"],
       ["Cause missing", "Risk line without hazard cause", "Enter the cause"],
       ["No risk control measure", "Risk line without measures", "+ Measure, or justify (e.g. broadly acceptable)"],
       ["Pre / Post likelihood missing", "Risk line not rated before / after control", "Choose the likelihood"],
       ["Post L > pre L", "Likelihood after control higher than before", "Check the entries"],
       ["Software cause: likelihood before should be L5", "Cause / source is software but the likelihood before risk control was lowered", "Set L5 (IEC 62304) or reword the cause if it is not software"],
       ["Severity after risk control higher than hazard severity", "Severity after was set higher than the hazard severity", "Set 'same as hazard' or correct the hazard severity"],
       ["Residual risk intolerable", "Residual class IT", "See 8.5"],
       ["New hazard - add to Hazards", "A measure has NH? = Y", "Add the new hazard and analyse it"],
       ["Measure missing", "Empty row in the measure table", "Enter the measure or delete the row"],
       ["Verification missing", "Measure without verification reference", "Enter the test report / requirement ID"]], [0.28, 0.36, 0.36])

h2("8.7  Residual risk and risk-benefit conclusion")
p("The report ends with the evaluation of the residual risk and the benefit-risk conclusion (ISO 14971 clauses 7.3, 7.4 and 8). Use the Dashboard (overall residual "
  "risk acceptable? YES / NO), the Risk Charts and the hazards table as evidence.")
h3("Residual risk")
p("Hazards can usually only be reduced to an acceptable level, not eliminated. The residual risk of each hazard is the risk class of its mitigated risk lines "
  "(column <i>Residual</i> of the hazards table; risk class after risk control in the analysis). Typical wording: <i>'Through design, inspection, verification and "
  "validation activities and the user documentation, the risks of all identified hazards have been reduced as far as possible (AFAP). The residual risk of each hazard "
  "is defined by the mitigated risk parameters in the risk analysis table. No risk remains intolerable.'</i> If an IT line remains, the statement must name it and refer "
  "to its benefit-risk analysis (R/B = *).")
h3("Risk-benefit")
p("State that the benefit of the intended use outweighs the overall residual risk. Typical wording: <i>'The hazard analysis shows that all hazards have been sufficiently "
  "mitigated for the clinical environment and are controlled so that critical system behaviour is unlikely, even under single-fault conditions. No hazardous situation "
  "was evaluated as unacceptable after risk control; the hazards have been mitigated as far as possible. Hazards were resolved through at least one of: system design, "
  "hardware design, software design, development design controls and quality system procedures, operator knowledge, operator training, labelling. Like all medical "
  "devices, the device carries some residual risk; compared with the potential benefits of its application this residual risk is acceptable. The device has an acceptable "
  "safety profile.'</i>")
p("The <b>Word report</b> (7.4) contains this wording in chapters 19 and 20 and lists any remaining intolerable risk lines automatically.")
box("warn", "Write the conclusion only when the Dashboard shows 'Overall residual risk acceptable? YES', every intolerable line has a documented benefit-risk decision and "
            "all significant residual risks are disclosed in the accompanying documents (ISO 14971 clause 8).")

# ---------------------------------------------------------------- 9
h1("9  Typical workflows")
h2("9.1  New device")
steps(["New project › Settings › Risk Matrix (profile) › Project (data, team, intended use, scope, references, safe state).",
       "Answer the Characteristics questions and go through the Hazard domains checklist.",
       "Hazard identification workshop: enter hazards with severity.",
       "Analysis workshop: causes, technical sources, likelihood before, measures, likelihood after per bundle.",
       "Assign verification references as soon as tests exist; track open points in Actions.",
       "Define the essential performance and the software systems once the risk control measures are known.",
       "Review Checks, Dashboard and Risk Charts; write the residual risk and risk-benefit conclusion (8.7); Create PDF for the design review."])
h2("9.2  Moving an existing Excel analysis")
steps(["Import Excel and select the workbook (template v4.x or legacy v3.1).",
       "Check the import summary, the Dashboard figures against the Excel Dashboard, and the hazard numbering.",
       "Review the risk profile (older files are imported as 'Imported matrix') and the allocation list.",
       "Work through Checks; continue the analysis in SSI HRA only (do not edit the Excel file in parallel)."])
h2("9.3  Design change, review or post-market update")
steps(["Save copy as (frozen state before the change).",
       "Add new hazards (Insert hazard above where logical), new risk lines or measures; adjust likelihoods with production / field data.",
       "Add a revision row, Create PDF, file it with the change documentation."])

# ---------------------------------------------------------------- 10
h1("10  Troubleshooting and FAQ")
table(["Question / problem", "Answer"],
      [["Windows shows 'Windows protected your PC'", "More info › Run anyway (installer not code-signed)."],
       ["Excel shows 'Macros have been disabled' for the template export", "Click Enable Content (or right-click the file › Properties › Unblock). Formulas work without macros; the buttons need them."],
       ["Two spellings of the same cause / measure", "Terms &amp; Spelling › Similar entries › Keep A / Keep B."],
       ["'The project is in use on ...'", "Close the project on the other PC. Open anyway only if that session has ended (crash); the marker expires after 12 h."],
       ["A value cannot be entered", "Calculated columns cannot be edited; a hazardous situation must be unique and not empty."],
       ["The risk class is empty", "Severity of the hazard or the likelihood of the risk line is missing."],
       ["All classes changed suddenly", "The regulatory basis or the active risk profile was changed (Risk Matrix). Select the intended basis / profile again."],
       ["No BA / ALARP results although the profile has such cells", "The regulatory basis is EU MDR - these cells are evaluated as AFAP (intended)."],
       ["The PDF / Excel file cannot be written", "A file with the same name is open in a viewer or in Excel - close it or choose another name."],
       ["How do I undo a mistake?", "Edit the value back. For larger mistakes use Backup / Restore and restore the newest backup before the mistake."],
       ["Can two people work on one project?", "Not at the same time. Use one project file per person / topic, or agree who edits when."],
       ["Where is the manual inside the program?", "Page Help (short version of this guide)."],
       ["Is the Excel template still usable?", "Yes. Excel and the program are independent; do not edit the same analysis in both."]], [0.36, 0.64])

# ---------------------------------------------------------------- appendices
h1("Appendix A  Default severity and likelihood scales")
table(["Level", "Severity", "Definition"],
      [["1", "Negligible", "Limited (transient, minor impairment or complaints); temporary discomfort; resolves without treatment."],
       ["2", "Minor", "Reversible without medical intervention; may temporarily limit daily activities."],
       ["3", "Intervention necessary", "Requires or can be expected to require medical or surgical intervention, incl. hospitalisation."],
       ["4", "Permanent", "Permanent impairment of a body function or permanent damage to a body structure."],
       ["5", "Life-threatening", "Death has or could occur; threat to life requires immediate professional medical intervention."]], [0.08, 0.22, 0.7])
table(["Level", "Likelihood", "Definition"],
      [["1", "Improbable (O1)", "So remote that the event is not expected to occur during the lifetime of the device."],
       ["2", "Remote (O2)", "Unlikely to occur during product use."], ["3", "Occasional (O3)", "Occasional occurrence during product use."],
       ["4", "Probable (O4)", "Moderate probability of occurrence during product use."], ["5", "Frequent (O5)", "High probability; failure mode almost certain to occur."]],
      [0.08, 0.22, 0.7])
p("Both scales can be adapted per project (Settings). Where quantitative data exist, define probability ranges for each level in the Risk Management Plan.")
h1("Appendix B  Risk acceptability profiles")
p("Rows = severity, columns = likelihood. The profiles are proposals and must be confirmed in the Risk Management Plan. "
  "The tables show the classes as stored (ISO 14971 / FDA basis). With the regulatory basis <b>EU MDR</b> every ALARP or BA cell is evaluated as <b>AFAP</b>.")
for name, rows in (("High risk / high benefit (life-supporting devices)", ["AFAP AFAP IT IT IT", "AFAP AFAP AFAP IT IT", "AFAP AFAP AFAP IT IT", "AFAP AFAP AFAP AFAP IT", "AFAP AFAP AFAP AFAP AFAP"]),
                   ("Medium risk / high benefit", ["AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "AFAP AFAP AFAP IT IT", "BA AFAP AFAP AFAP IT", "BA BA AFAP AFAP AFAP"]),
                   ("Medium risk / low benefit", ["IT IT IT IT IT", "AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "BA AFAP AFAP IT IT", "BA BA AFAP AFAP IT"]),
                   ("High risk / low (no) benefit - donor", ["AFAP IT IT IT IT", "AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "AFAP AFAP IT IT IT", "BA AFAP AFAP IT IT"]),
                   ("Low risk / medium benefit", ["AFAP IT IT IT IT", "AFAP AFAP IT IT IT", "BA AFAP AFAP IT IT", "BA BA AFAP AFAP IT", "BA BA BA AFAP AFAP"])):
    matrix_table(rows, name)
h1("Appendix C  Excel import - what is taken over")
table(["Excel (template v4.x)", "SSI HRA"],
      [["Title B4:B12, team from row 27", "Project › General, Team"], ["Revisions, Scope", "Revisions, Project text boxes (one item per line); 'Applicable standards' → References"],
       ["Settings lists and scales", "Settings"], ["Risk Matrix profiles (v4.3+) or single matrix (v4.0-4.2)", "Risk Matrix profiles; active profile"],
       ["Hazards (ID, status, domain, situation, description, harm, latency, severity, rationale)", "Hazards (same order and numbering)"],
       ["Analysis rows (inputs A, E-G, K-P, U-Y)", "Risk lines (consecutive equal hazard / cause / source) with their measures"],
       ["Actions", "Actions"]], [0.55, 0.45])
table(["Excel (legacy v3.1)", "SSI HRA"],
      [["Hazards H-n incl. 'dropped' list", "Hazards; missing numbers as Dropped placeholders; dropped list as Dropped"],
       ["Analysis (HAZ#, cause, source, likelihoods, measures)", "Risk lines and measures (empty merged cells filled from above)"],
       ["Lists, Risk Table", "Settings, profile 'Imported matrix (v3.1)'"], ["Title team, Scope", "Team, Scope"]], [0.55, 0.45])
h1("Appendix D  Quick reference")
table(["Task", "How"],
      [["New / open / import project", "Top bar: New, Open, Import Excel (or Welcome screen)"], ["Choose acceptability criteria", "Risk Matrix › Regulatory basis + Active risk profile"],
       ["Report content", "Project tabs: Intended use, Scope, References, Safe state, Characteristics, Hazard domains, Ess. performance, Software"],
       ["Add hazard / insert in between", "Hazards › + Add hazard / Insert hazard above"], ["Remove hazard", "Hazards › Drop / reactivate (keeps it documented) or DEL (deletes it)"],
       ["Add cause / risk line", "Analysis › + Cause / + Risk line"], ["Add measure", "Analysis › + Measure (or Insert above)"],
       ["Rate the bundle", "Analysis › Likelihood after (whole bundle) + bundle rationale"], ["See everything as table", "Analysis › Table view"],
       ["Find gaps", "Checks (double-click to jump)"], ["Results", "Dashboard, Risk Charts, RC / HC"],
       ["Rename hazard / cause / source", "Analysis tree › double-click (or F2)"], ["Delete any line", "Red DEL button of the row / tree line"],
       ["Same wording everywhere", "Pick suggested entries; Terms &amp; Spelling for near-duplicates and spelling"],
       ["PDF / Excel / Word", "Create PDF / Export Excel / Excel template v4.8 / Word report (top bar)"], ["Frozen copy", "Save copy as"], ["Help", "Help page"], ["Backup / undo", "Backup / Restore page"], ["Version, licenses", "About page"]], [0.35, 0.65])

h1("Appendix E  License and copyright")
p("SSI HRA, the HRA Excel template and this user guide: Copyright (c) 2026 System Safety, Inc., released under the MIT License:")
for para in open(os.path.join(ROOT, "LICENSE")).read().split("\n\n"):
    story.append(Paragraph(" ".join(para.split()), ParagraphStyle("lic", parent=S["body"], fontSize=8.6, leading=11.5, leftIndent=12)))
h2("E.1  Third-party components in the installed program")
table(["Component", "License", "Source"],
      [["Slint 1.19 (user interface)", "Slint Royalty-free Desktop, Mobile and Web Applications License 2.0 ('Made with Slint')", "slint.dev"],
       ["rusqlite / SQLite", "MIT / public domain", "sqlite.org"], ["calamine, printpdf, rfd, zip", "MIT License", "crates.io"],
       ["rust_xlsxwriter, serde, regex, chrono", "MIT / Apache-2.0", "crates.io"], ["DejaVu fonts", "Bitstream Vera license", "dejavu-fonts.github.io"],
       ["Spelling word list (from pyspellchecker)", "MIT License", "github.com/barrust/pyspellchecker"]], [0.3, 0.45, 0.25])
p("The files LICENSE.txt and THIRD_PARTY_NOTICES.txt are installed in the program folder; the license texts are also shown at the end of the page <b>Help</b>. "
  "The third-party licenses do not restrict the MIT license of the SSI HRA source code.")

doc = Doc(OUT)
doc.multiBuild(story)
print("written", OUT)
