//! One sheet per flat blank: the flat pattern seen from the outer skin as
//! the main view, with chain dimensions, hole and radius callouts, bend
//! lines with their notes and numbered tags; one section per direction of
//! bend lines showing the folded profile with its flange lengths and
//! angles; the bend table and the notes along the bottom; the title
//! block's values. The sheet size and the scales are chosen so that the
//! flat pattern and the sections together are as large as the sheet
//! allows.

use serde::Serialize;

use super::dims::{self, Layout, NARROW, WIDE};
use super::features::{features, Features};
use super::section::{self, Piece, Profile, SectionPlan};
use super::sheet::{self, Paper, TitleValues};
use super::text::{self, Lang};
use super::Meta;
use crate::dxf::blank::{Blank, Seg, P2};
use crate::pdf::{Content, Doc};

/// ISO 5455 scales, largest first.
pub(crate) const SCALES: [f64; 19] = super::sheet::PART_SCALES;
const SECTION_TITLE_H: f64 = 7.0;
const TABLE_ROW: f64 = 5.0;
const TABLE_COLS: [f64; 6] = [8.0, 14.0, 14.0, 12.0, 14.0, 10.0];
/// Between the flat pattern's box and a section's.
const GAP: f64 = 6.0;

/// What one sheet says about itself, for the judge and the CPQ.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetReport {
    /// 1-based position in the dossier.
    pub index: usize,
    pub label: String,
    pub title: String,
    pub part_ids: Vec<String>,
    pub quantity: usize,
    pub paper: String,
    pub scale: String,
    pub scale_factor: f64,
    /// Where the blank's origin sits on the sheet, in mm from the lower
    /// left corner.
    pub origin: [f64; 2],
    pub blank: [f64; 2],
    pub material: String,
    pub thickness: f64,
    pub dimensions: Vec<DimReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chains: Vec<ChainReport>,
    pub bends: Vec<BendReport>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<SectionReport>,
    /// Folded extents L × W × H along the base flange's axes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extents: Option<[f64; 3]>,
    /// The isometric pictorial of the folded part, when it found room.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isometric: Option<IsoReport>,
    /// `flat` or `folded`.
    pub kind: String,
    /// Overall size of a folded part along the front view's frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<super::folded::ViewReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minor_bound: Option<f64>,
    /// The sheet's page in the dossier, 0-based.
    pub page: usize,
    /// `laser`, `laser+bend` or `folded`.
    pub route: String,
    /// The position this blank is the mirror image of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mirror_of: Option<usize>,
    /// Per piece, kg, when the density is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    /// Outline plus holes, mm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut_length: Option<f64>,
    /// Net, mm².
    #[serde(skip_serializing_if = "Option::is_none")]
    pub area: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holes: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DimReport {
    /// `diameter`, `radius`, `ordinate`, `flange`, `width`, `height` or
    /// `angle`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axis: Option<String>,
    pub value: f64,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    pub sources: Vec<String>,
    /// The section's letter for a section's dimension.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
}

/// One chain of dimensions: along `direction`, from the first station to
/// the last, each value the distance between two consecutive stations.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainReport {
    /// `bend`, `outline`, `hole` or `overall`.
    pub kind: String,
    /// `x`, `y` or `oblique`.
    pub axis: String,
    pub direction: [f64; 2],
    /// `-1`: below or left of the blank; `1`: above or right.
    pub side: f64,
    pub stations: Vec<StationReport>,
    pub values: Vec<f64>,
    pub texts: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StationReport {
    /// Model mm along the chain's direction.
    pub t: f64,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BendReport {
    pub nr: usize,
    pub id: String,
    pub angle_deg: f64,
    pub direction: String,
    pub inside_radius: f64,
    pub allowance: f64,
    /// The note written along the line, when it fit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The stroke of the proposed bend sequence that makes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionReport {
    pub letter: String,
    /// The cut on the blank (model), entry to exit.
    pub cut: [[f64; 2]; 2],
    pub direction: [f64; 2],
    pub bends: Vec<usize>,
    pub pieces: Vec<PieceReport>,
    pub scale: String,
    pub scale_factor: f64,
    /// Paper position of the walk's origin (the cut's entry, outer skin).
    pub origin: [f64; 2],
    pub width: f64,
    pub height: f64,
    pub dimensions: Vec<DimReport>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IsoReport {
    pub scale: String,
    pub scale_factor: f64,
    /// Paper position of the picture plane's origin, in mm from the lower
    /// left corner.
    pub origin: [f64; 2],
    /// Paper box of the pictorial.
    pub bbox: [f64; 4],
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceReport {
    /// `flat` or `bend`.
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// The drawn length of an interrupted flange.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bend: Option<usize>,
}

/// The values the title block and the outline need for one sheet.
pub struct SheetInfo<'a> {
    /// Position number.
    pub index: usize,
    pub total: usize,
    /// This sheet's page in the dossier (0-based) and the page count.
    pub page: usize,
    pub pages: usize,
    pub title: &'a str,
    pub part_ids: &'a [String],
    pub material: &'a str,
    pub thickness: f64,
    /// Per piece, kg, when the lists know it.
    pub weight: Option<f64>,
    /// The position this blank is the mirror image of.
    pub mirror_of: Option<usize>,
    /// The parts list's page, which the title block links back to.
    pub bom_page: Option<usize>,
    /// Where the part sits in the assembly, when the dossier has one.
    pub key: Option<&'a sheet::Key>,
    /// The press brake the bend sequence is proposed for.
    pub brake: &'a crate::bending::PressBrake,
}

/// One placed section.
pub struct Placed {
    pub profile: Profile,
    pub plan: SectionPlan,
    /// Paper position of the walk's origin.
    pub origin: P2,
}

pub struct Plan {
    pub paper: Paper,
    pub s: f64,
    pub origin: P2,
    pub layout: Layout,
    /// What the sheet says beyond its title block.
    pub remarks: sheet::Remarks,
    pub sections: Vec<Placed>,
    /// The isometric pictorial's scale and paper origin, when it fits.
    pub iso: Option<(f64, P2)>,
    pub iso_lines: Option<super::iso::Iso>,
}

/// Most rows in one column of the bend table. A faceted transition has
/// dozens of fold lines; their table runs on in columns side by side.
const TABLE_MAX_ROWS: usize = 14;
const TABLE_GAP: f64 = 2.0;

/// Columns and rows per column of the bend table, which stands in the
/// sheet's top right corner against the frame: at most two columns.
fn table_grid(bends: usize) -> (usize, usize) {
    let cols = bends.div_ceil(TABLE_MAX_ROWS).clamp(1, 2);
    (cols, bends.div_ceil(cols))
}

fn table_h(bends: usize) -> f64 {
    if bends == 0 {
        0.0
    } else {
        TABLE_ROW * (table_grid(bends).1 as f64 + 1.0)
    }
}

fn table_w(bends: usize) -> f64 {
    if bends == 0 {
        return 0.0;
    }
    let cols = table_grid(bends).0 as f64;
    TABLE_COLS.iter().sum::<f64>() * cols + TABLE_GAP * (cols - 1.0).max(0.0)
}

fn notes(blank: &Blank, f: &Features, info: &SheetInfo, lang: Lang, sections: bool) -> Vec<String> {
    // Material, thickness, sizes and the DXF file stand in the title
    // block; here only what the title block cannot say.
    let mut v = vec![format!("{}.", capital(lang.t("flat_sub")))];
    if !blank.bends.is_empty() {
        v.push(lang.t("chain_note").to_string());
    }
    if f.minor > 0 {
        v.push(lang.t("minor_note").to_string());
    }
    if !f.curves.is_empty() {
        v.push(lang.t("curve_note").to_string());
    }
    v.extend(mill_notes(blank, lang));
    if !blank.bends.is_empty() {
        v.push(lang.t("bend_note").to_string());
        let plan = crate::bending::plan(blank, info.thickness, info.brake);
        v.push(
            lang.t(match plan.map(|p| p.status) {
                Some(crate::bending::Status::Planned) => "bend_order_planned",
                _ => "bend_order_manual",
            })
            .to_string(),
        );
    }
    if sections {
        v.push(lang.t("section_note").to_string());
    }
    if let Some(m) = info.mirror_of {
        v.push(format!(
            "{}.",
            lang.t("mirror_of").replace("{}", &m.to_string())
        ));
    }
    v
}

fn capital(s: &str) -> String {
    let mut ch = s.chars();
    match ch.next() {
        Some(f) => f.to_uppercase().collect::<String>() + ch.as_str(),
        None => String::new(),
    }
}

/// One line per kind of mill on the blank (countersinks by size and
/// side, pockets and blind holes by depth and side), then where the DXF
/// keeps their outlines. Nothing when the blank has none.
fn mill_notes(blank: &Blank, lang: Lang) -> Vec<String> {
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for m in &blank.mills {
        let side = lang.t(if m.inner { "side_inner" } else { "side_outer" });
        let line = match m.countersink {
            Some((angle, d)) => lang
                .t("mill_countersink")
                .replace("{d}", &text::mm(d))
                .replace("{a}", &text::mm(angle))
                .replace("{side}", side),
            None => lang
                .t("mill_pocket")
                .replace("{depth}", &text::mm(m.depth))
                .replace("{side}", side),
        };
        match kinds.iter_mut().find(|(k, _)| *k == line) {
            Some((_, n)) => *n += 1,
            None => kinds.push((line, 1)),
        }
    }
    if kinds.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<String> = kinds
        .into_iter()
        .map(|(k, n)| format!("{}.", k.replace("{n}", &n.to_string())))
        .collect();
    v.push(lang.t("mill_note").to_string());
    v
}

/// Choose sheet and scale: the largest scale at which the flat pattern
/// and its sections (at the same scale) fit, the smaller sheet preferred.
pub fn plan(
    f: &Features,
    blank: &Blank,
    t: f64,
    notes: &[String],
    lang: Lang,
    key: bool,
) -> Result<Plan, String> {
    let iso = super::iso::isometric(blank, t);
    let (tw, th) = (table_w(blank.bends.len()), table_h(blank.bends.len()));
    let mut best: Option<(f64, Plan)> = None;
    for s in SCALES {
        for (paper, k) in Paper::ALL.into_iter().flat_map(|p| [(p, 0), (p, 1)]) {
            let remarks = sheet::Remarks::with_key(paper, notes, key);
            let lo = dims::layout(f, &blank.bends, s, lang);
            // The bend table takes the top right corner: the views go
            // under it or left of it.
            let area = paper.view_area(remarks.above(paper));
            let [x0, y0, x1, y1] = sheet::beside_corner(area, tw, th)[k];
            if k == 1 && th == 0.0 {
                continue;
            }
            let need_w = f.max[0] * s + lo.margin[0] + lo.margin[2];
            let need_h = f.max[1] * s + lo.margin[1] + lo.margin[3];
            let (aw, ah) = (x1 - x0, y1 - y0);
            if need_w > aw || need_h > ah {
                continue;
            }
            let profiles = section::profiles(blank, f, &lo, s, t);
            if profiles.is_empty() {
                // Centre the flat pattern.
                let ox = x0 + lo.margin[0] + (aw - need_w) / 2.0;
                let oy = y0 + lo.margin[1] + (ah - need_h) / 2.0;
                let score = 10.0 * s.ln() - if paper == Paper::A3 { 0.01 } else { 0.0 };
                if best.as_ref().is_none_or(|(b, _)| score > *b + 1e-9) {
                    best = Some((
                        score,
                        Plan {
                            paper,
                            s,
                            origin: [ox, oy],
                            layout: lo,
                            remarks,
                            sections: vec![],
                            iso: None,
                            iso_lines: None,
                        },
                    ));
                }
                continue;
            }
            // The cut markers widen the flat pattern's box.
            let ext = [
                -lo.margin[0],
                -lo.margin[1],
                f.max[0] * s + lo.margin[2],
                f.max[1] * s + lo.margin[3],
            ];
            let mut grown = ext;
            let mut avoid = lo.boxes.clone();
            for p in &profiles {
                let (_, _, _, bx) = section::cut_marker(p, s, ext, &avoid, &lo.lines);
                avoid.push(bx);
                grown[0] = grown[0].min(bx[0]);
                grown[1] = grown[1].min(bx[1]);
                grown[2] = grown[2].max(bx[2]);
                grown[3] = grown[3].max(bx[3]);
            }
            let need_w = grown[2] - grown[0];
            let need_h = grown[3] - grown[1];
            if need_w > aw || need_h > ah {
                continue;
            }
            // Flat pattern at the top left; sections in the strip to its
            // right (stacked down) or below it (left to right).
            let flat_box = [x0, y1 - need_h, x0 + need_w, y1];
            let origin = [x0 - grown[0], flat_box[1] - grown[1]];
            let mut right_top = y1;
            let right_x0 = flat_box[2] + GAP;
            let bottom_y1 = flat_box[1] - GAP;
            let mut bottom_x = x0;
            let mut placed = Vec::new();
            let mut score = 10.0 * s.ln() - if paper == Paper::A3 { 0.01 } else { 0.0 };
            let mut ok = true;
            // The sections share the flat pattern's scale.
            for p in &profiles {
                let mut choice: Option<(f64, P2, SectionPlan, bool)> = None;
                for ss in [s] {
                    let sp = section::plan(p, ss);
                    let w = sp.bbox[2] - sp.bbox[0];
                    let h = sp.bbox[3] - sp.bbox[1] + SECTION_TITLE_H;
                    // Right strip.
                    if right_x0 + w <= x1 && right_top - h >= y0 {
                        let o = [right_x0 - sp.bbox[0], right_top - h - sp.bbox[1]];
                        choice = Some((ss, o, sp, true));
                        break;
                    }
                    if bottom_x + w <= x1 && bottom_y1 - h >= y0 {
                        let o = [bottom_x - sp.bbox[0], bottom_y1 - h - sp.bbox[1]];
                        choice = Some((ss, o, sp, false));
                        break;
                    }
                }
                let Some((ss, o, sp, right)) = choice else {
                    ok = false;
                    break;
                };
                if right {
                    right_top -= sp.bbox[3] - sp.bbox[1] + SECTION_TITLE_H + GAP;
                } else {
                    bottom_x += sp.bbox[2] - sp.bbox[0] + GAP;
                }
                score += ss.ln() / profiles.len() as f64;
                placed.push(Placed {
                    profile: p.clone(),
                    plan: sp,
                    origin: o,
                });
            }
            if !ok {
                continue;
            }
            // The pictorial where room is left, at the flat pattern's
            // scale or up to two steps smaller; never on a bigger sheet
            // for its sake.
            let mut iso_at = None;
            if let Some(iso) = &iso {
                for &ss in SCALES
                    .iter()
                    .filter(|&&ss| ss <= s + 1e-12 && ss >= s / 4.0 - 1e-12)
                {
                    let w = (iso.bbox[2] - iso.bbox[0]) * ss + 2.0;
                    let h = (iso.bbox[3] - iso.bbox[1]) * ss + SECTION_TITLE_H;
                    if right_x0 + w <= x1 && right_top - h >= y0 {
                        iso_at = Some((
                            ss,
                            [
                                right_x0 + 1.0 - iso.bbox[0] * ss,
                                right_top - h - iso.bbox[1] * ss,
                            ],
                        ));
                        break;
                    }
                    if bottom_x + w <= x1 && bottom_y1 - h >= y0 {
                        iso_at = Some((
                            ss,
                            [
                                bottom_x + 1.0 - iso.bbox[0] * ss,
                                bottom_y1 - h - iso.bbox[1] * ss,
                            ],
                        ));
                        break;
                    }
                }
            }
            if iso_at.is_some() {
                score += 0.005;
            }
            if best.as_ref().is_none_or(|(b, _)| score > *b + 1e-9) {
                best = Some((
                    score,
                    Plan {
                        paper,
                        s,
                        origin,
                        layout: lo,
                        remarks,
                        sections: placed,
                        iso: iso_at,
                        iso_lines: None,
                    },
                ));
            }
        }
    }
    best.map(|(_, mut p)| {
        if p.iso.is_some() {
            p.iso_lines = iso;
        }
        p
    })
    .ok_or_else(|| {
        format!(
            "blank of {} × {} mm fits no sheet, not even A3 at 1:100",
            text::mm(f.max[0]),
            text::mm(f.max[1])
        )
    })
}

/// Weight from the blank's area, thickness and the material's density
/// (kg/m³), when the meta knows it.
pub(crate) fn weight(
    blank: &Blank,
    f: &Features,
    t: f64,
    material: &str,
    meta: &Meta,
) -> Option<f64> {
    let density = density_of(material, meta)?;
    if t <= 0.0 {
        return None;
    }
    let _ = blank;
    Some(net_area(f) * 1e-6 * t * 1e-3 * density)
}

/// The material's density in kg/m³: the meta's, else the one its name says.
pub(crate) fn density_of(material: &str, meta: &Meta) -> Option<f64> {
    match meta.densities.get(material) {
        Some(d) => Some(*d),
        None => density(material),
    }
}

/// The blank's area less its holes, mm².
pub(crate) fn net_area(f: &Features) -> f64 {
    let outer = super::features::outer_loop(&f.loops);
    let mut area = 0.0;
    for (li, lp) in f.loops.iter().enumerate() {
        let pts = super::features::loop_points(lp, 1.0);
        let n = pts.len();
        let mut a = 0.0;
        for i in 0..n {
            let (p, q) = (pts[i], pts[(i + 1) % n]);
            a += p[0] * q[1] - q[0] * p[1];
        }
        let a = a.abs() / 2.0;
        if li == outer {
            area += a;
        } else {
            area -= a;
        }
    }
    area
}

/// Whether the material is glass or a clear plastic one sees through.
pub(crate) fn glass(material: &str) -> bool {
    let m = material.to_uppercase();
    ["GLAS", "VERRE", "VSG", "ESG", "PMMA", "PLEXI"]
        .iter()
        .any(|k| m.contains(k))
}

/// Whether the material is one a laser cuts and a press brake bends: not
/// wood, board, glass, stone or rubber (an unknown name counts as metal).
pub(crate) fn metal(material: &str) -> bool {
    let m = material.to_uppercase();
    plastic(material).is_none()
        && ![
            "CONCRETE",
            "BETON",
            "BÉTON",
            "GLAS",
            "VERRE",
            "VSG",
            "ESG",
            "MDF",
            "CHIPBOARD",
            "SPAANPLAAT",
            "PARTICLEBOARD",
            "AGGLOMÉRÉ",
            "HPL",
            "TRESPA",
            "EPDM",
            "RUBBER",
            "CAOUTCHOUC",
            "OAK",
            "EIK",
            "CHÊNE",
            "CHENE",
            "BEECH",
            "BEUK",
            "HÊTRE",
            "WOOD",
            "HOUT",
            "BOIS",
            "TIMBER",
            "PINE",
            "GRENEN",
            "SPRUCE",
            "VUREN",
            "LARCH",
            "LARIKS",
            "MULTIPLEX",
            "PLYWOOD",
            "OSB",
            "VENEER",
            "FINEER",
            "PLACAGE",
            "STONE",
            "STEEN",
            "PIERRE",
            "GRANIET",
            "GRANITE",
            "COMPOSITE",
            "COMPOSIET",
            "DIBOND",
            "ALUCOBOND",
        ]
        .iter()
        .any(|n| m.contains(n))
}

/// Densities in kg/m³ by material name, for the weight when the meta
/// gives none.
/// A plastic named by its code or name as a word ("PE zwart", "PA6",
/// "Plexiglas"): its density in kg/m³.
fn plastic(material: &str) -> Option<f64> {
    let m = material.to_uppercase();
    let words: Vec<&str> = m
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let word = |codes: &[&str]| {
        words.iter().any(|w| {
            codes.iter().any(|c| {
                *w == *c || (w.starts_with(c) && w[c.len()..].chars().all(|d| d.is_ascii_digit()))
            })
        })
    };
    let has = |needles: &[&str]| needles.iter().any(|n| m.contains(n));
    if word(&["PE", "HDPE", "PEHD", "LDPE", "PE500", "PE1000"]) || has(&["POLYETH"]) {
        Some(950.0)
    } else if word(&["PP"]) || has(&["POLYPROP"]) {
        Some(900.0)
    } else if word(&["PVC"]) {
        Some(1400.0)
    } else if word(&["PA", "NYLON"]) || has(&["POLYAMID"]) {
        Some(1140.0)
    } else if word(&["POM", "DELRIN"]) {
        Some(1410.0)
    } else if word(&["PMMA"]) || has(&["PLEXI", "ACRYL"]) {
        Some(1190.0)
    } else if word(&["PC"]) || has(&["POLYCARB"]) {
        Some(1200.0)
    } else {
        None
    }
}

pub fn density(material: &str) -> Option<f64> {
    let m: String = material
        .to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '_')
        .collect();
    if m.is_empty() {
        return None;
    }
    let has = |needles: &[&str]| needles.iter().any(|n| m.contains(n));
    let starts = |needles: &[&str]| needles.iter().any(|n| m.starts_with(n));
    if let Some(d) = plastic(material) {
        return Some(d);
    }
    // Building materials before metals: "C25/30" is concrete, not a C45 steel.
    if has(&["CONCRETE", "BETON", "BÉTON"]) {
        return Some(2400.0);
    }
    if has(&["GLAS", "VERRE", "VSG", "ESG"]) {
        return Some(2500.0);
    }
    // An aluminium composite panel: two skins round a plastic core.
    if has(&["COMPOSITE", "COMPOSIET", "DIBOND", "ALUCOBOND"]) {
        return Some(1500.0);
    }
    if has(&["MDF"]) {
        return Some(750.0);
    }
    if has(&["CHIPBOARD", "SPAANPLAAT", "PARTICLEBOARD", "AGGLOMÉRÉ"]) {
        return Some(650.0);
    }
    if has(&["HPL", "TRESPA"]) {
        return Some(1400.0);
    }
    if has(&["EPDM", "RUBBER", "CAOUTCHOUC"]) {
        return Some(1200.0);
    }
    if has(&["OAK", "EIK", "CHÊNE", "CHENE", "BEECH", "BEUK", "HÊTRE"]) {
        return Some(700.0);
    }
    if has(&[
        "WOOD",
        "HOUT",
        "BOIS",
        "TIMBER",
        "PINE",
        "GRENEN",
        "SPRUCE",
        "VUREN",
        "LARCH",
        "LARIKS",
        "MULTIPLEX",
        "PLYWOOD",
        "OSB",
    ]) {
        return Some(550.0);
    }
    // Stainless before steel: "1.4301" and "304" are not "S355".
    if has(&["INOX", "RVS", "STAINLESS", "EDELSTAHL"])
        || starts(&["1.43", "1.44", "1.45", "1.46", "X"])
        || [
            "301", "303", "304", "304L", "316", "316L", "316TI", "321", "430", "441", "2205",
            "2507", "904L",
        ]
        .iter()
        .any(|g| m == *g || m.starts_with(&format!("{g}/")) || m.starts_with(&format!("AISI{g}")))
    {
        return Some(if has(&["430", "441", "1.4016", "1.4509"]) {
            7700.0
        } else {
            7900.0
        });
    }
    if has(&["ALU", "ALMG", "ALSI", "ALZN", "ENAW", "EN AW"])
        || starts(&["AW", "AL", "5754", "5083", "6061", "6082", "1050", "3003"])
    {
        return Some(2700.0);
    }
    if has(&["CU", "COPPER", "KOPER", "CUIVRE"]) && !has(&["CUZN", "BRASS", "MESSING", "LAITON"]) {
        return Some(8940.0);
    }
    if has(&["CUZN", "BRASS", "MESSING", "LAITON", "MS58", "MS63"]) {
        return Some(8500.0);
    }
    if has(&["ZINC", "ZINK", "TITANZINK"]) {
        return Some(7140.0);
    }
    if has(&["TITAN", "TI6AL4V"]) || starts(&["TI"]) {
        return Some(4430.0);
    }
    if has(&[
        "S235",
        "S275",
        "S355",
        "DC01",
        "DC03",
        "DC04",
        "DX51",
        "DX52",
        "DX53",
        "DX54",
        "S250",
        "S280",
        "S320",
        "ST37",
        "ST52",
        "HARDOX",
        "STRENX",
        "DOMEX",
        "STEEL",
        "STAAL",
        "ACIER",
        "SENDZIMIR",
        "ZM",
        "CORTEN",
        "S460",
        "S500",
        "S700",
        "QSTE",
        "GALVA",
    ]) || starts(&[
        "1.0", "1.1", "1.2", "1.5", "1.7", "1.8", "S", "DC", "DX", "HX", "HC", "C45", "C",
    ]) {
        return Some(7850.0);
    }
    None
}

pub(crate) fn kg(w: f64) -> String {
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
    format!("{} kg", s.replace('.', ","))
}

/// Draw the sheet into `doc` and describe it.
pub fn sheet(
    doc: &mut Doc,
    blank: &Blank,
    info: &SheetInfo,
    meta: &Meta,
    lang: Lang,
) -> Result<SheetReport, String> {
    let f = features(blank);
    let t = info.thickness;
    let note_lines = notes(blank, &f, info, lang, !blank.bends.is_empty());
    let p = plan(&f, blank, t, &note_lines, lang, info.key.is_some())?;
    let paper = p.paper;
    let o = p.origin;
    let s = p.s;
    let mut c = Content::new();
    c.caps_butt_joins_round();
    c.fill_gray(0.0);

    // Title block values.
    let extents = section::folded_extents(blank, t);
    let scale_text = text::scale(s);
    let tv = TitleValues {
        id: info.title.to_string(),
        description: meta.title.clone(),
        customer: meta.customer.clone(),
        quantity: info.part_ids.len(),
        sheet: info.page + 1,
        sheets: info.pages,
        designer: meta.created_by.clone(),
        date: meta.date.clone(),
        approved: meta.approved_by.clone(),
        approved_date: meta.approved_date.clone(),
        scale: scale_text.clone(),
        material: text::material(info.material, lang),
        thickness: if t > 0.0 {
            format!("{} mm", text::mm(t))
        } else {
            String::new()
        },
        weight: weight(blank, &f, t, info.material, meta)
            .map(kg)
            .unwrap_or_default(),
        extents: match f.loops.as_slice() {
            [lp] if matches!(lp.as_slice(), [Seg::Circle { .. }]) => {
                format!("⌀{} × {}", text::mm(blank.max[0]), text::mm(t))
            }
            _ => extents
                .map(|e| {
                    format!(
                        "{} × {} × {}",
                        text::mm(e[0]),
                        text::mm(e[1]),
                        text::mm(e[2])
                    )
                })
                .unwrap_or_default(),
        },
        blank: format!("{} × {}", text::mm(blank.max[0]), text::mm(blank.max[1])),
        file: format!("{}.dxf", info.part_ids[0]),
        general: if metal(info.material) {
            lang.t("deburr").to_string()
        } else {
            String::new()
        },
    };
    sheet::title_values(&mut c, paper, lang, &tv);

    // What the title block cannot say, in the remarks cell against it;
    // the bend table in the top right corner against the frame.
    p.remarks.draw(&mut c, paper, lang);
    if let Some(key) = info.key {
        p.remarks.draw_key(&mut c, paper, key);
    }
    let [_, _, fx1, fy1] = paper.frame();
    let th = table_h(blank.bends.len());
    let tw = table_w(blank.bends.len());
    let col_w: f64 = TABLE_COLS.iter().sum();
    let (_, rows) = table_grid(blank.bends.len());
    let bend_plan = crate::bending::plan(blank, t, info.brake);
    let step_of = |id: &str| bend_plan.as_ref().and_then(|pl| pl.step_of(id));
    let mut bend_reports = Vec::new();
    for (i, b) in blank.bends.iter().enumerate() {
        bend_reports.push(BendReport {
            nr: i + 1,
            id: b.id.clone(),
            angle_deg: b.angle_deg,
            direction: b.direction.label().to_lowercase(),
            inside_radius: b.inside_radius,
            allowance: b.allowance,
            note: p
                .layout
                .tags
                .iter()
                .find(|tg| tg.nr == i + 1)
                .and_then(|tg| tg.note.as_ref().map(|n| n.0.clone())),
            step: step_of(&b.id),
        });
    }
    if th > 0.0 {
        let ty = fy1 - th;
        c.width(NARROW);
        let heads = [
            "bend",
            "direction",
            "angle",
            "inside_r",
            "allowance",
            "step",
        ];
        for (ci, chunk) in blank.bends.chunks(rows.max(1)).enumerate() {
            let tx = fx1 - tw + ci as f64 * (col_w + TABLE_GAP);
            c.rect_stroke(tx, ty, col_w, th);
            let mut row_y = ty + th - TABLE_ROW;
            let mut x = tx;
            c.line([tx, row_y], [tx + col_w, row_y]);
            for (i, k) in heads.iter().enumerate() {
                let (tt, h) = sheet::shrink_to(lang.t(k), 2.5, TABLE_COLS[i] - 1.5);
                c.text([x + 0.8, row_y + 1.5], h, 0.0, &tt);
                x += TABLE_COLS[i];
                if i + 1 < heads.len() {
                    c.line([x, ty], [x, ty + th]);
                }
            }
            for (k, b) in chunk.iter().enumerate() {
                let i = ci * rows + k;
                row_y -= TABLE_ROW;
                if k + 1 < rows {
                    c.line([tx, row_y], [tx + col_w, row_y]);
                }
                let dir = match b.direction {
                    crate::view::BendDirection::Up => lang.t("up"),
                    crate::view::BendDirection::Down => lang.t("down"),
                };
                let cells = [
                    (i + 1).to_string(),
                    dir.to_string(),
                    text::deg(b.angle_deg),
                    text::mm(b.inside_radius),
                    text::mm(b.allowance),
                    step_of(&b.id).map_or("–".to_string(), |n| n.to_string()),
                ];
                let mut x = tx;
                for (j, tt) in cells.iter().enumerate() {
                    c.text([x + 0.8, row_y + 1.5], 2.5, 0.0, tt);
                    x += TABLE_COLS[j];
                }
            }
        }
    }

    // The outline, wide.
    c.width(WIDE);
    let pm = |pt: P2| [o[0] + pt[0] * s, o[1] + pt[1] * s];
    for lp in &f.loops {
        draw_loop(&mut c, lp, &pm, s);
    }
    // Mill openings, narrow: solid from the outer skin, dashed from the
    // inner one. They are not cut.
    c.width(NARROW);
    for m in &blank.mills {
        if m.inner {
            c.dash(&[3.0, 1.5], 0.0);
        }
        draw_loop(&mut c, &m.segs, &pm, s);
        if m.inner {
            c.solid();
        }
    }
    // Dimensions, callouts, bend lines, notes and tags, narrow.
    dims::draw(&p.layout, &f, &mut c, o);

    // The sections and their cutting lines.
    let ext = [
        -p.layout.margin[0],
        -p.layout.margin[1],
        blank.max[0] * s + p.layout.margin[2],
        blank.max[1] * s + p.layout.margin[3],
    ];
    let mut section_reports = Vec::new();
    let mut dimensions = Vec::new();
    let mut avoid: Vec<[f64; 4]> = p.layout.boxes.clone();
    for pl in &p.sections {
        let placed = section::draw_cut(&pl.profile, &mut c, o, s, ext, &avoid, &p.layout.lines);
        avoid.extend(placed);
        section::draw(&pl.plan, &mut c, pl.origin);
        let title = section::title(&pl.profile, lang, pl.plan.s, s);
        let cx = pl.origin[0] + (pl.plan.bbox[0] + pl.plan.bbox[2]) / 2.0;
        c.text_centred(cx, pl.origin[1] + pl.plan.bbox[3] + 2.0, 4.0, &title);
        let mut dims_r = Vec::new();
        for d in &pl.plan.dims {
            dims_r.push(DimReport {
                kind: d.kind.into(),
                axis: None,
                value: d.value,
                text: d.text.clone(),
                count: None,
                sources: d
                    .piece
                    .map(|i| vec![format!("piece:{i}")])
                    .unwrap_or_default(),
                section: Some(pl.profile.letter.to_string()),
            });
        }
        for a in &pl.plan.angles {
            dims_r.push(DimReport {
                kind: "angle".into(),
                axis: None,
                value: a.value,
                text: a.text.clone(),
                count: None,
                sources: vec![format!("bend:{}", a.nr)],
                section: Some(pl.profile.letter.to_string()),
            });
        }
        dimensions.extend(dims_r.iter().cloned());
        section_reports.push(SectionReport {
            letter: pl.profile.letter.to_string(),
            cut: pl.profile.cut,
            direction: pl.profile.c,
            bends: pl.profile.bends.clone(),
            pieces: pl
                .profile
                .pieces
                .iter()
                .enumerate()
                .map(|(i, pc)| match pc {
                    Piece::Flat { len } => PieceReport {
                        kind: "flat".into(),
                        length: Some(*len),
                        shown: pl
                            .plan
                            .breaks
                            .iter()
                            .find(|b| b.0 == i)
                            .map(|_| pl.plan.shown[i]),
                        bend: None,
                    },
                    Piece::Bend { nr, .. } => PieceReport {
                        kind: "bend".into(),
                        length: None,
                        shown: None,
                        bend: Some(*nr),
                    },
                })
                .collect(),
            scale: text::scale(pl.plan.s),
            scale_factor: pl.plan.s,
            origin: pl.origin,
            width: pl.plan.width,
            height: pl.plan.height,
            dimensions: dims_r,
        });
    }

    // The isometric pictorial, thin lines, titled.
    let mut iso_report = None;
    if let (Some((ss, io)), Some(iso)) = (p.iso, &p.iso_lines) {
        c.width(0.35);
        for pl in &iso.polylines {
            let simple = thin(
                pl.iter()
                    .map(|q| [io[0] + q[0] * ss, io[1] + q[1] * ss])
                    .collect(),
            );
            if simple.len() >= 2 {
                c.polyline(&simple, false);
            }
        }
        // A pictorial needs no name; only its scale when it differs.
        let title = if (ss - s).abs() > 1e-9 {
            text::scale(ss)
        } else {
            String::new()
        };
        let bbox = [
            io[0] + iso.bbox[0] * ss,
            io[1] + iso.bbox[1] * ss,
            io[0] + iso.bbox[2] * ss,
            io[1] + iso.bbox[3] * ss,
        ];
        // Over the picture's highest point, so a slanted picture keeps its
        // scale beside it, not over the empty corner of its box.
        let top = iso
            .polylines
            .iter()
            .flatten()
            .map(|q| [io[0] + q[0] * ss, io[1] + q[1] * ss])
            .max_by(|a, b| a[1].total_cmp(&b[1]))
            .map_or((bbox[0] + bbox[2]) / 2.0, |q| q[0]);
        let half = crate::pdf::font::width(&title, 4.0) / 2.0;
        let x = top.clamp(bbox[0] + half, (bbox[2] - half).max(bbox[0] + half));
        c.text_centred(x, bbox[3] + 2.0, 4.0, &title);
        iso_report = Some(IsoReport {
            scale: text::scale(ss),
            scale_factor: ss,
            origin: io,
            bbox,
        });
    }

    let (w, h) = paper.size();
    let label = format!("Pos {}", info.index);
    let page = doc.add_page(w, h, &[paper.form_name()], c, &label);
    if let Some(bom) = info.bom_page {
        doc.add_link(page, sheet::id_rect(paper), bom);
    }

    let mut chains = Vec::new();
    for ch in &p.layout.chains {
        let axis = if ch.n[1].abs() < 1e-9 {
            "x"
        } else if ch.n[0].abs() < 1e-9 {
            "y"
        } else {
            "oblique"
        };
        chains.push(ChainReport {
            kind: ch.kind.into(),
            axis: axis.into(),
            direction: ch.n,
            side: ch.side,
            stations: ch
                .stations
                .iter()
                .map(|st| StationReport {
                    t: st.t,
                    sources: st.sources.clone(),
                })
                .collect(),
            values: ch.texts.iter().map(|t| t.value).collect(),
            texts: ch.texts.iter().map(|t| t.text.clone()).collect(),
        });
    }
    for co in &p.layout.callouts {
        dimensions.push(DimReport {
            kind: co.kind.into(),
            axis: None,
            value: co.value,
            text: co.text.clone(),
            count: Some(co.count),
            sources: vec![],
            section: None,
        });
        // A pitch circle's angular spacing under its hole callout.
        if let Some(note) = &co.note {
            dimensions.push(DimReport {
                kind: "spacing".into(),
                axis: None,
                value: 360.0 / co.count as f64,
                text: note.clone(),
                count: Some(co.count),
                sources: vec![],
                section: None,
            });
        }
    }
    for pd in &p.layout.polars {
        if let Some(a) = &pd.angle {
            dimensions.push(DimReport {
                kind: "angle".into(),
                axis: None,
                value: (a.ray[1][1] - a.ray[0][1])
                    .atan2(a.ray[1][0] - a.ray[0][0])
                    .to_degrees(),
                text: a.text.clone(),
                count: None,
                sources: vec![],
                section: None,
            });
        }
    }
    Ok(SheetReport {
        index: info.index,
        label,
        title: info.title.to_string(),
        part_ids: info.part_ids.to_vec(),
        quantity: info.part_ids.len(),
        paper: paper.name().into(),
        scale: scale_text,
        scale_factor: s,
        origin: o,
        blank: blank.max,
        material: text::material(info.material, lang),
        thickness: t,
        dimensions,
        chains,
        bends: bend_reports,
        sections: section_reports,
        extents,
        isometric: iso_report,
        kind: "flat".into(),
        size: None,
        views: vec![],
        minor_bound: None,
        page: info.page,
        route: String::new(),
        mirror_of: info.mirror_of,
        weight: None,
        cut_length: None,
        area: None,
        holes: None,
    })
}

/// Thin a polyline on paper: points closer than 0,15 mm add nothing, nor
/// does a point within 0,05 mm of the line through its neighbours; a
/// polyline shorter than 0,3 mm is dropped.
pub(crate) fn thin(pts: Vec<P2>) -> Vec<P2> {
    let n = pts.len();
    let mut kept: Vec<P2> = Vec::with_capacity(n);
    for (i, q) in pts.iter().enumerate() {
        let keep = match kept.last() {
            Some(l) => (q[0] - l[0]).hypot(q[1] - l[1]) >= 0.15 || i + 1 == n,
            None => true,
        };
        if keep {
            kept.push(*q);
        }
    }
    let mut simple: Vec<P2> = Vec::with_capacity(kept.len());
    for (i, q) in kept.iter().enumerate() {
        if i == 0 || i + 1 == kept.len() {
            simple.push(*q);
            continue;
        }
        let a = *simple.last().unwrap();
        let b = kept[i + 1];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy).max(1e-9);
        let dev = ((q[0] - a[0]) * dy - (q[1] - a[1]) * dx).abs() / len;
        if dev >= 0.05 {
            simple.push(*q);
        }
    }
    let length: f64 = simple
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum();
    if simple.len() < 2 || length < 0.3 {
        return Vec::new();
    }
    simple
}

/// One closed loop as a single path, so corners join cleanly.
pub(crate) fn draw_loop(c: &mut Content, lp: &[Seg], pm: &impl Fn(P2) -> P2, s: f64) {
    let Some(first) = lp.first() else {
        return;
    };
    if let Seg::Circle { c: cc, r } = first {
        c.circle(pm(*cc), r * s);
        return;
    }
    // Enter the first segment at the end the second does not share, so
    // an arc at the start of the loop runs the loop's way.
    let (fa, fb) = super::features::ends(first);
    let start = match lp.get(1) {
        Some(second) if !matches!(second, Seg::Circle { .. }) => {
            let (sa, sb) = super::features::ends(second);
            let near = |p: P2, q: P2| (p[0] - q[0]).abs() + (p[1] - q[1]).abs();
            let fb_shared = near(fb, sa).min(near(fb, sb));
            let fa_shared = near(fa, sa).min(near(fa, sb));
            if fb_shared <= fa_shared {
                fa
            } else {
                fb
            }
        }
        _ => fa,
    };
    c.move_to(pm(start));
    let mut cur = start;
    for seg in lp {
        let (a, b) = super::features::ends(seg);
        // Loops run one way, but an arc is stored counter-clockwise: enter
        // it at whichever end we stand on.
        let forward = (a[0] - cur[0]).abs() + (a[1] - cur[1]).abs()
            <= (b[0] - cur[0]).abs() + (b[1] - cur[1]).abs();
        match *seg {
            Seg::Line { a, b } => {
                let next = if forward { b } else { a };
                c.line_to(pm(next));
                cur = next;
            }
            Seg::Arc {
                c: cc,
                r,
                start,
                end,
            } => {
                let pc = pm(cc);
                let sweep = (end - start).rem_euclid(360.0);
                let sweep = if sweep == 0.0 { 360.0 } else { sweep };
                if forward {
                    c.arc_sweep(pc, r * s, start, sweep);
                    cur = b;
                } else {
                    c.arc_sweep(pc, r * s, end, -sweep);
                    cur = a;
                }
            }
            Seg::Circle { .. } => {}
        }
    }
    c.close();
    c.stroke();
}
