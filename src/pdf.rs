//! SSI HRA - PDF results package. Created 2026-11-30 (UTC+7).
//! Title page, scope, hazards, analysis (classic layout), RC / HC tables and the three risk charts (one per page).
//! Updated 2026-12-08 16:30 (UTC+7) - commented in detail.
//! Own small layout engine on printpdf (landscape Letter, DejaVu Sans embedded).
//! Copyright (c) 2026 System Safety, Inc. - MIT License (see LICENSE).

//!
//! # How the PDF is built (for beginners)
//!
//! `printpdf` (pinned to 0.7.0 - see CLAUDE.md) can only place text, lines, filled shapes and images at given
//! coordinates. Everything else - word wrapping, tables that continue on the next page with repeated headers,
//! headings that do not stand alone at the bottom of a page - is done by the small layout engine in `Doc`:
//!
//! * All sizes are in **points** (1 pt = 1/72 inch); the page is US Letter landscape, 792 x 612 pt.
//! * `Doc::y` is the current writing position measured **from the top** of the page. printpdf measures from the
//!   bottom in millimetres, so every drawing call converts with `mm(PH - y)`.
//! * Text widths are measured with the real glyph widths of the embedded DejaVu fonts (`ttf_parser`), so wrapping
//!   is exact. DejaVu covers characters like • – ≥ µ that the 14 standard PDF fonts lack.
//! * Every page has one layer; the layers are kept in `Doc::layers` so that the header / footer ("Page i of n")
//!   can be drawn on all pages at the very end, when the page count is known.
//!
//! Content order of `make_pdf`: title page (logo, project data, purpose, profile, team, revisions) -> intended use
//! and user characteristics -> scope -> references -> definitions (safe state) -> characteristics (Annex A) -> hazard
//! examples (Annex C) -> hazards table -> analysis table (classic HRA layout) -> unique risk controls (RC) and hazard
//! causes (HC) -> risks covered by standards -> essential performance -> software -> three charts. Chapters without
//! content are left out.
use crate::db::{risk_colors, Db};
use crate::logic::{self, opt};
use crate::p;
use crate::report;
use printpdf::*;
use std::io::BufWriter;

// Fonts and logo are built into the program (include_bytes!) - nothing has to be installed on the PC.
static FONT_R: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
static FONT_B: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");
static LOGO: &[u8] = include_bytes!("../assets/ssi_logo.png");

/// corporate logo flattened on white (PDF images without alpha)
// Every pixel is mixed with white according to its transparency (alpha): out = colour * a + 255 * (1 - a).
fn logo_image() -> Option<Image> {
    let img = image_crate::load_from_memory(LOGO).ok()?.to_rgba8();
    let mut rgb = image_crate::RgbImage::new(img.width(), img.height());
    for (x, y, p) in img.enumerate_pixels() {
        let a = p[3] as f32 / 255.0;
        let mix = |c: u8| (c as f32 * a + 255.0 * (1.0 - a)).round() as u8;
        rgb.put_pixel(x, y, image_crate::Rgb([mix(p[0]), mix(p[1]), mix(p[2])]));
    }
    Some(Image::from_dynamic_image(&image_crate::DynamicImage::ImageRgb8(rgb)))
}

/// place the logo with its top-left corner at (x, y from top), width w (pt)
fn put_logo(layer: &PdfLayerReference, x: f32, y: f32, w: f32) {
    if let Some(img) = logo_image() {
        // The logo PNG is 250 x 227 pixels. printpdf scales images by dpi, so choose the dpi that gives width `w`.
        let (pw, ph) = (250.0f32, 227.0f32);
        let dpi = pw / (w / 72.0);
        let h = ph / dpi * 72.0;
        img.add_to_layer(layer.clone(), ImageTransform { translate_x: Some(mm(x)), translate_y: Some(mm(PH - y - h)), dpi: Some(dpi), ..Default::default() });
    }
}

// Page width / height and the margins left, right, top, bottom - all in points.
const PW: f32 = 792.0; // pt, landscape letter
const PH: f32 = 612.0;
const ML: f32 = 36.0;
const MR: f32 = 36.0;
const MT: f32 = 46.0;
const MB: f32 = 46.0;

/// Points -> millimetres (printpdf's unit): 1 pt = 0.352778 mm.
fn mm(pt: f32) -> Mm {
    Mm(pt * 0.352_778)
}

#[derive(Clone, Copy)]
/// A colour as red, green, blue fractions 0.0..1.0 (the form PDF uses).
pub struct Rgbc(pub f32, pub f32, pub f32);

/// "#RRGGBB" -> [`Rgbc`] (black if the text is not valid).
pub fn hexc(h: &str) -> Rgbc {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap_or(0);
    Rgbc(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0)
}

// Colour scheme: blue-grey for table headers / sub-headings, almost black for headings, light grey lines, grey text.
const PRIMARY: &str = "#37474F";
const DARK: &str = "#263238";
const DIV: &str = "#E0E0E0";
const MUTED: &str = "#616161";

/// Glyph metrics of the regular and bold font - used to measure text width for wrapping and alignment.
struct Metrics {
    r: ttf_parser::Face<'static>,
    b: ttf_parser::Face<'static>,
}

impl Metrics {
    /// Width of `text` in points at font `size`: sum of the glyph advances (font units) scaled by size / units-per-em.
    /// A character missing in the font counts as 0.55 em.
    fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        let f = if bold { &self.b } else { &self.r };
        let upem = f.units_per_em() as f32;
        text.chars().map(|c| f.glyph_index(c).and_then(|g| f.glyph_hor_advance(g)).unwrap_or((upem * 0.55) as u16) as f32).sum::<f32>() * size / upem
    }
    /// word wrap into lines that fit `w`
    fn wrap(&self, text: &str, size: f32, bold: bool, w: f32) -> Vec<String> {
        let mut out = vec![];
        // Each line break starts a new paragraph; words are added to the line while the line still fits.
        for para in text.split('\n') {
            let mut line = String::new();
            for word in para.split(' ') {
                let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
                if self.width(&cand, size, bold) <= w || line.is_empty() {
                    if self.width(&cand, size, bold) > w && line.is_empty() {
                        // break a very long word
                        let mut part = String::new();
                        for ch in word.chars() {
                            let c2 = format!("{part}{ch}");
                            if self.width(&c2, size, bold) > w && !part.is_empty() {
                                out.push(part.clone());
                                part = ch.to_string();
                            } else {
                                part = c2;
                            }
                        }
                        line = part;
                    } else {
                        line = cand;
                    }
                } else {
                    out.push(line);
                    line = word.to_string();
                }
            }
            out.push(line);
        }
        out
    }
}

#[derive(Clone)]
/// One table cell: text, bold, background (None = transparent), text colour, centred, struck through (not
/// applicable hazards), and `span` = number of columns it covers (used for the group headers of the analysis table).
pub struct Cell {
    pub text: String,
    pub bold: bool,
    pub bg: Option<Rgbc>,
    pub fg: Rgbc,
    pub center: bool,
    pub strike: bool,
    pub span: usize,
}

impl Cell {
    /// Normal text cell.
    fn t(s: impl Into<String>) -> Cell {
        Cell { text: s.into(), bold: false, bg: None, fg: hexc("#212121"), center: false, strike: false, span: 1 }
    }
    /// Bold text cell.
    fn b(s: impl Into<String>) -> Cell {
        Cell { bold: true, ..Cell::t(s) }
    }
    /// Header cell: bold white centred text on the primary colour.
    fn hd(s: impl Into<String>) -> Cell {
        Cell { bold: true, fg: hexc("#FFFFFF"), center: true, bg: Some(hexc(PRIMARY)), ..Cell::t(s) }
    }
}

#[derive(Clone)]
/// One table row. `line_above` = optional separator line (thickness, colour, starting column) - used to show where a
/// new hazard, cause or source begins; `grey` = draw all text grey (dropped hazards).
pub struct TRow {
    pub cells: Vec<Cell>,
    pub line_above: Option<(f32, Rgbc, usize)>, // thickness, colour, from column
    pub grey: bool,
}

/// The document being written: printpdf document, one layer per page, the two fonts, metrics and the current y position.
struct Doc {
    doc: PdfDocumentReference,
    layers: Vec<PdfLayerReference>,
    fr: IndirectFontRef,
    fb: IndirectFontRef,
    m: Metrics,
    y: f32, // distance from top
}

impl Doc {
    /// Layer of the current (last) page - all drawing goes there.
    fn layer(&self) -> &PdfLayerReference {
        self.layers.last().unwrap()
    }
    /// Starts a new page and puts the writing position at the top margin.
    fn new_page(&mut self) {
        let (pg, ly) = self.doc.add_page(mm(PW), mm(PH), "Layer");
        self.layers.push(self.doc.get_page(pg).get_layer(ly));
        self.y = MT;
    }
    /// Sets the fill colour (used for text and filled shapes).
    fn fill(&self, c: Rgbc) {
        self.layer().set_fill_color(Color::Rgb(Rgb::new(c.0, c.1, c.2, None)));
    }
    /// Sets line colour and thickness.
    fn stroke(&self, c: Rgbc, w: f32) {
        self.layer().set_outline_color(Color::Rgb(Rgb::new(c.0, c.1, c.2, None)));
        self.layer().set_outline_thickness(w);
    }
    /// text at x, baseline y (from top)
    fn text(&self, s: &str, x: f32, y: f32, size: f32, bold: bool, c: Rgbc) {
        self.fill(c);
        self.layer().use_text(s, size, mm(x), mm(PH - y), if bold { &self.fb } else { &self.fr });
    }
    /// Text that ends at x = xr (right aligned).
    fn text_right(&self, s: &str, xr: f32, y: f32, size: f32, bold: bool, c: Rgbc) {
        let w = self.m.width(s, size, bold);
        self.text(s, xr - w, y, size, bold, c);
    }
    /// Text centred on x = xc.
    fn text_center(&self, s: &str, xc: f32, y: f32, size: f32, bold: bool, c: Rgbc) {
        let w = self.m.width(s, size, bold);
        self.text(s, xc - w / 2.0, y, size, bold, c);
    }
    /// Filled rectangle with its top-left corner at (x, y from top), width w, height h.
    fn rect(&self, x: f32, y: f32, w: f32, h: f32, c: Rgbc) {
        self.fill(c);
        let pts = vec![(Point::new(mm(x), mm(PH - y)), false), (Point::new(mm(x + w), mm(PH - y)), false),
                       (Point::new(mm(x + w), mm(PH - y - h)), false), (Point::new(mm(x), mm(PH - y - h)), false)];
        self.layer().add_polygon(Polygon { rings: vec![pts], mode: path::PaintMode::Fill, winding_order: path::WindingOrder::NonZero });
    }
    /// Straight line from (x1, y1) to (x2, y2), y from top.
    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, c: Rgbc, w: f32) {
        self.stroke(c, w);
        self.layer().add_line(Line { points: vec![(Point::new(mm(x1), mm(PH - y1)), false), (Point::new(mm(x2), mm(PH - y2)), false)], is_closed: false });
    }
    /// Filled circle (a 40-corner polygon), optionally with a 1.2 pt border - the bubbles of the risk charts.
    fn circle(&self, cx: f32, cy: f32, r: f32, fillc: Rgbc, border: Option<Rgbc>) {
        let n = 40;
        let pts: Vec<(Point, bool)> = (0..n).map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            (Point::new(mm(cx + r * a.cos()), mm(PH - (cy + r * a.sin()))), false)
        }).collect();
        self.fill(fillc);
        if let Some(b) = border {
            self.stroke(b, 1.2);
            self.layer().add_polygon(Polygon { rings: vec![pts], mode: path::PaintMode::FillStroke, winding_order: path::WindingOrder::NonZero });
        } else {
            self.layer().add_polygon(Polygon { rings: vec![pts], mode: path::PaintMode::Fill, winding_order: path::WindingOrder::NonZero });
        }
    }
    /// Space left on the current page above the bottom margin.
    fn room(&self) -> f32 {
        PH - MB - self.y
    }
    /// Starts a new page if less than `h` points are left.
    fn ensure(&mut self, h: f32) {
        if self.room() < h {
            self.new_page();
        }
    }
    /// Heading of font size `size` in colour `c`, `before` points below the previous content. It needs room for itself
    /// plus some lines (size * 2.5 + 30) - otherwise it moves to the next page so it never stands alone at the bottom.
    fn heading(&mut self, s: &str, size: f32, c: &str, before: f32) {
        self.ensure(size * 2.5 + 30.0);
        self.y += before + size;
        self.text(s, ML, self.y, size, true, hexc(c));
        self.y += size * 0.45;
    }
    /// Wrapped paragraph over the full text width, optionally with a bullet (•) and 12 pt indent; line height = 1.32 x size.
    fn para(&mut self, s: &str, size: f32, bullet: bool) {
        let ind = if bullet { 12.0 } else { 0.0 };
        let lines = self.m.wrap(s, size, false, PW - ML - MR - ind);
        let lead = size * 1.32;
        for (i, l) in lines.iter().enumerate() {
            self.ensure(lead);
            self.y += lead;
            if bullet && i == 0 {
                self.text("•", ML + 2.0, self.y, size, false, hexc("#212121"));
            }
            self.text(l, ML + ind, self.y, size, false, hexc("#212121"));
        }
    }

    /// table with repeated header rows; widths in pt
    ///
    /// `header` rows are repeated at the top of every page the table runs onto; `grid` draws vertical cell borders.
    /// Each row is first *measured* (wrapped text lines per cell -> row height = tallest cell + padding), then drawn.
    /// A row never splits across pages: if it does not fit, a new page with the header is started first.
    fn table(&mut self, widths: &[f32], header: &[TRow], rows: &[TRow], size: f32, grid: bool) {
        let lead = size * 1.2;
        let pad = 2.5;
        // measure(row) -> (wrapped lines of each cell, row height). A cell spanning columns gets the sum of their widths.
        let measure = |d: &Doc, r: &TRow| -> (Vec<Vec<String>>, f32) {
            let mut col = 0;
            let mut out = vec![];
            let mut h: f32 = 0.0;
            for c in &r.cells {
                let w: f32 = widths[col..(col + c.span).min(widths.len())].iter().sum::<f32>() - 2.0 * pad;
                let ls = if c.text.is_empty() { vec![] } else { d.m.wrap(&c.text, size, c.bold, w.max(4.0)) };
                h = h.max(ls.len() as f32 * lead);
                out.push(ls);
                col += c.span;
            }
            (out, h.max(lead) + 2.0 * pad)
        };
        // draw(row): background, text lines (left or centred, optional strike line), borders, bottom line, separator above.
        let draw = |d: &Doc, r: &TRow, ls: &[Vec<String>], h: f32| {
            let mut x = ML;
            let mut col = 0;
            for (k, c) in r.cells.iter().enumerate() {
                let w: f32 = widths[col..(col + c.span).min(widths.len())].iter().sum();
                if let Some(bg) = c.bg {
                    d.rect(x, d.y, w, h, bg);
                }
                let fg = if r.grey { hexc("#9E9E9E") } else { c.fg };
                for (i, l) in ls[k].iter().enumerate() {
                    let by = d.y + pad + (i as f32 + 1.0) * lead - size * 0.25;
                    if c.center {
                        d.text_center(l, x + w / 2.0, by, size, c.bold, fg);
                    } else {
                        d.text(l, x + pad, by, size, c.bold, fg);
                    }
                    if c.strike {
                        let lw = d.m.width(l, size, c.bold);
                        d.line(x + pad, by - size * 0.3, x + pad + lw, by - size * 0.3, fg, 0.5);
                    }
                }
                if grid {
                    d.stroke(hexc(DIV), 0.25);
                    d.line(x, d.y, x, d.y + h, hexc(DIV), 0.25);
                    d.line(x + w, d.y, x + w, d.y + h, hexc(DIV), 0.25);
                }
                x += w;
                col += c.span;
            }
            let total: f32 = widths.iter().sum();
            d.line(ML, d.y + h, ML + total, d.y + h, hexc(DIV), 0.3);
            if let Some((t, c, from)) = r.line_above {
                let x0 = ML + widths[..from].iter().sum::<f32>();
                d.line(x0, d.y, ML + total, d.y, c, t);
            }
        };
        // Measure the header once; it is drawn again after every page break.
        let hm: Vec<_> = header.iter().map(|r| measure(self, r)).collect();
        let hh: f32 = hm.iter().map(|x| x.1).sum();
        let put_header = |d: &mut Doc| {
            for (r, (ls, h)) in header.iter().zip(hm.iter()) {
                draw(d, r, ls, *h);
                d.y += h;
            }
        };
        self.ensure(hh + 30.0);
        put_header(self);
        for r in rows {
            let (ls, h) = measure(self, r);
            if self.room() < h {
                self.new_page();
                put_header(self);
            }
            draw(self, r, &ls, h);
            self.y += h;
        }
    }
}

/// Creates the complete PDF report of the project at `path` (see the module description for the chapter order).
pub fn make_pdf(db: &Db, path: &str) -> Result<(), String> {
    let stamp = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    // New document (title = project name) with the first page, the embedded fonts and their metrics.
    let (doc, pg, ly) = PdfDocument::new(format!("HRA {}", db.meta("project")), mm(PW), mm(PH), "Layer");
    let fr = doc.add_external_font(std::io::Cursor::new(FONT_R)).map_err(|e| e.to_string())?;
    let fb = doc.add_external_font(std::io::Cursor::new(FONT_B)).map_err(|e| e.to_string())?;
    let m = Metrics { r: ttf_parser::Face::parse(FONT_R, 0).map_err(|e| e.to_string())?, b: ttf_parser::Face::parse(FONT_B, 0).map_err(|e| e.to_string())? };
    let first = doc.get_page(pg).get_layer(ly);
    let mut d = Doc { doc, layers: vec![first], fr, fb, m, y: MT };
    let prof = logic::active_profile(db);
    let device = { let x = db.meta("device"); if x.is_empty() { "device".to_string() } else { x } };
    // k8: a two-column "label: value" row for the project data table of the title page.
    let k8 = |l: &str, v: String| TRow { cells: vec![Cell::b(l), Cell::t(v)], line_above: None, grey: false };

    // ---- title page
    // Title page: logo, title, project name, header data table, purpose bullets, profile, basis, team, revisions.
    put_logo(d.layer(), ML, MT - 6.0, 62.0);
    d.y += 56.0;
    d.heading("Hazard and Risk Analysis", 22.0, DARK, 0.0);
    d.heading(&db.meta("project"), 14.0, DARK, 4.0);
    d.y += 6.0;
    let mut rows: Vec<TRow> = crate::db::META_FIELDS.iter().map(|(k, l)| k8(l, db.meta(k))).collect();
    rows.push(k8("Risk profile", prof.as_ref().map(|p| p.s("name")).unwrap_or_default()));
    rows.push(k8("Regulatory basis", logic::basis_label(&logic::basis(db)).to_string()));
    d.table(&[115.0, 400.0], &[], &rows, 8.0, false);
    d.heading("Purpose", 10.5, PRIMARY, 10.0);
    for x in [format!("Identify possible risks and hazards that could occur to a patient, operator, or bystander if a component or subsystem of the {device} fails to provide adequate safety."),
              "Estimate the risk by determining the occurrence probability (likelihood) of the hazard.".into(),
              "Estimate the maximum possible severity of the hazard.".into(),
              "Determine the likelihood and / or severity reduction necessary to make the risk acceptable; identify risk control measures.".into(),
              "Analyze whether the proposed risk control measures introduce additional hazards.".into(),
              "Estimate the resulting (residual) risk of the controlled or mitigated hazard.".into()] {
        d.para(&x, 9.5, true);
    }
    if let Some(p) = &prof {
        if !p.s("rationale").is_empty() {
            d.heading("Risk acceptability profile", 10.5, PRIMARY, 8.0);
            d.para(&format!("{}: {}", p.s("name"), p.s("rationale")), 9.5, false);
        }
    }
    d.para(&format!("Regulatory basis: {}", if logic::basis(db) == "EU" {
        "EU MDR - every risk is reduced as far as possible (AFAP); risk classes IT and AFAP only, ALARP / broadly acceptable cells of the profile are evaluated as AFAP."
    } else { "ISO 14971 / FDA - risk classes IT, ALARP, AFAP and BA as defined in the profile." }), 9.5, false);
    let team = db.q("SELECT * FROM team ORDER BY pos, id", p![]);
    if !team.is_empty() {
        d.heading("Team", 10.5, PRIMARY, 8.0);
        let h = TRow { cells: vec![Cell::hd("Team member"), Cell::hd("Abbr."), Cell::hd("Role / qualification")], line_above: None, grey: false };
        let rows: Vec<TRow> = team.iter().map(|r| TRow { cells: vec![Cell::t(r.s("name")), Cell::t(r.s("abbr")), Cell::t(r.s("role"))], line_above: None, grey: false }).collect();
        d.table(&[158.0, 58.0, 295.0], &[h], &rows, 8.0, false);
    }
    let revs = db.q("SELECT * FROM revisions ORDER BY pos, id", p![]);
    if !revs.is_empty() {
        d.heading("Revision history", 10.5, PRIMARY, 8.0);
        let h = TRow { cells: vec![Cell::hd("Rev"), Cell::hd("Date"), Cell::hd("Author"), Cell::hd("Description")], line_above: None, grey: false };
        let rows: Vec<TRow> = revs.iter().map(|r| TRow { cells: vec![Cell::t(r.s("rev")), Cell::t(r.s("date")), Cell::t(r.s("author")), Cell::t(r.s("description"))],
                                                         line_above: None, grey: false }).collect();
        d.table(&[43.0, 65.0, 86.0, 317.0], &[h], &rows, 8.0, false);
    }

    // ---- intended use, scope, references, safe state, characteristics, hazard domains
    // Helpers for the report-content chapters: hrow = header row from labels, trow = plain row from cells,
    // text_of = text of a scope section, put_sections = each non-empty section as heading + paragraph(s)
    // (several lines become bullets), grp = the sections of a Project tab (report::GROUPS).
    let hrow = |hs: &[&str]| TRow { cells: hs.iter().map(|h| Cell::hd(*h)).collect(), line_above: None, grey: false };
    let trow = |v: Vec<Cell>| TRow { cells: v, line_above: None, grey: false };
    let text_of = |sec: &str| db.vals("SELECT text FROM scope WHERE section=?", p![sec]);
    let put_sections = |d: &mut Doc, secs: &[&str]| {
        for sec in secs {
            let items: Vec<String> = text_of(sec).lines().filter(|x| !x.trim().is_empty()).map(|x| x.to_string()).collect();
            if items.is_empty() {
                continue;
            }
            d.ensure(30.0 + items.len().min(8) as f32 * 12.5);
            d.heading(sec, 10.5, PRIMARY, 6.0);
            let bullets = items.len() > 1;
            for it in items {
                d.para(&it, 9.5, bullets);
            }
        }
    };
    let grp = |g: &str| report::GROUPS.iter().find(|x| x.0 == g).map(|x| x.1.to_vec()).unwrap_or_default();
    let users = db.q("SELECT * FROM user_groups ORDER BY pos, id", p![]);
    // Intended use chapter: all sections of the tab except the last, then the user table, then the last section.
    let iu = grp("Intended use");
    if !users.is_empty() || iu.iter().any(|s| !text_of(s).trim().is_empty()) {
        d.new_page();
        d.heading("Intended Purpose / Intended Use", 14.0, DARK, 0.0);
        put_sections(&mut d, &iu[..iu.len() - 1]);
        if !users.is_empty() {
            d.heading("User characteristics", 10.5, PRIMARY, 8.0);
            let rows: Vec<TRow> = users.iter().map(|r| trow(["grp", "role", "age", "education", "experience", "training", "limitations"].iter()
                .enumerate().map(|(k, c)| if k == 0 { Cell::b(r.s(c)) } else { Cell::t(r.s(c)) }).collect())).collect();
            let cw = [110.0, 150.0, 50.0, 100.0, 100.0, 100.0, 130.0];
            d.table(&cw, &[hrow(&["User group", "Role / tasks", "Age", "Education", "Experience", "Training", "Limitations / special needs"])], &rows, 7.5, false);
        }
        put_sections(&mut d, &iu[iu.len() - 1..]);
    }
    let scg = grp("Scope");
    let shown = report::shown_sections();
    // Scope chapter also prints old sections that are no longer on any tab but still hold text (older files).
    let legacy: Vec<String> = db.q("SELECT section FROM scope WHERE trim(COALESCE(text,''))<>'' ORDER BY pos", p![]).iter().map(|r| r.s("section"))
        .filter(|x| !shown.contains(&x.as_str())).collect();
    if scg.iter().any(|s| !text_of(s).trim().is_empty()) || !legacy.is_empty() {
        d.new_page();
        d.heading("Scope", 14.0, DARK, 0.0);
        put_sections(&mut d, &scg);
        put_sections(&mut d, &legacy.iter().map(|x| x.as_str()).collect::<Vec<_>>());
    }
    // References: Methodology first, then Compliance; numbered {R1}, {R2} ... across both tables.
    let refs = db.q("SELECT * FROM refs ORDER BY CASE kind WHEN 'Methodology' THEN 0 ELSE 1 END, pos, id", p![]);
    if !refs.is_empty() {
        d.new_page();
        d.heading("References", 14.0, DARK, 0.0);
        let mut rn = 0;
        for (k, title, intro) in [("Methodology", "Methodology", "This analysis is based on the methodology described in:"),
                                  ("Compliance", "Compliance references", "Consensus standards considered for risk evaluation:")] {
            let rs: Vec<_> = refs.iter().filter(|r| if k == "Methodology" { r.s("kind") == k } else { r.s("kind") != "Methodology" }).collect();
            if rs.is_empty() {
                continue;
            }
            d.heading(title, 10.5, PRIMARY, 6.0);
            d.para(intro, 9.5, false);
            d.y += 6.0;
            let rows: Vec<TRow> = rs.iter().map(|r| { rn += 1; trow(vec![Cell::t(format!("{{R{}}}", rn)), Cell::b(r.s("number")), Cell::t(r.s("title"))]) }).collect();
            d.table(&[40.0, 170.0, 520.0], &[hrow(&["Ref.", "Number", "Title"])], &rows, 8.0, false);
        }
    }
    // Definitions chapter (safe state etc.) - on the same page if there is room for 120 pt.
    let sst = grp("Safe state");
    if sst.iter().any(|s| !text_of(s).trim().is_empty()) {
        d.ensure(120.0);
        d.heading("Definitions", 14.0, DARK, 14.0);
        put_sections(&mut d, &sst);
    }
    // Characteristics (Annex A) - only if at least one question was answered.
    let ch = db.q("SELECT * FROM characteristics ORDER BY pos, id", p![]);
    if ch.iter().any(|r| !r.s("answer").trim().is_empty()) {
        d.new_page();
        d.heading("Qualitative and Quantitative Characteristics", 14.0, DARK, 0.0);
        d.para("The questions of ISO 14971 / ISO/TR 24971 Annex A were used to identify the characteristics of the device that could affect safety.", 9.5, false);
        d.y += 6.0;
        let rows: Vec<TRow> = ch.iter().map(|r| {
            let topic = if r.s("question").is_empty() || r.s("question") == "(own question)" { r.s("topic") } else { format!("{}\n{}", r.s("topic"), r.s("question")) };
            trow(vec![Cell { center: true, ..Cell::b(r.s("num")) }, Cell::t(topic), Cell::t(r.s("answer")),
                      Cell { center: true, bold: r.s("relevant") == "Yes", ..Cell::t(r.s("relevant")) }])
        }).collect();
        d.table(&[30.0, 300.0, 350.0, 50.0], &[hrow(&["No.", "Characteristic / question", "Answer / rationale", "Relevant"])], &rows, 7.5, false);
    }
    // Hazard examples (Annex C) - only if at least one item has a status. One table per source; the category is printed
    // only on its first row (with a separator line); "Not applicable" items are struck through and grey, "Added" bold.
    let ex = db.q("SELECT * FROM hazard_examples ORDER BY pos, id", p![]);
    if ex.iter().any(|r| !r.s("status").is_empty()) {
        d.new_page();
        d.heading("Examples of Hazards and Hazard Domains", 14.0, DARK, 0.0);
        d.para("ISO 14971:2019 Annex C lists hazards and initiating events that should be considered. Hazards that can be excluded because of the design and function of the device are struck through; device-specific additions are shown in bold.", 9.5, false);
        d.y += 6.0;
        let mut srcs: Vec<String> = vec![];
        for r in &ex {
            if !srcs.contains(&r.s("source")) { srcs.push(r.s("source")); }
        }
        for src in srcs {
            d.heading(&src, 10.5, PRIMARY, 6.0);
            let mut last = String::new();
            let rows: Vec<TRow> = ex.iter().filter(|r| r.s("source") == src).map(|r| {
                let st = r.s("status");
                let na = st == "Not applicable";
                let cat = r.s("category");
                let show = if cat == last { String::new() } else { cat.clone() };
                let la = if cat != last && !last.is_empty() { Some((0.6, hexc("#90A4AE"), 0)) } else { None };
                last = cat;
                TRow { cells: vec![Cell::b(show), Cell { strike: na, bold: st == "Added", ..Cell::t(r.s("item")) },
                                   Cell::t(if st.is_empty() { "not assessed".into() } else { st.clone() }), Cell::t(r.s("note"))],
                       line_above: la, grey: na }
            }).collect();
            d.table(&[170.0, 260.0, 80.0, 220.0], &[hrow(&["Category", "Hazard / initiating event", "Status", "Rationale / reference"])], &rows, 7.5, false);
        }
    }

    // ---- hazards
    d.new_page();
    d.heading("Hazards, Hazardous Situations and Harms", 14.0, DARK, 0.0);
    d.y += 4.0;
    let sev = logic::severity(db);
    let st = logic::hazard_stats(db);
    // Hazards table: dropped hazards are struck through and grey and get no statistics; the residual risk cell is coloured.
    // The column widths are given in inches (x 72) and then scaled so the table fills the page width exactly.
    let hdr = TRow { cells: ["ID", "Status", "Domain", "Hazardous situation", "Description", "Harm (worst case)", "Latency", "Severity", "S", "Rationale",
                             "# Causes", "Max RPN post", "Residual"].iter().map(|h| Cell::hd(*h)).collect(), line_above: None, grey: false };
    let rows: Vec<TRow> = logic::hazard_rows(db).iter().enumerate().map(|(i, h)| {
        let dropped = h.s("status") == "Dropped";
        let s = if dropped { None } else { st.get(&h.id()).cloned() };
        let worst = s.as_ref().map(|x| x.worst.clone()).unwrap_or_default();
        let mut cells = vec![Cell::b(format!("H-{}", i + 1)), Cell::t(h.s("status")), Cell::t(h.s("domain")),
                             Cell { strike: dropped, ..Cell::t(h.s("situation")) }, Cell::t(h.s("description")), Cell::t(h.s("harm")), Cell::t(h.s("latency")),
                             Cell::t(h.i("severity").and_then(|x| sev.get(&x).cloned()).unwrap_or_default()), Cell::t(opt(h.i("severity"))),
                             Cell::t(h.s("rationale")), Cell::t(s.as_ref().map(|x| x.causes.to_string()).unwrap_or_default()),
                             Cell::t(s.as_ref().and_then(|x| x.max_post).map(|x| x.to_string()).unwrap_or_default()), Cell::t(worst.clone())];
        if let Some((bg, fg)) = risk_colors(&worst) {
            cells[12].bg = Some(hexc(bg));
            cells[12].fg = hexc(fg);
            cells[12].bold = true;
        }
        for k in [8, 10, 11, 12] {
            cells[k].center = true;
        }
        TRow { cells, line_above: None, grey: dropped }
    }).collect();
    let cw: Vec<f32> = [0.42, 0.6, 0.85, 1.35, 1.55, 1.1, 0.6, 0.75, 0.25, 1.25, 0.45, 0.45, 0.5].iter().map(|x| x * 72.0).collect();
    let sc_ = (PW - ML - MR) / cw.iter().sum::<f32>();
    d.table(&cw.iter().map(|x| x * sc_).collect::<Vec<_>>(), &[hdr], &rows, 6.6, false);

    // ---- analysis (classic layout)
    d.new_page();
    d.heading("Hazard and Risk Analysis", 14.0, DARK, 0.0);
    d.y += 4.0;
    // Analysis table (classic HRA layout): two header rows - group headers spanning several columns, then the 25 column
    // headers. Risk cells before / after are coloured. Separator lines: thick dark line = new hazard, medium line from
    // the cause column = new cause, thin line from the source column = new technical source.
    let grp = |s: &str, span: usize| Cell { span, bg: Some(hexc("#546E7A")), ..Cell::hd(s) };
    let h1 = TRow { cells: vec![grp("Hazardous situation", 4), grp("Cause and pre-mitigation risk", 6), grp("Risk control measure", 5),
                                grp("Post-mitigation (residual) risk", 5), grp("Evaluation", 5)], line_above: None, grey: false };
    let h2 = TRow { cells: ["ID", "Hazardous situation", "Severity", "S", "Hazard cause", "Technical source", "Likelihood", "L", "RPN", "Risk", "Obs.",
                            "Origin.", "MS", "Risk control measure", "NH?", "Likelihood", "L", "RPN", "Risk", "RR", "R/B", "Alarm", "Alloc.",
                            "Requirement / comment", "Verification"].iter().map(|h| Cell::hd(*h)).collect(), line_above: None, grey: false };
    let center = [3usize, 7, 8, 9, 10, 12, 14, 16, 17, 18, 19, 20, 21, 22];
    let rows: Vec<TRow> = logic::flat_rows(db, true).iter().enumerate().map(|(i, f)| {
        let vals = [f.hid.clone(), f.situation.clone(), f.severity.clone(), opt(f.s), f.cause.clone(), f.source.clone(), f.pre_lik.clone(), opt(f.pre_l),
                    opt(f.pre_rpn), f.pre_risk.clone(), f.observable.clone(), f.originator.clone(), f.ms.clone(), f.measure.clone(), f.nh.clone(),
                    f.post_lik_label(), opt(f.post_l), opt(f.post_rpn), f.post_risk.clone(), opt(f.rr), f.rb.clone(), f.alarm.clone(), f.alloc.clone(),
                    f.requirement.clone(), f.verification.clone()];
        let mut cells: Vec<Cell> = vals.iter().enumerate().map(|(k, v)| Cell { bold: k < 2, center: center.contains(&k), ..Cell::t(v.clone()) }).collect();
        for (k, code) in [(9usize, &f.pre_risk), (18, &f.post_risk)] {
            if let Some((bg, fg)) = risk_colors(code) {
                cells[k].bg = Some(hexc(bg));
                cells[k].fg = hexc(fg);
                cells[k].bold = true;
            }
        }
        let la = if i == 0 { None } else if f.new_hazard { Some((1.2, hexc(DARK), 0)) } else if f.new_cause { Some((0.7, hexc("#607D8B"), 4)) }
                 else if f.new_source && !f.source.is_empty() { Some((0.5, hexc("#90A4AE"), 5)) } else { None };
        TRow { cells, line_above: la, grey: false }
    }).collect();
    let cw = [0.36f32, 0.85, 0.6, 0.2, 0.75, 0.75, 0.55, 0.2, 0.28, 0.4, 0.28, 0.45, 0.25, 1.05, 0.25, 0.55, 0.2, 0.28, 0.4, 0.25, 0.25, 0.3, 0.33, 0.95, 0.5];
    let sc_ = (PW - ML - MR) / cw.iter().sum::<f32>();
    d.table(&cw.iter().map(|x| x * sc_).collect::<Vec<_>>(), &[h1, h2], &rows, 6.0, true);

    // ---- RC / HC
    d.new_page();
    d.heading("Unique Risk Controls (RC)", 14.0, DARK, 0.0);
    d.y += 4.0;
    // Unique risk controls (RC) and unique hazard causes (HC), each on its own page.
    let h = TRow { cells: ["RC ID", "Risk control measure", "# Uses", "First hazard", "MS", "Allocation", "Verification"].iter().map(|h| Cell::hd(*h)).collect(),
                   line_above: None, grey: false };
    let rows: Vec<TRow> = logic::rc_list(db).into_iter().map(|r| TRow { cells: vec![Cell::b(r.id), Cell::t(r.measure), Cell { center: true, ..Cell::t(r.uses.to_string()) },
        Cell { center: true, ..Cell::t(r.first) }, Cell { center: true, ..Cell::t(r.ms) }, Cell { center: true, ..Cell::t(r.alloc) }, Cell::t(r.verification)],
        line_above: None, grey: false }).collect();
    d.table(&[43.0, 331.0, 43.0, 58.0, 36.0, 58.0, 151.0], &[h], &rows, 7.0, false);
    d.new_page();
    d.heading("Unique Hazard Causes (HC)", 14.0, DARK, 0.0);
    d.y += 4.0;
    let h = TRow { cells: ["HC ID", "Hazard cause", "# Hazards", "First hazard"].iter().map(|h| Cell::hd(*h)).collect(), line_above: None, grey: false };
    let rows: Vec<TRow> = logic::hc_list(db).into_iter().map(|r| TRow { cells: vec![Cell::b(r.id), Cell::t(r.cause), Cell { center: true, ..Cell::t(r.hazards.to_string()) },
        Cell { center: true, ..Cell::t(r.first) }], line_above: None, grey: false }).collect();
    d.table(&[43.0, 360.0, 58.0, 65.0], &[h], &rows, 7.0, false);

    // ---- risks evaluated in consensus standards, essential performance, software
    // Compliance references with a "consideration" text: risks handled by compliance with that standard.
    let cons: Vec<_> = refs.iter().filter(|r| r.s("kind") != "Methodology" && !r.s("consideration").trim().is_empty()).collect();
    if !cons.is_empty() {
        d.new_page();
        d.heading("Risks Evaluated in Consensus Standards", 14.0, DARK, 0.0);
        d.para("Risks that are controlled by compliance with consensus standards are not repeated in the risk analysis table. The following items of these standards were considered specifically:", 9.5, false);
        d.y += 6.0;
        let rows: Vec<TRow> = cons.iter().map(|r| trow(vec![Cell::b(r.s("number")), Cell::t(r.s("title")), Cell::t(r.s("consideration"))])).collect();
        d.table(&[150.0, 250.0, 330.0], &[hrow(&["Standard", "Title", "Consideration"])], &rows, 8.0, false);
    }
    // Essential performance (IEC 60601-1) with running IDs EP-1, EP-2 ...
    let ep = db.q("SELECT * FROM ess_perf ORDER BY pos, id", p![]);
    if !ep.is_empty() {
        d.new_page();
        d.heading("Essential Performance", 14.0, DARK, 0.0);
        d.para("Essential performance (IEC 60601-1, 3.27): performance of a clinical function, other than that related to basic safety, where loss or degradation beyond the limits specified by the manufacturer results in an unacceptable risk. The review of the active risk control measures shows the following functions necessary for risk reduction and essential performance:", 9.5, false);
        d.y += 6.0;
        let rows: Vec<TRow> = ep.iter().enumerate().map(|(i, r)| trow(vec![Cell { center: true, ..Cell::b(format!("EP-{}", i + 1)) }, Cell::b(r.s("function")),
            Cell::t(r.s("criteria")), Cell { center: true, ..Cell::t(r.s("alarm")) }, Cell::t(r.s("ref"))])).collect();
        d.table(&[45.0, 230.0, 250.0, 60.0, 145.0], &[hrow(&["ID", "Essential performance", "Pass / fail criterion", "Alarm", "Risk control / reference"])], &rows, 8.0, false);
    }
    // Software chapter: free-text description, table of software systems, and the IEC 62304 class explanation.
    let sw = db.q("SELECT * FROM software ORDER BY pos, id", p![]);
    let swd = text_of("Software description");
    if !sw.is_empty() || !swd.trim().is_empty() {
        d.new_page();
        d.heading("Software Description", 14.0, DARK, 0.0);
        for l in swd.lines().filter(|x| !x.trim().is_empty()) {
            d.para(l, 9.5, false);
        }
        if !sw.is_empty() {
            d.y += 4.0;
            let rows: Vec<TRow> = sw.iter().enumerate().map(|(i, r)| {
                let mut v = vec![Cell { center: true, ..Cell::t((i + 1).to_string()) }];
                v.extend(["name", "resides", "version", "language", "soup"].iter().map(|k| if *k == "name" { Cell::b(r.s(k)) } else { Cell::t(r.s(k)) }));
                v.push(Cell { center: true, bold: true, ..Cell::t(r.s("sclass")) });
                v.push(Cell::t(r.s("rationale")));
                trow(v)
            }).collect();
            d.table(&[25.0, 130.0, 100.0, 55.0, 70.0, 100.0, 60.0, 190.0],
                    &[hrow(&["#", "Software system", "Resides on", "Version", "Written in", "SOUP / OTS", "IEC 62304 class", "Highest risk / rationale"])], &rows, 8.0, false);
            d.y += 6.0;
            d.para("IEC 62304 software safety classes: A - no injury or damage to health is possible; B - non-serious injury is possible; C - death or serious injury is possible. A failure of the software system is assumed to occur with a probability of 100 %; the class may be lowered only by a hardware risk control measure outside the software system.", 8.5, false);
        }
    }

    // ---- charts (one per page)
    // Charts: bubble charts of the risk lines before / after control on the risk matrix, and the risk reduction histogram.
    let mx = logic::matrix(db, None, false);
    let sev = logic::severity(db);
    let lik = logic::likelihood(db);
    for (title, pre) in [("Risk distribution before risk control", true), ("Risk distribution after risk control", false)] {
        d.new_page();
        d.heading(title, 14.0, DARK, 0.0);
        bubble_chart(&d, &logic::matrix_counts(db, pre), &mx, &sev, &lik, if pre { "Unmitigated risk distribution" } else { "Mitigated risk distribution" });
    }
    d.new_page();
    d.heading("Risk reduction distribution", 14.0, DARK, 0.0);
    rr_chart(&d, &logic::rr_distribution(db));

    // ---- header / footer on every page
    // Header and footer on every page (now that the page count is known): small logo, document info, risk profile,
    // generation time, "Page i of n" and two thin lines.
    let total = d.layers.len();
    let info = (logic::doc_info(db), logic::profile_label(db));
    for (i, l) in d.layers.iter().enumerate() {
        let put = |s: &str, x: f32, y: f32, right: bool| {
            l.set_fill_color(Color::Rgb(Rgb::new(0.38, 0.38, 0.38, None)));
            let w = if right { d.m.width(s, 7.0, false) } else { 0.0 };
            l.use_text(s, 7.0, mm(x - w), mm(PH - y), &d.fr);
        };
        put_logo(l, ML, 13.0, 16.0);
        put(&info.0, ML + 22.0, 25.0, false);
        put(&format!("Risk profile: {}", info.1), PW - MR, 25.0, true);
        put(&format!("Generated {stamp}"), ML, PH - 22.0, false);
        put(&format!("Page {} of {}", i + 1, total), PW - MR, PH - 22.0, true);
        let c = hexc(DIV);
        l.set_outline_color(Color::Rgb(Rgb::new(c.0, c.1, c.2, None)));
        l.set_outline_thickness(0.5);
        for y in [29.0, PH - 32.0] {
            l.add_line(Line { points: vec![(Point::new(mm(ML), mm(PH - y)), false), (Point::new(mm(PW - MR), mm(PH - y)), false)], is_closed: false });
        }
    }
    // Save. A typical error is that the old PDF is still open in a viewer, which locks the file on Windows.
    let f = std::fs::File::create(path).map_err(|e| format!("The PDF could not be written ({e}) - is a file with this name open in a PDF viewer?"))?;
    d.doc.save(&mut BufWriter::new(f)).map_err(|e| e.to_string())?;
    // (Keeps the MUTED constant in use when no chart is drawn.)
    let _ = MUTED;
    Ok(())
}

/// Risk matrix chart: 5 x 5 grid (severity 5..1 top to bottom, likelihood 1..5 left to right), each cell coloured by
/// its risk class, with a bubble whose *area* is proportional to the number of risk lines in that cell (radius ~ √n,
/// at least 9 pt so the number stays readable). Severity and likelihood names are written along the axes.
fn bubble_chart(d: &Doc, counts: &std::collections::HashMap<(i64, i64), usize>, mx: &logic::Matrix,
                sev: &std::collections::BTreeMap<i64, String>, lik: &std::collections::BTreeMap<i64, String>, title: &str) {
    let top = d.y + 26.0;
    let (left, right, bottom) = (ML + 150.0, PW - MR - 120.0, PH - MB - 50.0);
    let (gw, gh) = (right - left, bottom - top);
    let (cw, ch) = (gw / 5.0, gh / 5.0);
    d.text_center(title, (left + right) / 2.0, top - 10.0, 12.0, true, hexc(DARK));
    let maxn = counts.values().copied().max().unwrap_or(1).max(1) as f32;
    for i in 0..5 {
        let s = 5 - i as i64;
        for l in 1..=5i64 {
            let (x, y) = (left + (l - 1) as f32 * cw, top + i as f32 * ch);
            let code = mx.get(&(s, l)).cloned().unwrap_or_default();
            let bg = risk_colors(&code).map(|c| c.0).unwrap_or("#ECEFF1");
            d.rect(x + 1.0, y + 1.0, cw - 2.0, ch - 2.0, hexc(bg));
            let n = counts.get(&(s, l)).copied().unwrap_or(0);
            if n > 0 {
                let r = ((n as f32 / maxn).sqrt() * cw.min(ch) * 0.46).max(9.0);
                d.circle(x + cw / 2.0, y + ch / 2.0, r, hexc("#37474F"), Some(hexc("#FFFFFF")));
                d.text_center(&n.to_string(), x + cw / 2.0, y + ch / 2.0 + 3.5, 10.0, true, hexc("#FFFFFF"));
            }
        }
        let lab = format!("{}  {}", s, sev.get(&s).cloned().unwrap_or_default());
        let lines = d.m.wrap(&lab, 8.0, true, 135.0);
        for (k, ln) in lines.iter().enumerate() {
            d.text_right(ln, left - 8.0, top + i as f32 * ch + ch / 2.0 + 3.0 + (k as f32 - (lines.len() as f32 - 1.0) / 2.0) * 10.0, 8.0, true, hexc(DARK));
        }
    }
    for l in 1..=5i64 {
        let lab = format!("{}  {}", l, lik.get(&l).cloned().unwrap_or_default());
        for (k, ln) in d.m.wrap(&lab, 8.0, true, cw - 6.0).iter().enumerate() {
            d.text_center(ln, left + (l - 1) as f32 * cw + cw / 2.0, bottom + 14.0 + k as f32 * 10.0, 8.0, true, hexc(DARK));
        }
    }
    d.text_center("Likelihood", (left + right) / 2.0, bottom + 42.0, 10.0, true, hexc(DARK));
    d.text("Severity", ML, top - 10.0, 10.0, true, hexc(DARK));
}

/// Bar chart of the risk reduction RR = RPN before - RPN after: `vals[i]` = number of risk lines with RR = i.
/// The y axis gets about 6 grid lines with a whole-number step.
fn rr_chart(d: &Doc, vals: &[usize]) {
    let top = d.y + 30.0;
    let (left, right, bottom) = (ML + 60.0, PW - MR - 10.0, PH - MB - 60.0);
    let (gw, gh) = (right - left, bottom - top);
    d.text_center("Risk Reduction Distribution", (left + right) / 2.0, top - 12.0, 12.0, true, hexc(DARK));
    let mx = vals.iter().copied().max().unwrap_or(0).max(1);
    let step = ((mx as f32 / 6.0).ceil() as usize).max(1);
    let top_v = step * ((mx as f32 / step as f32).ceil() as usize);
    let mut v = 0;
    while v <= top_v {
        let y = top + gh - gh * v as f32 / top_v as f32;
        d.line(left, y, right, y, hexc(DIV), 0.6);
        d.text_right(&v.to_string(), left - 6.0, y + 3.0, 8.0, false, hexc(MUTED));
        v += step;
    }
    let bw = gw / vals.len() as f32;
    for (i, n) in vals.iter().enumerate() {
        let x = left + i as f32 * bw;
        if *n > 0 {
            let h = gh * *n as f32 / top_v as f32;
            d.rect(x + bw * 0.15, top + gh - h, bw * 0.7, h, hexc("#66BB6A"));
            d.text_center(&n.to_string(), x + bw / 2.0, top + gh - h - 4.0, 8.0, true, hexc(DARK));
        }
        d.text_center(&i.to_string(), x + bw / 2.0, top + gh + 12.0, 8.0, false, hexc(MUTED));
    }
    d.text_center("Risk reduction RR (pre RPN - post RPN)", (left + right) / 2.0, bottom + 34.0, 10.0, true, hexc(DARK));
    d.text("Number of risk lines", ML, top - 12.0, 10.0, true, hexc(DARK));
}
