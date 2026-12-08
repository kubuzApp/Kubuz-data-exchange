//! The assembly sheets: every part folded and placed as the view places
//! it, drawn as one isometric pictorial with item balloons (ISO 6433)
//! pointing at each position, and the parts list beside it above the
//! title block.
//!
//! A complex assembly gets a sheet per group (sub-assembly): the whole
//! picture with that group's parts in wide lines and the rest narrow and
//! grey for context, balloons for that group's positions only, and its
//! own part of the parts list. The overview sheet then names the groups
//! instead of the positions. Parts too small to point at on the picture
//! get a detail view (ISO 128-30): an enlarged circle of the picture
//! beside the parts list, with their balloons around it.

use serde::Serialize;

use super::balloons::{self, Side, Slot};
use super::iso::{Iso, Scene};
use super::lists::{self, Row, Table};
use super::section::P3;
use super::sheet::{self, Paper};
use super::text::{self, Lang};
use super::Meta;
use crate::dxf::blank::{Blank, P2};
use crate::pdf::Doc;
use crate::view::{Arrangement, Solid};

/// What a placed part is drawn from: its flat blank folded (a bent
/// sheet part), a flat plate's solid, or any other solid as it is (a
/// bar, a tube, a part the view already shows folded).
///
/// A flat view places a sheet part by its neutral plane; placed and
/// folded, the kernel puts the part's outer skin at its origin. The
/// blank's [`Blank::skin_offset`] bridges the two, so the plates and the
/// folded parts of a flat view sit where the folded view has them.
#[derive(Clone, Copy)]
pub enum Shape<'a> {
    Blank { blank: &'a Blank, thickness: f64 },
    Plate { solid: &'a Solid, blank: &'a Blank },
    Solid(&'a Solid),
}

/// A placed part: which row it belongs to and where the view puts it.
#[derive(Clone, Copy)]
pub struct Instance<'a> {
    pub row: usize,
    pub shape: Shape<'a>,
    pub matrix: [P3; 3],
    pub position: P3,
    /// The part's place in a cabinet's layout, from the view.
    pub tag: Option<Arrangement>,
    /// Glass: its edges are drawn, it hides nothing behind it.
    pub clear: bool,
}

impl Instance<'_> {
    /// The part's own point in the world.
    pub fn world(&self, q: P3) -> P3 {
        let (m, t) = (self.matrix, self.position);
        [
            m[0][0] * q[0] + m[0][1] * q[1] + m[0][2] * q[2] + t[0],
            m[1][0] * q[0] + m[1][1] * q[1] + m[1][2] * q[2] + t[1],
            m[2][0] * q[0] + m[2][1] * q[1] + m[2][2] * q[2] + t[2],
        ]
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BalloonReport {
    pub pos: usize,
    /// Balloon centre on the sheet, mm.
    pub at: [f64; 2],
    /// Where its leader ends on the part.
    pub anchor: [f64; 2],
}

/// A group named on the overview: the label, where its reference line
/// ends and where its leader ends on one of the group's parts.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalloutReport {
    pub group: String,
    pub text: String,
    pub at: [f64; 2],
    pub anchor: [f64; 2],
    /// The page (0-based) of the group's sheet.
    pub page: usize,
}

/// An enlarged circle of the picture: where it is on the main picture
/// (centre and radius on the sheet), where its copy is drawn and at what
/// scale, and the balloons around it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailReport {
    pub letter: String,
    pub scale: String,
    pub scale_factor: f64,
    /// The circle on the main picture, sheet mm.
    pub centre: [f64; 2],
    pub radius: f64,
    /// Where model `(0, 0)` of the picture plane sits in the detail.
    pub origin: [f64; 2],
    /// The detail's circle on the sheet.
    pub at: [f64; 2],
    pub at_radius: f64,
    pub balloons: Vec<BalloonReport>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssemblyReport {
    pub page: usize,
    pub paper: String,
    pub scale: String,
    pub scale_factor: f64,
    /// Where model `(0, 0)` of the picture plane sits on the sheet.
    pub origin: [f64; 2],
    pub bbox: [f64; 4],
    pub balloons: Vec<BalloonReport>,
    /// The group this sheet is about; none on the overview.
    pub group: Option<String>,
    pub callouts: Vec<CalloutReport>,
    pub detail: Option<DetailReport>,
}

const BALLOON_R: f64 = 4.0;
/// Clear ring between the picture and the balloons.
const RING: f64 = 11.0;
const SPACING: f64 = 9.5;
/// A part smaller than this on the sheet (mm, the larger side of its
/// picture) goes to the detail view.
const TINY: f64 = 4.0;
const LABEL_H: f64 = 3.5;
const LABEL_GAP: f64 = 7.5;

/// The scene of every instance, with the row each object of it belongs
/// to and its layout tag; `None` when nothing folds or places.
pub fn scene(instances: &[Instance]) -> Option<(Scene, Vec<usize>, Vec<Option<Arrangement>>)> {
    let mut sc = Scene::new();
    let mut owner_row = Vec::new();
    let mut tags = Vec::new();
    for inst in instances {
        let facets = sc.facet_count();
        let added = match inst.shape {
            Shape::Blank { blank, thickness } => {
                let world = |p: P3| inst.world(blank.to_solid_at(p, 0.0));
                sc.add_blank(blank, thickness, &world)
            }
            Shape::Plate { solid, blank } => {
                let o = blank.skin_offset();
                let world = |p: P3| inst.world([p[0] - o[0], p[1] - o[1], p[2] - o[2]]);
                sc.add_solid(solid, &world)
            }
            Shape::Solid(solid) => sc.add_solid(solid, &|p| inst.world(p)),
        };
        if inst.clear {
            sc.see_through(facets);
        }
        if added.is_some() {
            owner_row.push(inst.row);
            tags.push(inst.tag);
        }
    }
    if sc.objects() == 0 {
        return None;
    }
    Some((sc, owner_row, tags))
}

/// What one assembly sheet shows.
pub struct Page<'a> {
    pub caption: String,
    pub sub: String,
    /// The title block's description and the page label.
    pub description: String,
    pub label: String,
    /// The group drawn wide; the others narrow and grey. `None`: all wide.
    pub focus: Option<usize>,
    /// The rows (indices) that get a balloon.
    pub marked: Vec<usize>,
    /// Groups named on the picture instead: group index, text, its page.
    pub callouts: Vec<(usize, String, usize)>,
    /// The group of every row.
    pub row_group: &'a [usize],
    /// The group key, for the report.
    pub group_key: Option<String>,
    /// The approval drawing's notes instead of the workshop's (0.16.0).
    pub approval: bool,
    /// The floor the product stands on (z = 0): its footprint `[x0, y0,
    /// x1, y1]`, drawn dashed under the overview's pictorial.
    pub floor: Option<[f64; 4]>,
}

/// The pictorial's lines on the sheet: outlines wide, tangent edges thin
/// (ISO 128-2); lines `wide` says are context come narrow and grey.
pub fn draw_lines(
    c: &mut crate::pdf::Content,
    iso: &Iso,
    pm: &dyn Fn(P2) -> P2,
    wide: &dyn Fn(usize) -> bool,
    clip: Option<(P2, f64)>,
) {
    for pass in 0..3 {
        // Context first, then tangent edges, then outlines on top.
        match pass {
            0 => {
                c.width(0.13);
                c.stroke_gray(0.55);
            }
            1 => {
                c.width(0.18);
                c.stroke_gray(0.0);
            }
            _ => c.width(0.35),
        }
        for (k, pl) in iso.polylines.iter().enumerate() {
            let focus = wide(iso.owner[k]);
            let thin = iso.thin.get(k).copied().unwrap_or(false);
            let this = if !focus {
                0
            } else if thin {
                1
            } else {
                2
            };
            if this != pass {
                continue;
            }
            let pts: Vec<P2> = super::flat::thin(pl.iter().map(|q| pm(*q)).collect());
            match clip {
                None => {
                    if pts.len() >= 2 {
                        c.polyline(&pts, false);
                    }
                }
                Some((cc, r)) => {
                    for piece in clip_circle(&pts, cc, r) {
                        if piece.len() >= 2 {
                            c.polyline(&piece, false);
                        }
                    }
                }
            }
        }
    }
    c.stroke_gray(0.0);
}

/// The pieces of a polyline inside a circle.
/// A straight narrow line with a zigzag about every 60 mm of paper.
fn zigzag(c: &mut crate::pdf::Content, a: P2, b: P2) {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l = d[0].hypot(d[1]);
    if l < 1e-6 {
        return;
    }
    let (u, n) = ([d[0] / l, d[1] / l], [-d[1] / l, d[0] / l]);
    let at = |t: f64, h: f64| [a[0] + u[0] * t + n[0] * h, a[1] + u[1] * t + n[1] * h];
    let zs = ((l / 60.0).round() as usize).max(1);
    let mut pts = vec![a];
    for k in 0..zs {
        let t = l * (k as f64 + 0.5) / zs as f64;
        pts.extend([
            at(t - 1.5, 0.0),
            at(t - 0.75, 2.5),
            at(t + 0.75, -2.5),
            at(t + 1.5, 0.0),
        ]);
    }
    pts.push(b);
    c.polyline(&pts, false);
}

fn clip_circle(pts: &[P2], c: P2, r: f64) -> Vec<Vec<P2>> {
    let inside = |p: P2| (p[0] - c[0]).hypot(p[1] - c[1]) <= r;
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut cur: Vec<P2> = Vec::new();
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let f = [a[0] - c[0], a[1] - c[1]];
        let qa = d[0] * d[0] + d[1] * d[1];
        let qb = 2.0 * (f[0] * d[0] + f[1] * d[1]);
        let qc = f[0] * f[0] + f[1] * f[1] - r * r;
        let disc = qb * qb - 4.0 * qa * qc;
        let (t0, t1) = if qa < 1e-12 || disc <= 0.0 {
            if inside(a) {
                (0.0, 1.0)
            } else {
                (1.0, 0.0)
            }
        } else {
            let sq = disc.sqrt();
            (
                ((-qb - sq) / (2.0 * qa)).max(0.0),
                ((-qb + sq) / (2.0 * qa)).min(1.0),
            )
        };
        if t0 >= t1 {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let at = |t: f64| [a[0] + d[0] * t, a[1] + d[1] * t];
        if cur.is_empty() || t0 > 1e-9 {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur.push(at(t0));
        }
        cur.push(at(t1));
        if t1 < 1.0 - 1e-9 {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A balloon with its leader: from the rim toward the anchor, ending in
/// an arrowhead on the part's line (ISO 128-22).
fn balloon(c: &mut crate::pdf::Content, at: P2, anchor: P2, text: &str) {
    let (dx, dy) = (anchor[0] - at[0], anchor[1] - at[1]);
    let len = dx.hypot(dy).max(1e-9);
    let u = [dx / len, dy / len];
    let rim = [at[0] + u[0] * BALLOON_R, at[1] + u[1] * BALLOON_R];
    c.width(0.25);
    c.line(rim, anchor);
    super::dims::arrow(c, anchor, u);
    c.width(0.5);
    c.circle(at, BALLOON_R);
    c.text_centred(at[0], at[1] - 1.75, 3.5, text);
}

/// The sheet box of each row's largest instance on the picture.
fn row_sizes(iso: &Iso, owner_row: &[usize], pm: &dyn Fn(P2) -> P2, n_rows: usize) -> Vec<f64> {
    let mut boxes: std::collections::HashMap<usize, [f64; 4]> = std::collections::HashMap::new();
    for (k, pl) in iso.polylines.iter().enumerate() {
        let b = boxes
            .entry(iso.owner[k])
            .or_insert([f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
        for q in pl {
            let p = pm(*q);
            b[0] = b[0].min(p[0]);
            b[1] = b[1].min(p[1]);
            b[2] = b[2].max(p[0]);
            b[3] = b[3].max(p[1]);
        }
    }
    let mut size = vec![0.0f64; n_rows];
    for (obj, b) in boxes {
        if let Some(&row) = owner_row.get(obj) {
            size[row] = size[row].max((b[2] - b[0]).max(b[3] - b[1]));
        }
    }
    size
}

/// The part of `iso` inside `b`: each polyline cut at the box's edges.
fn crop(iso: &Iso, b: [f64; 4]) -> Iso {
    let inside = |q: P2| q[0] >= b[0] && q[0] <= b[2] && q[1] >= b[1] && q[1] <= b[3];
    // The part of segment p..q inside the box (Liang-Barsky).
    let clip = |p: P2, q: P2| -> Option<(P2, P2)> {
        let d = [q[0] - p[0], q[1] - p[1]];
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for (pk, qk) in [
            (-d[0], p[0] - b[0]),
            (d[0], b[2] - p[0]),
            (-d[1], p[1] - b[1]),
            (d[1], b[3] - p[1]),
        ] {
            if pk.abs() < 1e-12 {
                if qk < 0.0 {
                    return None;
                }
            } else {
                let r = qk / pk;
                if pk < 0.0 {
                    t0 = t0.max(r);
                } else {
                    t1 = t1.min(r);
                }
            }
        }
        (t0 <= t1).then(|| {
            (
                [p[0] + d[0] * t0, p[1] + d[1] * t0],
                [p[0] + d[0] * t1, p[1] + d[1] * t1],
            )
        })
    };
    let mut out = Iso {
        polylines: Vec::new(),
        owner: Vec::new(),
        thin: Vec::new(),
        bbox: b,
        hidden: iso
            .hidden
            .iter()
            .filter(|(_, c)| c[0] >= b[0] && c[0] <= b[2] && c[1] >= b[1] && c[1] <= b[3])
            .copied()
            .collect(),
        boxes: iso.boxes.clone(),
    };
    for (k, pl) in iso.polylines.iter().enumerate() {
        let mut cur: Vec<P2> = Vec::new();
        let mut flush = |cur: &mut Vec<P2>| {
            if cur.len() > 1 {
                out.polylines.push(std::mem::take(cur));
                out.owner.push(iso.owner[k]);
                out.thin.push(iso.thin.get(k).copied().unwrap_or(false));
            }
            cur.clear();
        };
        for w in pl.windows(2) {
            match clip(w[0], w[1]) {
                Some((a, e)) => {
                    if cur
                        .last()
                        .is_none_or(|l| (l[0] - a[0]).hypot(l[1] - a[1]) > 1e-9)
                    {
                        flush(&mut cur);
                        cur.push(a);
                    }
                    cur.push(e);
                    if !inside(w[1]) {
                        flush(&mut cur);
                    }
                }
                None => flush(&mut cur),
            }
        }
        flush(&mut cur);
    }
    out
}

/// Draw assembly sheet `pg` into reserved page `page` (A3), with the
/// parts list rows `bom_range` of `bom` beside it. Returns the report.
#[allow(clippy::too_many_arguments)]
pub fn sheet(
    doc: &mut Doc,
    page: usize,
    pages: usize,
    meta: &Meta,
    lang: Lang,
    rows: &[Row],
    iso: &Iso,
    owner_row: &[usize],
    bom: Option<(&Table, std::ops::Range<usize>)>,
    pg: &Page,
) -> AssemblyReport {
    let paper = Paper::A3;
    let notes: Vec<&str> = if pg.approval {
        vec![lang.t("approval_note"), lang.t("approval_balloon_note")]
    } else {
        vec![lang.t("balloon_note"), lang.t("order_note")]
    };
    let (mut c, area) = lists::begin(paper, lang, &notes);
    // The parts list in the top right corner, against the frame; without
    // one the picture takes the sheet's width.
    let [_, _, fx1, fy1] = paper.frame();
    let has_bom = bom.is_some();
    let (bx, bom_bottom) = match bom {
        Some((bom, range)) => {
            let bx = fx1 - bom.width();
            (bx, bom.draw(&mut c, doc, page, bx, fy1, range))
        }
        None => (area[2] + 6.0, area[1]),
    };
    let row_group = |obj: usize| owner_row.get(obj).map(|&r| pg.row_group[r]);
    // A group that takes a small corner of the whole: the picture closes
    // in on it, with a margin of the rest around it as context.
    let cropped = pg.focus.and_then(|g| {
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        // The group whole, its hidden stretches too.
        for (o, q) in iso.boxes.iter().enumerate() {
            if row_group(o) != Some(g) || q[2] <= q[0] {
                continue;
            }
            b = [
                b[0].min(q[0]),
                b[1].min(q[1]),
                b[2].max(q[2]),
                b[3].max(q[3]),
            ];
        }
        let area = |b: [f64; 4]| (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
        if !b[0].is_finite() {
            return None;
        }
        let m = 0.25 * (b[2] - b[0]).max(b[3] - b[1]);
        let b = [
            (b[0] - m).max(iso.bbox[0]),
            (b[1] - m).max(iso.bbox[1]),
            (b[2] + m).min(iso.bbox[2]),
            (b[3] + m).min(iso.bbox[3]),
        ];
        (area(b) < 0.4 * area(iso.bbox)).then(|| crop(iso, b))
    });
    let whole = iso.bbox;
    let iso = cropped.as_ref().unwrap_or(iso);
    let wide = |obj: usize| match pg.focus {
        None => true,
        Some(g) => row_group(obj) == Some(g),
    };

    // Callout labels need their width beside the picture.
    let label_w = pg
        .callouts
        .iter()
        .map(|(_, t, _)| crate::pdf::font::width(t, LABEL_H) + 2.0)
        .fold(0.0, f64::max);
    let mx = if pg.callouts.is_empty() {
        RING + BALLOON_R
    } else {
        RING + label_w
    };
    let my = if pg.callouts.is_empty() {
        RING + BALLOON_R
    } else {
        2.0
    };
    // The picture area left of the parts list.
    let (mw, mh) = (iso.bbox[2] - iso.bbox[0], iso.bbox[3] - iso.bbox[1]);
    let fit = |b: [f64; 4]| {
        sheet::OVERVIEW_SCALES
            .iter()
            .copied()
            .find(|s| mw * s <= b[2] - b[0] && mh * s <= b[3] - b[1])
            .unwrap_or(0.01)
    };
    // Left of the parts list, or under it across the sheet's width when a
    // short list leaves that the bigger room (then no detail view).
    let left = [area[0] + mx, area[1] + my, bx - 6.0 - mx, area[3] - my];
    let under = [
        area[0] + mx,
        area[1] + my,
        area[2] - mx,
        bom_bottom - 6.0 - my,
    ];
    // A tall picture may run down left of the title block.
    let column = lists::pocket(paper, &notes).map(|p| {
        [
            area[0] + mx,
            p[1] + my,
            p[2].min(bx - 6.0) - mx,
            area[3] - my,
        ]
    });
    let below = has_bom && fit(under) > fit(left) * 1.001;
    let tall =
        column.filter(|c| fit(*c) > fit(left).max(if below { fit(under) } else { 0.0 }) * 1.001);
    let below = below && tall.is_none();
    let [px0, py0, px1, py1] = match tall {
        Some(c) => c,
        None if below => under,
        None => left,
    };
    let bx = if below { area[2] + 4.0 } else { bx };
    let s = fit([px0, py0, px1, py1]);
    let scale_text = text::scale(s);
    let origin = [
        (px0 + px1) / 2.0 - (iso.bbox[0] + iso.bbox[2]) / 2.0 * s,
        (py0 + py1) / 2.0 - (iso.bbox[1] + iso.bbox[3]) / 2.0 * s,
    ];
    let pm = |q: P2| [origin[0] + q[0] * s, origin[1] + q[1] * s];
    let bbox = [
        origin[0] + iso.bbox[0] * s,
        origin[1] + iso.bbox[1] * s,
        origin[0] + iso.bbox[2] * s,
        origin[1] + iso.bbox[3] * s,
    ];
    draw_lines(&mut c, iso, &pm, &wide, None);
    if let (Some(f), None) = (pg.floor, &cropped) {
        floor_lines(&mut c, f, iso.bbox, &pm);
    }
    // A picture closed in on a group ends where it cuts the rest: a
    // narrow zigzag line along each cut edge (ISO 128-2 type 01.1).
    if cropped.is_some() {
        let b = iso.bbox;
        let corners = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]];
        let cut = [
            b[1] > whole[1] + 1e-6,
            b[2] < whole[2] - 1e-6,
            b[3] < whole[3] - 1e-6,
            b[0] > whole[0] + 1e-6,
        ];
        c.width(super::dims::NARROW);
        for (k, cut) in cut.into_iter().enumerate() {
            if cut {
                zigzag(&mut c, pm(corners[k]), pm(corners[(k + 1) % 4]));
            }
        }
    }

    // Which marked rows are too small to point at: they go to a detail
    // view when there is room for one beside the parts list.
    let size = row_sizes(iso, owner_row, &pm, rows.len());
    // A part only glimpsed between others (a strip behind a frame) is
    // pointed at where it shows; only a part small as a whole is enlarged.
    let mut whole = vec![0.0f64; rows.len()];
    for (o, b) in iso.boxes.iter().enumerate() {
        if let Some(&r) = owner_row.get(o) {
            whole[r] = whole[r].max((b[2] - b[0]).max(b[3] - b[1]) * s);
        }
    }
    let tiny: Vec<usize> = pg
        .marked
        .iter()
        .copied()
        .filter(|&r| size[r] > 0.0 && size[r] < TINY && whole[r] < 4.0 * TINY)
        .collect();
    let free = [bx, area[1], area[2], bom_bottom - 8.0];
    let detail_d = (free[2] - free[0]).min(free[3] - free[1]) - 2.0 * (RING + BALLOON_R) - 8.0;
    let detail_on = !tiny.is_empty() && detail_d >= 40.0;
    let mut on_main: Vec<usize> = pg
        .marked
        .iter()
        .copied()
        .filter(|r| !detail_on || !tiny.contains(r))
        .collect();

    // The detail circle on the main picture: around the spot where most
    // of the small parts sit together. The balloons keep clear of it.
    let marked_key =
        |obj: usize, set: &[usize]| owner_row.get(obj).copied().filter(|r| set.contains(r));
    let mut best: Option<(usize, P2)> = None;
    let mut in_detail = std::collections::HashSet::new();
    let mut rm = 0.0;
    if detail_on {
        // Candidate centres: every small part's anchor, by instance.
        let tiny_anchor = balloons::anchors(iso, &|o| marked_key(o, &tiny), &pm, bbox);
        // Model radius around a centre on the picture plane: enough for a
        // few of the small parts, at least a hand's width.
        let biggest = tiny.iter().map(|&r| size[r]).fold(0.0, f64::max) / s;
        rm = (biggest * 4.0).clamp(30.0, 150.0);
        let inv = |p: P2| [(p[0] - origin[0]) / s, (p[1] - origin[1]) / s];
        // Pick the centre that holds the most different small parts.
        for (_, a) in &tiny_anchor {
            let cm = inv(*a);
            let mut held = std::collections::HashSet::new();
            for (k, pl) in iso.polylines.iter().enumerate() {
                let Some(&row) = owner_row.get(iso.owner[k]) else {
                    continue;
                };
                if !tiny.contains(&row) {
                    continue;
                }
                if pl
                    .iter()
                    .any(|q| (q[0] - cm[0]).hypot(q[1] - cm[1]) < rm * 0.7)
                {
                    held.insert(row);
                }
            }
            if best.as_ref().is_none_or(|(n, _)| held.len() > *n) {
                best = Some((held.len(), cm));
                in_detail = held;
            }
        }
        // Small parts the detail will not hold are ballooned on the main
        // picture with the rest, so their marks are spaced as one.
        on_main.extend(tiny.iter().copied().filter(|r| !in_detail.contains(r)));
        on_main.sort_unstable();
    }
    let mut ring_box = bbox;
    if let Some((_, cm)) = best {
        let (centre, radius) = (pm(cm), rm * s);
        ring_box = [
            bbox[0].min(centre[0] - radius),
            bbox[1].min(centre[1] - radius),
            bbox[2].max(centre[0] + radius),
            bbox[3].max(centre[1] + radius),
        ];
    }

    // The balloons on the main picture.
    let room = match tall {
        Some(c) => [area[0], c[1] - my, c[2] + mx, area[3]],
        None if below => [area[0], area[1], area[2], bom_bottom - 4.0],
        None => [area[0], area[1], bx - 4.0, area[3]],
    };
    let mut balloons_out = Vec::new();
    let anchors = balloons::anchors(iso, &|o| marked_key(o, &on_main), &pm, bbox);
    let slots = balloons::place(
        &anchors,
        ring_box,
        room,
        RING,
        SPACING,
        &Side::ALL,
        BALLOON_R,
    );
    for sl in &slots {
        let pos = rows[sl.key].pos;
        balloon(&mut c, sl.at, sl.anchor, &pos.to_string());
        balloons_out.push(BalloonReport {
            pos,
            at: sl.at,
            anchor: sl.anchor,
        });
    }

    // Group callouts: a label on a reference line, its leader to one of
    // the group's parts.
    let mut callouts_out = Vec::new();
    if !pg.callouts.is_empty() {
        let groups: Vec<usize> = pg.callouts.iter().map(|(g, _, _)| *g).collect();
        let key = |obj: usize| row_group(obj).filter(|g| groups.contains(g));
        let anchors = balloons::anchors(iso, &key, &pm, bbox);
        let slots: Vec<Slot> = balloons::place(
            &anchors,
            bbox,
            room,
            RING,
            LABEL_GAP,
            &[Side::Left, Side::Right],
            1.0,
        );
        c.width(0.25);
        for sl in &slots {
            let Some((_, text, gpage)) = pg.callouts.iter().find(|(g, _, _)| *g == sl.key) else {
                continue;
            };
            let w = crate::pdf::font::width(text, LABEL_H);
            let (x0, x1) = match sl.side {
                Side::Left => (sl.at[0] - w - 1.0, sl.at[0]),
                _ => (sl.at[0], sl.at[0] + w + 1.0),
            };
            c.line([x0, sl.at[1]], [x1, sl.at[1]]);
            c.text([x0 + 0.5, sl.at[1] + 0.8], LABEL_H, 0.0, text);
            let (dx, dy) = (sl.anchor[0] - sl.at[0], sl.anchor[1] - sl.at[1]);
            let len = dx.hypot(dy).max(1e-9);
            c.line(sl.at, sl.anchor);
            super::dims::arrow(&mut c, sl.anchor, [dx / len, dy / len]);
            doc.add_link(
                page,
                [x0, sl.at[1] - 0.5, x1, sl.at[1] + LABEL_H + 1.0],
                *gpage,
            );
            callouts_out.push(CalloutReport {
                group: sl.key.to_string(),
                text: text.clone(),
                at: sl.at,
                anchor: sl.anchor,
                page: *gpage,
            });
        }
    }

    // The detail view: the circle around the spot where most of the
    // small parts sit together, enlarged beside the parts list.
    let mut detail = None;
    if detail_on {
        if let Some((_, cm)) = best {
            let ds = super::flat::SCALES
                .iter()
                .copied()
                .find(|x| 2.0 * rm * x <= detail_d)
                .unwrap_or(s);
            let ar = rm * ds;
            let at = [(free[0] + free[2]) / 2.0, (free[1] + free[3]) / 2.0 + 2.0];
            let dorigin = [at[0] - cm[0] * ds, at[1] - cm[1] * ds];
            let dm = |q: P2| [dorigin[0] + q[0] * ds, dorigin[1] + q[1] * ds];
            draw_lines(&mut c, iso, &dm, &wide, Some((at, ar)));
            c.width(0.25);
            c.circle(at, ar);
            // The circle on the main picture, with its letter.
            let centre = pm(cm);
            let radius = rm * s;
            c.width(0.25);
            c.circle(centre, radius);
            let letter = "A".to_string();
            let lp = letter_spot(
                iso,
                &pm,
                centre,
                radius,
                crate::pdf::font::width(&letter, 5.0),
                5.0,
            );
            c.text(lp, 5.0, 0.0, &letter);
            let caption = format!("{} {} ({})", lang.t("detail_view"), letter, text::scale(ds));
            c.text_centred(at[0], at[1] + ar + RING + BALLOON_R + 1.5, 3.5, &caption);
            // Balloons around the detail for the small parts it shows.
            let dbox = [at[0] - ar, at[1] - ar, at[0] + ar, at[1] + ar];
            let inside = |p: P2| (p[0] - at[0]).hypot(p[1] - at[1]) < ar - 0.5;
            let held: Vec<usize> = tiny
                .iter()
                .copied()
                .filter(|r| !on_main.contains(r))
                .collect();
            let key = |obj: usize| marked_key(obj, &held);
            let anchors = balloons::anchors_where(iso, &key, &dm, dbox, &|p| inside(p));
            let slots = balloons::place(&anchors, dbox, free, RING, SPACING, &Side::ALL, BALLOON_R);
            let mut dballoons = Vec::new();
            for sl in &slots {
                let pos = rows[sl.key].pos;
                balloon(&mut c, sl.at, sl.anchor, &pos.to_string());
                dballoons.push(BalloonReport {
                    pos,
                    at: sl.at,
                    anchor: sl.anchor,
                });
            }
            // Small parts the detail does not show still get a balloon on
            // the main picture.
            let shown: Vec<usize> = slots.iter().map(|sl| sl.key).collect();
            let left: Vec<usize> = held
                .iter()
                .copied()
                .filter(|r| !shown.contains(r))
                .collect();
            if !left.is_empty() {
                let mut all = on_main.clone();
                all.extend(&left);
                let anchors = balloons::anchors(iso, &|o| marked_key(o, &all), &pm, bbox);
                let extra: Vec<(usize, P2)> = anchors
                    .into_iter()
                    .filter(|(k, _)| left.contains(k))
                    .collect();
                let taken: Vec<P2> = balloons_out.iter().map(|b| b.at).collect();
                let slots = balloons::place(
                    &extra,
                    bbox,
                    room,
                    RING + 2.0 * BALLOON_R + 2.0,
                    SPACING,
                    &Side::ALL,
                    BALLOON_R,
                );
                for sl in &slots {
                    if taken
                        .iter()
                        .any(|t| (t[0] - sl.at[0]).hypot(t[1] - sl.at[1]) < SPACING)
                    {
                        continue;
                    }
                    let pos = rows[sl.key].pos;
                    balloon(&mut c, sl.at, sl.anchor, &pos.to_string());
                    balloons_out.push(BalloonReport {
                        pos,
                        at: sl.at,
                        anchor: sl.anchor,
                    });
                }
            }
            detail = Some(DetailReport {
                letter,
                scale: text::scale(ds),
                scale_factor: ds,
                centre,
                radius,
                origin: dorigin,
                at,
                at_radius: ar,
                balloons: dballoons,
            });
        }
    }

    lists::finish(
        doc,
        page,
        paper,
        lang,
        meta,
        c,
        &pg.description,
        &scale_text,
        pages,
        &pg.label,
    );
    AssemblyReport {
        page,
        paper: paper.name().into(),
        scale: scale_text,
        scale_factor: s,
        origin,
        bbox,
        balloons: balloons_out,
        group: pg.group_key.clone(),
        callouts: callouts_out,
        detail,
    }
}

/// Where a detail circle's letter goes: just outside the circle, on the
/// side where the fewest of the picture's lines cross it. Returns the
/// text's start (lower left).
fn letter_spot(iso: &Iso, pm: &dyn Fn(P2) -> P2, centre: P2, radius: f64, w: f64, h: f64) -> P2 {
    let hits = |b: [f64; 4]| {
        let inside = |p: P2| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3];
        iso.polylines
            .iter()
            .flat_map(|pl| pl.windows(2))
            .filter(|seg| {
                let (a, q) = (pm(seg[0]), pm(seg[1]));
                (0..=8).any(|i| {
                    let t = i as f64 / 8.0;
                    inside([a[0] + (q[0] - a[0]) * t, a[1] + (q[1] - a[1]) * t])
                })
            })
            .count()
    };
    let mut best = (usize::MAX, [centre[0] + radius, centre[1] + radius]);
    for k in 0..8 {
        let ang = std::f64::consts::FRAC_PI_4 * (k as f64 + 0.5);
        let (dx, dy) = (ang.cos(), ang.sin());
        let p = [
            centre[0] + dx * (radius + 1.0),
            centre[1] + dy * (radius + 1.0),
        ];
        // The box's corner nearest the circle at p.
        let x0 = if dx >= 0.0 { p[0] } else { p[0] - w };
        let y0 = if dy >= 0.0 { p[1] } else { p[1] - h };
        let n = hits([x0 - 0.5, y0 - 0.5, x0 + w + 0.5, y0 + h + 0.5]);
        if n < best.0 {
            best = (n, [x0, y0]);
        }
    }
    best.1
}

/// The parts list on an A4 page of its own (when there is no picture).
pub fn bom_only(
    doc: &mut Doc,
    first_page: usize,
    pages: usize,
    meta: &Meta,
    lang: Lang,
    bom: &Table,
) -> usize {
    lists::table_pages(
        doc,
        first_page,
        pages,
        meta,
        lang,
        bom,
        lang.t("bom_title"),
        &[lang.t("balloon_note"), lang.t("order_note")],
    )
}

/// The floor under a pictorial (rule L04): the footprint at z = 0, a
/// little wider than the product, dashed and kept inside the picture.
fn floor_lines(c: &mut crate::pdf::Content, f: [f64; 4], bbox: [f64; 4], pm: &dyn Fn(P2) -> P2) {
    let m = 0.08 * (f[2] - f[0]).max(f[3] - f[1]);
    let (x0, y0, x1, y1) = (f[0] - m, f[1] - m, f[2] + m, f[3] + m);
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let p = |q: [f64; 2]| super::iso::project([q[0], q[1], 0.0]).0;
    let pad = 0.03 * (bbox[2] - bbox[0]).max(bbox[3] - bbox[1]);
    let b = [bbox[0] - pad, bbox[1] - pad, bbox[2] + pad, bbox[3] + pad];
    c.save();
    c.width(0.18);
    c.dash(&[4.0, 1.5], 0.0);
    for k in 0..4 {
        let (a, e) = (p(corners[k]), p(corners[(k + 1) % 4]));
        if let Some((a, e)) = clip_box(a, e, b) {
            c.line(pm(a), pm(e));
        }
    }
    c.restore();
}

/// The part of segment `a`-`e` inside box `b` (Liang-Barsky).
fn clip_box(a: P2, e: P2, b: [f64; 4]) -> Option<(P2, P2)> {
    let d = [e[0] - a[0], e[1] - a[1]];
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (q, r) in [
        (-d[0], a[0] - b[0]),
        (d[0], b[2] - a[0]),
        (-d[1], a[1] - b[1]),
        (d[1], b[3] - a[1]),
    ] {
        if q.abs() < 1e-12 {
            if r < 0.0 {
                return None;
            }
        } else {
            let t = r / q;
            if q < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    (t0 < t1).then(|| {
        (
            [a[0] + d[0] * t0, a[1] + d[1] * t0],
            [a[0] + d[0] * t1, a[1] + d[1] * t1],
        )
    })
}
