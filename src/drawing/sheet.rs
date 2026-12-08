//! The sheet around a drawing: ISO 5457 sizes, margins and a single frame
//! line (no centring marks, no grid reference: a sheet prints on its own
//! format and nobody refers to a zone), and a title block of 180 × 48 mm
//! in the Kubuz layout: who drew and approved it and when, the customer
//! and the count, scale, size, projection symbol and sheet number,
//! material, thickness, weight, extents, flat pattern and DXF file, the
//! part's number and description, the owner's logo and address and the
//! ownership line. What a sheet has to say beyond that goes in a remarks
//! cell against the title block, never in a loose list. The captions are
//! drawn once per format (in a Form XObject); the values each page writes
//! itself.

use super::logo::Logo;
use super::text::Lang;
use crate::pdf::{font, Content};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    /// Portrait, the only way ISO 5457 allows it.
    A4,
    /// Landscape.
    A3,
}

/// Scales for a part sheet, largest first: the ISO 5455 ones plus the
/// steps between them, so a part that just misses 1:5 is drawn at 1:6
/// and not at 1:10 on a half-empty sheet.
pub const PART_SCALES: [f64; 19] = [
    5.0,
    2.0,
    1.0,
    1.0 / 2.0,
    1.0 / 3.0,
    1.0 / 4.0,
    1.0 / 5.0,
    1.0 / 6.0,
    1.0 / 8.0,
    1.0 / 10.0,
    1.0 / 12.0,
    1.0 / 15.0,
    1.0 / 20.0,
    1.0 / 25.0,
    1.0 / 30.0,
    1.0 / 40.0,
    1.0 / 50.0,
    1.0 / 75.0,
    1.0 / 100.0,
];

/// Title block size.
pub const TB_W: f64 = 180.0;
pub const TB_H: f64 = 48.0;
/// The six caption rows at the top, the big row, the ownership line.
const SUB: f64 = 4.0;
const ROWS: usize = 6;
const ROW_A: f64 = ROWS as f64 * SUB;
const ROW_C: f64 = 4.0;
const ROW_B: f64 = TB_H - ROW_A - ROW_C;
/// The scale, size and projection cells take the top four rows of the
/// middle; the sheet number and the general line the two under them.
const MID_TOP: f64 = 4.0 * SUB;
/// Column edges of the top rows: captions left, scale, size, projection
/// symbol, captions right.
const COLS: [f64; 6] = [0.0, 62.0, 84.0, 104.0, 128.0, TB_W];
const LABEL_H: f64 = 2.2;
/// Where a value starts after its caption, in the left and right columns.
const VALUE_X: [f64; 2] = [23.0, 19.0];
/// Scales for the overviews (assembly, general arrangement), largest
/// first: the ISO 5455 series with the steps between, so a picture nobody
/// measures on fills its sheet.
pub const OVERVIEW_SCALES: [f64; 15] = [
    5.0,
    2.0,
    1.0,
    0.5,
    0.2,
    0.1,
    1.0 / 15.0,
    0.05,
    1.0 / 25.0,
    1.0 / 30.0,
    1.0 / 40.0,
    0.02,
    1.0 / 75.0,
    0.01,
    0.005,
];
/// White between the frame (or the title block) and what is drawn.
pub const MARGIN: f64 = 4.0;
/// Remarks: text height, line pitch, and the cell's widths on A3.
const REMARK_H: f64 = 2.2;
const REMARK_PITCH: f64 = 3.0;
const REMARK_WIDTHS: [f64; 4] = [80.0, 110.0, 150.0, 206.0];

impl Paper {
    pub const ALL: [Paper; 2] = [Paper::A4, Paper::A3];

    pub fn name(self) -> &'static str {
        match self {
            Paper::A4 => "A4",
            Paper::A3 => "A3",
        }
    }

    pub fn form_name(self) -> &'static str {
        match self {
            Paper::A4 => "FrA4",
            Paper::A3 => "FrA3",
        }
    }

    pub fn size(self) -> (f64, f64) {
        match self {
            Paper::A4 => (210.0, 297.0),
            Paper::A3 => (420.0, 297.0),
        }
    }

    /// The frame: left margin 20 (filing), the rest 10.
    pub fn frame(self) -> [f64; 4] {
        let (w, h) = self.size();
        [20.0, 10.0, w - 10.0, h - 10.0]
    }

    /// Lower-left corner of the title block.
    pub fn title_block(self) -> (f64, f64) {
        let [_, y0, x1, _] = self.frame();
        (x1 - TB_W, y0)
    }

    /// Where the views go when `above` mm is taken above the title block
    /// (the remarks on A4): `[x0, y0, x1, y1]`, a margin inside the frame.
    pub fn view_area(self, above: f64) -> [f64; 4] {
        let [x0, y0, x1, y1] = self.frame();
        [
            x0 + MARGIN,
            y0 + TB_H + above + MARGIN,
            x1 - MARGIN,
            y1 - MARGIN,
        ]
    }

    /// The pocket left of the title block on A3, under the view area:
    /// `[x0, y0, x1, y1]` once the remarks took `remarks_w` of it. None on A4.
    pub fn pocket(self, remarks_w: f64) -> Option<[f64; 4]> {
        let [x0, y0, x1, _] = self.frame();
        match self {
            Paper::A4 => None,
            Paper::A3 => Some([
                x0 + MARGIN,
                y0 + MARGIN,
                x1 - TB_W - remarks_w - MARGIN,
                y0 + TB_H,
            ]),
        }
    }
}

/// The two rectangles a table of `w` × `h` mm in the top-right corner of
/// `area` leaves: the full width under it, the full height left of it.
pub fn beside_corner(area: [f64; 4], w: f64, h: f64) -> [[f64; 4]; 2] {
    if w <= 0.0 || h <= 0.0 {
        return [area, area];
    }
    [
        [area[0], area[1], area[2], area[3] - h],
        [area[0], area[1], area[2] - w, area[3]],
    ]
}

/// What a sheet says beyond its title block, wrapped to the remarks cell:
/// against the title block's left side on A3, on top of it on A4.
#[derive(Clone, Debug, Default)]
pub struct Remarks {
    lines: Vec<String>,
    w: f64,
    /// The sheet also carries the key picture, in a cell left of the
    /// remarks.
    key: bool,
}

/// The key picture's cell: left of the remarks, on top of the title block
/// on A4 and beside it on A3.
pub const KEY_W: f64 = 60.0;
pub const KEY_H: f64 = 40.0;
/// The form the whole assembly is drawn in once, in grey.
pub const KEY_FORM: &str = "Key";

/// Where a part sits in the assembly: the assembly's picture is a form
/// drawn once (grey), `w` × `h` mm; `part` is this sheet's part in the
/// same picture, drawn black over it.
pub struct Key {
    pub w: f64,
    pub h: f64,
    pub part: Vec<Vec<[f64; 2]>>,
    /// Where each of the part's pieces stands in the key, for a part too
    /// small to see.
    pub at: Vec<[f64; 2]>,
}

impl Remarks {
    pub fn new(paper: Paper, notes: &[String]) -> Remarks {
        Remarks::with_key(paper, notes, false)
    }

    pub fn with_key(paper: Paper, notes: &[String], key: bool) -> Remarks {
        let notes: Vec<&String> = notes.iter().filter(|n| !n.trim().is_empty()).collect();
        if notes.is_empty() {
            return Remarks {
                key,
                ..Remarks::default()
            };
        }
        let key_w = if key { KEY_W } else { 0.0 };
        let wrap = |w: f64| -> Vec<String> {
            let mut out = Vec::new();
            for n in &notes {
                let mut line = String::new();
                for word in n.split_whitespace() {
                    let t = if line.is_empty() {
                        word.to_string()
                    } else {
                        format!("{line} {word}")
                    };
                    if font::width(&t, REMARK_H) > w - 2.0 && !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                        line = word.to_string();
                    } else {
                        line = t;
                    }
                }
                if !line.is_empty() {
                    out.push(line);
                }
            }
            out
        };
        match paper {
            Paper::A4 => Remarks {
                lines: wrap(TB_W - key_w),
                w: TB_W - key_w,
                key,
            },
            Paper::A3 => {
                let room = ((TB_H - LABEL_H - 2.5) / REMARK_PITCH).floor() as usize;
                let mut r = Remarks::default();
                for w in REMARK_WIDTHS {
                    // The key's cell needs its room left of the remarks.
                    if key && w > 150.0 && !r.lines.is_empty() {
                        break;
                    }
                    r = Remarks {
                        lines: wrap(w),
                        w,
                        key,
                    };
                    if r.lines.len() <= room {
                        break;
                    }
                }
                r.lines.truncate(room);
                r
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The height the cell adds on top of the title block (A4 only).
    pub fn above(&self, paper: Paper) -> f64 {
        let text = if self.is_empty() {
            0.0
        } else {
            LABEL_H + 2.5 + REMARK_PITCH * self.lines.len() as f64
        };
        match paper {
            Paper::A4 if self.key => text.max(KEY_H),
            Paper::A4 => text,
            _ => 0.0,
        }
    }

    /// The key picture's cell `[x, y, w, h]`.
    fn key_cell(&self, paper: Paper) -> [f64; 4] {
        let (bx, by) = paper.title_block();
        match paper {
            Paper::A4 => [bx, by + TB_H, KEY_W, self.above(paper)],
            Paper::A3 => [bx - self.beside(paper) - KEY_W, by, KEY_W, TB_H],
        }
    }

    /// The key picture: the assembly in grey from its form, this sheet's
    /// part over it in black.
    pub fn draw_key(&self, c: &mut Content, paper: Paper, key: &Key) {
        if !self.key {
            return;
        }
        let [x, y, w, h] = self.key_cell(paper);
        c.width(0.5);
        c.rect_stroke(x, y, w, h);
        let o = [x + (w - key.w) / 2.0, y + (h - key.h) / 2.0];
        let k = 1.0 / 0.028346457;
        c.raw(&format!(
            "q {k:.5} 0 0 {k:.5} {:.0} {:.0} cm /{KEY_FORM} Do Q\n",
            o[0] * crate::pdf::content::UNITS_PER_MM,
            o[1] * crate::pdf::content::UNITS_PER_MM
        ));
        c.width(0.3);
        c.stroke_gray(0.0);
        let mut bb = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for pl in &key.part {
            let pts: Vec<[f64; 2]> = pl.iter().map(|q| [o[0] + q[0], o[1] + q[1]]).collect();
            for q in &pts {
                bb = [
                    bb[0].min(q[0]),
                    bb[1].min(q[1]),
                    bb[2].max(q[0]),
                    bb[3].max(q[1]),
                ];
            }
            if pts.len() >= 2 {
                c.polyline(&pts, false);
            }
        }
        // A part too small to see at the key's scale (a cap, an end
        // plate) gets a black ring round where it is.
        if bb[0] > bb[2] || (bb[2] - bb[0]).hypot(bb[3] - bb[1]) < 2.5 {
            c.width(0.35);
            let r = if key.at.len() > 4 { 0.45 } else { 1.6 };
            if key.at.len() > 4 {
                c.width(0.25);
            }
            for at in &key.at {
                let m = [o[0] + at[0], o[1] + at[1]];
                let ring: Vec<[f64; 2]> = (0..=16)
                    .map(|k| {
                        let a = std::f64::consts::TAU * k as f64 / 16.0;
                        [m[0] + r * a.cos(), m[1] + r * a.sin()]
                    })
                    .collect();
                c.polyline(&ring, false);
            }
        }
        c.width(0.25);
    }

    /// The width the cell takes left of the title block (A3 only).
    pub fn beside(&self, paper: Paper) -> f64 {
        match paper {
            Paper::A3 if !self.is_empty() => self.w,
            _ => 0.0,
        }
    }

    pub fn draw(&self, c: &mut Content, paper: Paper, lang: Lang) {
        if self.is_empty() {
            return;
        }
        let (bx, by) = paper.title_block();
        let (x, y, h) = match paper {
            Paper::A4 => (bx + TB_W - self.w, by + TB_H, self.above(paper)),
            Paper::A3 => (bx - self.w, by, TB_H),
        };
        c.width(0.5);
        c.rect_stroke(x, y, self.w, h);
        c.width(0.25);
        c.text(
            [x + 1.0, y + h - LABEL_H - 1.0],
            LABEL_H,
            0.0,
            &format!("{}:", lang.t("remarks")),
        );
        let mut ty = y + h - LABEL_H - 1.0 - REMARK_PITCH;
        for l in &self.lines {
            let (t, th) = shrink_to(l, REMARK_H, self.w - 2.0);
            c.text([x + 1.0, ty], th, 0.0, &t);
            ty -= REMARK_PITCH;
        }
    }
}

/// The title block's cells: caption key, lower-left corner relative to
/// the block, width, height, and where the value starts (relative to the
/// cell) with its height.
struct Cell {
    key: &'static str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    /// Caption at the cell's top left when true; else no caption.
    caption: bool,
    /// Value origin (relative), height, centred when `centre`.
    vx: f64,
    vy: f64,
    vh: f64,
    centre: bool,
}

fn cells() -> Vec<Cell> {
    let mut v = Vec::new();
    let left = [
        "designer",
        "design_date",
        "approved",
        "approved_date",
        "customer",
        "quantity",
    ];
    let right = [
        "material",
        "thickness",
        "weight",
        "extents",
        "tb_blank",
        "tb_file",
    ];
    for (i, k) in left.iter().enumerate() {
        for (key, col, vx) in [(*k, 0, VALUE_X[0]), (right[i], 4, VALUE_X[1])] {
            v.push(Cell {
                key,
                x: COLS[col],
                y: TB_H - SUB * (i as f64 + 1.0),
                w: COLS[col + 1] - COLS[col],
                h: SUB,
                caption: true,
                vx,
                vy: 0.9,
                vh: 2.5,
                centre: false,
            });
        }
    }
    for (key, col) in [("scale", 1), ("size", 2)] {
        v.push(Cell {
            key,
            x: COLS[col],
            y: TB_H - MID_TOP,
            w: COLS[col + 1] - COLS[col],
            h: MID_TOP,
            caption: true,
            vx: (COLS[col + 1] - COLS[col]) / 2.0,
            vy: 4.5,
            vh: 4.0,
            centre: true,
        });
    }
    v.push(Cell {
        key: "projection",
        x: COLS[3],
        y: TB_H - MID_TOP,
        w: COLS[4] - COLS[3],
        h: MID_TOP,
        caption: false,
        vx: 0.0,
        vy: 0.0,
        vh: 0.0,
        centre: false,
    });
    v.push(Cell {
        key: "sheet",
        x: COLS[1],
        y: TB_H - ROW_A,
        w: COLS[2] - COLS[1],
        h: ROW_A - MID_TOP,
        caption: true,
        vx: (COLS[2] - COLS[1]) / 2.0,
        vy: 1.0,
        vh: 3.0,
        centre: true,
    });
    v.push(Cell {
        key: "general",
        x: COLS[2],
        y: TB_H - ROW_A,
        w: COLS[4] - COLS[2],
        h: ROW_A - MID_TOP,
        caption: false,
        vx: (COLS[4] - COLS[2]) / 2.0,
        vy: 2.9,
        vh: 2.2,
        centre: true,
    });
    // The big row: id and description left; the owner right.
    v.push(Cell {
        key: "id",
        x: COLS[0],
        y: ROW_C,
        w: COLS[4],
        h: ROW_B,
        caption: false,
        vx: COLS[4] / 2.0,
        vy: ROW_B - 9.5,
        vh: 5.0,
        centre: true,
    });
    v.push(Cell {
        key: "owner",
        x: COLS[4],
        y: ROW_C,
        w: COLS[5] - COLS[4],
        h: ROW_B,
        caption: false,
        vx: (COLS[5] - COLS[4]) / 2.0,
        vy: ROW_B - 5.5,
        vh: 3.0,
        centre: true,
    });
    v.push(Cell {
        key: "property",
        x: 0.0,
        y: 0.0,
        w: TB_W,
        h: ROW_C,
        caption: false,
        vx: TB_W / 2.0,
        vy: 1.2,
        vh: 1.8,
        centre: true,
    });
    v
}

fn cell(key: &str) -> Cell {
    cells()
        .into_iter()
        .find(|c| c.key == key)
        .unwrap_or_else(|| panic!("no title block cell {key}"))
}

/// The values one page writes into its title block.
#[derive(Clone, Debug, Default)]
pub struct TitleValues {
    pub id: String,
    pub description: String,
    pub customer: String,
    pub quantity: usize,
    pub sheet: usize,
    pub sheets: usize,
    pub designer: String,
    pub date: String,
    pub approved: String,
    pub approved_date: String,
    pub scale: String,
    pub material: String,
    pub thickness: String,
    pub weight: String,
    pub extents: String,
    /// Flat pattern L × W.
    pub blank: String,
    /// The DXF file of the flat pattern.
    pub file: String,
    /// The second line of the general cell, under "dimensions in mm".
    pub general: String,
}

/// Where a captioned cell's value starts: after its caption in `lang`,
/// never before the column's usual value position.
fn value_x(cell: &Cell, lang: Lang) -> f64 {
    if !cell.caption || cell.centre {
        return cell.vx;
    }
    let caption = font::width(&format!("{}:", lang.t(cell.key)), LABEL_H);
    cell.vx.max(1.0 + caption + 1.5)
}

/// Write the values of one page.
pub fn title_values(c: &mut Content, paper: Paper, lang: Lang, v: &TitleValues) {
    let (bx, by) = paper.title_block();
    let put = |c: &mut Content, key: &str, text: &str| {
        let cell = cell(key);
        let vx = value_x(&cell, lang);
        let room = if cell.centre {
            cell.w - 2.0
        } else {
            cell.w - vx - 1.0
        };
        let (t, h) = shrink_to(text, cell.vh, room);
        let x = bx + cell.x + vx;
        let y = by + cell.y + cell.vy;
        // Too long for one line: two lines of the cell's height, broken at
        // a comma or a space, rather than cut.
        if !cell.centre && t != text {
            if let Some((a, b)) = two_lines(text, LINE2_H, room) {
                c.text([x, by + cell.y + 0.3 + LINE2_H + 0.4], LINE2_H, 0.0, &a);
                c.text([x, by + cell.y + 0.3], LINE2_H, 0.0, &b);
                return;
            }
            // Materials that fill two lines too are all in the parts
            // list: the cell says so instead of cutting the list short.
            if key == "material" {
                let see = lang.t("see_parts_list");
                let (t, h) = shrink_to(see, cell.vh, room);
                c.text([x, y], h, 0.0, &t);
                return;
            }
        }
        if cell.centre {
            c.text_centred(x, y, h, &t);
        } else {
            c.text([x, y], h, 0.0, &t);
        }
    };
    put(c, "designer", &v.designer);
    put(c, "design_date", &v.date);
    put(c, "approved", &v.approved);
    put(c, "approved_date", &v.approved_date);
    put(c, "scale", &v.scale);
    put(c, "size", paper.name());
    put(c, "material", &v.material);
    put(c, "thickness", &v.thickness);
    put(c, "weight", &v.weight);
    put(c, "extents", &v.extents);
    put(c, "tb_blank", &v.blank);
    put(c, "tb_file", &v.file);
    put(c, "customer", &v.customer);
    if v.quantity > 0 {
        put(c, "quantity", &v.quantity.to_string());
    }
    put(c, "sheet", &format!("{}/{}", v.sheet, v.sheets));
    put(c, "id", &v.id);
    if !v.general.is_empty() {
        let g = cell("general");
        let (t, h) = shrink_to(&v.general, g.vh, g.w - 2.0);
        c.text_centred(bx + g.x + g.vx, by + g.y + 1.0, h, &t);
    }
    // Description under the id.
    let id = cell("id");
    let (t, h) = shrink_to(&v.description, 3.0, id.w - 2.0);
    c.text_centred(bx + id.x + id.w / 2.0, by + id.y + id.vy - 5.5, h, &t);
}

/// The id cell of the title block on the page, `[x0, y0, x1, y1]`: where
/// a part sheet links back to the parts list.
pub fn id_rect(paper: Paper) -> [f64; 4] {
    let (bx, by) = paper.title_block();
    let id = cell("id");
    [bx + id.x, by + id.y, bx + id.x + id.w, by + id.y + id.h]
}

/// The Form XObject of one format: frame, title block grid and captions,
/// owner block, logo and projection symbol.
pub fn frame_form(
    paper: Paper,
    lang: Lang,
    logo: Option<&Logo>,
    owner: &str,
    address: &[String],
) -> Result<Content, String> {
    let mut c = Content::new();
    let [x0, y0, x1, y1] = paper.frame();
    c.caps_butt_joins_round();
    c.fill_gray(0.0);

    // One frame line: no trimming or centring marks and no grid
    // reference; sheets print on their own format.
    c.width(0.7);
    c.rect_stroke(x0, y0, x1 - x0, y1 - y0);

    // Title block grid and captions.
    let (bx, by) = paper.title_block();
    c.width(0.5);
    c.rect_stroke(bx, by, TB_W, TB_H);
    c.width(0.25);
    for cell in cells() {
        c.rect_stroke(bx + cell.x, by + cell.y, cell.w, cell.h);
        if cell.caption {
            c.text(
                [bx + cell.x + 1.0, by + cell.y + cell.h - LABEL_H - 1.0],
                LABEL_H,
                0.0,
                &format!("{}:", lang.t(cell.key)),
            );
        }
    }
    // The general cell's fixed line.
    let g = cell("general");
    c.text_centred(bx + g.x + g.vx, by + g.y + g.vy + 1.4, g.vh, lang.t("mm"));
    // Owner block: logo above the name when there is one, address under.
    let o = cell("owner");
    let (ox, oy) = (bx + o.x, by + o.y);
    let mut lines: Vec<&str> = vec![owner];
    lines.extend(address.iter().map(|s| s.as_str()));
    let lh = 2.2;
    let block_h = 3.0 + lh * (lines.len() as f64 - 1.0) + 1.0;
    let mut top = oy + o.h;
    if let Some(l) = logo {
        let lh_logo = (o.h - block_h - 2.0).max(5.0);
        super::logo::draw(l, &mut c, ox + 4.0, top - lh_logo - 1.0, o.w - 8.0, lh_logo)?;
        top -= lh_logo + 1.5;
    } else {
        top -= (o.h - block_h) / 2.0;
    }
    let mut y = top - 3.0;
    for (i, line) in lines.iter().enumerate() {
        let h = if i == 0 { 3.0 } else { lh };
        let (t, h) = shrink_to(line, h, o.w - 2.0);
        c.text_centred(ox + o.w / 2.0, y, h, &t);
        y -= if i == 0 { lh + 1.0 } else { lh + 0.6 };
    }
    // Ownership line.
    let p = cell("property");
    let note = lang.t("property").replace("{}", owner);
    let (t, h) = shrink_to(&note, p.vh, p.w - 2.0);
    c.text_centred(bx + p.x + p.w / 2.0, by + p.y + p.vy, h, &t);

    // First-angle projection symbol (ISO 5456-2): the truncated cone's
    // side view with its large end left, the circles to its right.
    let pr = cell("projection");
    let base = by + pr.y + pr.h / 2.0 - 2.5;
    let sx = bx + pr.x + pr.w / 2.0 - 8.0;
    c.width(0.35);
    c.move_to([sx, base]);
    c.line_to([sx, base + 5.0]);
    c.line_to([sx + 6.0, base + 3.75]);
    c.line_to([sx + 6.0, base + 1.25]);
    c.close();
    c.stroke();
    let cc = [sx + 11.5, base + 2.5];
    c.circle(cc, 2.5);
    c.circle(cc, 1.25);
    c.width(0.18);
    c.dash(&[4.0, 0.75, 0.0, 0.75], 0.0);
    c.caps_round();
    c.line([sx - 1.5, base + 2.5], [cc[0] + 4.0, base + 2.5]);
    c.solid();
    c.caps_butt_joins_round();
    Ok(c)
}

/// Text height of a value written on two lines in a title block row.
const LINE2_H: f64 = 1.6;

/// `text` broken in two at a comma or space so both halves fit `w` at
/// height `h`; the break nearest the middle.
fn two_lines(text: &str, h: f64, w: f64) -> Option<(String, String)> {
    let mut best: Option<(f64, String, String)> = None;
    for (i, ch) in text.char_indices() {
        if ch != ' ' {
            continue;
        }
        let (a, b) = (text[..i].trim_end(), text[i..].trim_start());
        if a.is_empty() || b.is_empty() {
            continue;
        }
        let (wa, wb) = (font::width(a, h), font::width(b, h));
        if wa <= w && wb <= w {
            let comma = if a.ends_with(',') { 0.0 } else { 1.0 };
            let score = comma * 1000.0 + (wa - wb).abs();
            if best.as_ref().is_none_or(|(s, _, _)| score < *s) {
                best = Some((score, a.to_string(), b.to_string()));
            }
        }
    }
    best.map(|(_, a, b)| (a, b))
}

/// `text` at height `h`, or smaller (never under 1,8 mm), or cut with
/// three dots, so it fits `w` mm.
pub fn shrink_to(text: &str, h: f64, w: f64) -> (String, f64) {
    let width = font::width;
    let mut h = h;
    while width(text, h) > w && h > 1.8 {
        h = (h - 0.25).max(1.8);
    }
    if width(text, h) <= w {
        return (text.to_string(), h);
    }
    let mut s: String = text.to_string();
    // The font subset has no ellipsis glyph; three dots read the same.
    while !s.is_empty() && width(&format!("{s}..."), h) > w {
        s.pop();
    }
    (format!("{}...", s.trim_end()), h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_tile_the_title_block() {
        for p in Paper::ALL {
            let mut area = 0.0;
            for c in cells() {
                assert!(c.x >= -1e-9 && c.x + c.w <= TB_W + 1e-9, "{}", c.key);
                assert!(c.y >= -1e-9 && c.y + c.h <= TB_H + 1e-9, "{}", c.key);
                area += c.w * c.h;
            }
            assert!((area - TB_W * TB_H).abs() < 1e-6);
            let f = frame_form(p, Lang::Nl, None, "Kubuz", &["Bosbeek 56".into()]).unwrap();
            assert!(f.as_str().contains(" Tj ET"));
            let mut c = Content::new();
            title_values(
                &mut c,
                p,
                Lang::Nl,
                &TitleValues {
                    id: "Top".into(),
                    quantity: 2,
                    sheet: 1,
                    sheets: 3,
                    ..TitleValues::default()
                },
            );
            assert!(c.as_str().contains("Tj"));
        }
    }

    #[test]
    fn long_values_shrink_then_truncate() {
        let (t, h) = shrink_to("1.4301 (X5CrNi18-10) EN 10088-2 2B", 3.5, 28.0);
        assert!(h < 3.5);
        assert!(t.ends_with("...") || t.len() == 34);
        assert_eq!(shrink_to("A4", 3.5, 28.0), ("A4".to_string(), 3.5));
        let (cut, _) = shrink_to("mdf_moisture_resistant_board_of_eighteen", 2.5, 20.0);
        assert!(cut.ends_with("..."), "{cut}");
        assert!(cut.chars().all(font::has), "{cut}");
    }

    #[test]
    fn values_start_after_their_caption_in_every_language() {
        for lang in [Lang::Nl, Lang::En, Lang::Fr] {
            for cell in cells().iter().filter(|c| c.caption && !c.centre) {
                let caption = font::width(&format!("{}:", lang.t(cell.key)), LABEL_H);
                assert!(
                    value_x(cell, lang) >= 1.0 + caption + 1.0,
                    "{} in {lang:?}",
                    cell.key
                );
            }
        }
        let nl = cell("approved_date");
        assert!(value_x(&nl, Lang::Nl) > VALUE_X[0]);
    }
}
