//! The dossier's front matter: the cover sheet, the parts list (ISO
//! 7573), the laser list and the bend list, as tables on ISO sheets with
//! the same title block as the drawings. Every row that names a part
//! links to its sheet.

use super::sheet::{self, Paper, TitleValues};
use super::text::{self, Lang};
use super::Meta;
use crate::pdf::{font, Content, Doc};
use crate::view::BendDirection;

/// Which machine a part goes to, in dossier order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Route {
    /// Cut only.
    Laser,
    /// Cut, then bent.
    LaserBend,
    /// A bar, tube or section cut to length.
    Bar,
    /// A plate the kernel gave as a slice of a bar (a cap): no flat pattern.
    Plate,
    /// Drawn from a folded view: no flat pattern to cut.
    Folded,
    /// Neither cut from metal nor bent: wood, glass, a casting, a part
    /// the model gives as a mesh.
    Other,
    /// Ordered as it is: no sheet, no blank.
    Bought,
}

impl Route {
    pub fn name(self) -> &'static str {
        match self {
            Route::Laser => "laser",
            Route::LaserBend => "laser+bend",
            Route::Bar => "bar",
            Route::Plate => "plate",
            Route::Folded => "folded",
            Route::Other => "other",
            Route::Bought => "bought",
        }
    }
}

#[derive(Clone, Debug)]
pub struct BendRow {
    pub nr: usize,
    pub angle_deg: f64,
    pub direction: BendDirection,
    pub inside_radius: f64,
    pub allowance: f64,
    /// Along the bend line.
    pub length: f64,
    /// The stroke of the proposed bend sequence that makes it.
    pub step: Option<usize>,
}

/// One line of the parts list: a sheet of the dossier and what the lists
/// say about it.
#[derive(Clone, Debug)]
pub struct Row {
    pub pos: usize,
    pub id: String,
    /// What the lists and the sheet call it: the part's name in the
    /// dossier's language, else its id.
    pub name: String,
    /// The group (sub-assembly) it belongs to, an index into the export's
    /// groups.
    pub group: usize,
    pub part_ids: Vec<String>,
    pub material: String,
    pub thickness: f64,
    /// Flat pattern L × W.
    pub blank: Option<[f64; 2]>,
    /// Folded L × W × H.
    pub folded: Option<[f64; 3]>,
    /// A bar's or a cap's name with its sizes, in place of `folded`.
    pub section: Option<String>,
    /// Per piece, kg.
    pub weight: Option<f64>,
    pub cut_length: Option<f64>,
    /// Net, mm².
    pub area: Option<f64>,
    pub holes: Option<usize>,
    pub bends: Vec<BendRow>,
    pub route: Route,
    pub mirror_of: Option<usize>,
    /// The page (0-based) of its sheet.
    pub page: usize,
}

impl Row {
    pub fn quantity(&self) -> usize {
        self.part_ids.len()
    }
}

const ROW_H: f64 = 5.0;
const HEAD_H: f64 = 6.0;
const TEXT_H: f64 = 2.5;
const PAD: f64 = 0.8;

pub struct Col {
    pub title: String,
    pub w: f64,
    pub right: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A band naming the group the rows under it belong to.
    Group,
    Normal,
    Total,
}

pub struct TRow {
    pub kind: Kind,
    pub cells: Vec<String>,
    /// The page this row links to.
    pub link: Option<usize>,
}

pub struct Table {
    pub cols: Vec<Col>,
    pub rows: Vec<TRow>,
}

fn col(title: &str, w: f64, right: bool) -> Col {
    Col {
        title: title.to_string(),
        w,
        right,
    }
}

fn group(text: String) -> TRow {
    TRow {
        kind: Kind::Group,
        cells: vec![text],
        link: None,
    }
}

impl Table {
    pub fn width(&self) -> f64 {
        self.cols.iter().map(|c| c.w).sum()
    }

    /// How many rows fit under the header in `h` mm.
    pub fn capacity(h: f64) -> usize {
        ((h - HEAD_H) / ROW_H).floor().max(0.0) as usize
    }

    /// Split the rows over pages that take `first` rows, then `rest`
    /// rows each; a group band never ends a page.
    pub fn split(&self, first: usize, rest: usize) -> Vec<std::ops::Range<usize>> {
        let mut pages = Vec::new();
        let n = self.rows.len();
        let mut at = 0;
        while at < n {
            let cap = if pages.is_empty() { first } else { rest }.max(2);
            let mut end = (at + cap).min(n);
            if end < n && self.rows[end - 1].kind == Kind::Group {
                end -= 1;
            }
            pages.push(at..end);
            at = end;
        }
        if pages.is_empty() {
            pages.push(0..0);
        }
        pages
    }

    /// The table as wide as `w`: the widest left-aligned column (the
    /// name) takes up what the others leave, so a table that fills a
    /// page runs from frame to frame instead of leaving a sliver.
    pub fn stretched(&self, w: f64) -> Table {
        let extra = w - self.width();
        let mut cols: Vec<Col> = self
            .cols
            .iter()
            .map(|c| col(&c.title, c.w, c.right))
            .collect();
        if extra > 0.0 {
            if let Some(i) = (0..cols.len())
                .filter(|&i| !cols[i].right)
                .max_by(|&a, &b| cols[a].w.total_cmp(&cols[b].w))
            {
                cols[i].w += extra;
            }
        }
        Table {
            cols,
            rows: self
                .rows
                .iter()
                .map(|r| TRow {
                    kind: r.kind,
                    cells: r.cells.clone(),
                    link: r.link,
                })
                .collect(),
        }
    }

    /// Draw `rows[range]` across the whole width of `area`, against the
    /// frame on the left, the right and the top.
    pub fn draw_across(
        &self,
        c: &mut Content,
        doc: &mut Doc,
        page: usize,
        area: [f64; 4],
        range: std::ops::Range<usize>,
    ) -> f64 {
        self.stretched(area[2] - area[0])
            .draw(c, doc, page, area[0], area[3], range)
    }

    /// Draw the header and `rows[range]` with the top-left corner at
    /// `(x, y_top)`, registering links on `page`. Returns the bottom.
    pub fn draw(
        &self,
        c: &mut Content,
        doc: &mut Doc,
        page: usize,
        x: f64,
        y_top: f64,
        range: std::ops::Range<usize>,
    ) -> f64 {
        let w = self.width();
        let rows = &self.rows[range];
        let h = HEAD_H + ROW_H * rows.len() as f64;
        let y0 = y_top - h;
        c.width(0.5);
        c.rect_stroke(x, y0, w, h);
        c.width(0.25);
        // Header.
        let hy = y_top - HEAD_H;
        c.line([x, hy], [x + w, hy]);
        // Column separators run through the header and the ordinary rows,
        // never through a group band.
        let separators = |c: &mut Content, y0: f64, y1: f64| {
            let mut cx = x;
            for (i, cl) in self.cols.iter().enumerate() {
                cx += cl.w;
                if i + 1 < self.cols.len() {
                    c.line([cx, y0], [cx, y1]);
                }
            }
        };
        separators(c, hy, y_top);
        let mut cx = x;
        for cl in &self.cols {
            let (t, th) = sheet::shrink_to(&cl.title, TEXT_H, cl.w - 2.0 * PAD);
            if cl.right {
                c.text_right(cx + cl.w - PAD, hy + 1.8, th, &t);
            } else {
                c.text([cx + PAD, hy + 1.8], th, 0.0, &t);
            }
            cx += cl.w;
        }
        // Rows.
        let mut ry = hy;
        for (k, r) in rows.iter().enumerate() {
            ry -= ROW_H;
            match r.kind {
                Kind::Group => {
                    c.fill_gray(0.9);
                    c.rect_fill(x + 0.3, ry + 0.3, w - 0.6, ROW_H - 0.6);
                    c.fill_gray(0.0);
                    let (t, th) = sheet::shrink_to(&r.cells[0], TEXT_H, w - 2.0 * PAD);
                    c.text([x + PAD, ry + 1.5], th, 0.0, &t);
                }
                Kind::Normal | Kind::Total => {
                    separators(c, ry, ry + ROW_H);
                    if r.kind == Kind::Total {
                        c.width(0.5);
                        c.line([x, ry + ROW_H], [x + w, ry + ROW_H]);
                        c.width(0.25);
                    }
                    let mut cx = x;
                    for (i, cl) in self.cols.iter().enumerate() {
                        if let Some(s) = r.cells.get(i) {
                            if !s.is_empty() {
                                let room = cl.w - 2.0 * PAD;
                                // A name too long for one line takes two.
                                if !cl.right && font::width(s, 1.8) > room {
                                    if let Some((l1, l2, th)) = two_lines(s, room) {
                                        let lo = 0.55;
                                        let hi = lo + th * (1.0 + 0.3) + 0.15;
                                        c.text([cx + PAD, ry + hi], th, 0.0, &l1);
                                        c.text([cx + PAD, ry + lo], th, 0.0, &l2);
                                        cx += cl.w;
                                        continue;
                                    }
                                }
                                let (t, th) = sheet::shrink_to(s, TEXT_H, room);
                                if cl.right {
                                    c.text_right(cx + cl.w - PAD, ry + 1.5, th, &t);
                                } else {
                                    c.text([cx + PAD, ry + 1.5], th, 0.0, &t);
                                }
                            }
                        }
                        cx += cl.w;
                    }
                }
            }
            if k + 1 < rows.len() {
                c.line([x, ry], [x + w, ry]);
            }
            if let Some(p) = r.link {
                doc.add_link(page, [x, ry, x + w, ry + ROW_H], p);
            }
        }
        y0
    }
}

/// `s` split at a space into two lines that each fit `w` mm, at the
/// largest lettering from 1,8 down to 1,6 mm, or `None`.
fn two_lines(s: &str, w: f64) -> Option<(String, String, f64)> {
    for h in [1.8, 1.6] {
        let mut best: Option<(String, String)> = None;
        for (i, ch) in s.char_indices() {
            if ch != ' ' {
                continue;
            }
            let (a, b) = (s[..i].trim_end(), s[i..].trim_start());
            if font::width(a, h) <= w && font::width(b, h) <= w {
                let worse = |x: &(String, String)| font::width(&x.0, h).max(font::width(&x.1, h));
                let cand = (a.to_string(), b.to_string());
                if best.as_ref().is_none_or(|bst| worse(&cand) < worse(bst)) {
                    best = Some(cand);
                }
            }
        }
        if let Some((a, b)) = best {
            return Some((a, b, h));
        }
    }
    None
}

/// A list page: its notes go in the remarks cell against the title
/// block. Returns the content and the area `[x0, y0, x1, y1]` for views,
/// a margin inside the frame.
pub fn begin(paper: Paper, lang: Lang, notes: &[&str]) -> (Content, [f64; 4]) {
    let mut c = Content::new();
    c.caps_butt_joins_round();
    c.fill_gray(0.0);
    let notes: Vec<String> = notes.iter().map(|n| n.to_string()).collect();
    let remarks = sheet::Remarks::new(paper, &notes);
    remarks.draw(&mut c, paper, lang);
    (c, paper.view_area(remarks.above(paper)))
}

/// The pocket left of the title block and its remarks (A3): a tall
/// picture may run down into it.
pub fn pocket(paper: Paper, notes: &[&str]) -> Option<[f64; 4]> {
    let notes: Vec<String> = notes.iter().map(|n| n.to_string()).collect();
    paper.pocket(sheet::Remarks::new(paper, &notes).beside(paper))
}

/// Where a table goes on a list page: against the frame, from its top
/// right corner down to the title block (and the remarks on it).
pub fn table_box(paper: Paper, notes: &[&str]) -> [f64; 4] {
    let notes: Vec<String> = notes.iter().map(|n| n.to_string()).collect();
    let remarks = sheet::Remarks::new(paper, &notes);
    let [x0, y0, x1, y1] = paper.frame();
    [x0, y0 + sheet::TB_H + remarks.above(paper), x1, y1]
}

/// Write the title block values and fill reserved page `page`.
#[allow(clippy::too_many_arguments)]
pub fn finish(
    doc: &mut Doc,
    page: usize,
    paper: Paper,
    lang: Lang,
    meta: &Meta,
    mut c: Content,
    description: &str,
    scale: &str,
    pages: usize,
    label: &str,
) {
    let tv = TitleValues {
        id: if meta.number.is_empty() {
            dossier_title(meta, lang)
        } else {
            meta.number.clone()
        },
        description: description.to_string(),
        customer: meta.customer.clone(),
        quantity: 1,
        sheet: page + 1,
        sheets: pages,
        designer: meta.created_by.clone(),
        date: meta.date.clone(),
        approved: meta.approved_by.clone(),
        approved_date: meta.approved_date.clone(),
        scale: scale.to_string(),
        material: meta.summary.material.clone(),
        thickness: "-".to_string(),
        weight: meta.summary.weight.clone(),
        extents: meta.summary.extents.clone(),
        ..TitleValues::default()
    };
    sheet::title_values(&mut c, paper, lang, &tv);
    let (w, h) = paper.size();
    doc.fill_page(page, w, h, &[paper.form_name()], c, label);
}

pub fn dossier_title(meta: &Meta, lang: Lang) -> String {
    if meta.title.is_empty() {
        lang.t("dossier").to_string()
    } else {
        meta.title.clone()
    }
}

fn lw(v: [f64; 2]) -> String {
    format!("{} × {}", text::mm(v[0]), text::mm(v[1]))
}

fn lwh(v: [f64; 3]) -> String {
    format!(
        "{} × {} × {}",
        text::mm(v[0]),
        text::mm(v[1]),
        text::mm(v[2])
    )
}

/// A weight in kg as the lists print it: two decimals under 10 kg, one
/// above, no trailing zero, decimal comma.
/// The rows' total weight in kg and the pieces without one; `None` when
/// no row has a weight.
pub fn total_weight(rows: &[Row]) -> Option<(f64, usize)> {
    let mut w = 0.0;
    let mut any = false;
    let mut missing = 0;
    for r in rows {
        match r.weight {
            Some(x) => {
                w += x * r.quantity() as f64;
                any = true;
            }
            None => missing += r.quantity(),
        }
    }
    any.then_some((w, missing))
}

/// `779,5 kg`, with the pieces it leaves out when some have no weight
/// (`short` for a title block).
pub fn total_kg(rows: &[Row], lang: Lang, short: bool) -> String {
    let key = if short {
        "unweighed_short"
    } else {
        "unweighed"
    };
    match total_weight(rows) {
        // Bought parts the app gives no weight: say so rather than leave
        // the title block's weight empty.
        None if rows.is_empty() || !short || rows.iter().any(|r| r.route != Route::Bought) => {
            String::new()
        }
        None => format!(
            "- ({})",
            lang.t(key).replace(
                "{}",
                &rows.iter().map(Row::quantity).sum::<usize>().to_string()
            )
        ),
        Some((w, 0)) => format!("{} kg", kg(w)),
        Some((w, n)) => format!(
            "{} kg ({})",
            kg(w),
            lang.t(key).replace("{}", &n.to_string())
        ),
    }
}

pub fn kg(w: f64) -> String {
    // A bolt head or a washer weighs something, under what the column's
    // two decimals show.
    if w > 0.0 && w < 0.005 {
        return "< 0,01".into();
    }
    let v = if w >= 10.0 {
        (w * 10.0).round() / 10.0
    } else {
        (w * 100.0).round() / 100.0
    };
    let mut s = format!("{v}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    s.replace('.', ",")
}

/// `dm²` to a hundredth.
fn dm2(mm2: f64) -> String {
    let v = (mm2 / 10_000.0 * 100.0).round() / 100.0;
    let mut s = format!("{v:.2}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s.replace('.', ",")
}

/// The title block's materials: each in the sheet's language, or
/// "Aankoop" when every part is bought.
pub fn materials_text(materials: &[&str], rows: &[Row], lang: Lang) -> String {
    if materials.is_empty() && rows.iter().any(|r| r.route == Route::Bought) {
        return lang.t("route_bought").to_string();
    }
    materials
        .iter()
        .map(|m| text::material(m, lang))
        .collect::<Vec<_>>()
        .join(", ")
}

fn material_line(material: &str, t: f64, lang: Lang) -> String {
    let mut s = String::new();
    if !material.is_empty() {
        s.push_str(&text::material(material, lang));
    }
    if t > 0.0 {
        if !s.is_empty() {
            s.push_str(" · ");
        }
        s.push_str(&format!("t = {} mm", text::mm(t)));
    }
    if s.is_empty() {
        s.push_str(lang.t("material"));
    }
    s
}

/// The parts list, one row per sheet, with a total.
/// The parts list's width: the A4 frame's.
const BOM_W: f64 = 180.0;

pub fn bom_table(rows: &[Row], lang: Lang) -> Table {
    let cols = vec![
        col(lang.t("pos"), 10.0, true),
        col(lang.t("quantity"), 12.0, true),
        col(lang.t("name"), 40.0, false),
        col(lang.t("material"), 22.0, false),
        col("t", 8.0, true),
        col(lang.t("blank"), 24.0, false),
        col(lang.t("folded_size"), 46.0, false),
        col("kg", 16.0, true),
    ];
    let mut trows = Vec::new();
    let mut total_q = 0;
    for r in rows {
        let q = r.quantity();
        total_q += q;
        let mut name = r.name.clone();
        if let Some(m) = r.mirror_of {
            name.push_str(&format!(
                " ({})",
                lang.t("mirror_of").replace("{}", &m.to_string())
            ));
        }
        trows.push(TRow {
            kind: Kind::Normal,
            cells: vec![
                r.pos.to_string(),
                q.to_string(),
                name,
                if r.route == Route::Bought {
                    lang.t("route_bought").to_string()
                } else {
                    text::material(&r.material, lang)
                },
                if r.thickness > 0.0 && r.route != Route::Bought {
                    text::mm(r.thickness)
                } else {
                    String::new()
                },
                r.blank.map(lw).unwrap_or_default(),
                r.section.clone().or(r.folded.map(lwh)).unwrap_or_default(),
                r.weight.map(kg).unwrap_or_default(),
            ],
            link: (r.route != Route::Bought).then_some(r.page),
        });
    }
    trows.push(TRow {
        kind: Kind::Total,
        cells: vec![
            String::new(),
            total_q.to_string(),
            match total_weight(rows) {
                Some((_, n)) if n > 0 => format!(
                    "{} ({})",
                    lang.t("total"),
                    lang.t("unweighed").replace("{}", &n.to_string())
                ),
                _ => lang.t("total").to_string(),
            },
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            if total_q > 0 {
                total_weight(rows).map(|(w, _)| kg(w)).unwrap_or_default()
            } else {
                String::new()
            },
        ],
        link: None,
    });
    let mut cols = cols;
    // The text columns take the width of their longest text, the name and
    // material first: a value cut short tells the shop nothing. The table
    // stays as wide as an A4 frame.
    let heads: Vec<f64> = cols
        .iter()
        .map(|c| crate::pdf::font::width(&c.title, TEXT_H) + 2.0 * PAD + 0.5)
        .collect();
    let need = |i: usize, w: f64| {
        trows
            .iter()
            .filter(|r| r.kind == Kind::Normal)
            .map(|r| crate::pdf::font::width(&r.cells[i], TEXT_H) + 2.0 * PAD + 0.5)
            .fold(heads[i], f64::max)
            .min(w)
    };
    for i in [5usize, 6] {
        cols[i].w = need(i, cols[i].w);
    }
    let room = BOM_W - cols.iter().map(|c| c.w).sum::<f64>();
    let grow: Vec<f64> = [2usize, 3]
        .iter()
        .map(|&i| (need(i, 80.0) - cols[i].w).max(0.0))
        .collect();
    let total: f64 = grow.iter().sum();
    if total > 0.0 && room > 0.0 {
        let k = (room / total).min(1.0);
        for (j, i) in [2usize, 3].into_iter().enumerate() {
            cols[i].w += grow[j] * k;
        }
    }
    Table { cols, rows: trows }
}

/// The parts list a customer reads on the approval drawing (0.16.0):
/// position, quantity, name, material, thickness and weight, no blank
/// sizes and no links to part sheets.
pub fn bom_table_customer(rows: &[Row], lang: Lang) -> Table {
    let full = bom_table(rows, lang);
    let keep = [0usize, 1, 2, 3, 4, 7];
    Table {
        cols: keep
            .iter()
            .map(|&i| col(&full.cols[i].title, full.cols[i].w, full.cols[i].right))
            .collect(),
        rows: full
            .rows
            .into_iter()
            .map(|r| TRow {
                kind: r.kind,
                cells: if r.cells.len() > 7 {
                    keep.iter().map(|&i| r.cells[i].clone()).collect()
                } else {
                    r.cells
                },
                link: None,
            })
            .collect(),
    }
}

/// The laser list: per material and thickness, every blank with its cut
/// length, holes, net area and weight.
pub fn laser_table(rows: &[Row], lang: Lang) -> Table {
    let cols = vec![
        col(lang.t("pos"), 10.0, true),
        col(lang.t("quantity"), 12.0, true),
        col(lang.t("part"), 44.0, false),
        col(lang.t("blank"), 30.0, false),
        col(&format!("{} mm", lang.t("cut_length")), 24.0, true),
        col(lang.t("holes"), 12.0, true),
        col(lang.t("area"), 16.0, true),
        col(lang.t("per_piece"), 14.0, true),
        col(lang.t("kg_total"), 14.0, true),
    ];
    let mut trows = Vec::new();
    let mut i = 0;
    let mut cut: Vec<&Row> = rows
        .iter()
        .filter(|r| matches!(r.route, Route::Laser | Route::LaserBend))
        .collect();
    // One group per material and thickness, thin to thick, in position
    // order within it.
    cut.sort_by(|a, b| {
        a.material
            .cmp(&b.material)
            .then(a.thickness.total_cmp(&b.thickness))
    });
    let mut grand = (0usize, 0.0f64, 0usize, 0.0f64, 0.0f64, true);
    let mut groups = 0;
    while i < cut.len() {
        let (m, t) = (cut[i].material.clone(), cut[i].thickness);
        let mut j = i;
        while j < cut.len() && cut[j].material == m && (cut[j].thickness - t).abs() < 1e-9 {
            j += 1;
        }
        trows.push(group(material_line(&m, t, lang)));
        let mut sum = (0usize, 0.0f64, 0usize, 0.0f64, 0.0f64, true);
        for r in &cut[i..j] {
            let q = r.quantity();
            let cl = r.cut_length.unwrap_or(0.0);
            let holes = r.holes.unwrap_or(0);
            let area = r.area.unwrap_or(0.0);
            sum.0 += q;
            sum.1 += cl * q as f64;
            sum.2 += holes * q;
            sum.3 += area * q as f64;
            match r.weight {
                Some(w) => sum.4 += w * q as f64,
                None => sum.5 = false,
            }
            trows.push(TRow {
                kind: Kind::Normal,
                cells: vec![
                    r.pos.to_string(),
                    q.to_string(),
                    r.name.clone(),
                    r.blank.map(lw).unwrap_or_default(),
                    text::mm(cl),
                    holes.to_string(),
                    dm2(area),
                    r.weight.map(kg).unwrap_or_default(),
                    r.weight.map(|w| kg(w * q as f64)).unwrap_or_default(),
                ],
                link: (r.route != Route::Bought).then_some(r.page),
            });
        }
        trows.push(TRow {
            kind: Kind::Total,
            cells: vec![
                String::new(),
                sum.0.to_string(),
                lang.t("total").to_string(),
                String::new(),
                text::mm(sum.1),
                sum.2.to_string(),
                dm2(sum.3),
                String::new(),
                if sum.5 { kg(sum.4) } else { String::new() },
            ],
            link: None,
        });
        grand.0 += sum.0;
        grand.1 += sum.1;
        grand.2 += sum.2;
        grand.3 += sum.3;
        grand.4 += sum.4;
        grand.5 &= sum.5;
        groups += 1;
        i = j;
    }
    if groups > 1 {
        trows.push(TRow {
            kind: Kind::Total,
            cells: vec![
                String::new(),
                grand.0.to_string(),
                format!(
                    "{} ({})",
                    lang.t("total"),
                    lang.t("laser_title").to_lowercase()
                ),
                String::new(),
                text::mm(grand.1),
                grand.2.to_string(),
                dm2(grand.3),
                String::new(),
                if grand.5 { kg(grand.4) } else { String::new() },
            ],
            link: None,
        });
    }
    Table { cols, rows: trows }
}

/// The bend list: per thickness and inside radius (the tool), every
/// bend of every bent part.
pub fn bend_table(rows: &[Row], lang: Lang) -> Table {
    let cols = vec![
        col(lang.t("pos"), 10.0, true),
        col(lang.t("quantity"), 12.0, true),
        col(lang.t("part"), 40.0, false),
        col(lang.t("bend"), 12.0, true),
        col(lang.t("step"), 10.0, true),
        col(lang.t("angle"), 14.0, true),
        col(lang.t("direction"), 18.0, false),
        col(lang.t("inside_r"), 16.0, true),
        col(lang.t("allowance"), 18.0, true),
        col(lang.t("bend_length"), 26.0, true),
    ];
    // Tools: (thickness, radius) in ascending order.
    let mut tools: Vec<(f64, f64)> = Vec::new();
    for r in rows {
        for b in &r.bends {
            let key = (r.thickness, b.inside_radius);
            if !tools
                .iter()
                .any(|(t, rr)| (t - key.0).abs() < 1e-6 && (rr - key.1).abs() < 1e-6)
            {
                tools.push(key);
            }
        }
    }
    tools.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut trows = Vec::new();
    for (t, radius) in tools {
        let mut band = String::new();
        if t > 0.0 {
            band.push_str(&format!("t = {} mm · ", text::mm(t)));
        }
        band.push_str(&format!("{} {} mm", lang.t("inside_r"), text::mm(radius)));
        trows.push(group(band));
        let mut count = 0;
        for r in rows {
            let mine: Vec<&BendRow> = r
                .bends
                .iter()
                .filter(|b| {
                    (r.thickness - t).abs() < 1e-6 && (b.inside_radius - radius).abs() < 1e-6
                })
                .collect();
            for (k, b) in mine.iter().enumerate() {
                let dir = match b.direction {
                    BendDirection::Up => lang.t("up"),
                    BendDirection::Down => lang.t("down"),
                };
                trows.push(TRow {
                    kind: Kind::Normal,
                    cells: vec![
                        if k == 0 {
                            r.pos.to_string()
                        } else {
                            String::new()
                        },
                        if k == 0 {
                            r.quantity().to_string()
                        } else {
                            String::new()
                        },
                        if k == 0 {
                            r.name.clone()
                        } else {
                            String::new()
                        },
                        b.nr.to_string(),
                        b.step.map_or("–".to_string(), |n| n.to_string()),
                        text::deg(b.angle_deg),
                        dir.to_string(),
                        text::mm(b.inside_radius),
                        text::mm(b.allowance),
                        text::mm(b.length),
                    ],
                    link: (r.route != Route::Bought).then_some(r.page),
                });
            }
            count += mine.len() * r.quantity();
        }
        trows.push(TRow {
            kind: Kind::Total,
            cells: vec![
                String::new(),
                String::new(),
                format!("{count} {}", lang.t("bends_total")),
            ],
            link: None,
        });
    }
    Table { cols, rows: trows }
}

/// What the cover says about the dossier: the key-value block, the
/// totals and the contents. `sections` are (title, first page, last page).
pub struct CoverInfo<'a> {
    pub rows: &'a [Row],
    pub sections: Vec<(String, usize, usize)>,
}

/// The cover's word for a route.
fn route_label(route: Route, lang: Lang) -> &'static str {
    match route {
        Route::Laser => lang.t("route_laser"),
        Route::LaserBend => lang.t("route_bend"),
        Route::Bar => lang.t("route_bar"),
        Route::Plate => lang.t("route_plate"),
        Route::Folded => lang.t("folded_part"),
        Route::Other => lang.t("route_other"),
        Route::Bought => lang.t("route_bought"),
    }
}

/// Draw the cover into reserved page `page`.
pub fn cover(doc: &mut Doc, page: usize, pages: usize, meta: &Meta, lang: Lang, info: &CoverInfo) {
    let paper = Paper::A4;
    let (mut c, [x0, y0, x1, y1]) = begin(paper, lang, &[]);
    let title = dossier_title(meta, lang);
    let (t, h) = sheet::shrink_to(&title, 7.0, x1 - x0 - 2.0);
    let mut y = y1 - 6.0;
    c.text([x0 + 1.0, y], h, 0.0, &t);
    y -= 9.0;
    // Key-value block.
    let mut kv: Vec<(&str, String)> = Vec::new();
    if !meta.number.is_empty() {
        kv.push(("number", meta.number.clone()));
    }
    kv.push(("revision", meta.revision.clone()));
    if !meta.customer.is_empty() {
        kv.push(("customer", meta.customer.clone()));
    }
    kv.push(("date", meta.date.clone()));
    kv.push(("created", meta.created_by.clone()));
    if !meta.approved_by.is_empty() {
        kv.push(("approved", meta.approved_by.clone()));
    }
    if !meta.status.is_empty() {
        kv.push(("status", meta.status.clone()));
    }
    kv.push(("tolerances", meta.tolerances.clone()));
    for (k, v) in &kv {
        c.text([x0 + 1.0, y], TEXT_H, 0.0, &format!("{}:", lang.t(k)));
        let (t, h) = sheet::shrink_to(v, TEXT_H, x1 - x0 - 46.0);
        c.text([x0 + 45.0, y], h, 0.0, &t);
        y -= 4.5;
    }
    y -= 3.0;
    // Totals.
    let total_q: usize = info.rows.iter().map(Row::quantity).sum();
    let mut totals: Vec<(String, String)> = vec![
        (lang.t("parts_total").to_string(), total_q.to_string()),
        (
            lang.t("unique_parts").to_string(),
            info.rows.len().to_string(),
        ),
    ];
    if total_q > 0 && total_weight(info.rows).is_some() {
        totals.push((
            lang.t("total_weight").to_string(),
            total_kg(info.rows, lang, false),
        ));
    }
    // Per material and thickness.
    let mut mats: Vec<(String, f64, usize, f64, bool)> = Vec::new();
    for r in info.rows {
        let q = r.quantity();
        let bought = r.route == Route::Bought;
        let (material, thickness) = if bought {
            (String::new(), -1.0)
        } else {
            (r.material.clone(), r.thickness)
        };
        match mats
            .iter_mut()
            .find(|m| m.0 == material && (m.1 - thickness).abs() < 1e-9)
        {
            Some(m) => {
                m.2 += q;
                match r.weight {
                    Some(w) => m.3 += w * q as f64,
                    None => m.4 = false,
                }
            }
            None => mats.push((
                material,
                thickness,
                q,
                r.weight.unwrap_or(0.0) * q as f64,
                r.weight.is_some(),
            )),
        }
    }
    for m in &mats {
        let mut v = format!("{} {}", m.2, lang.t("pieces"));
        if m.4 {
            v.push_str(&format!(" · {} kg", kg(m.3)));
        }
        let line = if m.1 < 0.0 {
            lang.t("bought_parts").to_string()
        } else {
            material_line(&m.0, m.1, lang)
        };
        totals.push((line, v));
    }
    // The fixings that come with the product: bought, no sheet.
    let fixings: Vec<&super::Fixing> = meta.fixings.iter().filter(|f| f.qty > 0).collect();
    if !fixings.is_empty() {
        totals.push((lang.t("fixings").to_string(), String::new()));
        for f in fixings {
            let name = if f.spec.is_empty() {
                f.name.clone()
            } else {
                format!("{} {}", f.name, f.spec)
            };
            let mut v = format!("{} {}", f.qty, lang.t("pieces"));
            if let Some(w) = f.kg_each.filter(|w| *w > 0.0) {
                v.push_str(&format!(" · {} kg", kg(w * f.qty as f64)));
            }
            totals.push((format!("  {name}"), v));
        }
    }
    for (k, v) in &totals {
        let (t, h) = sheet::shrink_to(k, TEXT_H, 43.0);
        c.text([x0 + 1.0, y], h, 0.0, &t);
        let (t, h) = sheet::shrink_to(v, TEXT_H, x1 - x0 - 46.0);
        c.text([x0 + 45.0, y], h, 0.0, &t);
        y -= 4.5;
    }
    y -= 3.0;
    // Contents.
    c.text([x0 + 1.0, y], 3.5, 0.0, lang.t("contents"));
    y -= 3.0;
    let mut table = Table {
        cols: vec![
            // As wide as the text block: the same margin left and right.
            col("", x1 - x0 - 50.0, false),
            col(lang.t("sheet"), 24.0, true),
            col(lang.t("route"), 26.0, false),
        ],
        rows: Vec::new(),
    };
    let room = Table::capacity(y - y0);
    // Many sub-assembly sheets share one row, so the part sheets keep
    // theirs: the routes need at most eight rows.
    let mut sections: Vec<(String, usize, usize)> = info.sections.clone();
    if sections.len() + 8 > room {
        let prefix = format!("{} · ", lang.t("sub_assembly_title"));
        let mut merged: Vec<(String, usize, usize)> = Vec::new();
        for s in sections {
            match merged.last_mut() {
                Some(m) if m.0.starts_with(&prefix) && s.0.starts_with(&prefix) => {
                    m.0 = lang.t("sub_assemblies").to_string();
                    m.2 = m.2.max(s.2);
                }
                Some(m) if m.0 == lang.t("sub_assemblies") && s.0.starts_with(&prefix) => {
                    m.2 = m.2.max(s.2);
                }
                _ => merged.push(s),
            }
        }
        sections = merged;
    }
    for (title, first, last) in &sections {
        let pages_text = if first == last {
            format!("{}", first + 1)
        } else {
            format!("{}–{}", first + 1, last + 1)
        };
        table.rows.push(TRow {
            kind: Kind::Normal,
            cells: vec![title.clone(), pages_text, String::new()],
            link: Some(*first),
        });
    }
    let listed = info.rows.len() <= room.saturating_sub(table.rows.len() + 1);
    if listed {
        for r in info.rows {
            let mut name = format!("    {} {} · {}", lang.t("pos"), r.pos, r.name);
            if r.quantity() > 1 {
                name.push_str(&format!(" ({}×)", r.quantity()));
            }
            table.rows.push(TRow {
                kind: Kind::Normal,
                cells: vec![
                    name,
                    if r.route == Route::Bought {
                        "-".to_string()
                    } else {
                        format!("{}", r.page + 1)
                    },
                    route_label(r.route, lang).to_string(),
                ],
                link: (r.route != Route::Bought).then_some(r.page),
            });
        }
    }
    if !listed {
        // Too many parts for a row each: a row per route, with its
        // sheets, in sheet order.
        let mut routes = vec![
            Route::Laser,
            Route::LaserBend,
            Route::Folded,
            Route::Plate,
            Route::Bar,
            Route::Other,
            Route::Bought,
        ];
        routes.sort_by_key(|&rt| {
            info.rows
                .iter()
                .filter(|r| r.route == rt && rt != Route::Bought)
                .map(|r| r.page)
                .min()
                .unwrap_or(usize::MAX)
        });
        for route in routes {
            let of: Vec<&Row> = info.rows.iter().filter(|r| r.route == route).collect();
            if of.is_empty() {
                continue;
            }
            let pages_text = if route == Route::Bought {
                "-".to_string()
            } else {
                let lo = of.iter().map(|r| r.page).min().unwrap_or(0);
                let hi = of.iter().map(|r| r.page).max().unwrap_or(0);
                if lo == hi {
                    format!("{}", lo + 1)
                } else {
                    format!("{}–{}", lo + 1, hi + 1)
                }
            };
            let count: usize = of.iter().map(|r| r.quantity()).sum();
            table.rows.push(TRow {
                kind: Kind::Normal,
                cells: vec![
                    format!(
                        "    {} {} · {} {}",
                        of.len(),
                        lang.t("positions"),
                        count,
                        lang.t("pieces")
                    ),
                    pages_text,
                    route_label(route, lang).to_string(),
                ],
                link: (route != Route::Bought)
                    .then(|| of.iter().map(|r| r.page).min().unwrap_or(0)),
            });
        }
    }
    let n = table.rows.len().min(room);
    table.draw(&mut c, doc, page, x0, y, 0..n);
    finish(
        doc,
        page,
        paper,
        lang,
        meta,
        c,
        lang.t("cover_title"),
        "-",
        pages,
        lang.t("cover_title"),
    );
}

/// Draw a table over as many reserved pages as it needs, starting at
/// `first_page`; `title` is the title block's description. Returns the number of pages used.
#[allow(clippy::too_many_arguments)]
pub fn table_pages(
    doc: &mut Doc,
    first_page: usize,
    pages: usize,
    meta: &Meta,
    lang: Lang,
    table: &Table,
    title: &str,
    notes: &[&str],
) -> usize {
    let paper = Paper::A4;
    let area = table_box(paper, notes);
    let cap = Table::capacity(area[3] - area[1]);
    let ranges = table.split(cap, cap);
    for (k, r) in ranges.iter().enumerate() {
        let (mut c, _) = begin(paper, lang, notes);
        let page = first_page + k;
        table.draw_across(&mut c, doc, page, area, r.clone());
        let label = if k == 0 {
            title.to_string()
        } else {
            format!("{title} {}", k + 1)
        };
        finish(doc, page, paper, lang, meta, c, title, "-", pages, &label);
    }
    ranges.len()
}

/// How many A4 pages `table` takes.
pub fn table_page_count(table: &Table, notes: &[&str]) -> usize {
    let area = table_box(Paper::A4, notes);
    let cap = Table::capacity(area[3] - area[1]);
    table.split(cap, cap).len()
}
