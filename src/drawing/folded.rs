//! One sheet per folded sheet-metal part: first-angle principal views
//! chosen from the bends (ISO 128-30), an isometric in the free corner,
//! running dimensions to the outside of the part, hole and radius
//! callouts, bend angles as the deviation from flat, numbered bends and
//! a bend table.
//!
//! The front view looks at the outer skin of the largest flange, its
//! long side horizontal. A side view is added where a bend's axis points
//! at the viewer (so the bend's angle and the flange's length are true),
//! or where a hole faces only that viewer. Each coordinate is dimensioned
//! once across the views; the sheet thickness is written, not drawn as a
//! dimension.

use std::collections::HashMap;

use serde::Serialize;

use super::features::{Features, Ordinate, SAME};
use super::flat::{BendReport, DimReport, SheetInfo, SheetReport};
use super::project::{
    add, coincident_circles, dot, norm, project, sample_edge, scale as mul, topology, Basis,
    Projection, Topology,
};
use super::running::{self as dims, arrow, sample, sample_line, Layout, H, NARROW, WIDE};
use super::sheet::{self, Paper};
use super::text::{self, Lang};
use super::Meta;
use crate::dxf::blank::{Seg, P2};
use crate::pdf::{font, Content, Doc};
use crate::step::writer::{cross, sub, unit};
use crate::view::{Solid, Surface, P3};

const SCALES: [f64; 19] = super::sheet::PART_SCALES;
const TABLE_ROW: f64 = 5.0;
const TABLE_COLS: [f64; 4] = [8.0, 14.0, 14.0, 12.0];
/// Space between neighbouring views beyond their dimensions.
const GAP: f64 = 8.0;
/// Radius of an angle dimension's arc on paper.
const ANGLE_R: f64 = 10.0;
const TAG_R: f64 = 2.5;
/// View arrow (ISO 128-30): its length and the letter's height.
const ARROW_L: f64 = 10.0;
const ARROW_H: f64 = 5.0;
const MINOR_MIN: f64 = 6.0;
const MINOR_MAX: f64 = 25.0;
const ISO_TITLE_H: f64 = 6.0;

/// A planar zone of the sheet, seen on its outer skin.
#[derive(Clone, Debug)]
pub struct Flange {
    pub zone: String,
    pub face: usize,
    /// Outward unit normal of the outer skin.
    pub n: P3,
    pub origin: P3,
    pub area: f64,
    pub centre: P3,
    /// Direction of the longest straight edge of the outer skin.
    pub long_edge: Option<P3>,
}

/// A bend zone between two flanges.
#[derive(Clone, Debug)]
pub struct Bend {
    pub zone: String,
    pub axis: P3,
    pub origin: P3,
    pub r_outer: f64,
    pub r_inner: f64,
    /// Flange indices, parent (nearer the base) first once the tree is
    /// built.
    pub flanges: [usize; 2],
    pub angle_deg: f64,
    /// Folds toward the outer skin's normal.
    pub up: bool,
    pub nr: usize,
}

pub struct Analysis {
    pub flanges: Vec<Flange>,
    pub bends: Vec<Bend>,
    pub base: usize,
    pub thickness: f64,
    /// Axes of the rolled zones (cylindrical outer skin without flanges).
    pub rolls: Vec<(P3, P3)>,
    /// The wall of a hollow section (a tube): its corners are part of
    /// the section, not bends somebody makes. With the section's axis.
    pub wall: Option<(f64, P3)>,
}

/// Whether the solid is a folded (or rolled) sheet rather than a flat
/// blank: its outer skin is not one plane.
pub fn is_folded(solid: &Solid) -> bool {
    let mut normal: Option<P3> = None;
    for f in &solid.faces {
        if f.role != "outerSkin" {
            continue;
        }
        match solid.surfaces.get(f.surface) {
            Some(Surface::Plane { normal: n, .. }) => {
                let n = unit(*n);
                match normal {
                    None => normal = Some(n),
                    Some(m) => {
                        if dot(m, n) < 0.9999 {
                            return true;
                        }
                    }
                }
            }
            _ => return true,
        }
    }
    false
}

fn face_area_and_centre(solid: &Solid, fi: usize, n: P3) -> (f64, P3, Option<P3>) {
    let f = &solid.faces[fi];
    let e1 = crate::step::writer::any_perp(n);
    let e2 = cross(n, e1);
    let mut area = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut long: Option<(f64, P3)> = None;
    for (li, lp) in f.loops.iter().enumerate() {
        let mut pts: Vec<P2> = Vec::new();
        for le in lp {
            if le.edge >= solid.edges.len() {
                continue;
            }
            let s = sample_edge(solid, le.edge, 2.0);
            let e = solid.edges[le.edge];
            if li == 0 && matches!(solid.curves.get(e.curve), Some(crate::view::Curve::Line)) {
                let d = sub(solid.vertices[e.end], solid.vertices[e.start]);
                let l = norm(d);
                if l > 1e-9 && long.map(|(ll, _)| l > ll).unwrap_or(true) {
                    long = Some((l, unit(d)));
                }
            }
            let n = s.pts.len();
            let order: Vec<usize> = if le.forward {
                (0..n - 1).collect()
            } else {
                (1..n).rev().collect()
            };
            for i in order {
                pts.push([dot(s.pts[i], e1), dot(s.pts[i], e2)]);
            }
        }
        let m = pts.len();
        let mut a = 0.0;
        let mut sx = 0.0;
        let mut sy = 0.0;
        for i in 0..m {
            let (p, q) = (pts[i], pts[(i + 1) % m]);
            let w = p[0] * q[1] - q[0] * p[1];
            a += w;
            sx += (p[0] + q[0]) * w;
            sy += (p[1] + q[1]) * w;
        }
        let a = a / 2.0;
        if a.abs() > 1e-9 {
            // Holes come with the opposite sign and subtract themselves.
            area += a.abs() * if li == 0 { 1.0 } else { -1.0 };
            let sign = if li == 0 { 1.0 } else { -1.0 };
            cx += sign * sx / 6.0 * a.signum();
            cy += sign * sy / 6.0 * a.signum();
        }
    }
    let area = area.max(1e-9);
    let c2 = [cx / area, cy / area];
    let along = dot(
        *solid.faces[fi]
            .loops
            .first()
            .and_then(|lp| lp.first())
            .and_then(|le| solid.edges.get(le.edge))
            .and_then(|e| solid.vertices.get(e.start))
            .unwrap_or(&[0.0; 3]),
        n,
    );
    let centre = add(add(mul(e1, c2[0]), mul(e2, c2[1])), mul(n, along));
    (area, centre, long.map(|l| l.1))
}

/// Read the zones of a folded sheet.
pub fn analyse(solid: &Solid, topo: &Topology, thickness: f64) -> Result<Analysis, String> {
    let mut flanges: Vec<Flange> = Vec::new();
    let mut by_face: HashMap<usize, usize> = HashMap::new();
    for (fi, f) in solid.faces.iter().enumerate() {
        if f.role != "outerSkin" {
            continue;
        }
        if let Some(Surface::Plane { origin, normal }) = solid.surfaces.get(f.surface) {
            let n = unit(*normal);
            let n = if f.same_sense { n } else { mul(n, -1.0) };
            let (area, centre, long_edge) = face_area_and_centre(solid, fi, n);
            by_face.insert(fi, flanges.len());
            flanges.push(Flange {
                zone: f.zone_id.clone(),
                face: fi,
                n,
                origin: *origin,
                area,
                centre,
                long_edge,
            });
        }
    }
    let mut bends: Vec<Bend> = Vec::new();
    let mut rolls = Vec::new();
    // Every cylindrical outer-skin face: axis, radius, zone.
    let mut corners: Vec<(P3, f64, String)> = Vec::new();
    for f in &solid.faces {
        if f.role != "outerSkin" {
            continue;
        }
        let (origin, axis, radius) = match solid.surfaces.get(f.surface) {
            Some(Surface::Cylinder {
                origin,
                axis,
                radius,
            }) => (origin, axis, radius),
            // A cone or a torus is drawn like a roll: seen along its axis.
            Some(
                Surface::Cone { origin, axis, .. }
                | Surface::Torus {
                    center: origin,
                    axis,
                    ..
                },
            ) => {
                if !rolls.iter().any(|r: &(P3, P3)| r.0 == *origin) {
                    rolls.push((*origin, unit(*axis)));
                }
                continue;
            }
            _ => continue,
        };
        let axis = unit(*axis);
        corners.push((axis, *radius, f.zone_id.clone()));
        // The flanges this zone runs into, through the edges it shares
        // with planar outer-skin faces.
        // The two flanges it shares the most edge length with.
        let mut shared: Vec<(usize, f64)> = Vec::new();
        for le in f.loops.iter().flatten() {
            for &other in topo
                .faces_of_edge
                .get(le.edge)
                .map(|v| v.as_slice())
                .unwrap_or(&[])
            {
                if let Some(&fl) = by_face.get(&other) {
                    let l = topo.chord.get(le.edge).copied().unwrap_or(0.0);
                    match shared.iter_mut().find(|(k, _)| *k == fl) {
                        Some(e) => e.1 += l,
                        None => shared.push((fl, l)),
                    }
                }
            }
        }
        shared.sort_by(|p, q| q.1.total_cmp(&p.1));
        let touching: Vec<usize> = shared.iter().take(2).map(|(k, _)| *k).collect();
        if bends.iter().any(|b: &Bend| b.zone == f.zone_id) {
            continue;
        }
        // The inner skin of the same zone gives the other radius.
        let r_other = solid
            .faces
            .iter()
            .find(|g| g.role == "innerSkin" && g.zone_id == f.zone_id)
            .and_then(|g| match solid.surfaces.get(g.surface) {
                Some(Surface::Cylinder { radius, .. }) => Some(*radius),
                _ => None,
            })
            .unwrap_or(*radius + thickness);
        if touching.len() != 2 {
            rolls.push((*origin, axis));
            continue;
        }
        let (a, b) = (&flanges[touching[0]], &flanges[touching[1]]);
        let angle_deg = dot(a.n, b.n).clamp(-1.0, 1.0).acos().to_degrees();
        bends.push(Bend {
            zone: f.zone_id.clone(),
            axis,
            origin: *origin,
            r_outer: *radius,
            r_inner: r_other,
            flanges: [touching[0], touching[1]],
            angle_deg,
            up: *radius < r_other,
            nr: 0,
        });
    }
    if flanges.is_empty() && rolls.is_empty() {
        return Err("no outer skin: not a sheet".into());
    }
    // A hollow section: the outer skin is one zone that closes on itself,
    // flats joined by corners along one axis. The view names no bends for
    // it (nobody folds a tube), and its wall is the corners' difference.
    let wall = hollow_wall(solid, &flanges, &corners).or_else(|| round_wall(solid, &flanges));
    if wall.is_some() {
        bends.clear();
    }
    // The base: the largest flange. Orient the bends from it.
    let base = (0..flanges.len())
        .max_by(|a, b| flanges[*a].area.total_cmp(&flanges[*b].area))
        .unwrap_or(0);
    let mut seen = vec![false; flanges.len()];
    if !flanges.is_empty() {
        seen[base] = true;
    }
    let mut queue = vec![base];
    let mut order: Vec<usize> = Vec::new();
    while let Some(fl) = queue.first().copied() {
        queue.remove(0);
        for (bi, b) in bends.iter_mut().enumerate() {
            if order.contains(&bi) {
                continue;
            }
            let other = if b.flanges[0] == fl {
                Some(b.flanges[1])
            } else if b.flanges[1] == fl {
                Some(b.flanges[0])
            } else {
                None
            };
            if let Some(o) = other {
                b.flanges = [fl, o];
                order.push(bi);
                if !seen[o] {
                    seen[o] = true;
                    queue.push(o);
                }
            }
        }
    }
    // Bends unreachable from the base keep their order after the rest.
    for bi in 0..bends.len() {
        if !order.contains(&bi) {
            order.push(bi);
        }
    }
    let mut numbered: Vec<Bend> = Vec::with_capacity(bends.len());
    for (k, bi) in order.iter().enumerate() {
        let mut b = bends[*bi].clone();
        b.nr = k + 1;
        numbered.push(b);
    }
    Ok(Analysis {
        flanges,
        bends: numbered,
        base,
        thickness,
        rolls,
        wall,
    })
}

/// The wall thickness when the solid is a hollow section with rounded
/// corners: no bends from the kernel, one outer zone, at least three
/// corners along one axis and as many flats between them.
fn hollow_wall(
    solid: &Solid,
    flanges: &[Flange],
    corners: &[(P3, f64, String)],
) -> Option<(f64, P3)> {
    if !solid.bends.is_empty() || corners.len() < 3 || corners.len() != flanges.len() {
        return None;
    }
    let (axis, r_outer, zone) = &corners[0];
    if corners
        .iter()
        .any(|c| dot(c.0, *axis).abs() < 0.9999 || c.2 != *zone)
        || flanges
            .iter()
            .any(|f| f.zone != *zone || dot(f.n, *axis).abs() > 1e-4)
    {
        return None;
    }
    let r_inner = solid
        .faces
        .iter()
        .filter(|g| g.role == "innerSkin" && g.zone_id == *zone)
        .filter_map(|g| match solid.surfaces.get(g.surface) {
            Some(Surface::Cylinder { radius, .. }) => Some(*radius),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min);
    let wall = r_outer - r_inner;
    (wall.is_finite() && wall > 1e-6).then_some((wall, *axis))
}

/// The wall of a round tube: outer and inner skins all cylinders about
/// one axis, the outer radius less the inner.
fn round_wall(solid: &Solid, flanges: &[Flange]) -> Option<(f64, P3)> {
    if !flanges.is_empty() || !solid.bends.is_empty() {
        return None;
    }
    let mut axis: Option<P3> = None;
    let (mut ro, mut ri) = (0.0f64, f64::INFINITY);
    for f in &solid.faces {
        let outer = match f.role.as_str() {
            "outerSkin" => true,
            "innerSkin" => false,
            _ => continue,
        };
        let Some(Surface::Cylinder {
            axis: a, radius, ..
        }) = solid.surfaces.get(f.surface)
        else {
            return None;
        };
        let a = {
            let l = norm(*a);
            [a[0] / l, a[1] / l, a[2] / l]
        };
        match axis {
            Some(x) if dot(x, a).abs() < 0.9999 => return None,
            None => axis = Some(a),
            _ => {}
        }
        if outer {
            ro = ro.max(*radius);
        } else {
            ri = ri.min(*radius);
        }
    }
    let wall = ro - ri;
    (wall.is_finite() && wall > 1e-6).then_some((wall, axis?))
}

/// The front view's frame: looking at the base flange's outer skin, the
/// direction of greatest extent to the right.
pub fn front_basis(solid: &Solid, a: &Analysis) -> Basis {
    let mut d = if let Some(f) = a.flanges.get(a.base) {
        f.n
    } else {
        a.rolls[0].1
    };
    // A part without bends (a tube, a bar, a plate) is looked at where its
    // holes are: the face with the most of them, so the front view carries
    // the hole pattern and no extra view is needed for it.
    if a.bends.is_empty() && !a.flanges.is_empty() {
        let holes = |f: &Flange| solid.faces[f.face].loops.len().saturating_sub(1);
        let base_holes = a.flanges.get(a.base).map(holes).unwrap_or(0);
        if let Some(best) = a
            .flanges
            .iter()
            .max_by(|x, y| holes(x).cmp(&holes(y)).then(x.area.total_cmp(&y.area)))
        {
            if holes(best) > base_holes {
                d = best.n;
            }
        }
    }
    if a.bends.is_empty() {
        if let Some(ax) = super::bar::axis(solid) {
            return bar_basis(solid, ax, d);
        }
    }
    // Facets meeting at sharp folds (a faceted transition): no facet is
    // square to the part, so look along the world axis nearest the base
    // facet, with the longest world axis across to the right.
    if faceted(a) {
        let k = (0..3)
            .max_by(|i, j| d[*i].abs().total_cmp(&d[*j].abs()))
            .unwrap();
        let mut dw = [0.0; 3];
        dw[k] = d[k].signum();
        let extent = |i: usize| {
            let (lo, hi) = solid
                .vertices
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p[i]), hi.max(p[i]))
                });
            hi - lo
        };
        let rk = (0..3)
            .filter(|i| *i != k)
            .max_by(|i, j| extent(*i).total_cmp(&extent(*j)))
            .unwrap();
        let mut rw = [0.0; 3];
        rw[rk] = 1.0;
        return Basis::new(dw, rw);
    }
    let mut candidates: Vec<(P3, usize)> = Vec::new();
    let push = |v: P3, w: usize, cands: &mut Vec<(P3, usize)>| {
        let v = sub(v, mul(d, dot(v, d)));
        if norm(v) < 1e-6 {
            return;
        }
        let v = unit(v);
        for c in cands.iter_mut() {
            if dot(c.0, v).abs() > 0.9999 {
                c.1 += w;
                return;
            }
        }
        cands.push((v, w));
    };
    for b in &a.bends {
        push(b.axis, 1, &mut candidates);
    }
    if let Some(Some(e)) = a.flanges.get(a.base).map(|f| f.long_edge) {
        push(e, 0, &mut candidates);
    }
    if candidates.is_empty() {
        push(crate::step::writer::any_perp(d), 0, &mut candidates);
    }
    let extent = |v: P3| -> f64 {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &solid.vertices {
            let x = dot(*p, v);
            lo = lo.min(x);
            hi = hi.max(x);
        }
        hi - lo
    };
    let mut best = candidates[0];
    let mut best_ext = extent(best.0);
    for c in &candidates[1..] {
        let e = extent(c.0);
        if e > best_ext * 1.01 || ((e - best_ext).abs() <= best_ext * 0.01 && c.1 > best.1) {
            best = *c;
            best_ext = e;
        }
    }
    // Sign: along the world axis it leans to.
    let mut r = best.0;
    let k = (0..3)
        .max_by(|i, j| r[*i].abs().total_cmp(&r[*j].abs()))
        .unwrap();
    if r[k] < 0.0 {
        r = mul(r, -1.0);
    }
    Basis::new(d, r)
}

/// A bar lies along the sheet, looked at where a mitre shows its true
/// angle (the one nearest `prefer`, the face with the holes), else from
/// the holes' side.
fn bar_basis(solid: &Solid, ax: P3, prefer: P3) -> Basis {
    let mut prefer = sub(prefer, mul(ax, dot(prefer, ax)));
    if norm(prefer) < 1e-6 {
        // A round bar: from where its holes are drilled, if any.
        prefer = solid
            .faces
            .iter()
            .filter(|f| f.role == "wall")
            .find_map(|f| match solid.surfaces.get(f.surface) {
                Some(Surface::Cylinder { axis, .. }) if dot(unit(*axis), ax).abs() < 1e-3 => {
                    Some(unit(*axis))
                }
                _ => None,
            })
            .unwrap_or_else(|| crate::step::writer::any_perp(ax));
    }
    let mut prefer = unit(prefer);
    if let Some((a, b)) = super::bar::section_axes(solid, ax) {
        let snap = if dot(a, prefer).abs() >= dot(b, prefer).abs() {
            a
        } else {
            b
        };
        prefer = if dot(snap, prefer) < 0.0 {
            mul(snap, -1.0)
        } else {
            snap
        };
    }
    let mitres = super::bar::mitre_views(solid, ax);
    let mut d = mitres
        .iter()
        .copied()
        .max_by(|x, y| dot(*x, prefer).abs().total_cmp(&dot(*y, prefer).abs()))
        .unwrap_or(prefer);
    if dot(d, prefer) < 0.0 {
        d = mul(d, -1.0);
    }
    let mut r = ax;
    let k = (0..3)
        .max_by(|i, j| r[*i].abs().total_cmp(&r[*j].abs()))
        .unwrap();
    if r[k] < 0.0 {
        r = mul(r, -1.0);
    }
    Basis::new(d, r)
}

/// Facets meeting at sharp folds, with no bend between them: a faceted
/// transition.
fn faceted(a: &Analysis) -> bool {
    a.bends.is_empty() && a.rolls.is_empty() && a.flanges.len() > 2
}

/// Consecutive outline lines that turn by less than [`STRAIGHT_DEG`] made
/// one line. A faceted transition's rim, seen edge-on, is a row of facet
/// ends tilted by its thickness: a fraction of a millimetre, no corner a
/// workshop measures.
fn straighten(lp: Vec<Seg>) -> Vec<Seg> {
    const STRAIGHT_DEG: f64 = 3.0;
    let dir = |a: P2, b: P2| (b[1] - a[1]).atan2(b[0] - a[0]);
    let mut out: Vec<Seg> = Vec::new();
    for s in lp {
        if let (Some(Seg::Line { a: pa, b: pb }), Seg::Line { a: _, b }) = (out.last().copied(), s)
        {
            let turn = (dir(pa, pb) - dir(pb, b) + std::f64::consts::PI)
                .rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI;
            if turn.abs().to_degrees() < STRAIGHT_DEG {
                *out.last_mut().unwrap() = Seg::Line { a: pa, b };
                continue;
            }
        }
        out.push(s);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Centre,
    /// Placed right of the front view: the view from the left.
    Right,
    Left,
    /// Placed below: the view from above.
    Below,
    Above,
    Iso,
    /// An auxiliary view (ISO 128-30) in a free corner, lettered A, B, …
    Aux(u8),
}

impl Place {
    fn name(self) -> String {
        match self {
            Place::Centre => "front".into(),
            Place::Right => "left".into(),
            Place::Left => "right".into(),
            Place::Below => "top".into(),
            Place::Above => "bottom".into(),
            Place::Iso => "isometric".into(),
            Place::Aux(k) => format!("aux {}", Place::letter(k)),
        }
    }

    fn letter(k: u8) -> char {
        (b'A' + k) as char
    }
}

/// The arrow on the front view that says where an auxiliary view looks
/// from (ISO 128-30), in view millimetres until `place_extras` sets the
/// paper points.
#[derive(Clone, Debug)]
pub struct ViewArrow {
    pub letter: char,
    /// Where the arrow's line leaves the view's box, and the viewing
    /// direction, both in view coordinates.
    pub exit: P2,
    pub dir: P2,
    /// Paper tail and tip of the arrow and lower-left of the letter.
    pub tail: P2,
    pub tip: P2,
    pub at: P2,
}

/// How far a centre line runs past the part, paper mm.
const AXIS_PAST: f64 = 3.0;

/// An angle dimension in a view, in view millimetres.
#[derive(Clone, Debug)]
pub struct AngleDim {
    pub bend: usize,
    pub corner: P2,
    /// Unit direction of the parent flange's line past the corner.
    pub a: P2,
    /// Unit direction of the child flange's line from the corner.
    pub c: P2,
    pub value: f64,
    pub text: String,
    /// Paper radius of the arc and the text's lower-left, relative to the
    /// view origin.
    pub radius: f64,
    pub at: P2,
    pub box_: [f64; 4],
    /// The `c` leg is no line of the part (a cut line's extension past
    /// the corner): drawn as an extension line too.
    pub c_line: bool,
    /// How far the part's own line runs along `c` from the corner (view mm).
    pub c_len: f64,
}

#[derive(Clone, Debug)]
pub struct BendTag {
    pub nr: usize,
    /// View point on the convex arc the leader starts at.
    pub on_arc: P2,
    /// Unit direction the tag moves out along (the bend's outward
    /// bisector), or none for the direction away from the view's centre.
    pub dir: Option<P2>,
    /// Paper centre of the tag circle relative to the view origin.
    pub at: P2,
    /// Paper centre of an earlier tag the leader runs from instead of
    /// the arc, when it would cross that tag: the tags then chain.
    pub from: Option<P2>,
}

/// One view on the sheet.
pub struct ViewPlan {
    pub place: Place,
    pub proj: Projection,
    pub feat: Features,
    pub angles: Vec<AngleDim>,
    pub tags: Vec<BendTag>,
    pub arrows: Vec<ViewArrow>,
    /// The zone an auxiliary view is limited to.
    pub zone: Option<String>,
    /// A hollow section seen along its axis: the wall thickness, and
    /// where its value is written (paper, relative to the view).
    pub wall: Option<(f64, Option<P2>)>,
    pub layout: Option<Layout>,
    /// Paper margins [left, bottom, right, top] beyond the scaled view.
    pub margin: [f64; 4],
}

impl ViewPlan {
    fn w(&self) -> f64 {
        self.feat.max[0]
    }
    fn h(&self) -> f64 {
        self.feat.max[1]
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewReport {
    pub name: String,
    pub r: P3,
    pub u: P3,
    pub d: P3,
    /// World point of the view's model origin (its lower-left corner).
    pub origin_world: P3,
    pub origin: [f64; 2],
    pub scale_factor: f64,
    pub size: [f64; 2],
    pub angles: Vec<AngleReport>,
    pub tags: Vec<usize>,
    /// The zone an auxiliary view shows on its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partial: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AngleReport {
    pub bend: usize,
    pub value: f64,
    pub text: String,
}

fn canon(v: P3) -> (P3, f64) {
    let k = (0..3)
        .max_by(|i, j| v[*i].abs().total_cmp(&v[*j].abs()))
        .unwrap();
    if v[k] < 0.0 {
        (mul(v, -1.0), -1.0)
    } else {
        (v, 1.0)
    }
}

/// Values already dimensioned along each world axis.
#[derive(Default)]
struct Registry {
    axes: Vec<(P3, Vec<f64>)>,
}

impl Registry {
    fn claim(&mut self, axis: P3, world: f64) -> bool {
        let (c, sign) = canon(axis);
        let w = world * sign;
        let entry = match self.axes.iter().position(|(a, _)| dot(*a, c) > 0.9999) {
            Some(i) => &mut self.axes[i].1,
            None => {
                self.axes.push((c, Vec::new()));
                &mut self.axes.last_mut().unwrap().1
            }
        };
        if entry.iter().any(|v| (v - w).abs() < SAME) {
            return false;
        }
        entry.push(w);
        true
    }

    /// Whether a value already dimensioned on this axis lies a sheet
    /// thickness or a bend radius from `world`, farther from `centre`:
    /// the outer line of a pair, which makes `world` derived.
    fn shadowed(&self, axis: P3, world: f64, centre: f64, t: f64, derived: &[f64]) -> bool {
        let (c, sign) = canon(axis);
        let (w, cw) = (world * sign, centre * sign);
        self.axes
            .iter()
            .find(|(a, _)| dot(*a, c) > 0.9999)
            .is_some_and(|(_, vals)| {
                vals.iter().any(|v| {
                    let d = (v - w).abs();
                    d > SAME
                        && (d <= t + SAME || derived.iter().any(|x| (d - x).abs() <= SAME))
                        && (v - cw).abs() > (w - cw).abs()
                })
            })
    }
}

/// Distance from `p` to the segment `a`–`b`.
fn seg_point_dist(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 < 1e-12 {
        0.0
    } else {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    };
    dist(p, [a[0] + d[0] * t, a[1] + d[1] * t])
}

fn dist(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn minor_bound(solid: &Solid) -> f64 {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &solid.vertices {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let ext = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
    (0.02 * ext).clamp(MINOR_MIN, MINOR_MAX)
}

/// Which vertices may carry a dimension: sharp (no smooth edge), not
/// minor (no adjacent sharp edge shorter than the bound, the edges
/// across the sheet's thickness aside).
/// Holes on a bar's middle across its length: the middle becomes a centre
/// line (`mids`) and their cross ordinate is not written, so no projection
/// line runs the bar's length to it. `axis` is the view axis across the bar.
pub(super) fn mid_holes(
    ords: &mut Vec<super::features::Ordinate>,
    axis: usize,
    axis_w: P3,
    ax: P3,
    max: P2,
    mids: &mut Vec<[P2; 2]>,
) {
    if dot(axis_w, ax).abs() > 1e-6 {
        return;
    }
    let half = max[axis] / 2.0;
    let on_mid = |o: &super::features::Ordinate| {
        (o.value - half).abs() <= SAME
            && o.sources.iter().all(|s| {
                s.starts_with("circle") || s.starts_with("slot") || s.starts_with("pattern")
            })
    };
    if ords.iter().any(on_mid) {
        ords.retain(|o| !on_mid(o));
        mids.push(if axis == 1 {
            [[0.0, half], [max[0], half]]
        } else {
            [[half, 0.0], [half, max[1]]]
        });
    }
}

fn dimensionable(solid: &Solid, topo: &Topology, t: f64) -> (Vec<bool>, usize) {
    let bound = minor_bound(solid);
    let mut minor = 0;
    let v = (0..solid.vertices.len())
        .map(|vi| {
            let edges = &topo.edges_of_vertex[vi];
            if edges.is_empty() || !topo.on_skin[vi] {
                return false;
            }
            if edges.iter().any(|&e| topo.smooth[e]) || topo.tangent_junction[vi] {
                return false;
            }
            if edges
                .iter()
                .any(|&e| topo.chord[e] < bound && (topo.chord[e] - t).abs() > SAME)
            {
                minor += 1;
                return false;
            }
            if edges.iter().any(|&e| narrow_edge(solid, topo, e, bound)) {
                minor += 1;
                return false;
            }
            true
        })
        .collect();
    (v, minor)
}

/// Whether straight edge `e` has another straight edge of some other
/// face running alongside it closer than `bound` over at least half its
/// length: the side of a relief slit or a sliver between two flanges.
fn narrow_edge(solid: &Solid, topo: &Topology, e: usize, bound: f64) -> bool {
    let line = |k: usize| {
        matches!(
            solid.curves.get(solid.edges[k].curve),
            Some(crate::view::Curve::Line)
        )
    };
    if !line(e) || topo.chord[e] < SAME {
        return false;
    }
    let (a, b) = (
        solid.vertices[solid.edges[e].start],
        solid.vertices[solid.edges[e].end],
    );
    let l = topo.chord[e];
    let u = unit(sub(b, a));
    let faces = &topo.faces_of_edge[e];
    (0..solid.edges.len()).any(|k| {
        if k == e || !line(k) || topo.chord[k] < SAME {
            return false;
        }
        if topo.faces_of_edge[k].iter().any(|f| faces.contains(f)) {
            return false;
        }
        let (c, d) = (
            solid.vertices[solid.edges[k].start],
            solid.vertices[solid.edges[k].end],
        );
        if dot(unit(sub(d, c)), u).abs() < 0.996 {
            return false;
        }
        let w = sub(c, a);
        let along = dot(w, u);
        let off = norm(sub(w, mul(u, along)));
        if off >= bound {
            return false;
        }
        let t1 = dot(sub(d, a), u);
        let (lo, hi) = (along.min(t1).max(0.0), along.max(t1).min(l));
        hi - lo >= 0.5 * l
    })
}

/// Loops of a face-on skin face's holes, in view coordinates.
fn hole_loops(
    solid: &Solid,
    fi: usize,
    proj: &Projection,
    shift: &impl Fn(P2) -> P2,
) -> Vec<Vec<Seg>> {
    let f = &solid.faces[fi];
    let b = proj.basis;
    let mut out = Vec::new();
    for lp in f.loops.iter().skip(1) {
        let mut segs: Vec<Seg> = Vec::new();
        for le in lp {
            let Some(e) = solid.edges.get(le.edge) else {
                continue;
            };
            let (first, last) = if le.forward {
                (e.start, e.end)
            } else {
                (e.end, e.start)
            };
            match solid.curves.get(e.curve) {
                Some(crate::view::Curve::Circle { .. }) => {
                    if let Some(pc) = proj.circles.iter().find(|c| c.edge == le.edge) {
                        if pc.full {
                            segs.push(Seg::Circle {
                                c: shift(pc.c),
                                r: pc.r,
                            });
                        } else {
                            segs.push(Seg::Arc {
                                c: shift(pc.c),
                                r: pc.r,
                                start: pc.start,
                                end: pc.end,
                            });
                        }
                    }
                }
                Some(crate::view::Curve::Bspline { .. }) => {
                    let sm = sample_edge(solid, le.edge, 1.0);
                    let pts: Vec<P2> = sm.pts.iter().map(|p| shift(b.xy(*p))).collect();
                    let pts = if le.forward {
                        pts
                    } else {
                        pts.into_iter().rev().collect()
                    };
                    for w in pts.windows(2) {
                        segs.push(Seg::Line { a: w[0], b: w[1] });
                    }
                }
                _ => segs.push(Seg::Line {
                    a: shift(b.xy(solid.vertices[first])),
                    b: shift(b.xy(solid.vertices[last])),
                }),
            }
        }
        if !segs.is_empty() {
            out.push(segs);
        }
    }
    out
}

/// Build the sheet's views and the geometry each dimensions.
fn plan_views(
    solid: &Solid,
    topo: &Topology,
    a: &Analysis,
    front: Basis,
) -> (Vec<ViewPlan>, usize) {
    let (ok, mut minor) = dimensionable(solid, topo, a.thickness);
    let t = a.thickness;
    // Offsets a bend puts between a flange's face and the next line.
    let derived: Vec<f64> = a
        .bends
        .iter()
        .flat_map(|bd| [bd.r_outer, bd.r_inner])
        .collect();
    let bases = |place: Place| -> Basis {
        let (r, u, d) = (front.r, front.u, front.d);
        match place {
            Place::Centre => front,
            Place::Right => Basis {
                r: d,
                u,
                d: mul(r, -1.0),
            },
            Place::Left => Basis {
                r: mul(d, -1.0),
                u,
                d: r,
            },
            Place::Below => Basis {
                r,
                u: mul(d, -1.0),
                d: u,
            },
            Place::Above => Basis {
                r,
                u: d,
                d: mul(u, -1.0),
            },
            Place::Iso => {
                let dd = unit(add(add(d, r), u));
                Basis::new(dd, unit(sub(r, mul(dd, dot(r, dd)))))
            }
            Place::Aux(_) => front,
        }
    };
    let candidates = [
        Place::Centre,
        Place::Right,
        Place::Left,
        Place::Below,
        Place::Above,
    ];
    let projs: Vec<Projection> = candidates
        .iter()
        .map(|p| project(solid, topo, bases(*p), t))
        .collect();
    let bends_facing = |b: &Basis| -> usize {
        a.bends
            .iter()
            .filter(|bd| dot(bd.axis, b.d).abs() > 0.9999)
            .count()
    };
    let holes_facing = |p: &Projection| -> usize {
        coincident_circles(&p.circles, SAME)
            .iter()
            .filter(|g| g.iter().any(|&i| p.circles[i].full && p.circles[i].planar))
            .filter(|g| g.iter().any(|&i| p.circles[i].visible > 0.5))
            .count()
    };
    // A bar: its axis, and the directions its mitres show true from.
    let bar = if a.bends.is_empty() {
        super::bar::axis(solid)
    } else {
        None
    };
    let mitre_dirs = bar
        .map(|ax| super::bar::mitre_views(solid, ax))
        .unwrap_or_default();
    let mitres_facing = |b: &Basis| -> usize {
        mitre_dirs
            .iter()
            .filter(|m| dot(**m, b.d).abs() > 0.9999)
            .count()
    };
    let mut chosen: Vec<usize> = vec![0];
    for pair in [[1usize, 2], [3, 4]] {
        let score = |i: usize| -> (usize, usize) {
            (
                bends_facing(&projs[i].basis) + mitres_facing(&projs[i].basis),
                holes_facing(&projs[i]),
            )
        };
        let (s0, s1) = (score(pair[0]), score(pair[1]));
        if s0.0 + s0.1 + s1.0 + s1.1 == 0 {
            continue;
        }
        chosen.push(if s1.1 > s0.1 { pair[1] } else { pair[0] });
    }
    if chosen.len() == 1 {
        chosen.push(1);
    }

    let mut registry = Registry::default();
    let mut views: Vec<ViewPlan> = Vec::new();
    let mut tagged: Vec<bool> = vec![false; a.bends.len()];
    for &ci in &chosen {
        let place = candidates[ci];
        let proj = projs[ci].clone();
        let min = proj.min;
        let max = [proj.max[0] - proj.min[0], proj.max[1] - proj.min[1]];
        let shift = |p: P2| [p[0] - min[0], p[1] - min[1]];
        let shift_seg = |s: &Seg| match *s {
            Seg::Line { a, b } => Seg::Line {
                a: shift(a),
                b: shift(b),
            },
            Seg::Arc { c, r, start, end } => Seg::Arc {
                c: shift(c),
                r,
                start,
                end,
            },
            Seg::Circle { c, r } => Seg::Circle { c: shift(c), r },
        };
        let b = proj.basis;

        // The blank the features come from: the outline, then the holes
        // of every skin face that faces the viewer and is seen.
        let mut loops: Vec<Vec<Seg>> = Vec::new();
        let mut outline: Vec<Seg> = proj.outline.iter().map(shift_seg).collect();
        if faceted(a) {
            outline = straighten(outline);
        }
        if outline.len() >= 3 || matches!(outline.as_slice(), [Seg::Circle { .. }]) {
            loops.push(outline);
        } else {
            loops.push(vec![
                Seg::Line {
                    a: [0.0, 0.0],
                    b: [max[0], 0.0],
                },
                Seg::Line {
                    a: [max[0], 0.0],
                    b: max,
                },
                Seg::Line {
                    a: max,
                    b: [0.0, max[1]],
                },
                Seg::Line {
                    a: [0.0, max[1]],
                    b: [0.0, 0.0],
                },
            ]);
        }
        // Saw cuts: where a bar or a tube ends on a mitre, the angle
        // between the cut and the long edge, at the sharp corner.
        let mut mitres: Vec<AngleDim> = Vec::new();
        let bar_long = bar.and_then(|ax| {
            if dot(ax, b.r).abs() > 0.9999 {
                Some(0)
            } else if dot(ax, b.u).abs() > 0.9999 {
                Some(1)
            } else {
                None
            }
        });
        let long_bar = bar.is_none() && max[0].max(max[1]) >= 3.0 * max[0].min(max[1]);
        if a.bends.is_empty() && (bar_long.is_some() || long_bar) {
            let long = bar_long.unwrap_or(if max[0] >= max[1] { 0 } else { 1 });
            let lines: Vec<(P2, P2)> = loops[0]
                .iter()
                .filter_map(|sg| match *sg {
                    Seg::Line { a, b } => Some((a, b)),
                    _ => None,
                })
                .collect();
            for &(p, q) in &lines {
                let d = [q[0] - p[0], q[1] - p[1]];
                if d[0].abs() < 0.5 || d[1].abs() < 0.5 || dist(p, q) < 3.0 {
                    continue;
                }
                for (corner, far) in [(p, q), (q, p)] {
                    let cut = unit2([far[0] - corner[0], far[1] - corner[1]]);
                    let edge = lines.iter().find_map(|&(e0, e1)| {
                        let (near, other) = if dist(e0, corner) < 1e-3 {
                            (e0, e1)
                        } else if dist(e1, corner) < 1e-3 {
                            (e1, e0)
                        } else {
                            return None;
                        };
                        let along = [other[0] - near[0], other[1] - near[1]];
                        (along[1 - long].abs() < 1e-6 && along[long].abs() > 3.0)
                            .then(|| unit2(along))
                    });
                    let Some(edge) = edge else { continue };
                    let value = (cut[0] * edge[0] + cut[1] * edge[1])
                        .clamp(-1.0, 1.0)
                        .acos()
                        .to_degrees();
                    if !(0.5..=89.5).contains(&value) {
                        continue;
                    }
                    mitres.push(AngleDim {
                        bend: 0,
                        corner,
                        a: edge,
                        c: cut,
                        value,
                        text: text::deg(value),
                        radius: ANGLE_R,
                        at: [0.0, 0.0],
                        box_: [0.0; 4],
                        c_line: false,
                        c_len: dist(corner, far),
                    });
                    // The saw is set from square: the same cut against
                    // the line square to the bar, the two adding up to 90°.
                    let square = {
                        let n = [-edge[1], edge[0]];
                        if n[0] * cut[0] + n[1] * cut[1] >= 0.0 {
                            n
                        } else {
                            [-n[0], -n[1]]
                        }
                    };
                    // From the written tenth, so the two texts add up to 90.
                    let rest = 90.0 - (value * 10.0).round() / 10.0;
                    mitres.push(AngleDim {
                        bend: 0,
                        corner,
                        a: square,
                        c: cut,
                        value: rest,
                        text: text::deg(rest),
                        radius: ANGLE_R,
                        at: [0.0, 0.0],
                        box_: [0.0; 4],
                        c_line: false,
                        c_len: dist(corner, far),
                    });
                }
            }
        }
        for (fi, f) in solid.faces.iter().enumerate() {
            if f.role != "outerSkin" && f.role != "innerSkin" {
                continue;
            }
            let Some(Surface::Plane { normal, .. }) = solid.surfaces.get(f.surface) else {
                continue;
            };
            let n = unit(*normal);
            let n = if f.same_sense { n } else { mul(n, -1.0) };
            if dot(n, b.d) < 0.9999 || f.loops.len() < 2 {
                continue;
            }
            // Seen: most of its outer loop's vertices are visible.
            let (mut seen, mut total) = (0, 0);
            for le in &f.loops[0] {
                if let Some(e) = solid.edges.get(le.edge) {
                    total += 1;
                    if proj.verts[e.start].visible {
                        seen += 1;
                    }
                }
            }
            if seen * 2 < total {
                continue;
            }
            loops.extend(hole_loops(solid, fi, &proj, &shift));
        }
        // A roll seen along its axis: every full circle on it is a
        // diameter, the outline's own aside.
        for (origin, axis) in &a.rolls {
            if dot(*axis, b.d).abs() < 0.9999 {
                continue;
            }
            let c0 = shift(b.xy(*origin));
            let mut radii: Vec<f64> = Vec::new();
            for pc in &proj.circles {
                if !pc.full || pc.visible < 0.5 || dist(shift(pc.c), c0) > SAME {
                    continue;
                }
                let outline_r = match loops.first().map(|l| l.as_slice()) {
                    Some([Seg::Circle { r, .. }]) => (*r - pc.r).abs() <= SAME,
                    _ => false,
                };
                if outline_r || radii.iter().any(|r| (r - pc.r).abs() <= SAME) {
                    continue;
                }
                radii.push(pc.r);
            }
            for r in radii {
                loops.push(vec![Seg::Circle { c: c0, r }]);
            }
        }
        let blank = crate::dxf::blank::Blank {
            loops,
            bends: vec![],
            zones: vec![],
            min: [0.0, 0.0],
            max,
            ..Default::default()
        };
        let mut feat = super::features::features(&blank);
        minor += feat.minor;
        // Bend arcs carry no radius callout: the table has them.
        feat.arcs.retain(|arc| {
            !a.bends.iter().any(|bd| {
                let c = shift(b.xy(bd.origin));
                dist(c, arc.c) < SAME
                    && ((arc.r - bd.r_outer).abs() < SAME || (arc.r - bd.r_inner).abs() < SAME)
            })
        });
        feat.loops = proj
            .visible
            .iter()
            .chain(proj.smooth.iter())
            .chain(proj.hidden.iter())
            .map(|s| vec![shift_seg(s)])
            .collect();
        feat.marks = super::project::centre_axes(solid, &proj.basis)
            .into_iter()
            .map(|(p, q)| [shift(p), shift(q)])
            .collect();
        feat.max = max;
        let mut mids: Vec<[P2; 2]> = Vec::new();
        let round_end = super::bar::solid_round(solid)
            && super::bar::extrusion(solid).is_some_and(|ax| dot(ax, b.d).abs() > 0.9999);
        for axis in 0..2 {
            let axis_w = if axis == 0 { b.r } else { b.u };
            let ords = if axis == 0 {
                &mut feat.xs
            } else {
                &mut feat.ys
            };
            // Across the sheet's thickness, or a bend radius away from
            // a flange's face, only the outer line counts.
            let mid = max[axis] / 2.0;
            let values: Vec<f64> = ords.iter().map(|o| o.value).collect();
            ords.retain(|o| {
                let v = o.value;
                let extent = o.sources.iter().any(|s| s == "extent");
                extent
                    || !values.iter().any(|w| {
                        let d = (w - v).abs();
                        d > SAME
                            && (d <= t + SAME || derived.iter().any(|x| (d - x).abs() <= SAME))
                            && (w - mid).abs() > (v - mid).abs()
                    })
            });
            // A bar is its length, its section and its holes: no corner
            // of the section or of a cut is located; looked at along the
            // bar, only the section's size.
            if let Some(ax) = bar {
                let along = dot(ax, b.d).abs() > 0.9999;
                let top = max[axis];
                ords.retain(|o| {
                    o.value.abs() <= SAME
                        || (o.value - top).abs() <= SAME
                        || o.sources.iter().any(|s| {
                            s == "extent"
                                || (!along
                                    && (s.starts_with("circle")
                                        || s.starts_with("slot")
                                        || s.starts_with("pattern")))
                        })
                });
                if !along {
                    mid_holes(ords, axis, axis_w, ax, max, &mut mids);
                }
            }
            // A bolt head or a nut seen along its axis: its diameter
            // says it all.
            if round_end {
                ords.clear();
            }
            ords.retain(|o| registry.claim(axis_w, o.value + min[axis]));
        }
        feat.marks.extend(mids.iter().copied());
        feat.symmetry = mids;

        // Bend angles and tags where the bend's axis points at the viewer.
        let mut angles = Vec::new();
        let mut tags = Vec::new();
        for (bi, bd) in a.bends.iter().enumerate() {
            if dot(bd.axis, b.d).abs() < 0.9999 {
                continue;
            }
            let [pi, ci] = bd.flanges;
            let (pf, cf) = (&a.flanges[pi], &a.flanges[ci]);
            let offset = if bd.up { t } else { 0.0 };
            let line = |f: &Flange| -> (P2, P2) {
                let o = sub(f.origin, mul(f.n, offset));
                let dir = unit(cross(b.d, f.n));
                let q = shift(b.xy(o));
                let d2 = b.xy(dir);
                (q, unit2(d2))
            };
            let (pq, pd) = line(pf);
            let (cq, cd) = line(cf);
            let det = pd[0] * cd[1] - pd[1] * cd[0];
            if det.abs() < 1e-9 {
                continue;
            }
            let s = ((cq[0] - pq[0]) * cd[1] - (cq[1] - pq[1]) * cd[0]) / det;
            let corner = [pq[0] + pd[0] * s, pq[1] + pd[1] * s];
            let along = |q: P2, d: P2, p: P2| -> P2 {
                let k = (p[0] - q[0]) * d[0] + (p[1] - q[1]) * d[1];
                [q[0] + d[0] * k, q[1] + d[1] * k]
            };
            let pc = along(pq, pd, shift(b.xy(pf.centre)));
            let cc = along(cq, cd, shift(b.xy(cf.centre)));
            let a2 = unit2([corner[0] - pc[0], corner[1] - pc[1]]);
            let c2 = unit2([cc[0] - corner[0], cc[1] - corner[1]]);
            let value = (a2[0] * c2[0] + a2[1] * c2[1])
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees();
            let arc_c = shift(b.xy(bd.origin));
            let rc = bd.r_outer.max(bd.r_inner);
            let bis3 = add(pf.n, cf.n);
            let bis3 = if bd.up { mul(bis3, -1.0) } else { bis3 };
            let bis = unit2(b.xy(bis3));
            tags.push(BendTag {
                from: None,
                nr: bd.nr,
                on_arc: [arc_c[0] + bis[0] * rc, arc_c[1] + bis[1] * rc],
                dir: Some(bis),
                at: [0.0, 0.0],
            });
            tagged[bi] = true;
            if (value - 90.0).abs() > 0.05 && value > 0.05 {
                angles.push(AngleDim {
                    bend: bd.nr,
                    corner,
                    a: a2,
                    c: c2,
                    value,
                    text: text::deg(value),
                    radius: ANGLE_R,
                    at: [0.0, 0.0],
                    box_: [0.0; 4],
                    c_line: false,
                    c_len: f64::INFINITY,
                });
            }
        }
        angles.extend(mitres);
        // A side view that adds nothing beyond the front view is dropped.
        let adds = place == Place::Centre
            || !feat.xs.is_empty()
            || !feat.ys.is_empty()
            || !feat.circles.is_empty()
            || !feat.arcs.is_empty()
            || !angles.is_empty();
        if !adds {
            for tg in &tags {
                if let Some(bi) = a.bends.iter().position(|bd| bd.nr == tg.nr) {
                    tagged[bi] = false;
                }
            }
            continue;
        }
        views.push(ViewPlan {
            place,
            proj,
            feat,
            angles,
            tags,
            arrows: vec![],
            zone: None,
            layout: None,
            wall: None,
            margin: [0.0; 4],
        });
    }

    // Every dimensionable vertex is located somewhere: the ones the
    // outlines and holes missed go to the first view that shows them,
    // hidden if need be. Across the thickness, the outer of a pair.
    let centre: P3 = {
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for p in &solid.vertices {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        [
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ]
    };
    // A bar's corners are its section's and its cuts': length, section
    // and angles say them all.
    for (vi, p) in solid.vertices.iter().enumerate() {
        if !ok[vi] || bar.is_some() {
            continue;
        }
        let mut done: Vec<P3> = Vec::new();
        for v in views.iter_mut() {
            let b = v.proj.basis;
            let min = v.proj.min;
            for axis in 0..2 {
                let axis_w = if axis == 0 { b.r } else { b.u };
                let (c, _) = canon(axis_w);
                if done.iter().any(|d| dot(*d, c) > 0.9999) {
                    continue;
                }
                done.push(c);
                let value = dot(*p, c);
                let twin_farther = solid.vertices.iter().enumerate().any(|(wi, w)| {
                    wi != vi
                        && ok[wi]
                        && norm(sub(*w, *p)) <= t + SAME
                        && (dot(*w, c) - value).abs() > SAME
                        && (dot(*w, c) - dot(centre, c)).abs() > (value - dot(centre, c)).abs()
                });
                let world = dot(*p, axis_w);
                if twin_farther
                    || registry.shadowed(axis_w, world, dot(centre, axis_w), t, &derived)
                    || !registry.claim(axis_w, world)
                {
                    continue;
                }
                let q = b.xy(*p);
                let local = [q[0] - min[0], q[1] - min[1]];
                let ords = if axis == 0 {
                    &mut v.feat.xs
                } else {
                    &mut v.feat.ys
                };
                ords.push(Ordinate {
                    value: local[axis],
                    sources: vec![format!("vertex:{vi}")],
                    points: vec![local],
                });
                ords.sort_by(|p, q| p.value.total_cmp(&q.value));
            }
        }
    }

    // Bends no side view tagged get their tag in the front view, on the
    // middle of the bend's convex skin.
    for (bi, bd) in a.bends.iter().enumerate() {
        if tagged[bi] {
            continue;
        }
        let v = &mut views[0];
        let b = v.proj.basis;
        let min = v.proj.min;
        let [pi, ci] = bd.flanges;
        let bis3 = add(a.flanges[pi].n, a.flanges[ci].n);
        let bis3 = if bd.up { mul(bis3, -1.0) } else { bis3 };
        let bis3 = unit(bis3);
        let rc = bd.r_outer.max(bd.r_inner);
        // Middle of the zone along its axis, from the vertices of its face.
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for f in &solid.faces {
            if f.zone_id != bd.zone {
                continue;
            }
            for le in f.loops.iter().flatten() {
                if let Some(e) = solid.edges.get(le.edge) {
                    let h = dot(sub(solid.vertices[e.start], bd.origin), bd.axis);
                    lo = lo.min(h);
                    hi = hi.max(h);
                }
            }
        }
        if !lo.is_finite() {
            continue;
        }
        let mid = add(bd.origin, mul(bd.axis, (lo + hi) / 2.0));
        let on = add(mid, mul(bis3, rc));
        let q = b.xy(on);
        let d2 = b.xy(bis3);
        let dir = if (d2[0] * d2[0] + d2[1] * d2[1]).sqrt() > 0.3 {
            Some(unit2(d2))
        } else {
            None
        };
        v.tags.push(BendTag {
            from: None,
            nr: bd.nr,
            on_arc: [q[0] - min[0], q[1] - min[1]],
            dir,
            at: [0.0, 0.0],
        });
    }

    // Auxiliary views (ISO 128-30): a flange with a hole or cutout that
    // no chosen view looks straight at is drawn true to shape on its own,
    // with an arrow and a letter on the front view saying where from.
    let mut aux_normals: Vec<P3> = Vec::new();
    for fl in &a.flanges {
        if solid.faces[fl.face].loops.len() < 2 {
            continue;
        }
        // On a part without bends a view that looks at the face from
        // behind shows its through holes just as well.
        let seen = |v: &ViewPlan| {
            let k = dot(v.proj.basis.d, fl.n);
            k > 0.9999 || (a.bends.is_empty() && k < -0.9999)
        };
        if views.iter().any(seen)
            || aux_normals.iter().any(|n| dot(*n, fl.n) > 0.9999)
            || aux_normals.len() >= 3
        {
            continue;
        }
        let k = aux_normals.len() as u8;
        aux_normals.push(fl.n);
        let mut r_hint = fl.long_edge.unwrap_or(front.r);
        if norm(sub(r_hint, mul(fl.n, dot(r_hint, fl.n)))) < 0.1 {
            r_hint = front.u;
        }
        // The flange reads like the front view: its long edge along the
        // front view's right, not against it.
        let b = Basis::new(fl.n, r_hint);
        let b = if dot(b.r, front.r) + dot(b.u, front.u) < 0.0 {
            Basis::new(fl.n, mul(b.r, -1.0))
        } else {
            b
        };
        // Only the zone's faces: the flange between its bends, with the
        // walls of its holes, so a hole's rim is an edge between two
        // faces and drawn as one.
        let edges_of = |f: &crate::view::Face| -> Vec<usize> {
            f.loops.iter().flatten().map(|le| le.edge).collect()
        };
        // The edges of the zone's holes: its faces' inner loops.
        let zone_edges: std::collections::HashSet<usize> = solid
            .faces
            .iter()
            .filter(|f| f.zone_id == fl.zone)
            .flat_map(|f| f.loops.iter().skip(1).flatten().map(|le| le.edge))
            .collect();
        let part = Solid {
            faces: solid
                .faces
                .iter()
                .filter(|f| {
                    f.zone_id == fl.zone
                        || (f.role == "wall" && edges_of(f).iter().any(|e| zone_edges.contains(e)))
                })
                .cloned()
                .collect(),
            ..solid.clone()
        };
        let part_topo = topology(&part);
        let proj = project(&part, &part_topo, b, t);
        let min = proj.min;
        let max = [proj.max[0] - proj.min[0], proj.max[1] - proj.min[1]];
        if max[0] < SAME || max[1] < SAME {
            continue;
        }
        let shift = |p: P2| [p[0] - min[0], p[1] - min[1]];
        let shift_seg = |s: &Seg| match *s {
            Seg::Line { a, b } => Seg::Line {
                a: shift(a),
                b: shift(b),
            },
            Seg::Arc { c, r, start, end } => Seg::Arc {
                c: shift(c),
                r,
                start,
                end,
            },
            Seg::Circle { c, r } => Seg::Circle { c: shift(c), r },
        };
        let mut loops: Vec<Vec<Seg>> = Vec::new();
        let mut outline: Vec<Seg> = proj.outline.iter().map(shift_seg).collect();
        if faceted(a) {
            outline = straighten(outline);
        }
        if outline.len() >= 3 || matches!(outline.as_slice(), [Seg::Circle { .. }]) {
            loops.push(outline);
        } else {
            continue;
        }
        for (fi, f) in part.faces.iter().enumerate() {
            if f.role != "outerSkin" {
                continue;
            }
            let Some(Surface::Plane { normal, .. }) = part.surfaces.get(f.surface) else {
                continue;
            };
            let n = unit(*normal);
            let n = if f.same_sense { n } else { mul(n, -1.0) };
            if dot(n, b.d) < 0.9999 || f.loops.len() < 2 {
                continue;
            }
            loops.extend(hole_loops(&part, fi, &proj, &shift));
        }
        let blank = crate::dxf::blank::Blank {
            loops,
            bends: vec![],
            zones: vec![],
            min: [0.0, 0.0],
            max,
            ..Default::default()
        };
        let mut feat = super::features::features(&blank);
        minor += feat.minor;
        feat.loops = proj
            .visible
            .iter()
            .chain(proj.smooth.iter())
            .chain(proj.hidden.iter())
            .map(|s| vec![shift_seg(s)])
            .collect();
        feat.max = max;
        let bar_axis = super::bar::axis(solid);
        let mut mids: Vec<[P2; 2]> = Vec::new();
        for axis in 0..2 {
            let axis_w = if axis == 0 { b.r } else { b.u };
            let ords = if axis == 0 {
                &mut feat.xs
            } else {
                &mut feat.ys
            };
            let mid = max[axis] / 2.0;
            let values: Vec<f64> = ords.iter().map(|o| o.value).collect();
            ords.retain(|o| {
                let v = o.value;
                let extent = o.sources.iter().any(|s| s == "extent");
                extent
                    || !values.iter().any(|w| {
                        let d = (w - v).abs();
                        d > SAME && d <= t + SAME && (w - mid).abs() > (v - mid).abs()
                    })
            });
            if let Some(ax) = bar_axis {
                mid_holes(ords, axis, axis_w, ax, max, &mut mids);
            }
            ords.retain(|o| registry.claim(axis_w, o.value + min[axis]));
        }
        feat.marks.extend(mids.iter().copied());
        feat.symmetry = mids;
        // The arrow on the front view: from the viewer's side of the
        // flange's centre, out of the view's box, pointing at it.
        {
            let v0 = &mut views[0];
            let bf = v0.proj.basis;
            let m0 = v0.proj.min;
            let c2 = [dot(fl.centre, bf.r) - m0[0], dot(fl.centre, bf.u) - m0[1]];
            let d2 = bf.xy(mul(fl.n, -1.0));
            let dir = if (d2[0] * d2[0] + d2[1] * d2[1]).sqrt() > 0.2 {
                unit2(d2)
            } else {
                [0.0, -1.0]
            };
            let back = [-dir[0], -dir[1]];
            let mx = v0.feat.max;
            let mut t_exit = f64::INFINITY;
            for k in 0..2 {
                if back[k].abs() > 1e-9 {
                    let edge = if back[k] > 0.0 { mx[k] } else { 0.0 };
                    t_exit = t_exit.min((edge - c2[k]) / back[k]);
                }
            }
            let t_exit = t_exit.max(0.0);
            v0.arrows.push(ViewArrow {
                letter: Place::letter(k),
                exit: [c2[0] + back[0] * t_exit, c2[1] + back[1] * t_exit],
                dir,
                tail: [0.0; 2],
                tip: [0.0; 2],
                at: [0.0; 2],
            });
        }
        views.push(ViewPlan {
            place: Place::Aux(k),
            proj,
            feat,
            angles: vec![],
            tags: vec![],
            arrows: vec![],
            zone: Some(fl.zone.clone()),
            layout: None,
            wall: None,
            margin: [0.0; 4],
        });
    }

    // The isometric, without dimensions.
    let proj = project(solid, topo, bases(Place::Iso), t);
    let mut feat = Features {
        max: [proj.max[0] - proj.min[0], proj.max[1] - proj.min[1]],
        ..Features::default()
    };
    let min = proj.min;
    for s in proj.visible.iter().chain(proj.smooth.iter()) {
        feat.loops.push(vec![match *s {
            Seg::Line { a, b } => Seg::Line {
                a: [a[0] - min[0], a[1] - min[1]],
                b: [b[0] - min[0], b[1] - min[1]],
            },
            Seg::Arc { c, r, start, end } => Seg::Arc {
                c: [c[0] - min[0], c[1] - min[1]],
                r,
                start,
                end,
            },
            Seg::Circle { c, r } => Seg::Circle {
                c: [c[0] - min[0], c[1] - min[1]],
                r,
            },
        }]);
    }
    views.push(ViewPlan {
        place: Place::Iso,
        proj,
        feat,
        angles: vec![],
        tags: vec![],
        arrows: vec![],
        zone: None,
        layout: None,
        wall: None,
        margin: [2.0; 4],
    });
    (views, minor)
}

fn unit2(v: P2) -> P2 {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-12);
    [v[0] / l, v[1] / l]
}

/// Place the angle texts and bend tags of a view at scale `s`, extending
/// its margins; `lo` carries the running dimensions.
fn place_extras(v: &mut ViewPlan, s: f64) {
    let lo = v.layout.as_ref().unwrap();
    let mut obstacles: Vec<P2> = Vec::new();
    for seg in v.feat.loops.iter().flatten() {
        sample(seg, s, &mut obstacles);
    }
    // Centre lines of tubes and side bores, as drawn: a little past the part.
    for m in v.feat.marks.iter().chain(v.feat.symmetry.iter()) {
        let (pa, pb) = ([m[0][0] * s, m[0][1] * s], [m[1][0] * s, m[1][1] * s]);
        let len = dist(pa, pb);
        if len > 1e-6 {
            let u = [(pb[0] - pa[0]) / len, (pb[1] - pa[1]) / len];
            sample_line(
                [pa[0] - u[0] * AXIS_PAST, pa[1] - u[1] * AXIS_PAST],
                [pb[0] + u[0] * AXIS_PAST, pb[1] + u[1] * AXIS_PAST],
                &mut obstacles,
            );
        }
    }
    for ci in &v.feat.circles {
        let (cc, e) = ([ci.c[0] * s, ci.c[1] * s], (ci.r * s + 2.0).max(2.0));
        sample_line([cc[0] - e, cc[1]], [cc[0] + e, cc[1]], &mut obstacles);
        sample_line([cc[0], cc[1] - e], [cc[0], cc[1] + e], &mut obstacles);
    }
    for l in &lo.xs {
        sample_line(
            [l.p, l.from[1] * s],
            [
                l.p,
                -dims::line_reach(l, lo.x_lmax, lo.x_line, lo.x_tick, true),
            ],
            &mut obstacles,
        );
    }
    for l in &lo.ys {
        sample_line(
            [l.from[0] * s, l.p],
            [
                -dims::line_reach(l, lo.y_lmax, lo.y_line, lo.y_tick, false),
                l.p,
            ],
            &mut obstacles,
        );
    }
    dims::overall_lines(&lo.xs, &lo.ys, [lo.x_line, lo.y_line], &mut obstacles);
    let mut boxes: Vec<[f64; 4]> = dims::label_boxes(lo);
    boxes.extend(lo.callouts.iter().map(|c| {
        let tw = font::width(&c.text, H);
        [
            c.at[0] - 0.8,
            c.at[1] - 0.8,
            c.at[0] + tw + 0.8,
            c.at[1] + H + 0.8,
        ]
    }));
    let hit = |bx: [f64; 4], obstacles: &[P2], boxes: &[[f64; 4]]| -> bool {
        obstacles
            .iter()
            .any(|p| p[0] >= bx[0] && p[0] <= bx[2] && p[1] >= bx[1] && p[1] <= bx[3])
            || boxes
                .iter()
                .any(|b| bx[0] < b[2] && b[0] < bx[2] && bx[1] < b[3] && b[1] < bx[3])
    };
    let w = v.feat.max[0] * s;
    let h = v.feat.max[1] * s;
    let mut margin = lo.margin;
    // The wall of a hollow section: its value right of the view, a leader
    // onto the wall, where nothing else stands.
    if let Some((wall, at)) = &mut v.wall {
        let t = format!("t = {}", text::mm(*wall));
        let tw = font::width(&t, H);
        *at = None;
        for frac in [0.3, 0.5, 0.7, 0.15, 0.85] {
            let p = [w + 6.0, h * frac - H / 2.0];
            let bx = [w + 0.6, p[1] - 0.8, p[0] + tw + 0.8, p[1] + H + 0.8];
            if !hit(bx, &obstacles, &boxes) {
                *at = Some(p);
                boxes.push(bx);
                margin[2] = margin[2].max(p[0] + tw + 1.5 - w);
                break;
            }
        }
    }
    // Every angle's extension line at the least radius, before any value
    // is placed: a saw cut's two angles share a corner, and the second's
    // line must not run through the first's value.
    for ang in &v.angles {
        let corner = [ang.corner[0] * s, ang.corner[1] * s];
        // As found: an earlier layout may have turned the legs.
        let a = if ang.c_line {
            [-ang.a[0], -ang.a[1]]
        } else {
            ang.a
        };
        sample_line(
            corner,
            [
                corner[0] + a[0] * (ANGLE_R + 2.0),
                corner[1] + a[1] * (ANGLE_R + 2.0),
            ],
            &mut obstacles,
        );
    }
    for ang in &mut v.angles {
        let corner = [ang.corner[0] * s, ang.corner[1] * s];
        let tw = font::width(&ang.text, H);
        // The same angle lies between both legs turned half round (a saw
        // cut's angle from square, on the cut line's extension): there
        // when the first side has no room.
        // From the legs as found, also when an earlier layout turned them.
        let first = if ang.c_line {
            ([-ang.a[0], -ang.a[1]], [-ang.c[0], -ang.c[1]])
        } else {
            (ang.a, ang.c)
        };
        let legs = |flip: bool| {
            let (a, c) = if flip {
                ([-first.0[0], -first.0[1]], [-first.1[0], -first.1[1]])
            } else {
                first
            };
            let a0 = a[1].atan2(a[0]);
            let mut sweep = c[1].atan2(c[0]) - a0;
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            while sweep < -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
            (a, c, a0, sweep)
        };
        // The value outside the arc: at its middle, else nearer one of its
        // legs, else on the other side, else on a wider arc.
        let mut found: Option<(bool, f64)> = None;
        // A narrow angle (a saw cut's angle from square) sits in the sharp
        // corner of the cut: its value goes first on the turned side, out
        // in the open, and may stand just past a leg.
        let narrow = legs(false).3.abs() < 0.45;
        let sides: [bool; 2] = if narrow { [true, false] } else { [false, true] };
        // The preferred side up to a few rows out, then the other side,
        // then wider on the preferred side.
        let order = (0..4)
            .map(|k| (sides[0], k))
            .chain((0..8).map(|k| (sides[1], k)))
            .chain((4..8).map(|k| (sides[0], k)));
        'fit: for (side, k) in order {
            let r = ANGLE_R + 4.0 * k as f64;
            for flip in [side] {
                let (a, cl, a0, sweep) = legs(flip);
                let fracs: &[f64] = if narrow {
                    &[0.5, 1.6, -0.6]
                } else {
                    &[0.5, 0.25, 0.75]
                };
                for &frac in fracs {
                    let t = a0 + sweep * frac;
                    let dir = [t.cos(), t.sin()];
                    let centre = [
                        corner[0] + dir[0] * (r + 2.5 + tw / 2.0),
                        corner[1] + dir[1] * (r + 2.5 + H / 2.0),
                    ];
                    let at = [centre[0] - tw / 2.0, centre[1] - H / 2.0];
                    let bx = [at[0] - 0.8, at[1] - 0.8, at[0] + tw + 0.8, at[1] + H + 0.8];
                    // Its own extension line grows with the arc.
                    let mut own = Vec::new();
                    sample_line(
                        corner,
                        [corner[0] + a[0] * (r + 2.0), corner[1] + a[1] * (r + 2.0)],
                        &mut own,
                    );
                    if flip {
                        sample_line(
                            corner,
                            [corner[0] + cl[0] * (r + 2.0), corner[1] + cl[1] * (r + 2.0)],
                            &mut own,
                        );
                    }
                    let n = 12;
                    let arc: Vec<P2> = (0..=n)
                        .map(|i| {
                            let t = a0 + sweep * i as f64 / n as f64;
                            [corner[0] + r * t.cos(), corner[1] + r * t.sin()]
                        })
                        .collect();
                    let crosses = own.iter().chain(arc.iter()).any(|p| {
                        boxes
                            .iter()
                            .any(|b| p[0] > b[0] && p[0] < b[2] && p[1] > b[1] && p[1] < b[3])
                    }) || arc[1..n].iter().any(|p| {
                        obstacles
                            .iter()
                            .any(|o| (o[0] - p[0]).abs() < 0.4 && (o[1] - p[1]).abs() < 0.4)
                    });
                    let free = !hit(bx, &obstacles, &boxes) && !hit(bx, &own, &[]) && !crosses;
                    if (flip == sides[0] && k == 0 && frac == 0.5) || free {
                        ang.at = at;
                        ang.box_ = bx;
                    }
                    if free {
                        found = Some((flip, r));
                        break 'fit;
                    }
                }
            }
        }
        let (flip, r) = found.unwrap_or((sides[0], ANGLE_R));
        let (a, c, a0, sweep) = legs(flip);
        ang.a = a;
        ang.c = c;
        ang.c_line = flip;
        ang.radius = r;
        boxes.push(ang.box_);
        // The arc and the extension line are obstacles too.
        let n = 24;
        for i in 0..=n {
            let t = a0 + sweep * i as f64 / n as f64;
            obstacles.push([corner[0] + r * t.cos(), corner[1] + r * t.sin()]);
        }
        sample_line(
            corner,
            [
                corner[0] + ang.a[0] * (r + 2.0),
                corner[1] + ang.a[1] * (r + 2.0),
            ],
            &mut obstacles,
        );
        margin[0] = margin[0].max(1.0 - ang.box_[0]);
        margin[1] = margin[1].max(1.0 - ang.box_[1]);
        margin[2] = margin[2].max(ang.box_[2] + 1.0 - w);
        margin[3] = margin[3].max(ang.box_[3] + 1.0 - h);
    }
    let mut placed: Vec<P2> = Vec::new();
    for tag in &mut v.tags {
        let on = [tag.on_arc[0] * s, tag.on_arc[1] * s];
        let centre = [w / 2.0, h / 2.0];
        let bis = tag
            .dir
            .unwrap_or_else(|| unit2([on[0] - centre[0], on[1] - centre[1]]));
        // Out along the bisector until the circle is clear; when the
        // leader would then run through a dimension's value, the same
        // again along a direction turned a little.
        let mut at = on;
        for turn in [0.0f64, 25.0, -25.0, 50.0, -50.0] {
            let (sn, cs) = turn.to_radians().sin_cos();
            let dir = [bis[0] * cs - bis[1] * sn, bis[0] * sn + bis[1] * cs];
            let mut q = [
                on[0] + dir[0] * (TAG_R + 4.0),
                on[1] + dir[1] * (TAG_R + 4.0),
            ];
            for _ in 0..40 {
                let bx = [q[0] - TAG_R, q[1] - TAG_R, q[0] + TAG_R, q[1] + TAG_R];
                let clash = hit(bx, &obstacles, &boxes)
                    || obstacles.iter().any(|p| dist(*p, q) < TAG_R + 0.4);
                if !clash {
                    break;
                }
                q = [q[0] + dir[0] * 2.0, q[1] + dir[1] * 2.0];
            }
            if turn == 0.0 {
                at = q;
            }
            let mut leader: Vec<P2> = Vec::new();
            sample_line(on, q, &mut leader);
            let through = leader.iter().any(|p| {
                boxes
                    .iter()
                    .any(|b| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3])
            });
            if !through {
                at = q;
                break;
            }
        }
        tag.at = at;
        // A leader through an earlier tag is drawn from that tag instead.
        tag.from = placed
            .iter()
            .filter(|q| seg_point_dist(on, at, **q) < TAG_R + 0.3)
            .max_by(|p, q| dist(on, **p).total_cmp(&dist(on, **q)))
            .copied();
        placed.push(at);
        boxes.push([at[0] - TAG_R, at[1] - TAG_R, at[0] + TAG_R, at[1] + TAG_R]);
        margin[0] = margin[0].max(TAG_R + 1.0 - at[0]);
        margin[1] = margin[1].max(TAG_R + 1.0 - at[1]);
        margin[2] = margin[2].max(at[0] + TAG_R + 1.0 - w);
        margin[3] = margin[3].max(at[1] + TAG_R + 1.0 - h);
    }
    // View arrows: the tip just outside the box, the letter past the tail,
    // pushed further out until clear.
    for ar in &mut v.arrows {
        let exit = [ar.exit[0] * s, ar.exit[1] * s];
        let back = [-ar.dir[0], -ar.dir[1]];
        let tw = font::width(&ar.letter.to_string(), ARROW_H);
        let mut gap = 3.0;
        for _ in 0..30 {
            let tip = [exit[0] + back[0] * gap, exit[1] + back[1] * gap];
            let tail = [tip[0] + back[0] * ARROW_L, tip[1] + back[1] * ARROW_L];
            let lc = [
                tail[0] + back[0] * (ARROW_H / 2.0 + 1.5),
                tail[1] + back[1] * (ARROW_H / 2.0 + 1.5),
            ];
            let bx = [
                lc[0] - tw / 2.0 - 0.5,
                lc[1] - ARROW_H / 2.0 - 0.5,
                lc[0] + tw / 2.0 + 0.5,
                lc[1] + ARROW_H / 2.0 + 0.5,
            ];
            let mut line: Vec<P2> = Vec::new();
            sample_line(tip, tail, &mut line);
            let clash = hit(bx, &obstacles, &boxes)
                || line.iter().any(|p| {
                    boxes
                        .iter()
                        .any(|b| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3])
                });
            if !clash || gap > 60.0 {
                ar.tip = tip;
                ar.tail = tail;
                ar.at = [lc[0] - tw / 2.0, lc[1] - ARROW_H / 2.0];
                boxes.push(bx);
                for q in [tip, tail] {
                    margin[0] = margin[0].max(1.0 - q[0]);
                    margin[1] = margin[1].max(1.0 - q[1]);
                    margin[2] = margin[2].max(q[0] + 1.0 - w);
                    margin[3] = margin[3].max(q[1] + 1.0 - h);
                }
                margin[0] = margin[0].max(1.0 - bx[0]);
                margin[1] = margin[1].max(1.0 - bx[1]);
                margin[2] = margin[2].max(bx[2] + 1.0 - w);
                margin[3] = margin[3].max(bx[3] + 1.0 - h);
                break;
            }
            gap += 2.0;
        }
    }
    if matches!(v.place, Place::Aux(_)) {
        margin[3] += ARROW_H + 2.0;
    }
    v.margin = margin;
}

pub struct Plan {
    pub paper: Paper,
    pub s: f64,
    pub remarks: sheet::Remarks,
    /// Paper origin per view (model (0, 0)), and the isometric's scale.
    pub origins: Vec<P2>,
    pub iso_scale: f64,
    /// The auxiliary views' scale: the main one, or the next that fits.
    pub aux_scale: f64,
}

fn table_h(bends: usize) -> f64 {
    if bends == 0 {
        0.0
    } else {
        TABLE_ROW * (bends as f64 + 1.0)
    }
}

/// Lay the views out in first-angle arrangement and pick sheet and
/// scale.
fn plan(
    views: &mut [ViewPlan],
    notes: &[String],
    bends: usize,
    lang: Lang,
    key: bool,
) -> Result<Plan, String> {
    // The largest scale that fits; when it leaves no room for the
    // pictorial, one of the next two scales that does.
    let first = plan_at(views, notes, bends, lang, key, &SCALES)?;
    if first.iso_scale > 0.0 {
        return Ok(first);
    }
    let at = SCALES
        .iter()
        .position(|x| (*x - first.s).abs() < 1e-12)
        .unwrap_or(0);
    for s in SCALES.iter().skip(at + 1).take(2) {
        if let Ok(p) = plan_at(views, notes, bends, lang, key, &[*s]) {
            if p.iso_scale > 0.0 {
                return Ok(p);
            }
        }
    }
    plan_at(views, notes, bends, lang, key, &[first.s])
}

fn plan_at(
    views: &mut [ViewPlan],
    notes: &[String],
    bends: usize,
    lang: Lang,
    key: bool,
    scales: &[f64],
) -> Result<Plan, String> {
    // The bend table takes the top right corner against the frame.
    let (tw, th) = (
        if bends > 0 {
            TABLE_COLS.iter().sum::<f64>()
        } else {
            0.0
        },
        table_h(bends),
    );
    let n = views.len();
    let iso = n - 1;
    // Auxiliary views go to the cells the principal views leave free:
    // a corner between two used lines first, then a cell beside the
    // front view, then any corner.
    let mut cells: Vec<(usize, usize)> = Vec::new();
    {
        let mut used: Vec<(usize, usize)> = Vec::new();
        for v in views[..iso].iter() {
            let c = match v.place {
                Place::Left => (0, 1),
                Place::Right => (2, 1),
                Place::Above => (1, 0),
                Place::Below => (1, 2),
                _ => (1, 1),
            };
            if !matches!(v.place, Place::Aux(_)) {
                used.push(c);
            }
        }
        let long = views[0].w() > 3.0 * views[0].h();
        let col_used = |c: usize, used: &[(usize, usize)]| used.iter().any(|u| u.0 == c);
        let row_used = |r: usize, used: &[(usize, usize)]| used.iter().any(|u| u.1 == r);
        for v in views[..iso].iter() {
            if !matches!(v.place, Place::Aux(_)) {
                cells.push((9, 9));
                continue;
            }
            // A long part's extra views stack under and over the front
            // view, so every view keeps the sheet's width.
            let order = if long {
                [
                    (1, 2),
                    (1, 0),
                    (2, 2),
                    (0, 2),
                    (2, 0),
                    (0, 0),
                    (2, 1),
                    (0, 1),
                ]
            } else {
                [
                    (2, 2),
                    (0, 2),
                    (2, 0),
                    (0, 0),
                    (1, 2),
                    (1, 0),
                    (2, 1),
                    (0, 1),
                ]
            };
            let pick = order
                .iter()
                .copied()
                .filter(|c| !used.contains(c))
                .find(|&(c, r)| long || (col_used(c, &used) && row_used(r, &used)))
                .or_else(|| order.iter().copied().find(|c| !used.contains(c)))
                .unwrap_or((0, 0));
            used.push(pick);
            cells.push(pick);
        }
    }
    for &s in scales {
        // Every view at the sheet's one scale; only the pictorial may be
        // smaller.
        for s_aux in [s] {
            let sc_of = |p: Place| if matches!(p, Place::Aux(_)) { s_aux } else { s };
            for v in views.iter_mut().take(iso) {
                let sc = sc_of(v.place);
                // The coordinates start past the angle arcs that reach
                // below or left of the view.
                let mut clear = [0.0f64; 2];
                for ang in &v.angles {
                    let corner = [ang.corner[0] * sc, ang.corner[1] * sc];
                    let far = ANGLE_R + 2.0;
                    for d in [
                        ang.a,
                        ang.c,
                        unit2([ang.a[0] + ang.c[0], ang.a[1] + ang.c[1]]),
                    ] {
                        clear[0] = clear[0].max(-(corner[0] + d[0] * far));
                        clear[1] = clear[1].max(-(corner[1] + d[1] * far));
                    }
                }
                let lo = dims::layout_clear(&v.feat, sc, lang, clear);
                v.layout = Some(lo);
                place_extras(v, sc);
            }
            // Beside the bend table the views go under it or left of it:
            // whichever keeps the pictorial, the first when both do.
            let mut pending: Option<Plan> = None;
            for (paper, k) in Paper::ALL.into_iter().flat_map(|p| [(p, 0), (p, 1)]) {
                if k == 0 || th == 0.0 {
                    if let Some(p) = pending.take() {
                        return Ok(p);
                    }
                }
                if k == 1 && th == 0.0 {
                    continue;
                }
                let remarks = sheet::Remarks::with_key(paper, notes, key);
                let area = paper.view_area(remarks.above(paper));
                let [x0, y0, x1, y1] = sheet::beside_corner(area, tw, th)[k];
                let (aw, ah) = (x1 - x0, y1 - y0);
                // Column and row of each view.
                let cell = |i: usize| -> (usize, usize) {
                    match views[i].place {
                        Place::Left => (0, 1),
                        Place::Right => (2, 1),
                        Place::Above => (1, 0),
                        Place::Below => (1, 2),
                        Place::Aux(_) => cells[i],
                        _ => (1, 1),
                    }
                };
                // Cell needs: width = left margin + w·s + right margin.
                let mut col_w = [0.0f64; 4];
                let mut row_h = [0.0f64; 4];
                let mut col_left = [0.0f64; 4];
                let mut row_bottom = [0.0f64; 4];
                let mut col_used = [false; 4];
                let mut row_used = [false; 4];
                for (i, v) in views[..iso].iter().enumerate() {
                    let (c, r) = cell(i);
                    col_used[c] = true;
                    row_used[r] = true;
                    col_left[c] = col_left[c].max(v.margin[0]);
                    row_bottom[r] = row_bottom[r].max(v.margin[1]);
                }
                for (i, v) in views[..iso].iter().enumerate() {
                    let (c, r) = cell(i);
                    let sc = sc_of(v.place);
                    col_w[c] = col_w[c].max(col_left[c] + v.w() * sc + v.margin[2]);
                    row_h[r] = row_h[r].max(row_bottom[r] + v.h() * sc + v.margin[3]);
                }
                let need_w: f64 = (0..3)
                    .filter(|c| col_used[*c])
                    .map(|c| col_w[c])
                    .sum::<f64>()
                    + GAP * (col_used[..3].iter().filter(|u| **u).count() as f64 - 1.0);
                let need_h: f64 = (0..3)
                    .filter(|r| row_used[*r])
                    .map(|r| row_h[r])
                    .sum::<f64>()
                    + GAP * (row_used[..3].iter().filter(|u| **u).count() as f64 - 1.0);
                if need_w > aw || need_h > ah {
                    continue;
                }
                // The isometric takes the biggest room the views leave:
                // a free corner between them, the strip under them or the
                // strip beside them, at the largest scale that fits there
                // (never above the views' own scale).
                let iso_v = &views[iso];
                let iso_sizes =
                    |sc: f64| (iso_v.w() * sc + 4.0, iso_v.h() * sc + 4.0 + ISO_TITLE_H);
                let fit = |w: f64, h: f64| -> f64 {
                    SCALES
                        .iter()
                        .copied()
                        .filter(|sc| *sc <= s + 1e-9 && *sc >= s / 5.0 - 1e-9)
                        .find(|sc| {
                            let (iw, ih) = iso_sizes(*sc);
                            iw <= w && ih <= h
                        })
                        .unwrap_or(0.0)
                };
                #[derive(Clone, Copy, PartialEq)]
                enum Spot {
                    Cell(usize, usize),
                    Under,
                    Beside,
                }
                let mut spots: Vec<(Spot, f64)> = Vec::new();
                for (r, c) in [(2usize, 2usize), (0, 2), (2, 0), (0, 0)] {
                    let taken = (0..iso).any(|i| cell(i) == (c, r));
                    if row_used[r] && col_used[c] && !taken {
                        spots.push((Spot::Cell(r, c), fit(col_w[c], row_h[r])));
                    }
                }
                let wide = need_w / aw >= need_h / ah;
                let under = (Spot::Under, fit(aw, ah - need_h - GAP));
                let beside = (Spot::Beside, fit(aw - need_w - GAP, ah));
                if wide {
                    spots.extend([under, beside]);
                } else {
                    spots.extend([beside, under]);
                }
                let mut spot = spots[0];
                for sp in &spots[1..] {
                    if sp.1 > spot.1 + 1e-12 {
                        spot = *sp;
                    }
                }
                let iso_scale = spot.1;
                let (iw, ih) = if iso_scale > 0.0 {
                    iso_sizes(iso_scale)
                } else {
                    (0.0, 0.0)
                };
                let (block_w, block_h) = match spot.0 {
                    Spot::Under if iso_scale > 0.0 => (need_w.max(iw), need_h + GAP + ih),
                    Spot::Beside if iso_scale > 0.0 => (need_w + GAP + iw, need_h.max(ih)),
                    _ => (need_w, need_h),
                };
                let bx = x0 + (aw - block_w) / 2.0;
                let by = y1 - (ah - block_h) / 2.0;
                // Positions: columns left to right, rows top to bottom.
                let mut col_x = [0.0f64; 4];
                let mut x = match spot.0 {
                    Spot::Under => bx + (block_w - need_w) / 2.0,
                    _ => bx,
                };
                for c in 0..3 {
                    if col_used[c] {
                        col_x[c] = x;
                        x += col_w[c] + GAP;
                    }
                }
                let mut row_y = [0.0f64; 4];
                let mut y = match spot.0 {
                    Spot::Beside => by - (block_h - need_h) / 2.0,
                    _ => by,
                };
                for r in 0..3 {
                    if row_used[r] {
                        row_y[r] = y - row_h[r];
                        y -= row_h[r] + GAP;
                    }
                }
                let mut origins = Vec::with_capacity(n);
                for i in 0..iso {
                    let (c, r) = cell(i);
                    origins.push([col_x[c] + col_left[c], row_y[r] + row_bottom[r]]);
                }
                origins.push(match spot.0 {
                    Spot::Cell(r, c) => [
                        col_x[c] + (col_w[c] - iw) / 2.0 + 2.0,
                        row_y[r] + (row_h[r] - ih) / 2.0 + 2.0,
                    ],
                    Spot::Under => [bx + (block_w - iw) / 2.0 + 2.0, by - block_h + 2.0],
                    Spot::Beside => [bx + need_w + GAP + 2.0, by - (block_h + ih) / 2.0 + 2.0],
                });
                let plan = Plan {
                    paper,
                    s,
                    remarks,
                    origins,
                    iso_scale,
                    aux_scale: s_aux,
                };
                if let Some(p) = pending.take() {
                    if p.iso_scale >= plan.iso_scale {
                        return Ok(p);
                    }
                }
                if k == 0 && th > 0.0 && plan.iso_scale <= 0.0 {
                    pending = Some(plan);
                    continue;
                }
                return Ok(plan);
            }
            if let Some(p) = pending.take() {
                return Ok(p);
            }
        }
    }
    Err("the views fit no sheet, not even A3 at 1:100".into())
}

fn notes(a: &Analysis, minor: usize, lang: Lang) -> Vec<String> {
    // Material, thickness and sizes stand in the title block.
    let mut v = Vec::new();
    if a.wall.is_none() {
        v.push(lang.t("outside_note").to_string());
    }
    if !a.bends.is_empty() {
        let r0 = a.bends[0].r_inner.min(a.bends[0].r_outer);
        if a.bends
            .iter()
            .all(|b| (b.r_inner.min(b.r_outer) - r0).abs() < SAME)
        {
            v.push(format!("{} R{}", lang.t("radius_note"), text::mm(r0)));
        }
        v.push(lang.t("angle_note").to_string());
    }
    if minor > 0 && a.wall.is_none() && !a.bends.is_empty() {
        v.push(lang.t("minor_note_folded").to_string());
    }
    v
}

/// Draw the sheet of one folded part into `doc` and describe it.
pub fn sheet(
    doc: &mut Doc,
    solid: &Solid,
    info: &SheetInfo,
    meta: &Meta,
    lang: Lang,
) -> Result<SheetReport, String> {
    let topo = topology(solid);
    let a = analyse(solid, &topo, info.thickness)?;
    let front = front_basis(solid, &a);
    let (mut views, minor) = plan_views(solid, &topo, &a, front);
    // Overall size along the front frame.
    let mut bbox = [0.0; 3];
    for (k, ax) in [front.r, front.u, front.d].iter().enumerate() {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in &solid.vertices {
            lo = lo.min(dot(*p, *ax));
            hi = hi.max(dot(*p, *ax));
        }
        bbox[k] = hi - lo;
    }
    // Bend zones reach past the vertices by their radius; the front view's
    // extents are exact.
    bbox[0] = views[0].feat.max[0];
    bbox[1] = views[0].feat.max[1];
    if let Some(v) = views
        .iter()
        .find(|v| v.place == Place::Right || v.place == Place::Left)
    {
        bbox[2] = v.feat.max[0];
    } else if let Some(v) = views
        .iter()
        .find(|v| v.place == Place::Below || v.place == Place::Above)
    {
        bbox[2] = v.feat.max[1];
    }
    if let Some((wall, axis)) = a.wall {
        for v in views.iter_mut() {
            if v.place != Place::Iso && dot(v.proj.basis.d, axis).abs() > 0.9999 {
                v.wall = Some((wall, None));
            }
        }
    }
    let bar = if a.bends.is_empty() && super::flat::metal(info.material) {
        super::bar::axis(solid)
    } else {
        None
    };
    if let (None, Some(ax), Some(wall)) = (a.wall, bar, super::bar::hollow_wall(solid)) {
        for v in views.iter_mut() {
            if v.place != Place::Iso && dot(v.proj.basis.d, ax).abs() > 0.9999 {
                v.wall = Some((wall, None));
            }
        }
    }
    let slab = if a.bends.is_empty() && super::flat::metal(info.material) {
        super::bar::plate(solid)
    } else {
        None
    };
    // A disc, nut or foot: its length along its axis.
    let ext_t = super::bar::extrusion(solid).map(|d| super::bar::length(solid, d));
    let plate_t = if a.bends.is_empty() {
        super::bar::plate(solid).map(|p| p.1)
    } else {
        None
    };
    let note_lines = if bar.is_some() {
        vec![lang.t("bar_note").to_string()]
    } else if slab.is_some() {
        Vec::new()
    } else {
        notes(&a, minor, lang)
    };
    let mut note_lines = note_lines;
    if let Some(m) = info.mirror_of {
        note_lines.insert(
            0,
            format!("{}.", lang.t("mirror_of").replace("{}", &m.to_string())),
        );
    }
    let p = plan(
        &mut views,
        &note_lines,
        a.bends.len(),
        lang,
        info.key.is_some(),
    )?;
    let paper = p.paper;
    let s = p.s;
    let mut c = Content::new();
    c.caps_butt_joins_round();
    c.fill_gray(0.0);

    // Title block values.
    let tv = sheet::TitleValues {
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
        scale: text::scale(s),
        material: text::material(info.material, lang),
        thickness: match (a.wall, bar.and_then(|_| super::bar::web(solid))) {
            (Some((w, _)), _) => format!("{} mm", text::mm(w)),
            (None, _) if bar.is_some() && super::bar::hollow_wall(solid).is_some() => format!(
                "{} mm",
                text::mm(super::bar::hollow_wall(solid).unwrap_or(0.0))
            ),
            (None, _) if plate_t.is_some() => {
                format!("{} mm", text::mm(plate_t.unwrap_or(0.0)))
            }
            (None, _) if info.thickness > 0.0 => format!("{} mm", text::mm(info.thickness)),
            (None, Some(w)) => format!("{} mm", text::mm(w)),
            // Glass, wood or stone: its smallest size.
            (None, None) if !super::flat::metal(info.material) => {
                format!("{} mm", text::mm(super::order_size(solid)[2]))
            }
            // A solid bar: across its section (a flat's thickness, a
            // round's diameter), never its length.
            (None, None) if bar.is_some() => format!(
                "{} mm",
                text::mm(bar.map_or(0.0, |ax| super::bar::section_min(solid, ax)))
            ),
            (None, None) if ext_t.is_some() => format!("{} mm", text::mm(ext_t.unwrap_or(0.0))),
            (None, None) => String::new(),
        },
        weight: info
            .weight
            .map(|w| format!("{} kg", super::lists::kg(w)))
            .unwrap_or_default(),
        extents: match (bar, slab) {
            (Some(ax), _) => format!(
                "{}, {} = {}",
                super::bar::section_name(
                    solid,
                    ax,
                    a.wall
                        .map(|w| w.0)
                        .or_else(|| super::bar::hollow_wall(solid)),
                    lang
                ),
                lang.t("bar_length"),
                text::mm(super::bar::length(solid, ax))
            ),
            (None, Some((n, t))) => super::bar::plate_label(solid, n, t, lang),
            (None, None) => format!(
                "{} × {} × {}",
                text::mm(bbox[0]),
                text::mm(bbox[1]),
                text::mm(bbox[2])
            ),
        },
        general: if super::flat::metal(info.material) {
            lang.t("deburr").to_string()
        } else {
            String::new()
        },
        ..sheet::TitleValues::default()
    };
    sheet::title_values(&mut c, paper, lang, &tv);
    let scale_text = text::scale(s);

    // What the title block cannot say, in the remarks cell against it;
    // the bend table in the top right corner against the frame.
    p.remarks.draw(&mut c, paper, lang);
    if let Some(key) = info.key {
        p.remarks.draw_key(&mut c, paper, key);
    }
    let [_, _, fx1, fy1] = paper.frame();
    let th = table_h(a.bends.len());
    let tw: f64 = TABLE_COLS.iter().sum();
    let mut bend_reports = Vec::new();
    if th > 0.0 {
        let tx = fx1 - tw;
        let ty = fy1 - th;
        c.width(NARROW);
        c.rect_stroke(tx, ty, tw, th);
        let heads = ["bend", "angle", "direction", "inside_r"];
        let mut row_y = ty + th - TABLE_ROW;
        let mut x = tx;
        c.line([tx, row_y], [tx + tw, row_y]);
        for (i, k) in heads.iter().enumerate() {
            let (t, h) = sheet::shrink_to(lang.t(k), 2.5, TABLE_COLS[i] - 1.5);
            c.text([x + 0.8, row_y + 1.5], h, 0.0, &t);
            x += TABLE_COLS[i];
            if i + 1 < heads.len() {
                c.line([x, ty], [x, ty + th]);
            }
        }
        for (i, b) in a.bends.iter().enumerate() {
            row_y -= TABLE_ROW;
            if i + 1 < a.bends.len() {
                c.line([tx, row_y], [tx + tw, row_y]);
            }
            let dir = if b.up { lang.t("up") } else { lang.t("down") };
            let r_in = b.r_inner.min(b.r_outer);
            let cells = [
                b.nr.to_string(),
                text::deg(b.angle_deg),
                dir.to_string(),
                text::mm(r_in),
            ];
            let mut x = tx;
            for (j, t) in cells.iter().enumerate() {
                c.text([x + 0.8, row_y + 1.5], 2.5, 0.0, t);
                x += TABLE_COLS[j];
            }
            bend_reports.push(BendReport {
                note: None,
                step: None,
                nr: b.nr,
                id: b.zone.clone(),
                angle_deg: b.angle_deg,
                direction: if b.up { "up" } else { "down" }.into(),
                inside_radius: r_in,
                allowance: 0.0,
            });
        }
    }

    // The views.
    let mut view_reports = Vec::new();
    let mut dimensions = Vec::new();
    let iso = views.len() - 1;
    for (i, view) in views.iter().enumerate() {
        let o = p.origins[i];
        let sv = if i == iso {
            p.iso_scale
        } else if matches!(view.place, Place::Aux(_)) {
            p.aux_scale
        } else {
            s
        };
        if i == iso && sv <= 0.0 {
            continue;
        }
        let pm = |pt: P2| [o[0] + pt[0] * sv, o[1] + pt[1] * sv];
        let min = view.proj.min;
        let shift = |pt: P2| [pt[0] - min[0], pt[1] - min[1]];
        let draw = |c: &mut Content, segs: &[Seg]| {
            // Runs of lines end to end go out as one polyline, thinned to
            // what the paper can show.
            let mut run: Vec<P2> = Vec::new();
            let flush = |c: &mut Content, run: &mut Vec<P2>| {
                if run.len() >= 2 {
                    let t = super::project::thin(run, 0.04);
                    if t.len() >= 2 {
                        c.polyline(&t, false);
                    }
                }
                run.clear();
            };
            // A line drawn twice (the two faces of a thin wall give the
            // same edge, once each way) goes out once: a dashed line back
            // over itself fills its own gaps.
            let mut seen: Vec<(P2, P2)> = Vec::new();
            for seg in segs {
                match *seg {
                    Seg::Line { a, b } => {
                        let (pa, pb) = (pm(shift(a)), pm(shift(b)));
                        if dist(pa, pb) <= 0.02 {
                            continue;
                        }
                        // Only lines long against the tolerance: the short
                        // steps of a sampled ellipse are no repeats.
                        let tol = (dist(pa, pb) / 4.0).min(0.25);
                        if seen.iter().any(|&(x, y)| {
                            (dist(x, pa) < tol && dist(y, pb) < tol)
                                || (dist(x, pb) < tol && dist(y, pa) < tol)
                        }) {
                            continue;
                        }
                        seen.push((pa, pb));
                        if run.last().is_some_and(|l| dist(*l, pa) > 1e-6) {
                            flush(c, &mut run);
                        }
                        if run.is_empty() {
                            run.push(pa);
                        }
                        run.push(pb);
                        continue;
                    }
                    _ => flush(c, &mut run),
                }
                match *seg {
                    Seg::Line { .. } => {}
                    Seg::Arc {
                        c: cc,
                        r,
                        start,
                        end,
                    } => c.arc(pm(shift(cc)), r * sv, start, end),
                    Seg::Circle { c: cc, r } => c.circle(pm(shift(cc)), r * sv),
                }
            }
            flush(c, &mut run);
        };
        if i != iso {
            c.width(NARROW);
            c.dash(&[3.0, 1.0], 0.0);
            draw(&mut c, &view.proj.hidden);
            c.solid();
        }
        // Tangent edges: thinner and light grey, so they do not read as
        // edges of the part.
        c.width(NARROW * 0.7);
        c.stroke_gray(0.6);
        // A tangent line closer than a line's width or two to an outline
        // (the round corners of a thin tube's side) only greys the edge.
        let near = 0.7 / sv;
        let hugs = |a: P2, b: P2| {
            view.proj.visible.iter().any(|v| match *v {
                Seg::Line { a: p, b: q } => {
                    let d = [q[0] - p[0], q[1] - p[1]];
                    let l = d[0].hypot(d[1]);
                    l > 1e-9
                        && [a, b].iter().all(|x| {
                            let w = [x[0] - p[0], x[1] - p[1]];
                            let t = (w[0] * d[0] + w[1] * d[1]) / (l * l);
                            (-0.01..=1.01).contains(&t)
                                && (w[0] * d[1] - w[1] * d[0]).abs() / l < near
                        })
                }
                _ => false,
            })
        };
        let tangents: Vec<Seg> = view
            .proj
            .smooth
            .iter()
            .filter(|sg| !matches!(**sg, Seg::Line { a, b } if hugs(a, b)))
            .cloned()
            .collect();
        draw(&mut c, &tangents);
        c.stroke_gray(0.0);
        c.width(if i == iso { NARROW } else { WIDE });
        draw(&mut c, &view.proj.visible);
        if i != iso {
            // The axis of a round bar or tube: a centre line a little
            // past the part at both ends.
            c.width(NARROW);
            let axes = super::project::centre_axes(solid, &view.proj.basis)
                .into_iter()
                .map(|(a, b)| (pm(shift(a)), pm(shift(b))))
                .chain(view.feat.symmetry.iter().map(|m| (pm(m[0]), pm(m[1]))));
            for (pa, pb) in axes {
                let len = dist(pa, pb);
                if len < 1e-6 {
                    continue;
                }
                let u = [(pb[0] - pa[0]) / len, (pb[1] - pa[1]) / len];
                dims::centre_line(
                    &mut c,
                    [pa[0] - u[0] * AXIS_PAST, pa[1] - u[1] * AXIS_PAST],
                    [pb[0] + u[0] * AXIS_PAST, pb[1] + u[1] * AXIS_PAST],
                );
            }
        }
        if i == iso {
            // A pictorial needs no name; only its scale when it differs.
            let title = if (sv - s).abs() > 1e-9 {
                text::scale(sv)
            } else {
                String::new()
            };
            // Under the picture's lowest point, so a slanted picture keeps
            // its scale beside it, not in the empty corner of its box.
            let low = view
                .proj
                .visible
                .iter()
                .flat_map(|sg| {
                    let (a, b) = super::features::ends(sg);
                    [a, b]
                })
                .map(|pt| pm(shift(pt)))
                .min_by(|a, b| a[1].total_cmp(&b[1]))
                .unwrap_or(o);
            let tw = font::width(&title, 3.5);
            c.text(
                [(low[0] - tw / 2.0).max(o[0]), low[1] - 2.0 - 3.5],
                3.5,
                0.0,
                &title,
            );
            view_reports.push(ViewReport {
                name: Place::Iso.name(),
                r: view.proj.basis.r,
                u: view.proj.basis.u,
                d: view.proj.basis.d,
                origin_world: view.proj.basis.world(min),
                origin: o,
                scale_factor: sv,
                size: view.feat.max,
                angles: vec![],
                tags: vec![],
                partial: None,
            });
            continue;
        }
        let lo = view.layout.as_ref().unwrap();
        dims::draw(lo, &view.feat, &mut c, o);
        if let Place::Aux(k) = view.place {
            let mut title = format!("{} {}", lang.t("view"), Place::letter(k));
            if (sv - s).abs() > 1e-9 {
                title.push(' ');
                title.push_str(&text::scale(sv));
            }
            let top = o[1] + view.feat.max[1] * sv + view.margin[3] - ARROW_H;
            c.text([o[0], top], ARROW_H * 0.7, 0.0, &title);
        }
        // Arrows of auxiliary views (ISO 128-30).
        c.width(NARROW);
        for ar in &view.arrows {
            let tail = [o[0] + ar.tail[0], o[1] + ar.tail[1]];
            let tip = [o[0] + ar.tip[0], o[1] + ar.tip[1]];
            c.line(tail, tip);
            arrow(&mut c, tip, ar.dir);
            c.text(
                [o[0] + ar.at[0], o[1] + ar.at[1]],
                ARROW_H,
                0.0,
                &ar.letter.to_string(),
            );
        }
        // Angle dimensions.
        c.width(NARROW);
        let mut angle_reports = Vec::new();
        for ang in &view.angles {
            let corner = pm(ang.corner);
            let r = ang.radius;
            c.line(
                corner,
                [
                    corner[0] + ang.a[0] * (r + 2.0),
                    corner[1] + ang.a[1] * (r + 2.0),
                ],
            );
            let along_c = [
                ang.corner[0] + ang.c[0] * ang.c_len.min(1e6),
                ang.corner[1] + ang.c[1] * ang.c_len.min(1e6),
            ];
            // A short cut line is drawn on to the arc, so the arc does not hang loose.
            if ang.c_line || dist(corner, pm(along_c)) < r + 1.0 {
                c.line(
                    corner,
                    [
                        corner[0] + ang.c[0] * (r + 2.0),
                        corner[1] + ang.c[1] * (r + 2.0),
                    ],
                );
            }
            let a0 = ang.a[1].atan2(ang.a[0]).to_degrees();
            let a1 = ang.c[1].atan2(ang.c[0]).to_degrees();
            let mut sweep = a1 - a0;
            while sweep > 180.0 {
                sweep -= 360.0;
            }
            while sweep < -180.0 {
                sweep += 360.0;
            }
            let (start, end) = if sweep >= 0.0 { (a0, a1) } else { (a1, a0) };
            c.arc(corner, r, start, end);
            // Arrowheads tangent to the arc at both ends, pointing out.
            for (ang_deg, ccw) in [(start, false), (end, true)] {
                let t = ang_deg.to_radians();
                let tip = [corner[0] + r * t.cos(), corner[1] + r * t.sin()];
                let tangent = if ccw {
                    [-t.sin(), t.cos()]
                } else {
                    [t.sin(), -t.cos()]
                };
                arrow(&mut c, tip, tangent);
            }
            c.text([o[0] + ang.at[0], o[1] + ang.at[1]], H, 0.0, &ang.text);
            if ang.bend > 0 {
                angle_reports.push(AngleReport {
                    bend: ang.bend,
                    value: ang.value,
                    text: ang.text.clone(),
                });
            }
            dimensions.push(DimReport {
                section: None,
                kind: "angle".into(),
                axis: None,
                value: ang.value,
                text: ang.text.clone(),
                count: None,
                sources: vec![format!("bend:{}", ang.bend)],
            });
        }
        // Bend tags.
        let mut tag_nrs = Vec::new();
        for tag in &view.tags {
            let at = [o[0] + tag.at[0], o[1] + tag.at[1]];
            let (on, gap) = match tag.from {
                Some(f) => ([o[0] + f[0], o[1] + f[1]], TAG_R),
                None => (pm(tag.on_arc), 0.0),
            };
            let d = [at[0] - on[0], at[1] - on[1]];
            let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
            if l > TAG_R + gap + 0.6 {
                let u = [d[0] / l, d[1] / l];
                c.line(
                    [on[0] + u[0] * gap, on[1] + u[1] * gap],
                    [at[0] - u[0] * TAG_R, at[1] - u[1] * TAG_R],
                );
            }
            c.circle(at, TAG_R);
            c.text_centred(at[0], at[1] - H / 2.0, H, &tag.nr.to_string());
            tag_nrs.push(tag.nr);
        }
        for (axis, labels) in [("x", &lo.xs), ("y", &lo.ys)] {
            for l in labels {
                dimensions.push(DimReport {
                    section: None,
                    kind: "ordinate".into(),
                    axis: Some(format!("{}:{axis}", view.place.name())),
                    value: l.value,
                    text: l.text.clone(),
                    count: None,
                    sources: l.sources.clone(),
                });
            }
        }
        if let Some((wall, Some(at))) = view.wall {
            let t = format!("t = {}", text::mm(wall));
            let y = o[1] + at[1] + H / 2.0;
            let tip = [o[0] + view.feat.max[0] * sv, y];
            c.width(NARROW);
            c.line([o[0] + at[0] - 0.8, y], tip);
            arrow(&mut c, tip, [-1.0, 0.0]);
            c.text([o[0] + at[0], o[1] + at[1]], H, 0.0, &t);
            dimensions.push(DimReport {
                section: None,
                kind: "wall".into(),
                axis: Some(view.place.name()),
                value: wall,
                text: t,
                count: None,
                sources: vec![],
            });
        }
        for co in &lo.callouts {
            dimensions.push(DimReport {
                section: None,
                kind: co.kind.into(),
                axis: Some(view.place.name()),
                value: co.value,
                text: co.text.clone(),
                count: Some(co.count),
                sources: vec![],
            });
        }
        view_reports.push(ViewReport {
            name: view.place.name(),
            partial: view.zone.clone(),
            r: view.proj.basis.r,
            u: view.proj.basis.u,
            d: view.proj.basis.d,
            origin_world: view.proj.basis.world(min),
            origin: o,
            scale_factor: sv,
            size: view.feat.max,
            angles: angle_reports,
            tags: tag_nrs,
        });
    }

    let (w, h) = paper.size();
    let label = format!("Pos {}", info.index);
    let page = doc.add_page(w, h, &[paper.form_name()], c, &label);
    if let Some(bom) = info.bom_page {
        doc.add_link(page, sheet::id_rect(paper), bom);
    }
    Ok(SheetReport {
        chains: vec![],
        sections: vec![],
        extents: None,
        isometric: None,
        index: info.index,
        label,
        title: info.title.to_string(),
        part_ids: info.part_ids.to_vec(),
        quantity: info.part_ids.len(),
        paper: paper.name().into(),
        scale: scale_text,
        scale_factor: s,
        origin: p.origins[0],
        blank: [bbox[0], bbox[1]],
        material: text::material(info.material, lang),
        thickness: info.thickness,
        dimensions,
        bends: bend_reports,
        kind: "folded".into(),
        size: Some(bbox),
        views: view_reports,
        minor_bound: Some(minor_bound(solid)),
        page: info.page,
        route: String::new(),
        mirror_of: info.mirror_of,
        weight: None,
        cut_length: None,
        area: None,
        holes: None,
    })
}
