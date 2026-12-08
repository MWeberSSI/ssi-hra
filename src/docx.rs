//! SSI HRA - export of the complete HRA report as an MS Word document (.docx). Created 2026-12-01 (UTC+7).
//! Outline, format and statistics follow the classic HRA report template: cover page, revision record, signatures,
//! table of contents, chapters 1-21, risk metrics tables and native Word charts (bubble charts on the risk matrix,
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! risk reduction bar chart). Project-specific text that the program does not hold is left as yellow placeholders.
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # How a .docx file is made without Word (for beginners)
//!
//! A Word file is a ZIP archive of XML files ("Office Open XML"). The important parts:
//!
//! ```text
//! [Content_Types].xml          which file has which type
//! _rels/.rels                  points to word/document.xml and the document properties
//! word/document.xml            the text: paragraphs <w:p>, runs <w:r> (text pieces with one format), tables <w:tbl>
//! word/_rels/document.xml.rels ids (rIdImg1, rIdChart1, ...) -> images, charts, headers, footers
//! word/styles.xml              paragraph styles (Heading1..4 with automatic numbering, TableText, Caption ...)
//! word/numbering.xml           chapter numbering 1 / 1.1 / 1.1.1 and the bullet list
//! word/header1.xml, footer1.xml   page header (logo, title, doc no., "Page x of y") and footer; *2 = first page
//! word/media/*.png             logo and chart backgrounds
//! word/charts/chartN.xml       native Word charts (editable in Word) with their data inside
//! ```
//!
//! This module writes all of these as text: `Doc` collects the body XML with small helpers (paragraph, heading,
//! bullet, placeholder, image, chart), `T` builds tables (column widths, header rows repeated on each page, merged
//! cells), and `export_docx` writes the chapters and finally the ZIP package.
//!
//! Units: Word measures page sizes and table widths in **twips** (1/20 pt = 1/1440 inch), font sizes in **half points**
//! (22 = 11 pt), and drawings in **EMU** (914400 per inch, so 635 EMU per twip).
//!
//! The table of contents is a Word field; Word fills it when the user chooses "Update field" (settings.xml also asks
//! Word to update fields on opening).
use crate::db::{Db, Row};
use crate::logic::{self, Flat};
use crate::p;
use crate::report;
use std::collections::HashMap;
use std::io::Write;

// Logo for the cover page and header; the bold DejaVu font is used to draw the class codes into the risk-matrix image.
static LOGO: &[u8] = include_bytes!("../assets/ssi_logo.png");
static FONT_B: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");

// page geometry (A4, margins like the template) in twips
// A4 width 210 mm = 11906 twips; left / right margin 1.25 / 1 inch; TEXT_W = usable text width.
const PAGE_W: i64 = 11906;
const MARG_L: i64 = 1800;
const MARG_R: i64 = 1440;
const TEXT_W: i64 = PAGE_W - MARG_L - MARG_R; // 8666
const EMU_PER_TWIP: i64 = 635;

// template colours
// Header fill colours of the template: yellow (risk control block), grey-blue, light green (pre-mitigation), blue.
const YELLOW_HD: &str = "FFD966";
const GREY_HD: &str = "D9E1F2";
const GREEN_HD: &str = "E2EFDA";
const BLUE_HD: &str = "4472C4";

/// Cell fill colour of a risk class in the Word report (the classic template colours: red, orange, yellow, green).
pub fn class_fill(code: &str) -> Option<&'static str> {
    match code {
        "IT" => Some("FF0000"),
        "ALARP" => Some("FFC000"),
        "AFAP" => Some("FFFF00"),
        "BA" => Some("00B050"),
        _ => None,
    }
}

/// Escapes & < > " for XML text and attributes.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

// ------------------------------------------------------------------ runs and paragraphs
#[derive(Clone, Default)]
/// Character format of a run: bold, italic, underline, strike-through, size in half points, colour (hex), yellow highlight.
struct F {
    b: bool,
    i: bool,
    u: bool,
    strike: bool,
    sz: Option<u32>, // half points
    color: Option<&'static str>,
    hl: bool,
}

/// One or more runs for text `t` with format `f`; line breaks in the text become `<w:br/>` (a line break in the same paragraph).
fn run(t: &str, f: &F) -> String {
    let mut pr = String::new();
    if f.b { pr.push_str("<w:b/>"); }
    if f.i { pr.push_str("<w:i/>"); }
    if f.strike { pr.push_str("<w:strike/>"); }
    if let Some(c) = f.color { pr.push_str(&format!("<w:color w:val=\"{c}\"/>")); }
    if let Some(s) = f.sz { pr.push_str(&format!("<w:sz w:val=\"{s}\"/><w:szCs w:val=\"{s}\"/>")); }
    if f.hl { pr.push_str("<w:highlight w:val=\"yellow\"/>"); }
    if f.u { pr.push_str("<w:u w:val=\"single\"/>"); }
    let rpr = if pr.is_empty() { String::new() } else { format!("<w:rPr>{pr}</w:rPr>") };
    let mut out = String::new();
    for (i, line) in t.split('\n').enumerate() {
        if i > 0 { out.push_str(&format!("<w:r>{rpr}<w:br/></w:r>")); }
        out.push_str(&format!("<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(line)));
    }
    out
}

/// Paragraph properties: style id, alignment (left / center / right / both) and any extra XML (e.g. page break before).
fn ppr(style: &str, jc: Option<&str>, extra: &str) -> String {
    let mut s = String::new();
    if !style.is_empty() { s.push_str(&format!("<w:pStyle w:val=\"{style}\"/>")); }
    s.push_str(extra);
    if let Some(j) = jc { s.push_str(&format!("<w:jc w:val=\"{j}\"/>")); }
    if s.is_empty() { String::new() } else { format!("<w:pPr>{s}</w:pPr>") }
}

/// The document being built: `body` = XML of all paragraphs and tables; `charts` = chart XML parts and their optional
/// background images (risk matrix); `images` = PNG files referenced as rIdImg1, rIdImg2 ...; `docpr` = running id that
/// every drawing object in Word must have (unique).
struct Doc {
    body: String,
    charts: Vec<String>,
    chart_imgs: Vec<Option<Vec<u8>>>,
    images: Vec<Vec<u8>>, // media for document.xml (image index -> rIdImgN)
    docpr: u32,
}

impl Doc {
    // Body helpers: raw XML, plain paragraph, formatted paragraph, heading of level 2-4, chapter heading (new page),
    // bullet item / list, empty paragraph, centred caption.
    fn raw(&mut self, x: &str) { self.body.push_str(x); }
    fn p(&mut self, t: &str) { self.body.push_str(&format!("<w:p>{}</w:p>", run(t, &F::default()))); }
    fn pf(&mut self, t: &str, f: F) { self.body.push_str(&format!("<w:p>{}</w:p>", run(t, &f))); }
    fn h(&mut self, lvl: u8, t: &str) { self.body.push_str(&format!("<w:p>{}{}</w:p>", ppr(&format!("Heading{lvl}"), None, ""), run(t, &F::default()))); }
    fn h1(&mut self, t: &str) {
        // every chapter on a new page, like the template
        self.body.push_str(&format!("<w:p>{}{}</w:p>", ppr("Heading1", None, "<w:pageBreakBefore/>"), run(t, &F::default())));
    }
    fn bullet(&mut self, t: &str) { self.body.push_str(&format!("<w:p>{}{}</w:p>", ppr("ListParagraph", None, "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"2\"/></w:numPr>"), run(t, &F::default()))); }
    fn bullets(&mut self, items: &[String]) { for x in items { self.bullet(x); } }
    fn empty(&mut self) { self.body.push_str("<w:p/>"); }
    fn caption(&mut self, t: &str) { self.body.push_str(&format!("<w:p>{}{}</w:p>", ppr("Caption", Some("center"), ""), run(t, &F::default()))); }
    /// yellow placeholder for project-specific text + blank lines to write in
    fn ph(&mut self, hint: &str, lines: usize) {
        self.body.push_str(&format!("<w:p>{}</w:p>", run(&format!("[{hint}]"), &F { hl: true, i: true, ..Default::default() })));
        for _ in 0..lines { self.empty(); }
    }
    /// text lines from the program, or a placeholder when empty
    fn lines_or_ph(&mut self, txt: &str, hint: &str, as_bullets: bool) {
        let items: Vec<String> = txt.lines().map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        if items.is_empty() {
            self.ph(hint, 2);
        } else if as_bullets && items.len() > 1 {
            self.bullets(&items);
        } else {
            for x in items { self.p(&x); }
        }
    }
    /// Hard page break.
    fn page_break(&mut self) { self.body.push_str("<w:p><w:r><w:br w:type=\"page\"/></w:r></w:p>"); }

    /// Inserts a PNG image `w_twips` wide (height from the image proportions), aligned left / center / right.
    fn image(&mut self, png: &[u8], w_twips: i64, align: &str) {
        let (pw, ph) = png_size(png);
        let cx = w_twips * EMU_PER_TWIP;
        let cy = cx * ph as i64 / pw.max(1) as i64;
        self.images.push(png.to_vec());
        let rid = format!("rIdImg{}", self.images.len());
        self.docpr += 1;
        let id = self.docpr;
        self.body.push_str(&format!("<w:p>{}<w:r>{}</w:r></w:p>", ppr("", Some(align), ""), inline_pic(&rid, cx, cy, id)));
    }
    /// Inserts a native Word chart (chart XML part) of the given size; `bg` = optional background picture of the plot area.
    fn chart(&mut self, xml: String, bg: Option<Vec<u8>>, w_twips: i64, h_twips: i64) {
        self.charts.push(xml);
        self.chart_imgs.push(bg);
        let rid = format!("rIdChart{}", self.charts.len());
        self.docpr += 1;
        let (cx, cy, id) = (w_twips * EMU_PER_TWIP, h_twips * EMU_PER_TWIP, self.docpr);
        self.body.push_str(&format!(
            "<w:p>{}<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/>\
             <wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/><wp:docPr id=\"{id}\" name=\"Chart {id}\"/><wp:cNvGraphicFramePr/>\
             <a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
             <c:chart xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" r:id=\"{rid}\"/></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>",
            ppr("", Some("center"), "")));
    }
}

/// DrawingML XML of an inline picture: relationship id, size in EMU and unique drawing id.
fn inline_pic(rid: &str, cx: i64, cy: i64, id: u32) -> String {
    format!("<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
        <wp:docPr id=\"{id}\" name=\"Picture {id}\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
        <a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
        <pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"image{id}.png\"/><pic:cNvPicPr/></pic:nvPicPr>\
        <pic:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
        <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing>")
}

/// Width and height of a PNG, read from its IHDR header (bytes 16-23, big-endian).
fn png_size(png: &[u8]) -> (u32, u32) {
    if png.len() > 24 {
        let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
        let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
        (w, h)
    } else {
        (1, 1)
    }
}

// ------------------------------------------------------------------ tables
#[derive(Clone, Default)]
/// One table cell: text `t` with format `f`, fill colour, `span` = columns covered, `vm` = vertical merge (0 none,
/// 1 = first cell of a merged block, 2 = continuation - shown empty), alignment `jc`, or several paragraphs in `lines`.
struct C {
    t: String,
    f: F,
    fill: Option<String>,
    span: usize,
    vm: u8, // 0 none, 1 restart, 2 continue
    jc: Option<&'static str>,
    lines: Vec<(String, F)>, // optional multi-paragraph content
}

// Cell constructors: plain, bold, header (bold, centred, filled).
fn c(t: impl Into<String>) -> C { C { t: t.into(), span: 1, ..Default::default() } }
fn cb(t: impl Into<String>) -> C { C { f: F { b: true, ..Default::default() }, ..c(t) } }
fn hd(t: impl Into<String>, fill: &str) -> C { C { fill: Some(fill.into()), jc: Some("center"), ..cb(t) } }

/// A table: column widths in twips, rows of cells, number of header rows (repeated on every page), font size (half points),
/// indent (negative = into the left margin, for the wide analysis table) and border colour.
struct T {
    widths: Vec<i64>,
    rows: Vec<Vec<C>>,
    header_rows: usize,
    sz: u32,
    indent: i64,
    border: &'static str,
}

impl T {
    /// Empty table with black borders.
    fn new(widths: &[i64], sz: u32) -> T { T { widths: widths.to_vec(), rows: vec![], header_rows: 0, sz, indent: 0, border: "000000" } }
    /// The table as WordprocessingML: fixed layout with the given grid, rows that never split across pages
    /// (`cantSplit`), header rows marked `tblHeader`, cells with width / span / merge / fill. A tiny empty paragraph follows,
    /// because Word needs a paragraph between two tables.
    fn xml(&self) -> String {
        let tw: i64 = self.widths.iter().sum();
        let b = self.border;
        let mut s = format!("<w:tbl><w:tblPr><w:tblW w:w=\"{tw}\" w:type=\"dxa\"/><w:tblInd w:w=\"{}\" w:type=\"dxa\"/>\
            <w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{b}\"/><w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{b}\"/>\
            <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{b}\"/><w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{b}\"/>\
            <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{b}\"/><w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"{b}\"/></w:tblBorders>\
            <w:tblLayout w:type=\"fixed\"/><w:tblCellMar><w:left w:w=\"57\" w:type=\"dxa\"/><w:right w:w=\"57\" w:type=\"dxa\"/></w:tblCellMar>\
            <w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>", self.indent);
        for w in &self.widths { s.push_str(&format!("<w:gridCol w:w=\"{w}\"/>")); }
        s.push_str("</w:tblGrid>");
        for (ri, r) in self.rows.iter().enumerate() {
            s.push_str("<w:tr>");
            let mut trpr = String::from("<w:cantSplit/>");
            if ri < self.header_rows { trpr.push_str("<w:tblHeader/>"); }
            s.push_str(&format!("<w:trPr>{trpr}</w:trPr>"));
            let mut col = 0;
            for cell in r {
                let span = cell.span.max(1);
                let w: i64 = self.widths[col..(col + span).min(self.widths.len())].iter().sum();
                col += span;
                let mut tcpr = format!("<w:tcW w:w=\"{w}\" w:type=\"dxa\"/>");
                if span > 1 { tcpr.push_str(&format!("<w:gridSpan w:val=\"{span}\"/>")); }
                match cell.vm { 1 => tcpr.push_str("<w:vMerge w:val=\"restart\"/>"), 2 => tcpr.push_str("<w:vMerge/>"), _ => {} }
                if let Some(f) = &cell.fill { tcpr.push_str(&format!("<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{f}\"/>")); }
                tcpr.push_str("<w:vAlign w:val=\"center\"/>");
                s.push_str(&format!("<w:tc><w:tcPr>{tcpr}</w:tcPr>"));
                let pp = ppr("TableText", cell.jc, "");
                if cell.vm == 2 {
                    s.push_str(&format!("<w:p>{pp}</w:p>"));
                } else if !cell.lines.is_empty() {
                    for (t, f) in &cell.lines {
                        let f2 = F { sz: f.sz.or(Some(self.sz)), ..f.clone() };
                        s.push_str(&format!("<w:p>{pp}{}</w:p>", run(t, &f2)));
                    }
                } else {
                    let f2 = F { sz: cell.f.sz.or(Some(self.sz)), ..cell.f.clone() };
                    s.push_str(&format!("<w:p>{pp}{}</w:p>", run(&cell.t, &f2)));
                }
                s.push_str("</w:tc>");
            }
            s.push_str("</w:tr>");
        }
        s.push_str("</w:tbl><w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"120\" w:lineRule=\"exact\"/><w:rPr><w:sz w:val=\"4\"/></w:rPr></w:pPr></w:p>");
        s
    }
}

/// scale relative widths to the text width
fn widths(rel: &[f64], total: i64) -> Vec<i64> {
    let sum: f64 = rel.iter().sum();
    rel.iter().map(|x| (x / sum * total as f64).round() as i64).collect()
}

/// Number with 2 decimals, "-" for None (statistics tables).
fn fmt2(v: Option<f64>) -> String { v.map(|x| format!("{x:.2}")).unwrap_or_else(|| "-".into()) }

/// small two-column statistics table like the template (label | value)
fn stat_table(d: &mut Doc, rows: &[(&str, String)]) {
    let mut t = T::new(&[2900, 700], 18);
    for (l, v) in rows {
        t.rows.push(vec![c(*l), C { jc: Some("right"), ..c(v.clone()) }]);
    }
    d.raw(&t.xml());
    d.raw("<w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\"/></w:pPr></w:p>");
}

// ------------------------------------------------------------------ risk matrix background image (PNG)
/// Draws the active risk matrix as a 1000 x 600 pixel PNG: 5 x 5 coloured cells with white borders and the class code
/// in each cell (glyphs rendered with ab_glyph and blended in dark grey). It is the background of the bubble charts, so
/// the bubbles appear on top of the matrix like in the Excel template.
fn matrix_png(mx: &logic::Matrix) -> Vec<u8> {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let (w, h) = (1000usize, 600usize);
    let mut px = vec![255u8; w * h * 3];
    let (cw, ch) = (w / 5, h / 5);
    let font = FontRef::try_from_slice(FONT_B).ok();
    for row in 0..5 {
        let s = 5 - row as i64;
        for l in 1..=5i64 {
            let code = mx.get(&(s, l)).cloned().unwrap_or_default();
            let hex = class_fill(&code).unwrap_or("FFFFFF");
            let rgb = [u8::from_str_radix(&hex[0..2], 16).unwrap_or(255), u8::from_str_radix(&hex[2..4], 16).unwrap_or(255),
                       u8::from_str_radix(&hex[4..6], 16).unwrap_or(255)];
            let (x0, y0) = ((l as usize - 1) * cw, row * ch);
            for y in y0..y0 + ch {
                for x in x0..x0 + cw {
                    let border = x == x0 || y == y0 || x == x0 + cw - 1 || y == y0 + ch - 1;
                    let o = (y * w + x) * 3;
                    let col = if border { [255, 255, 255] } else { rgb };
                    px[o..o + 3].copy_from_slice(&col);
                }
            }
            if let (Some(f), false) = (&font, code.is_empty()) {
                let scale = PxScale::from(46.0);
                let sf = f.as_scaled(scale);
                let tw: f32 = code.chars().map(|ch_| sf.h_advance(f.glyph_id(ch_))).sum();
                let mut cx = x0 as f32 + (cw as f32 - tw) / 2.0;
                let base = y0 as f32 + ch as f32 / 2.0 + sf.ascent() / 2.0 - 4.0;
                for ch_ in code.chars() {
                    let g = f.glyph_id(ch_).with_scale_and_position(scale, ab_glyph::point(cx, base));
                    cx += sf.h_advance(f.glyph_id(ch_));
                    if let Some(og) = f.outline_glyph(g) {
                        let bb = og.px_bounds();
                        og.draw(|gx, gy, cov| {
                            let (x, y) = (bb.min.x as i64 + gx as i64, bb.min.y as i64 + gy as i64);
                            if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                                let o = (y as usize * w + x as usize) * 3;
                                for k in 0..3 {
                                    let v = px[o + k] as f32 * (1.0 - cov) + 60.0 * cov;
                                    px[o + k] = v as u8;
                                }
                            }
                        });
                    }
                }
            }
        }
    }
    // Encode the raw RGB pixels as PNG.
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut wr) = enc.write_header() {
            let _ = wr.write_image_data(&px);
        }
    }
    out
}

// ------------------------------------------------------------------ native Word charts
/// Text properties of chart axes / legend: 10 pt Arial, black.
const AX_TXT: &str = "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"1000\" b=\"0\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill><a:latin typeface=\"Arial\"/></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>";

/// Chart title / axis title text (size in 1/100 pt).
fn rich(t: &str, sz: u32, b: bool) -> String {
    format!("<c:tx><c:rich><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"{sz}\" b=\"{}\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill><a:latin typeface=\"Arial\"/></a:defRPr></a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"{sz}\" b=\"{}\"/><a:t>{}</a:t></a:r></a:p></c:rich></c:tx>",
            if b { 1 } else { 0 }, if b { 1 } else { 0 }, esc(t))
}

/// Literal number list of a chart series (the chart has its own data - no embedded Excel sheet needed).
fn num_cache(vals: &[f64]) -> String {
    let mut s = format!("<c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"{}\"/>", vals.len());
    for (i, v) in vals.iter().enumerate() { s.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{v}</c:v></c:pt>")); }
    s.push_str("</c:numLit>");
    s
}

/// XML declaration and the opening chartSpace element with the namespaces.
fn chart_head() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<c:chartSpace xmlns:c=\"http://schemas.openxmlformats.org/drawingml/2006/chart\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><c:date1904 val=\"0\"/><c:lang val=\"en-US\"/><c:roundedCorners val=\"0\"/>"
}

/// bubble chart "Unmitigated / Mitigated Risk Distribution" (x = likelihood, y = severity, background = risk matrix)
fn bubble_chart_xml(title: &str, counts: &HashMap<(i64, i64), usize>, color: &str) -> String {
    // One bubble per matrix cell at its centre (l - 0.5, s - 0.5); size = count, area-proportional (sizeRepresents=area).
    let (mut xs, mut ys, mut sz) = (vec![], vec![], vec![]);
    for s in 1..=5i64 {
        for l in 1..=5i64 {
            xs.push(l as f64 - 0.5);
            ys.push(s as f64 - 0.5);
            sz.push(*counts.get(&(s, l)).unwrap_or(&0) as f64);
        }
    }
    let axis = |id: u32, cross: u32, pos: &str, t: &str, lbl: &str| format!(
        "<c:valAx><c:axId val=\"{id}\"/><c:scaling><c:orientation val=\"minMax\"/><c:max val=\"5\"/><c:min val=\"0\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"{pos}\"/>\
         <c:title>{}<c:overlay val=\"0\"/></c:title><c:numFmt formatCode=\"0\" sourceLinked=\"0\"/><c:majorTickMark val=\"out\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"{lbl}\"/>\
         <c:spPr><a:ln w=\"3175\"><a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill></a:ln></c:spPr>{AX_TXT}<c:crossAx val=\"{cross}\"/><c:crosses val=\"autoZero\"/>\
         <c:crossBetween val=\"midCat\"/><c:majorUnit val=\"1\"/><c:minorUnit val=\"1\"/></c:valAx>", rich(t, 1100, true));
    format!("{}<c:chart><c:title>{}<c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/><c:plotArea><c:layout><c:manualLayout><c:layoutTarget val=\"inner\"/>\
        <c:xMode val=\"edge\"/><c:yMode val=\"edge\"/><c:x val=\"0.10\"/><c:y val=\"0.12\"/><c:w val=\"0.86\"/><c:h val=\"0.66\"/></c:manualLayout></c:layout>\
        <c:bubbleChart><c:varyColors val=\"0\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v>{}</c:v></c:tx>\
        <c:spPr><a:solidFill><a:srgbClr val=\"{color}\"><a:alpha val=\"85000\"/></a:srgbClr></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr><c:invertIfNegative val=\"0\"/>\
        <c:xVal>{}</c:xVal><c:yVal>{}</c:yVal><c:bubbleSize>{}</c:bubbleSize><c:bubble3D val=\"0\"/></c:ser>\
        <c:bubbleScale val=\"60\"/><c:showNegBubbles val=\"0\"/><c:sizeRepresents val=\"area\"/><c:axId val=\"500001\"/><c:axId val=\"500002\"/></c:bubbleChart>{}{}\
        <c:spPr><a:blipFill><a:blip r:embed=\"rIdBg\"/><a:stretch><a:fillRect/></a:stretch></a:blipFill><a:ln w=\"25400\"><a:noFill/></a:ln></c:spPr></c:plotArea>\
        <c:legend><c:legendPos val=\"b\"/><c:overlay val=\"0\"/>{AX_TXT}</c:legend><c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart>\
        <c:spPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr></c:chartSpace>",
        chart_head(), rich(title, 1400, true), esc(title), num_cache(&xs), num_cache(&ys), num_cache(&sz),
        axis(500001, 500002, "b", "Likelihood", "none"), axis(500002, 500001, "l", "Severity", "nextTo"))
}

/// column chart "Risk Reduction Distribution" with data table, like the template
fn rr_chart_xml(vals: &[usize]) -> String {
    // Show RR 0..n where n covers the last non-zero value but at least 14 categories.
    let n = vals.iter().rposition(|x| *x > 0).map(|i| i + 1).unwrap_or(1).max(14).min(vals.len());
    let cats: Vec<String> = (0..n).map(|i| i.to_string()).collect();
    let mut cat = format!("<c:strLit><c:ptCount val=\"{n}\"/>");
    for (i, x) in cats.iter().enumerate() { cat.push_str(&format!("<c:pt idx=\"{i}\"><c:v>{x}</c:v></c:pt>")); }
    cat.push_str("</c:strLit>");
    let v: Vec<f64> = vals[..n].iter().map(|x| *x as f64).collect();
    format!("{}<c:chart><c:title>{}<c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/><c:plotArea><c:layout/>\
        <c:barChart><c:barDir val=\"col\"/><c:grouping val=\"clustered\"/><c:varyColors val=\"0\"/><c:ser><c:idx val=\"0\"/><c:order val=\"0\"/><c:tx><c:v># Risk lines</c:v></c:tx>\
        <c:spPr><a:solidFill><a:srgbClr val=\"5B9BD5\"/></a:solidFill></c:spPr><c:invertIfNegative val=\"0\"/><c:cat>{cat}</c:cat><c:val>{}</c:val></c:ser>\
        <c:gapWidth val=\"95\"/><c:axId val=\"600001\"/><c:axId val=\"600002\"/></c:barChart>\
        <c:catAx><c:axId val=\"600001\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"b\"/><c:title>{}<c:overlay val=\"0\"/></c:title>\
        <c:numFmt formatCode=\"General\" sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>{AX_TXT}<c:crossAx val=\"600002\"/><c:crosses val=\"autoZero\"/>\
        <c:auto val=\"1\"/><c:lblAlgn val=\"ctr\"/><c:lblOffset val=\"100\"/><c:noMultiLvlLbl val=\"0\"/></c:catAx>\
        <c:valAx><c:axId val=\"600002\"/><c:scaling><c:orientation val=\"minMax\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"l\"/><c:majorGridlines><c:spPr><a:ln w=\"3175\"><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>\
        <c:title>{}<c:overlay val=\"0\"/></c:title><c:numFmt formatCode=\"0\" sourceLinked=\"0\"/><c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"nextTo\"/>{AX_TXT}\
        <c:crossAx val=\"600001\"/><c:crosses val=\"autoZero\"/><c:crossBetween val=\"between\"/></c:valAx>\
        <c:dTable><c:showHorzBorder val=\"1\"/><c:showVertBorder val=\"1\"/><c:showOutline val=\"1\"/><c:showKeys val=\"1\"/>{AX_TXT}</c:dTable><c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr></c:plotArea>\
        <c:plotVisOnly val=\"1\"/><c:dispBlanksAs val=\"gap\"/></c:chart><c:spPr><a:solidFill><a:srgbClr val=\"FFFFFF\"/></a:solidFill><a:ln><a:noFill/></a:ln></c:spPr></c:chartSpace>",
        chart_head(), rich("Risk Reduction Distribution", 1400, true), num_cache(&v), rich("Risk reduction (RPN before - RPN after)", 1000, true), rich("Number of risk lines", 1000, true))
}

// ------------------------------------------------------------------ package parts
/// styles.xml: Calibri 11 pt body text, Arial bold numbered headings 1-4, TOC levels, caption, list, table text, header, footer.
fn styles_xml() -> String {
    let h = |id: &str, name: &str, lvl: u8, sz: u32, u: bool, before: u32, after: u32| format!(
        "<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:keepNext/><w:numPr><w:ilvl w:val=\"{lvl}\"/><w:numId w:val=\"1\"/></w:numPr><w:spacing w:before=\"{before}\" w:after=\"{after}\"/><w:jc w:val=\"left\"/><w:outlineLvl w:val=\"{lvl}\"/></w:pPr>\
         <w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\" w:cs=\"Arial\"/><w:b/><w:bCs/><w:sz w:val=\"{sz}\"/><w:szCs w:val=\"{sz}\"/>{}</w:rPr></w:style>",
        if u { "<w:u w:val=\"single\"/>" } else { "" });
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
        <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:eastAsia=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\"/><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/><w:lang w:val=\"en-US\"/></w:rPr></w:rPrDefault>\
        <w:pPrDefault><w:pPr><w:spacing w:after=\"80\"/></w:pPr></w:pPrDefault></w:docDefaults>\
        <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/><w:pPr><w:jc w:val=\"both\"/></w:pPr><w:rPr><w:sz w:val=\"22\"/></w:rPr></w:style>\
        {}{}{}{}\
        <w:style w:type=\"paragraph\" w:styleId=\"TOCHeading\"><w:name w:val=\"TOC Heading\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:jc w:val=\"center\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/><w:b/><w:sz w:val=\"24\"/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"TOC1\"><w:name w:val=\"toc 1\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"440\"/><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"8656\"/></w:tabs><w:spacing w:before=\"120\" w:after=\"40\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:caps/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"TOC2\"><w:name w:val=\"toc 2\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"880\"/><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"8656\"/></w:tabs><w:spacing w:after=\"20\"/><w:ind w:left=\"240\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"TOC3\"><w:name w:val=\"toc 3\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:pPr><w:tabs><w:tab w:val=\"left\" w:pos=\"1320\"/><w:tab w:val=\"right\" w:leader=\"dot\" w:pos=\"8656\"/></w:tabs><w:spacing w:after=\"20\"/><w:ind w:left=\"480\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"Caption\"><w:name w:val=\"caption\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:before=\"60\" w:after=\"200\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"18\"/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"ListParagraph\"><w:name w:val=\"List Paragraph\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"40\"/><w:ind w:left=\"720\"/><w:jc w:val=\"left\"/></w:pPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"TableText\"><w:name w:val=\"Table Text\"/><w:basedOn w:val=\"Normal\"/><w:qFormat/><w:pPr><w:spacing w:after=\"0\" w:line=\"228\" w:lineRule=\"auto\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:sz w:val=\"18\"/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"Header\"><w:name w:val=\"header\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"0\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/><w:sz w:val=\"18\"/></w:rPr></w:style>\
        <w:style w:type=\"paragraph\" w:styleId=\"Footer\"><w:name w:val=\"footer\"/><w:basedOn w:val=\"Normal\"/><w:pPr><w:tabs><w:tab w:val=\"right\" w:pos=\"8656\"/></w:tabs><w:spacing w:after=\"0\"/><w:jc w:val=\"left\"/></w:pPr><w:rPr><w:sz w:val=\"14\"/></w:rPr></w:style>\
        <w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\"><w:name w:val=\"Normal Table\"/><w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/><w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>\
        </w:styles>",
        h("Heading1", "heading 1", 0, 28, true, 180, 240), h("Heading2", "heading 2", 1, 22, false, 240, 80),
        h("Heading3", "heading 3", 2, 20, false, 160, 60), h("Heading4", "heading 4", 3, 20, false, 120, 60))
}

/// numbering.xml: list 1 = multi-level chapter numbering (1, 1.1, 1.1.1, 1.1.1.1) tied to Heading1-4; list 2 = bullets.
fn numbering_xml() -> String {
    let mut lv = String::new();
    let fmts = ["%1", "%1.%2", "%1.%2.%3", "%1.%2.%3.%4"];
    for (i, f) in fmts.iter().enumerate() {
        let ind = [432, 576, 720, 864][i];
        lv.push_str(&format!("<w:lvl w:ilvl=\"{i}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:pStyle w:val=\"Heading{}\"/><w:lvlText w:val=\"{f}\"/><w:lvlJc w:val=\"left\"/>\
            <w:pPr><w:ind w:left=\"{ind}\" w:hanging=\"{ind}\"/></w:pPr></w:lvl>", i + 1));
    }
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
        <w:abstractNum w:abstractNumId=\"0\"><w:multiLevelType w:val=\"multilevel\"/>{lv}</w:abstractNum>\
        <w:abstractNum w:abstractNumId=\"1\"><w:multiLevelType w:val=\"singleLevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{2022}\"/><w:lvlJc w:val=\"left\"/>\
        <w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr><w:rPr><w:rFonts w:ascii=\"Arial\" w:hAnsi=\"Arial\"/></w:rPr></w:lvl></w:abstractNum>\
        <w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num></w:numbering>")
}

/// settings.xml: asks Word to update fields (table of contents, page numbers) when the document is opened.
fn settings_xml() -> &'static str {
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:updateFields w:val=\"true\"/><w:defaultTabStop w:val=\"720\"/><w:characterSpacingControl w:val=\"doNotCompress\"/><w:compat><w:compatSetting w:name=\"compatibilityMode\" w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat></w:settings>"
}

/// Namespaces used in document, header and footer XML.
const NS: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

/// A Word field (e.g. PAGE, NUMPAGES) with the text shown until Word updates it.
fn fld(instr: &str, shown: &str) -> String {
    format!("<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> {instr} </w:instrText></w:r><w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:t>{shown}</w:t></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>")
}

/// Page header: a borderless 3-column table - logo | document title | "doc no., Rev. x" and "Page n of m".
fn header_xml(title: &str, doc_no: &str, rev: &str) -> String {
    let logo = inline_pic("rIdLogo", 380 * EMU_PER_TWIP, 345 * EMU_PER_TWIP, 9001);
    let nob = "<w:tcBorders><w:top w:val=\"nil\"/><w:left w:val=\"nil\"/><w:bottom w:val=\"nil\"/><w:right w:val=\"nil\"/></w:tcBorders>";
    let doc = if doc_no.is_empty() { "[Doc #]".to_string() } else { doc_no.to_string() };
    let rv = if rev.is_empty() { "[Rev]".to_string() } else { rev.to_string() };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:hdr {NS}><w:tbl><w:tblPr><w:tblW w:w=\"{TEXT_W}\" w:type=\"dxa\"/><w:tblLayout w:type=\"fixed\"/></w:tblPr>\
        <w:tblGrid><w:gridCol w:w=\"900\"/><w:gridCol w:w=\"5266\"/><w:gridCol w:w=\"2500\"/></w:tblGrid><w:tr>\
        <w:tc><w:tcPr><w:tcW w:w=\"900\" w:type=\"dxa\"/>{nob}<w:vAlign w:val=\"center\"/></w:tcPr><w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr><w:r>{logo}</w:r></w:p></w:tc>\
        <w:tc><w:tcPr><w:tcW w:w=\"5266\" w:type=\"dxa\"/>{nob}<w:vAlign w:val=\"center\"/></w:tcPr><w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>{}</w:p></w:tc>\
        <w:tc><w:tcPr><w:tcW w:w=\"2500\" w:type=\"dxa\"/>{nob}<w:vAlign w:val=\"center\"/></w:tcPr><w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>{}</w:p>\
        <w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr>{}{}{}{}</w:p></w:tc></w:tr></w:tbl><w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr></w:p></w:hdr>",
        run(title, &F::default()), run(&format!("{doc}, Rev. {rv}"), &F { b: true, ..Default::default() }),
        run("Page ", &F::default()), fld("PAGE", "1"), run(" of ", &F::default()), fld("NUMPAGES", "1"))
}

/// Footer of the following pages: left text, tab, right text (right tab stop at the text width).
fn footer_xml(left: &str, right: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:ftr {NS}><w:p><w:pPr><w:pStyle w:val=\"Footer\"/></w:pPr>{}<w:r><w:tab/></w:r>{}</w:p></w:ftr>",
            run(left, &F::default()), run(right, &F::default()))
}

/// Footer of the cover page.
fn footer_first_xml() -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:ftr {NS}><w:p><w:pPr><w:pStyle w:val=\"Footer\"/><w:jc w:val=\"center\"/></w:pPr>{}</w:p></w:ftr>",
            run("Unauthorized reproduction or distribution prohibited.", &F { b: true, ..Default::default() }))
}

// ------------------------------------------------------------------ the report
/// The value, or a placeholder text if it is empty.
fn s_or(v: String, ph: &str) -> String { if v.trim().is_empty() { ph.to_string() } else { v } }

/// Writes the complete HRA report as a Word document to `path`.
///
/// All data is read once at the start (dashboard figures, flat analysis rows, risk lines, scales). Text the program does
/// not hold (system description, responsibilities, risk-benefit discussion ...) is written as a yellow, italic
/// placeholder in square brackets with empty lines below, so the author sees what still has to be filled in Word.
pub fn export_docx(db: &Db, path: &str) -> Result<(), String> {
    let mut d = Doc { body: String::new(), charts: vec![], chart_imgs: vec![], images: vec![], docpr: 0 };
    let device = s_or(db.meta("device"), "[Device]");
    let customer = db.meta("customer");
    let title = format!("{} Hazard and Risk Analysis", if db.meta("device").is_empty() { db.meta("project") } else { db.meta("device") }).trim().to_string();
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let text_of = |sec: &str| db.vals("SELECT text FROM scope WHERE section=?", p![sec]);
    let prof = logic::active_profile(db);
    let mx = logic::matrix(db, None, false);
    let dash = logic::dashboard(db);
    let flat: Vec<Flat> = logic::flat_rows(db, false);
    let lines = logic::lines(db, None, None);
    let sev = logic::severity(db);
    let lik = logic::likelihood(db);

    // ================================================================ cover page
    d.image(LOGO, 1900, "left");
    for _ in 0..3 { d.empty(); }
    // Cover: borderless table with document number, revision, title and author (underlined values or blanks to fill).
    let mut t = T::new(&[2700, 3300, 1100, 1566], 22);
    t.border = "FFFFFF";
    let ul = |v: String| C { lines: vec![(v, F { u: true, ..Default::default() })], ..c("") };
    t.rows.push(vec![C { jc: Some("right"), ..c("Document # / Dokument-Nr.:") }, ul(s_or(db.meta("doc_no"), "____________________")),
                     C { jc: Some("right"), ..c("REV / Revision:") }, ul(s_or(db.meta("revision"), "______"))]);
    t.rows.push(vec![C { jc: Some("right"), ..c("Document Title / Titel:") }, C { span: 3, lines: vec![(title.clone(), F { b: true, u: true, ..Default::default() })], ..c("") }]);
    t.rows.push(vec![c(""), C { span: 3, ..c("") }]);
    t.rows.push(vec![C { jc: Some("right"), ..c("Originator or Revised by / Ersteller:") }, C { span: 3, ..ul(s_or(db.meta("prepared"), "____________________")) }]);
    d.raw(&t.xml());
    for _ in 0..8 { d.empty(); }
    d.raw(&format!("<w:p>{}{}</w:p>", ppr("", Some("center"), ""), run("*Unofficial copy unless watermarked*", &F { b: true, ..Default::default() })));
    d.raw(&format!("<w:p>{}{}</w:p>", ppr("", Some("center"), ""), run("Confirm the current revision in the document management system before using this hardcopy.", &F { b: true, ..Default::default() })));
    d.raw(&format!("<w:p>{}{}</w:p>", ppr("", Some("center"), ""), run(&format!("Generated by SSI HRA {stamp}"), &F { sz: Some(16), color: Some("808080"), ..Default::default() })));
    d.page_break();

    // ================================================================ revision record + status
    d.pf("Revision Record", F { b: true, ..Default::default() });
    let mut t = T::new(&[2888, 2889, 2889], 20);
    t.header_rows = 1;
    t.rows.push(vec![hd("REVISION RECORD", "FFFFFF"), hd("DCO NO.", "FFFFFF"), hd("EFFECTIVE DATE", "FFFFFF")]);
    for r in db.q("SELECT * FROM revisions ORDER BY pos, id", p![]) {
        t.rows.push(vec![C { jc: Some("center"), ..c(r.s("rev")) }, C { jc: Some("center"), ..c("") }, C { jc: Some("center"), ..c(r.s("date")) }]);
    }
    for _ in 0..2 { t.rows.push(vec![c(""), c(""), c("")]); }
    d.raw(&t.xml());
    d.empty();
    d.raw(&format!("<w:p>{}{}</w:p>", ppr("", Some("center"), ""), run("Status", &F::default())));
    // Signature table: author / reviewer / approvers with empty date, function and signature cells.
    let mut t = T::new(&[1500, 2300, 1300, 1600, 1966], 20);
    t.rows.push(vec![C { fill: Some("D9E1F2".into()), ..c("") }, hd("Name", "D9E1F2"), hd("Date", "D9E1F2"), hd("Function", "D9E1F2"), hd("Signature", "D9E1F2")]);
    let rows = [("Author", db.meta("prepared")), ("Reviewer", String::new()), ("Approver", db.meta("approved")), ("Approver", String::new()), ("Approver", String::new())];
    for (r, n) in rows {
        t.rows.push(vec![C { jc: Some("center"), ..c(r) }, c(n), c(""), c(""), c("")]);
    }
    for r in t.rows.iter_mut().skip(1) { for x in r.iter_mut() { x.f.sz = Some(20); } }
    d.raw(&t.xml());
    // detailed revision history
    let revs = db.q("SELECT * FROM revisions ORDER BY pos, id", p![]);
    if !revs.is_empty() {
        d.pf("Revision History", F { b: true, ..Default::default() });
        let mut t = T::new(&[900, 1300, 1600, 4866], 18);
        t.header_rows = 1;
        t.rows.push(vec![hd("Rev", GREY_HD), hd("Date", GREY_HD), hd("Author", GREY_HD), hd("Description of change", GREY_HD)]);
        for r in &revs { t.rows.push(vec![c(r.s("rev")), c(r.s("date")), c(r.s("author")), c(r.s("description"))]); }
        d.raw(&t.xml());
    }
    d.page_break();

    // ================================================================ table of contents
    d.raw(&format!("<w:p>{}{}</w:p>", ppr("TOCHeading", None, ""), run("Table of Contents", &F::default())));
    d.raw(&format!("<w:p><w:r><w:fldChar w:fldCharType=\"begin\" w:dirty=\"true\"/></w:r><w:r><w:instrText xml:space=\"preserve\"> TOC \\o \"1-3\" \\h \\z \\u </w:instrText></w:r>\
        <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>{}<w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p>",
        run("Right-click here and choose 'Update Field' to build the table of contents.", &F { i: true, color: Some("808080"), ..Default::default() })));

    // ================================================================ 1 PURPOSE
    d.h1("PURPOSE");
    d.h(2, "Scope & Purpose");
    d.p(&format!("This document identifies the possible hazards and risks to a patient, operator or bystander that could occur if a component or subsystem of the {device} fails to provide adequate safety. Any use of the equipment in an unforeseeable or unintended fashion is not covered by this analysis."));
    d.h(2, "Objectives");
    d.p("This document will:");
    d.bullets(&[format!("Identify possible risks and hazards that could occur to a patient, operator or bystander if a component or subsystem of the {device} fails to provide adequate safety;"),
                "Estimate the risk by determining the occurrence probability (likelihood) of the hazard;".into(),
                "Estimate the maximum possible severity of the hazard;".into(),
                "Determine the likelihood and / or severity reduction necessary to make the risk acceptable;".into(),
                "Identify risk control measures (mitigations) to reduce the risk;".into(),
                "Analyze whether the risk control measures introduce new hazards;".into(),
                "Estimate the resulting (residual) risk of the controlled or mitigated hazard.".into()]);
    d.h(2, "Context & Risk-Benefit Considerations");
    if let Some(p_) = &prof {
        d.p(&format!("Risk acceptability profile: {}. {}", p_.s("name"), p_.s("rationale")));
    }
    d.p(&format!("Regulatory basis: {}.", logic::basis_label(&logic::basis(db))));
    d.ph("Describe the clinical context of the device, the medical benefit for the patient and the alternatives (state of the art) that justify the chosen risk acceptability profile.", 3);
    d.h(2, "Hazard Analysis Team Members");
    d.p("All participants are qualified personnel as per ISO 14971:2019 clause 4.3.");
    let mut t = T::new(&[3400, 900, 4366], 20);
    t.header_rows = 1;
    t.rows.push(vec![hd("Team Member", YELLOW_HD), hd("Abbr.", YELLOW_HD), hd("Qualification", YELLOW_HD)]);
    let team = db.q("SELECT * FROM team ORDER BY pos, id", p![]);
    for r in &team { t.rows.push(vec![c(r.s("name")), C { jc: Some("center"), ..c(r.s("abbr")) }, c(r.s("role"))]); }
    if team.is_empty() { for _ in 0..4 { t.rows.push(vec![c(""), c(""), c("")]); } }
    d.raw(&t.xml());

    // ================================================================ 2 SYSTEM DESCRIPTION
    d.h1("SYSTEM DESCRIPTION");
    d.ph(&format!("Describe the {device}: principle of operation, main subsystems and components, accessories and disposables, user interface, software, energy and fluid paths. Insert a block diagram."), 6);
    d.ph("Figure: system block diagram", 4);

    // ================================================================ 3 INTENDED USE
    d.h1("INTENDED PURPOSE / INTENDED USE");
    d.h(2, "Indication");
    d.lines_or_ph(&text_of("Intended use / Indications"), "Intended use / indications for use", true);
    d.pf("Contraindications", F { b: true, ..Default::default() });
    d.lines_or_ph(&text_of("Contraindications"), "Contraindications", true);
    let se = text_of("Known side effects");
    if !se.trim().is_empty() {
        d.pf("Known side effects", F { b: true, ..Default::default() });
        d.lines_or_ph(&se, "", true);
    }
    d.h(2, "User Characteristics");
    let users = db.q("SELECT * FROM user_groups ORDER BY pos, id", p![]);
    let w = widths(&[1.4, 1.6, 0.6, 1.1, 1.1, 1.1, 1.3], TEXT_W);
    let mut t = T::new(&w, 18);
    t.header_rows = 1;
    t.rows.push(["Patient / user group", "Role / tasks", "Age", "Education", "Experience", "Training", "Limitations / handicaps"].iter().map(|h| hd(*h, YELLOW_HD)).collect());
    for r in &users {
        t.rows.push(["grp", "role", "age", "education", "experience", "training", "limitations"].iter().enumerate()
            .map(|(k, x)| if k == 0 { cb(r.s(x)) } else { c(r.s(x)) }).collect());
    }
    if users.is_empty() { for _ in 0..3 { t.rows.push((0..7).map(|_| c("")).collect()); } }
    d.raw(&t.xml());
    let ug = text_of("User groups");
    if !ug.trim().is_empty() { d.lines_or_ph(&ug, "", true); }
    d.h(2, "Use Environment");
    d.lines_or_ph(&text_of("Use environment"), "Use environment (e.g. ICU, operating room, transport, home) and treatment situations (attended / unattended, reaction time of the user)", true);
    let op = text_of("Operation / duty cycle");
    if !op.trim().is_empty() {
        d.pf("Operation / duty cycle", F { b: true, ..Default::default() });
        d.lines_or_ph(&op, "", true);
    }

    // ================================================================ 4 SCOPE
    d.h1("SCOPE");
    d.p(&format!("The scope of this analysis is to identify possible hazards and assign risks that could occur if a component or subsystem of the {device} fails. The boundaries of the system are:"));
    d.lines_or_ph(&text_of("System boundaries"), "System boundaries: components / subsystems inside the analysis", true);
    let ss_ = text_of("System states");
    if !ss_.trim().is_empty() { d.p("The following system states are considered:"); d.lines_or_ph(&ss_, "", true); }
    let ia = text_of("Interfaces / accessories");
    if !ia.trim().is_empty() { d.p("Interfaces and accessories:"); d.lines_or_ph(&ia, "", true); }
    d.h(2, "Analysis Exclusions");
    d.p("This analysis does not include the conditions presented by the following:");
    d.lines_or_ph(&text_of("Exclusions (out of scope)"), "Exclusions", true);
    d.h(2, "Analysis Assumptions");
    d.p("This analysis assumes the following:");
    d.lines_or_ph(&text_of("Analysis assumptions"), "Analysis assumptions", true);
    let legacy: Vec<Row> = db.q("SELECT * FROM scope WHERE trim(COALESCE(text,''))<>'' ORDER BY pos", p![]).into_iter()
        .filter(|r| !report::shown_sections().contains(&r.s("section").as_str())).collect();
    for r in legacy {
        d.pf(&r.s("section"), F { b: true, ..Default::default() });
        d.lines_or_ph(&r.s("text"), "", true);
    }

    // ================================================================ 5 REFERENCES
    d.h1("REFERENCES");
    let refs = db.q("SELECT * FROM refs ORDER BY CASE kind WHEN 'Methodology' THEN 0 ELSE 1 END, pos, id", p![]);
    d.h(2, "Methodology");
    d.p(&format!("This hazard analysis covers the {device}. It is based on the methodologies described in:"));
    let meth: Vec<&Row> = refs.iter().filter(|r| r.s("kind") == "Methodology").collect();
    let mut rn = 0;
    if meth.is_empty() { d.ph("Methodology references", 1); }
    for r in &meth {
        rn += 1;
        d.p(&format!("{{R{rn}}}  {} {}", r.s("number"), r.s("title")));
    }
    d.h(2, "Compliance references");
    d.p("Considered standards for risk evaluation purposes:");
    let comp: Vec<&Row> = refs.iter().filter(|r| r.s("kind") != "Methodology").collect();
    let mut t = T::new(&[2900, 5766], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("Number", GREEN_HD), hd("Title", GREEN_HD)]);
    for r in &comp { t.rows.push(vec![cb(r.s("number")), c(r.s("title"))]); }
    if comp.is_empty() { for _ in 0..4 { t.rows.push(vec![c(""), c("")]); } }
    d.raw(&t.xml());
    d.p("To concentrate this analysis on the system-specific hazards, commonly identified hazards and hazards that are mitigated by compliance with consensus standards are not specifically identified in the risk management table (chapter 12). This process is further described in chapter 9.1. Specific items of these standards are investigated separately in chapter 15.");

    // ================================================================ 6 DEFINITIONS
    d.h1("DEFINITIONS");
    d.h(2, "Operating environment");
    d.lines_or_ph(&text_of("Operating environment"), "Operating environment: who operates the device and how the user interface and the instructions prevent misunderstanding and foreseeable misuse", false);
    d.h(2, "Safe state");
    d.lines_or_ph(&text_of("Safe state"), "Safe state of the device and the alarm if the safe state cannot be maintained", false);
    d.h(2, "Definitions");
    for (k, v) in [("ESSENTIAL PERFORMANCE", "Performance of a clinical function, other than that related to basic safety, where loss or degradation beyond the limits specified by the manufacturer results in an unacceptable risk (IEC 60601-1, 3.27)."),
                   ("HARM", "Injury or damage to the health of people, or damage to property or the environment."),
                   ("HAZARD", "Potential source of harm."),
                   ("HAZARDOUS SITUATION", "Circumstance in which people, property or the environment is / are exposed to one or more hazards."),
                   ("HAZARD ANALYSIS", "Identification of hazards and their initiating causes."),
                   ("RESIDUAL RISK", "Risk remaining after risk control measures have been implemented."),
                   ("RISK", "Combination of the probability of occurrence of harm and the severity of that harm."),
                   ("RISK CONTROL", "Process in which decisions are made and measures implemented by which risks are reduced to, or maintained within, specified levels."),
                   ("SAFETY", "Freedom from unacceptable risk."),
                   ("SAFETY INTEGRITY", "Likelihood of a safety-related system satisfactorily performing the required safety functions under all stated conditions within a stated period of time."),
                   ("SEVERITY", "Measure of the possible consequences of a hazard."),
                   ("SINGLE FAULT CONDITION", "Condition in which a single means for reducing a risk is defective or a single abnormal condition is present.")] {
        d.raw(&format!("<w:p>{}{}</w:p>", run(&format!("{k}: "), &F { b: true, ..Default::default() }), run(v, &F::default())));
    }
    d.h(2, "Acronyms and Abbreviations");
    let mut t = T::new(&[1400, 7266], 18);
    for (k, v) in [("AFAP", "As far as possible"), ("ALARP", "As low as reasonably practicable"), ("BA", "Broadly acceptable"), ("HC", "Hazard cause"),
                   ("IFU", "Instructions for use"), ("IT", "Intolerable"), ("L / ML", "Likelihood level before / after risk control"),
                   ("MS", "Mitigation strategy (A avoidance, M mitigation / control, U alarm / user intervention, R residual risk / information)"),
                   ("NH", "New hazard (introduced by a risk control measure)"), ("O", "Observability"), ("R/B", "Risk / benefit accepted"),
                   ("RC", "Risk control measure"), ("RPN / MRPN", "Risk priority number before / after risk control (S x L)"), ("RR", "Risk reduction (RPN - MRPN)"),
                   ("S", "Severity level"), ("SOUP", "Software of unknown provenance")] {
        t.rows.push(vec![cb(k), c(v)]);
    }
    t.rows.push(vec![c(""), c("")]);
    d.raw(&t.xml());

    // ================================================================ 7 RESPONSIBILITY
    d.h1("RESPONSIBILITY");
    d.p("It is the responsibility of the project manager to develop and maintain this document. It is the responsibility of all hazard analysis team members, or replacements with a comparable knowledge base (section 1.4), to assist with the development and maintenance of this document by providing the necessary clinical and technical input.");
    d.ph("Name the responsible functions if different", 1);

    // ================================================================ 8 CHARACTERISTICS
    d.h1("QUALITATIVE AND QUANTITATIVE CHARACTERISTICS");
    d.p(&format!("In the following, the questions of ISO 14971 / ISO/TR 24971 Annex A are used to identify the characteristics of the {device} that could have an impact on safety."));
    let mut t = T::new(&[4300, 4366], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("Questions", GREY_HD), hd("Answers", GREY_HD)]);
    for r in db.q("SELECT * FROM characteristics ORDER BY pos, id", p![]) {
        let mut q = vec![(format!("{}. {}", r.s("num"), r.s("topic")), F { b: true, ..Default::default() })];
        if !r.s("question").is_empty() && r.s("question") != "(own question)" {
            q.push((r.s("question"), F { i: true, sz: Some(16), ..Default::default() }));
        }
        let ans = r.s("answer");
        let a = if ans.trim().is_empty() { C { lines: vec![("[Answer]".into(), F { hl: true, i: true, ..Default::default() })], ..c("") } }
                else {
                    let mut l = vec![(ans, F::default())];
                    if !r.s("relevant").is_empty() { l.push((format!("Relevant to safety: {}", r.s("relevant")), F { i: true, sz: Some(16), color: Some("595959"), ..Default::default() })); }
                    C { lines: l, ..c("") }
                };
        t.rows.push(vec![C { lines: q, ..c("") }, a]);
    }
    d.raw(&t.xml());

    // ================================================================ 9 HAZARD IDENTIFICATION
    d.h1("HAZARD IDENTIFICATION");
    d.h(2, "Hazard Identification Methodology");
    for x in ["Hazards can be defined on multiple hierarchical levels. Each of these events can either be considered a hazard or a cause of a hazard. To employ a uniform definition of hazards, this analysis considers the lowest clinical event as the definition of a hazard and the highest hierarchical technical event as the hazard cause or hazard source.",
              "To concentrate this analysis on the system-specific hazards, commonly identified hazards and hazards that are mitigated by compliance with consensus documents are not specifically identified in the risk management tables. It is assumed that compliance with these standards provides sufficient mitigation for known hazards and device properties. A list of applicable consensus documents can be found in the reference section. This allows specifically identifying issues NOT covered by external requirements and hazards specific to the unique functionality of the device. When a requirements standard is used instead of a risk item, the requirements are evaluated in terms of applicability and sufficient risk reduction.",
              "The unmitigated risk assessment is based on engineering and clinical judgment, since data for unmitigated hazards are usually not available.",
              "The probability rating can be based on several assessment time frames (per treatment, per device, per day, per installed base). In this analysis the probability is the total probability of the hazard considering the stated time frame.",
              "The criterion for user interaction being a viable mitigation measure is the observability of an impending hazard (not the manifestation of the hazard) and a sufficient hazard latency time (the time a potentially hazardous situation can exist without causing harm).",
              "If multiple mitigations are bundled to address a hazard cause, the combined risk reduction achieved by the bundle of measures is considered.",
              "The safety integrity of a mitigation measure or a bundle of measures can be determined by the difference between the unmitigated and the mitigated risk factor. The mitigation measure needs to be appropriate to the necessary risk reduction, and the reliability and availability of the risk reduction measures must be suitable for the stated safety integrity."] {
        d.p(x);
    }
    d.ph("State the probability time frame used (e.g. per treatment / per installed base)", 1);
    d.h(2, "Hazards and Hazard Sources");
    d.p("Hazardous events can be described on multiple levels of complexity, and often no clear distinction between a hazardous event and the root or derived cause of the event can be made. For the purpose of this analysis, a hazard is considered the highest clinical result of a hazardous event, and the source of a hazard is considered the highest technical level of the event. This convention levels the granularity of hazard identification and allows better identification of mitigation measures for the technical hazard cause.");
    d.h(2, "Mitigation Strategies");
    d.p("To mitigate potential hazards, the following strategy and prioritization is employed:");
    d.bullets(&["Inherent safe design / risk avoidance (alternative technologies, alternative implementation) - MS = A".into(),
                "Risk control / mitigation instrumentation (redundancy, active and passive mitigation measures) - MS = M".into(),
                "Protection measures requiring human intervention, including alarms - MS = U".into(),
                "User information about residual risks - MS = R".into()]);
    d.p("Only if the higher-level strategy is exhausted or not feasible, the next lower-level strategy is evaluated.");
    d.h(2, "Examples of Hazards and Hazard Domains");
    d.p("ISO 14971:2019 Annex C lists possible hazards and contributing factors that should be considered for medical devices. Potential hazards that can be excluded due to the design and function of the device are marked by strikethrough. Potential hazards related to the design and function of the device that are not listed in the annex are marked by thick underlining.");
    let ex = db.q("SELECT * FROM hazard_examples ORDER BY pos, id", p![]);
    let mut srcs: Vec<String> = vec![];
    for r in &ex { if !srcs.contains(&r.s("source")) { srcs.push(r.s("source")); } }
    for src in srcs {
        d.h(3, &src);
        let mut t = T::new(&[2600, 6066], 18);
        t.header_rows = 1;
        t.rows.push(vec![hd("General Category", GREY_HD), hd("Examples of hazards / initiating events and circumstances", GREY_HD)]);
        let mut cats: Vec<String> = vec![];
        for r in ex.iter().filter(|r| r.s("source") == src) { if !cats.contains(&r.s("category")) { cats.push(r.s("category")); } }
        for cat in cats {
            let mut l = vec![];
            for r in ex.iter().filter(|r| r.s("source") == src && r.s("category") == cat) {
                let st = r.s("status");
                let f = match st.as_str() {
                    "Not applicable" => F { strike: true, color: Some("7F7F7F"), ..Default::default() },
                    "Added" => F { b: true, u: true, ..Default::default() },
                    _ => F::default(),
                };
                let note = r.s("note");
                let txt = if note.is_empty() { r.s("item") } else { format!("{}  ({note})", r.s("item")) };
                l.push((txt, f));
            }
            t.rows.push(vec![cb(cat), C { lines: l, ..c("") }]);
        }
        d.raw(&t.xml());
    }
    d.caption("Table 1: Initiating causes and hazard domains");

    // ================================================================ 10 RISK ASSESSMENT METHOD
    d.h1("RISK ASSESSMENT METHOD");
    d.p("The risk management process follows ISO 14971:2019: intended use and characteristics (5.2, 5.3) → identification of hazards and hazardous situations (5.4) → risk estimation (5.5) → risk evaluation (6) → risk control option analysis, implementation and verification (7.1, 7.2) → residual risk evaluation (7.3) → benefit-risk analysis (7.4) → risks arising from risk control measures (7.5) → completeness of risk control (7.6) → evaluation of overall residual risk (8) → risk management review (9) → production and post-production activities (10). The scope of this analysis covers the steps up to the evaluation of the overall residual risk.");
    d.ph("Insert figure: risk management process (optional)", 2);
    d.p("Since sound quantitative data for hazard probability are usually not available, this analysis uses a semi-quantitative approach to risk estimation. Quantitative risk estimation is preferable when suitable data are available; without suitable data, qualitative methods of risk estimation can suffice.");
    d.p("The severity of each hazard is estimated and assigned a qualitative category. The severity levels are defined by:");
    let mut t = T::new(&[800, 2200, 5666], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("Scale", YELLOW_HD), hd("Severity", YELLOW_HD), hd("Definition", YELLOW_HD)]);
    for r in db.q("SELECT * FROM severity ORDER BY level DESC", p![]) {
        t.rows.push(vec![C { jc: Some("center"), ..cb(r.s("level")) }, cb(r.s("name")), c(r.s("definition"))]);
    }
    d.raw(&t.xml());
    d.caption("Table 2: Severity Rating");
    d.p("The probability of occurrence or likelihood level is defined by:");
    let mut t = T::new(&[800, 2200, 5666], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("Scale", YELLOW_HD), hd("Likelihood", YELLOW_HD), hd("Definition", YELLOW_HD)]);
    for r in db.q("SELECT * FROM likelihood ORDER BY level DESC", p![]) {
        t.rows.push(vec![C { jc: Some("center"), ..cb(r.s("level")) }, cb(r.s("name")), c(r.s("definition"))]);
    }
    d.raw(&t.xml());
    d.caption("Table 3: Likelihood Rating");
    d.p(&format!("These risk classes are linked to the occurrence probability and the consequence of the event (active risk acceptability profile: {}; regulatory basis: {}):",
                 prof.as_ref().map(|x| x.s("name")).unwrap_or_default(), logic::basis_label(&logic::basis(db))));
    let mut t = T::new(&[500, 2000, 1233, 1233, 1233, 1233, 1234], 18);
    let mut r0 = vec![C { span: 2, fill: Some(GREY_HD.into()), ..cb("Severity \\ Likelihood") }];
    for l in 1..=5i64 { r0.push(hd(format!("{l} {}", lik.get(&l).cloned().unwrap_or_default()), GREY_HD)); }
    t.rows.push(r0);
    for s in (1..=5i64).rev() {
        let mut r = vec![C { jc: Some("center"), ..cb(s.to_string()) }, cb(sev.get(&s).cloned().unwrap_or_default())];
        for l in 1..=5i64 {
            let code = mx.get(&(s, l)).cloned().unwrap_or_default();
            r.push(C { fill: class_fill(&code).map(|x| x.to_string()), jc: Some("center"), ..cb(code) });
        }
        t.rows.push(r);
    }
    d.raw(&t.xml());
    d.caption("Table 4: Risk Matrix and Risk Class Mapping");
    d.p("The device shall not generate a risk greater than the acceptable region under normal operating and single fault conditions:");
    let mut cls = vec![];
    for r in db.q("SELECT * FROM risk_classes ORDER BY pos", p![]) {
        if logic::classes(db).contains(&r.s("code").as_str()) {
            cls.push(format!("{} ({}): {} {}", r.s("code"), r.s("name"), r.s("meaning"), r.s("action")));
        }
    }
    d.bullets(&cls);
    d.p("The final risk assessment grades the risk of the device based on the mitigated or controlled risks. To enhance clarity, and to better identify the effectiveness of the risk control measures, the unmitigated risk is also graded using the same rating. Hazards are first assessed assuming that neither hazard mitigation nor control is employed, followed by the assessment of the resulting risk after the proposed risk control measures are implemented. This allows estimating the degree of risk reduction achieved through the measures, which indicates the necessary integrity of the measures and identifies the residual risk.");
    d.p("Risk priority number: RPN = S x L (before risk control) and MRPN = S x ML (after risk control). The RPN is used for ranking and statistics; acceptability is decided by the risk matrix.");

    // ================================================================ 11 HAZARD ANALYSIS
    d.h1("HAZARD ANALYSIS");
    d.p("No other hazardous situations were identified. Situations that will NOT result in potential harm are not documented even if they may have been considered but were ruled out as non-hazardous.");
    let w = widths(&[0.55, 1.0, 1.5, 1.9, 1.4, 0.8, 0.35, 0.8], TEXT_W);
    let mut t = T::new(&w, 16);
    t.header_rows = 1;
    t.rows.push(["Hazard ID", "Domain", "Potential Hazardous Situation", "Description", "Harm (worst case)", "Severity", "S", "Latency"].iter().map(|h| hd(*h, YELLOW_HD)).collect());
    for (i, h) in logic::hazard_rows(db).iter().enumerate() {
        let dropped = h.s("status") == "Dropped";
        let f = if dropped { F { strike: true, color: Some("7F7F7F"), ..Default::default() } } else { F::default() };
        let sv = h.i("severity");
        t.rows.push(vec![C { jc: Some("center"), f: F { b: true, ..f.clone() }, ..c(format!("H-{}", i + 1)) }, C { f: f.clone(), ..c(h.s("domain")) },
                         C { f: f.clone(), ..c(h.s("situation")) }, C { f: f.clone(), ..c(if dropped { format!("{} (dropped: {})", h.s("description"), h.s("rationale")) } else { h.s("description") }) },
                         C { f: f.clone(), ..c(h.s("harm")) }, C { f: f.clone(), ..c(sv.and_then(|x| sev.get(&x).cloned()).unwrap_or_default()) },
                         C { jc: Some("center"), f: f.clone(), ..c(logic::opt(sv)) }, C { f, ..c(h.s("latency")) }]);
    }
    d.raw(&t.xml());

    // ================================================================ 12 RISK ANALYSIS
    d.h1("RISK ANALYSIS");
    d.p("The hazard analysis table lists the following columns:");
    let mut t = T::new(&[2200, 6466], 18);
    t.header_rows = 1;
    t.rows.push(vec![C { fill: Some(BLUE_HD.into()), f: F { b: true, color: Some("FFFFFF"), ..Default::default() }, ..c("Abbreviation") },
                     C { fill: Some(BLUE_HD.into()), f: F { b: true, color: Some("FFFFFF"), ..Default::default() }, ..c("Column") }]);
    for (k, v) in [("Hazardous situation", "Clinical definition of the hazard"), ("Severity / S", "Severity of the hazard according to Table 2"),
                   ("Hazard Cause", "Clinical description of the hazard origin"), ("Technical Source", "Technical cause of the hazard"),
                   ("Likelihood / L", "Likelihood of the hazard before risk control according to Table 3"), ("RPN", "Risk priority number (L x S)"),
                   ("Risk", "Risk class before risk control according to Table 4"), ("O", "Is the hazardous situation observable (Y/N)"),
                   ("MS", "Mitigation strategy: A = avoidance, M = mitigation / control, U = alarm / user intervention, R = residual risk / information"),
                   ("Control", "Risk control measure implemented to reduce the risk"), ("NH?", "New hazard generated by the risk control measure"),
                   ("Likelihood / ML", "Mitigated likelihood of the hazard (whole bundle of measures) according to Table 3"),
                   ("MRPN", "Mitigated risk priority number (ML x S)"), ("Risk", "Mitigated risk class according to Table 4"),
                   ("R/B", "'*' indicates that the residual risk after mitigation vs. the benefit of the system has been deemed acceptable by the hazard analysis team"),
                   ("A", "Alarm or user involvement in risk control (alarm code)"), ("R", "Primary risk control implementation area (allocation)")] {
        t.rows.push(vec![c(k), c(v)]);
    }
    d.raw(&t.xml());
    d.p("If multiple mitigations for the same hazard cause are employed, the combined risk reduction of the bundle is estimated.");
    // analysis table (template layout)
    // The analysis table has 20 columns and is wider than the text (10200 twips, shifted 900 twips into the left margin).
    // Two header rows: the four left headers are merged vertically (vm 1/2) across both rows. In the body, hazard,
    // cause and per-line values are merged vertically while they repeat, so each appears once like in the template.
    let rel = [1.1, 0.78, 0.26, 1.0, 1.0, 0.75, 0.26, 0.4, 0.5, 0.26, 0.34, 1.6, 0.36, 0.75, 0.32, 0.48, 0.5, 0.34, 0.4, 0.4];
    let w = widths(&rel, 10200);
    let mut t = T::new(&w, 11);
    t.indent = -900;
    t.header_rows = 2;
    let g = |s: &str| C { fill: Some(GREY_HD.into()), jc: Some("center"), vm: 1, f: F { b: true, sz: Some(12), ..Default::default() }, ..c(s) };
    let gc = || C { fill: Some(GREY_HD.into()), vm: 2, ..c("") };
    let h2 = |s: &str, fill: &str| C { fill: Some(fill.into()), jc: Some("center"), f: F { b: true, sz: Some(12), ..Default::default() }, ..c(s) };
    t.rows.push(vec![g("Hazardous Situation"), g("Severity"), g("S"), g("Hazard Cause"),
                     C { span: 5, ..h2("Pre Mitigation", GREEN_HD) }, C { span: 11, ..h2("Risk Control Measures", YELLOW_HD) }]);
    let mut r2 = vec![gc(), gc(), gc(), gc()];
    for x in ["Technical Source", "Likelihood", "L", "RPN", "Risk"] { r2.push(h2(x, GREEN_HD)); }
    for x in ["O", "MS", "Control", "NH?", "Likelihood", "ML", "MRPN", "Risk", "R/B", "A", "R"] { r2.push(h2(x, YELLOW_HD)); }
    t.rows.push(r2);
    let mut last_line = -1i64;
    let mut last_hz = -1i64;
    let mut last_cause = (-1i64, String::new());
    for f in &flat {
        let new_hz = f.hazard_id != last_hz;
        let new_cause = new_hz || last_cause != (f.hazard_id, f.cause.clone());
        let new_line = f.line_id != last_line;
        last_hz = f.hazard_id;
        last_cause = (f.hazard_id, f.cause.clone());
        last_line = f.line_id;
        let vm = |n: bool| if n { 1 } else { 2 };
        let risk = |code: &str, n: bool| C { vm: vm(n), fill: class_fill(code).map(|x| x.to_string()), jc: Some("center"), ..cb(code) };
        let ctr = |t: String, v: u8| C { vm: v, jc: Some("center"), ..c(t) };
        t.rows.push(vec![
            C { vm: vm(new_hz), ..cb(format!("{}  {}", f.hid, f.situation)) }, C { vm: vm(new_hz), ..c(f.severity.clone()) }, ctr(logic::opt(f.s), vm(new_hz)),
            C { vm: vm(new_cause), ..c(f.cause.clone()) },
            C { vm: vm(new_line), ..c(f.source.clone()) }, C { vm: vm(new_line), ..c(f.pre_lik.clone()) }, ctr(logic::opt(f.pre_l), vm(new_line)),
            ctr(logic::opt(f.pre_rpn), vm(new_line)), risk(&f.pre_risk, new_line),
            ctr(f.observable.clone(), 0), ctr(f.ms.clone(), 0), c(f.measure.clone()), ctr(f.nh.clone(), 0),
            C { vm: vm(new_line), ..c(f.post_lik_label()) }, ctr(logic::opt(f.post_l), vm(new_line)), ctr(logic::opt(f.post_rpn), vm(new_line)),
            risk(&f.post_risk, new_line), ctr(f.rb.clone(), 0), ctr(f.alarm.clone(), 0), ctr(f.alloc.clone(), 0)]);
    }
    d.raw(&t.xml());
    // bundle rationales
    // Bundle notes explain why several measures together reduce the likelihood (combined rating).
    let notes: Vec<String> = lines.iter().filter(|l| !l.bundle_note.trim().is_empty())
        .map(|l| format!("{} / {} / {}: {}", l.hid, l.cause, l.source, l.bundle_note.trim())).collect();
    if !notes.is_empty() {
        d.pf("Bundle rationales (combined rating of risk control measures):", F { b: true, ..Default::default() });
        d.bullets(&notes);
    }
    d.h(2, "Hazard Causes Identified");
    let mut t = T::new(&[900, 6366, 1400], 18);
    t.header_rows = 1;
    t.border = "FFD966";
    t.rows.push(vec![C { fill: Some("FFC000".into()), f: F { b: true, sz: Some(24), ..Default::default() }, ..c("HC") },
                     C { fill: Some("FFC000".into()), f: F { b: true, sz: Some(24), ..Default::default() }, ..c("Hazard Causes") },
                     C { fill: Some("FFC000".into()), jc: Some("center"), ..cb("# Hazards") }]);
    for r in logic::hc_list(db) { t.rows.push(vec![cb(r.id), c(r.cause), C { jc: Some("center"), ..c(r.hazards.to_string()) }]); }
    d.raw(&t.xml());
    d.h(2, "Mitigations / Risk Control Measures Identified");
    let mut t = T::new(&[900, 5266, 700, 700, 1100], 18);
    t.header_rows = 1;
    t.border = "FFD966";
    t.rows.push(vec![C { fill: Some("FFC000".into()), f: F { b: true, sz: Some(24), ..Default::default() }, ..c("RC") },
                     C { fill: Some("FFC000".into()), f: F { b: true, sz: Some(24), ..Default::default() }, ..c("Unique Risk Controls") },
                     C { fill: Some("FFC000".into()), jc: Some("center"), ..cb("# Uses") }, C { fill: Some("FFC000".into()), jc: Some("center"), ..cb("MS") },
                     C { fill: Some("FFC000".into()), jc: Some("center"), ..cb("Alloc.") }]);
    for r in logic::rc_list(db) {
        t.rows.push(vec![cb(r.id), c(r.measure), C { jc: Some("center"), ..c(r.uses.to_string()) }, C { jc: Some("center"), ..c(r.ms) }, C { jc: Some("center"), ..c(r.alloc) }]);
    }
    d.raw(&t.xml());

    // ================================================================ 13 RISK METRICS
    d.h1("RISK METRICS");
    d.h(2, "Hazardous Situations");
    stat_table(&mut d, &[("Number of Hazardous Situations", dash.hazards_active.to_string()), ("Average severity rating", fmt2(dash.sev.avg)),
                         ("Minimum severity rating", fmt2(dash.sev.min)), ("Maximum severity rating", fmt2(dash.sev.max)), ("Median severity rating", fmt2(dash.sev.median))]);
    stat_table(&mut d, &[("Observable", dash.observable_y.to_string()), ("Non-observable", dash.observable_n.to_string())]);
    d.h(2, "Risk Priority Number (RPN)");
    stat_table(&mut d, &[("Average pre-RPN", fmt2(dash.pre.avg)), ("Minimum pre-RPN", fmt2(dash.pre.min)), ("Maximum pre-RPN", fmt2(dash.pre.max)), ("Median pre-RPN", fmt2(dash.pre.median))]);
    d.h(2, "Post Mitigation RPN");
    stat_table(&mut d, &[("Average post-RPN", fmt2(dash.post.avg)), ("Minimum post-RPN", fmt2(dash.post.min)), ("Maximum post-RPN", fmt2(dash.post.max)), ("Median post-RPN", fmt2(dash.post.median))]);
    d.h(2, "Mitigations");
    let nh_n = dash.controls.saturating_sub(dash.new_hazards);
    stat_table(&mut d, &[("New hazard", dash.new_hazards.to_string()), ("No new hazard", nh_n.to_string())]);
    let msn = |k: &str| dash.ms.get(k).copied().unwrap_or(0).to_string();
    stat_table(&mut d, &[("Avoidance", msn("A")), ("Mitigation / Control", msn("M")), ("Alarm / User intervention", msn("U")), ("Residual Risk", msn("R"))]);
    d.h(2, "Hazard Causes");
    let lk = logic::stats(&lines.iter().map(|l| l.pre_l).collect::<Vec<_>>());
    stat_table(&mut d, &[("Total number of hazard causes", dash.causes.to_string()), ("Average likelihood rating", fmt2(lk.avg)),
                         ("Minimum likelihood rating", fmt2(lk.min)), ("Maximum likelihood rating", fmt2(lk.max)), ("Median likelihood rating", fmt2(lk.median))]);
    d.h(2, "Risk Reduction");
    stat_table(&mut d, &[("Average Risk Reduction", fmt2(dash.rr.avg)), ("Minimum Risk Reduction", fmt2(dash.rr.min)), ("Maximum Risk Reduction", fmt2(dash.rr.max)), ("Median Risk Reduction", fmt2(dash.rr.median))]);
    d.h(2, "Risk Classes");
    let mut rows: Vec<(&str, String)> = vec![];
    for k in logic::classes(db) {
        rows.push((match k { "IT" => "IT before / after risk control", "ALARP" => "ALARP before / after risk control", "AFAP" => "AFAP before / after risk control", _ => "BA before / after risk control" },
                   format!("{} / {}", dash.class_pre.get(k).copied().unwrap_or(0), dash.class_post.get(k).copied().unwrap_or(0))));
    }
    rows.push(("Overall residual risk acceptable", dash.overall.clone()));
    stat_table(&mut d, &rows);

    // ================================================================ 14 RISK CLUSTER METRICS
    d.h1("RISK CLUSTER METRICS");
    // Charts: the same matrix picture is the background of both bubble charts (pre: blue, post: green bubbles).
    let bg = matrix_png(&mx);
    d.h(2, "Pre-mitigation Risk Allocation");
    d.chart(bubble_chart_xml("Unmitigated Risk Distribution", &logic::matrix_counts(db, true), "5B9BD5"), Some(bg.clone()), 7600, 4400);
    d.h(2, "Post-mitigation Risk Allocation");
    d.chart(bubble_chart_xml("Mitigated Risk Distribution", &logic::matrix_counts(db, false), "A9D18E"), Some(bg), 7600, 4400);
    d.p("Each bubble shows the number of risk lines (hazard cause / technical source) in the cell; the background is the active risk matrix.");
    d.h(2, "Risk Reduction Distribution");
    d.chart(rr_chart_xml(&logic::rr_distribution(db)), None, 8600, 4600);
    d.ph("Comment on the risk reduction distribution, e.g. risk lines with high risk reduction were reviewed to ensure that the risk control measures are sufficient to justify the reduction.", 2);

    // ================================================================ 15 CONSENSUS STANDARDS
    d.h1("RISKS EVALUATED IN CONSENSUS STANDARDS");
    d.p("As described under hazard identification methodology (chapter 9.1), the risk management process above does not consider risks which are mitigated by compliance with consensus standards. Nevertheless, the following table considers specific items of these standards and, where appropriate, defines further actions.");
    let mut t = T::new(&[2300, 3000, 3366], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("Standard", GREEN_HD), hd("Reference", GREEN_HD), hd("Consideration", GREEN_HD)]);
    let cons: Vec<&Row> = comp.iter().filter(|r| !r.s("consideration").trim().is_empty()).copied().collect();
    for r in &cons { t.rows.push(vec![cb(r.s("number")), c(r.s("title")), c(r.s("consideration"))]); }
    if cons.is_empty() { for _ in 0..4 { t.rows.push(vec![c(""), c(""), c("")]); } }
    d.raw(&t.xml());

    // ================================================================ 16 ESSENTIAL PERFORMANCE
    d.h1("ESSENTIAL PERFORMANCE");
    for x in ["The term ESSENTIAL PERFORMANCE is defined in IEC 60601-1 (3.27) as the performance of a clinical function, other than that related to basic safety, where loss or degradation beyond the limits specified by the manufacturer results in an unacceptable risk, and is therefore closely tied to the risk assessment and safety of the system.",
              "NOTE: Essential performance is most easily understood by considering whether its absence or degradation would result in an unacceptable risk.",
              "All features or functions that must perform properly to prevent harm to the patient, operator or others are important, but not every feature or function of ME equipment is essential performance. Essential performance can also be defined as all active mitigation measures that need to be maintained to reduce hazardous situations to an acceptable residual risk, in addition to maintaining life-supporting functions.",
              "Assessment of this risk is made on the assumption that the performance aspect in question has been lost or degraded and takes account of the probability that harm would then occur (which in some instances could be 100 %) and the severity of that harm. Application of the risk management process then ensures that the probability of loss of the performance aspect is low enough to make the residual risk acceptable.",
              "The review of all active mitigation measures shows the following functions necessary for risk reduction and essential performance:"] {
        d.p(x);
    }
    let ep = db.q("SELECT * FROM ess_perf ORDER BY pos, id", p![]);
    let mut t = T::new(&[800, 2900, 2900, 700, 1366], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("ID", YELLOW_HD), hd("Essential Performance", YELLOW_HD), hd("Pass / Fail Criteria", YELLOW_HD), hd("Alarm", YELLOW_HD), hd("Risk Control", YELLOW_HD)]);
    for (i, r) in ep.iter().enumerate() {
        t.rows.push(vec![C { jc: Some("center"), ..cb(format!("EP-{}", i + 1)) }, cb(r.s("function")), c(r.s("criteria")), C { jc: Some("center"), ..c(r.s("alarm")) }, c(r.s("ref"))]);
    }
    if ep.is_empty() { for _ in 0..3 { t.rows.push((0..5).map(|_| c("")).collect()); } }
    d.raw(&t.xml());

    // ================================================================ 17 SOFTWARE
    d.h1("SOFTWARE DESCRIPTION");
    d.lines_or_ph(&text_of("Software description"), "Software description: software systems, processors, function, SOUP / OTS components", false);
    let sw = db.q("SELECT * FROM software ORDER BY pos, id", p![]);
    let mut t = T::new(&[400, 2400, 1900, 900, 1300, 1766], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("#", GREY_HD), hd("Software System", GREY_HD), hd("Residing on", GREY_HD), hd("Version", GREY_HD), hd("Written in", GREY_HD), hd("SOUP", GREY_HD)]);
    for (i, r) in sw.iter().enumerate() {
        t.rows.push(vec![C { jc: Some("center"), ..c((i + 1).to_string()) }, cb(r.s("name")), c(r.s("resides")), c(r.s("version")), c(r.s("language")), c(r.s("soup"))]);
    }
    if sw.is_empty() { for _ in 0..2 { t.rows.push((0..6).map(|_| c("")).collect()); } }
    d.raw(&t.xml());
    d.caption("Table 5: Software Systems");

    d.h1("IEC 62304 CONSIDERATIONS");
    d.p("The manufacturer shall assign to each software system a software safety class (A, B or C) according to the possible effects on the patient, operator or other people resulting from a hazard to which the software system can contribute. The software safety classes are initially assigned based on severity:");
    d.bullets(&["Class A: No injury or damage to health is possible".into(), "Class B: Non-serious injury is possible".into(), "Class C: Death or serious injury is possible".into()]);
    d.p("If the hazard could arise from a failure of the software system to behave as specified, the probability of such failure is assumed to be 100 percent. If the risk of death or serious injury arising from a software failure is subsequently reduced to an acceptable level by a hardware risk control measure, either by reducing the consequences of the failure or by reducing the probability of death or serious injury arising from that failure, the software safety classification may be reduced from C to B; if the risk of non-serious injury is similarly reduced by a hardware risk control measure, the classification may be reduced from B to A.");
    d.p("SERIOUS INJURY is defined as injury or illness that directly or indirectly is life-threatening, results in permanent impairment of a body function or permanent damage to a body structure, or necessitates medical or surgical intervention to prevent permanent impairment of a body function or permanent damage to a body structure.");
    d.p("A safety software system that cannot itself contribute directly to a hazardous situation but controls situations in which serious injury or death can occur inherits the safety classification of the hazard it is controlling. Based on these definitions the software systems are characterized as:");
    let mut t = T::new(&[400, 2400, 1900, 2800, 1166], 18);
    t.header_rows = 1;
    t.rows.push(vec![hd("#", GREY_HD), hd("Software System", GREY_HD), hd("Residing on", GREY_HD), hd("Highest Risk", GREY_HD), hd("IEC 62304 Class", GREY_HD)]);
    for (i, r) in sw.iter().enumerate() {
        t.rows.push(vec![C { jc: Some("center"), ..c((i + 1).to_string()) }, cb(r.s("name")), c(r.s("resides")), c(r.s("rationale")), C { jc: Some("center"), ..cb(r.s("sclass")) }]);
    }
    if sw.is_empty() { for _ in 0..2 { t.rows.push((0..5).map(|_| c("")).collect()); } }
    d.raw(&t.xml());
    d.caption("Table 6: IEC 62304 Classification");

    // ================================================================ 19 RESIDUAL RISK
    d.h1("RESIDUAL RISK");
    d.p("Associated hazards can only be reduced to an acceptable level and not eliminated entirely. The residual risks associated with specific hazards are equivalent to the risk class of the mitigated hazard. Through design, inspection, verification and validation activities, as well as user documentation, the potential risk levels associated with all hazards have been mitigated to be acceptable or reduced as far as possible. The residual risk for each identified hazard is defined by the mitigated risk parameters in chapter 12 of this document.");
    if dash.it_post == 0 && dash.no_post == 0 && dash.not_analysed == 0 && dash.hazards_active > 0 {
        d.p(&format!("At this stage, no risks remain intolerable ({} risk lines evaluated; residual risk classes: {}).", dash.lines,
                     logic::classes(db).iter().map(|k| format!("{k} {}", dash.class_post.get(*k).copied().unwrap_or(0))).collect::<Vec<_>>().join(", ")));
    } else {
        d.p(&format!("Open items at this stage: {} risk line(s) with intolerable residual risk, {} risk line(s) without residual rating, {} hazard(s) not analysed.",
                     dash.it_post, dash.no_post, dash.not_analysed));
        d.ph("Describe the handling of the remaining intolerable risks (further risk control or benefit-risk analysis)", 2);
    }
    d.ph("Significant residual risks disclosed in the accompanying documents (IFU / labeling)", 2);

    // ================================================================ 20 RISK-BENEFIT
    d.h1("RISK-BENEFIT");
    d.p("The results of the hazard analysis show that all hazards have been sufficiently mitigated for the clinical environment and are controlled to make a critical system behavior unlikely even under single fault conditions.");
    d.p(&format!("The {device}, like all medical devices, carries some residual risk. The residual risk associated with this device, compared with the potential benefits of its application, is deemed acceptable. No hazardous situations were identified with the risk evaluation criteria 'intolerable' after mitigation{}; the reviewed hazards have been mitigated as far as possible. Hazard conditions were resolved through at least one of the following:",
                 if dash.rb > 0 { format!(" without a documented benefit-risk decision ({} measure(s) with R/B = *)", dash.rb) } else { String::new() }));
    d.bullets(&["System design".into(), "Hardware design".into(), "Software design".into(), "Development design controls and quality system procedures".into(),
                "Operator knowledge".into(), "Operator training".into(), "Labeling".into()]);
    d.ph("Summarize the medical benefit and state the overall risk-benefit conclusion", 2);
    d.p(&format!("In conclusion, the {device} has an acceptable safety profile."));

    // ================================================================ 21 ATTACHMENTS
    d.h1("ATTACHMENTS");
    d.ph("List attachments, e.g. checklist 'Risk management evaluation for ME equipment and ME systems' (IEC 60601-1), EMC risk evaluation (IEC 60601-1-2), usability risk analysis, biological risk assessment", 3);

    // section properties
    // Section properties: A4 portrait, margins, header / footer references; titlePg = different first page (cover).
    d.raw(&format!("<w:sectPr><w:headerReference w:type=\"default\" r:id=\"rIdHdr\"/><w:headerReference w:type=\"first\" r:id=\"rIdHdrFirst\"/>\
        <w:footerReference w:type=\"default\" r:id=\"rIdFtr\"/><w:footerReference w:type=\"first\" r:id=\"rIdFtrFirst\"/>\
        <w:pgSz w:w=\"{PAGE_W}\" w:h=\"16838\" w:code=\"9\"/><w:pgMar w:top=\"1296\" w:right=\"{MARG_R}\" w:bottom=\"1296\" w:left=\"{MARG_L}\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>\
        <w:cols w:space=\"720\"/><w:titlePg/></w:sectPr>"));

    // ================================================================ write the package
    // Build the package parts: relationships for every image and chart, content types, document properties.
    let company = if customer.trim().is_empty() { "[Company]".to_string() } else { customer.clone() };
    let doc_xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document {NS}><w:body>{}</w:body></w:document>", d.body);
    let mut rels = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rIdStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>\
        <Relationship Id=\"rIdNum\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>\
        <Relationship Id=\"rIdSet\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings\" Target=\"settings.xml\"/>\
        <Relationship Id=\"rIdHdr\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header1.xml\"/>\
        <Relationship Id=\"rIdHdrFirst\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/header\" Target=\"header2.xml\"/>\
        <Relationship Id=\"rIdFtr\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer1.xml\"/>\
        <Relationship Id=\"rIdFtrFirst\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer\" Target=\"footer2.xml\"/>");
    for i in 0..d.images.len() {
        rels.push_str(&format!("<Relationship Id=\"rIdImg{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/image{}.png\"/>", i + 1, i + 1));
    }
    for i in 0..d.charts.len() {
        rels.push_str(&format!("<Relationship Id=\"rIdChart{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"charts/chart{}.xml\"/>", i + 1, i + 1));
    }
    rels.push_str("</Relationships>");
    let mut ct = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
        <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>\
        <Default Extension=\"png\" ContentType=\"image/png\"/>\
        <Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
        <Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
        <Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>\
        <Override PartName=\"/word/settings.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml\"/>\
        <Override PartName=\"/word/header1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>\
        <Override PartName=\"/word/header2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml\"/>\
        <Override PartName=\"/word/footer1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\
        <Override PartName=\"/word/footer2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\"/>\
        <Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/>\
        <Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/>");
    for i in 0..d.charts.len() {
        ct.push_str(&format!("<Override PartName=\"/word/charts/chart{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.drawingml.chart+xml\"/>", i + 1));
    }
    ct.push_str("</Types>");
    let now_iso = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let core = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\
        <dc:title>{}</dc:title><dc:creator>{}</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{now_iso}</dcterms:created><dcterms:modified xsi:type=\"dcterms:W3CDTF\">{now_iso}</dcterms:modified></cp:coreProperties>",
        esc(&title), esc(&db.meta("prepared")));
    let app = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>SSI HRA</Application></Properties>";
    let root_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
        <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>";
    let hdr_rels = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rIdLogo\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"media/logo.png\"/></Relationships>";
    let empty_hdr = format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:hdr {NS}><w:p><w:pPr><w:pStyle w:val=\"Header\"/></w:pPr></w:p></w:hdr>");

    // Write all parts into the ZIP file. Each chart gets its own relationship file (for the background picture).
    let file = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut z = zip::ZipWriter::new(file);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut put = |name: &str, data: &[u8]| -> Result<(), String> {
        z.start_file(name, opt).map_err(|e| e.to_string())?;
        z.write_all(data).map_err(|e| e.to_string())
    };
    put("[Content_Types].xml", ct.as_bytes())?;
    put("_rels/.rels", root_rels.as_bytes())?;
    put("docProps/core.xml", core.as_bytes())?;
    put("docProps/app.xml", app.as_bytes())?;
    put("word/document.xml", doc_xml.as_bytes())?;
    put("word/_rels/document.xml.rels", rels.as_bytes())?;
    put("word/styles.xml", styles_xml().as_bytes())?;
    put("word/numbering.xml", numbering_xml().as_bytes())?;
    put("word/settings.xml", settings_xml().as_bytes())?;
    put("word/header1.xml", header_xml(&title, &db.meta("doc_no"), &db.meta("revision")).as_bytes())?;
    put("word/_rels/header1.xml.rels", hdr_rels.as_bytes())?;
    put("word/header2.xml", empty_hdr.as_bytes())?;
    put("word/footer1.xml", footer_xml(&format!("{company}  Proprietary and Confidential"), &format!("{}  |  {stamp}", s_or(db.meta("doc_no"), "Doc#"))).as_bytes())?;
    put("word/footer2.xml", footer_first_xml().as_bytes())?;
    put("word/media/logo.png", LOGO)?;
    for (i, img) in d.images.iter().enumerate() {
        put(&format!("word/media/image{}.png", i + 1), img)?;
    }
    for (i, ch) in d.charts.iter().enumerate() {
        put(&format!("word/charts/chart{}.xml", i + 1), ch.as_bytes())?;
        let mut r = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
        if let Some(bg) = &d.chart_imgs[i] {
            put(&format!("word/media/chartbg{}.png", i + 1), bg)?;
            r.push_str(&format!("<Relationship Id=\"rIdBg\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/chartbg{}.png\"/>", i + 1));
        }
        r.push_str("</Relationships>");
        put(&format!("word/charts/_rels/chart{}.xml.rels", i + 1), r.as_bytes())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}
