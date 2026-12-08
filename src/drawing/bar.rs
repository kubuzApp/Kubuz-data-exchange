//! Straight bars, tubes and sections cut to length: one way to draw them.
//!
//! The kernel builds a profile as a section swept along a straight axis,
//! cut square or on a mitre at each end, with holes. Its sheet says that
//! and nothing else: the length over the long points, the saw angles, the
//! holes from one end and the section with its name.

use crate::view::{Solid, Surface};

use super::project::{dot, norm};

type P3 = [f64; 3];

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: P3) -> P3 {
    let n = norm(v);
    [v[0] / n, v[1] / n, v[2] / n]
}

fn skin(role: &str) -> bool {
    role == "outerSkin" || role == "innerSkin"
}

fn plane_normal(solid: &Solid, fi: usize) -> Option<P3> {
    let f = &solid.faces[fi];
    match solid.surfaces.get(f.surface)? {
        Surface::Plane { normal, .. } => {
            let n = unit(*normal);
            Some(if f.same_sense {
                n
            } else {
                [-n[0], -n[1], -n[2]]
            })
        }
        _ => None,
    }
}

fn extent(solid: &Solid, d: P3) -> f64 {
    let (lo, hi) = solid
        .vertices
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            let x = dot(*p, d);
            (lo.min(x), hi.max(x))
        });
    hi - lo
}

/// The direction a straight bar runs in: every skin face is a plane that
/// holds it or a cylinder about it. A plate (two parallel skins), a short
/// rolled ring and a slice thinner than half its section (a cap, an end
/// plate: see [`plate`]) are not bars.
pub fn axis(solid: &Solid) -> Option<P3> {
    prism(solid).filter(|&d| !slice(solid, d) && squat(solid, d).is_none())
}

/// A cap or end plate the kernel built as a bar cut short: its normal and
/// thickness. The shop cuts it from plate, so it is drawn and listed as one.
pub fn plate(solid: &Solid) -> Option<(P3, f64)> {
    let d = prism(solid)?;
    if slice(solid, d) {
        return Some((d, extent(solid, d)));
    }
    squat(solid, d)
}

/// A flat bar shorter than three times its width (a base plate, a hinge
/// plate) is cut from plate, not sawn: its thin side's normal and the
/// thickness.
fn squat(solid: &Solid, d: P3) -> Option<(P3, f64)> {
    let planes = (0..solid.faces.len())
        .filter(|&i| skin(&solid.faces[i].role))
        .filter(|&i| plane_normal(solid, i).is_some())
        .count();
    if planes != 4 || solid.faces.iter().any(|f| f.role == "innerSkin") {
        return None;
    }
    let (a, b) = section_axes(solid, d)?;
    let mut dirs = [
        (d, extent(solid, d)),
        (a, extent(solid, a)),
        (b, extent(solid, b)),
    ];
    dirs.sort_by(|x, y| x.1.total_cmp(&y.1));
    let [(n, t), (_, mid), (_, long)] = dirs;
    (t < 0.5 * mid && long < 3.0 * mid).then_some((n, t))
}

/// A round disc smaller than this is a bolt head, a nut or a washer, not
/// a part cut from plate.
const MIN_DISC: f64 = 20.0;

/// The radius of a solid round section: every skin a cylinder.
fn round(solid: &Solid) -> Option<f64> {
    let mut r: Option<f64> = None;
    for i in 0..solid.faces.len() {
        match solid.faces[i].role.as_str() {
            "innerSkin" => return None,
            "outerSkin" => r = Some(cylinder(solid, i)?.1.max(r.unwrap_or(0.0))),
            _ => {}
        }
    }
    r
}

/// A short solid round part that is neither a bar nor a plate: a bolt
/// head, a nut, a washer.
pub fn solid_round(solid: &Solid) -> bool {
    round(solid).is_some()
}

fn slice(solid: &Solid, d: P3) -> bool {
    if solid.faces.iter().any(|f| f.role == "innerSkin") {
        return false;
    }
    if let Some(r) = round(solid) {
        return extent(solid, d) < r;
    }
    let Some((a, b)) = section_axes(solid, d) else {
        return false;
    };
    extent(solid, d) < 0.5 * extent(solid, a).min(extent(solid, b))
}

/// The straight prism's direction, bar or slice; see [`axis`].
pub fn prism(solid: &Solid) -> Option<P3> {
    extruded(solid, true)
}

/// The direction of any straight extrusion, a short round one (a disc,
/// a nut, a foot) too: what its weight is measured along.
pub fn extrusion(solid: &Solid) -> Option<P3> {
    extruded(solid, false)
}

fn extruded(solid: &Solid, bars_only: bool) -> Option<P3> {
    let skins: Vec<usize> = (0..solid.faces.len())
        .filter(|&i| skin(&solid.faces[i].role))
        .collect();
    if skins.len() < 3 && !skins.iter().any(|&i| cylinder(solid, i).is_some()) {
        return None;
    }
    let mut d: Option<P3> = skins.iter().find_map(|&i| cylinder(solid, i).map(|c| c.0));
    if d.is_none() {
        let normals: Vec<P3> = skins
            .iter()
            .filter_map(|&i| plane_normal(solid, i))
            .collect();
        'outer: for (k, a) in normals.iter().enumerate() {
            for b in &normals[k + 1..] {
                let c = cross(*a, *b);
                if norm(c) > 1e-3 {
                    d = Some(unit(c));
                    break 'outer;
                }
            }
        }
    }
    let d = d?;
    for &i in &skins {
        if let Some(n) = plane_normal(solid, i) {
            if dot(n, d).abs() > 1e-4 {
                return None;
            }
        } else if let Some((ax, _)) = cylinder(solid, i) {
            if dot(ax, d).abs() < 1.0 - 1e-6 {
                return None;
            }
        } else {
            return None;
        }
    }
    // Two skins a sheet's thickness apart with free long edges are a
    // folded sheet, not a tube: a tube's section closes.
    let inner = skins.iter().any(|&i| solid.faces[i].role == "innerSkin");
    let long_edge = (0..solid.faces.len()).any(|i| {
        solid.faces[i].role == "wall"
            && plane_normal(solid, i).is_some_and(|n| dot(n, d).abs() < 1e-3)
    });
    if inner && long_edge {
        return None;
    }
    let round_only = skins.iter().all(|&i| cylinder(solid, i).is_some());
    if round_only && bars_only {
        // A rolled sheet is open along its seam; a bar or tube closes.
        let topo = super::project::topology(solid);
        if super::project::rounds(solid, &topo, &["outerSkin"]).is_empty() {
            return None;
        }
        let r = skins
            .iter()
            .filter_map(|&i| cylinder(solid, i).map(|c| c.1))
            .fold(0.0, f64::max);
        let hollow = skins.iter().any(|&i| solid.faces[i].role == "innerSkin");
        let len = extent(solid, d);
        if (hollow && len < 3.0 * r) || (len < r && 2.0 * r < MIN_DISC) {
            return None;
        }
    }
    Some(d)
}

fn cylinder(solid: &Solid, fi: usize) -> Option<(P3, f64)> {
    match solid.surfaces.get(solid.faces[fi].surface)? {
        Surface::Cylinder { axis, radius, .. } => Some((unit(*axis), *radius)),
        _ => None,
    }
}

/// The directions to look along to see each mitre on its true angle:
/// square to the bar and to the cut's normal. One per distinct plane.
pub fn mitre_views(solid: &Solid, ax: P3) -> Vec<P3> {
    let mut out: Vec<P3> = Vec::new();
    for fi in 0..solid.faces.len() {
        if skin(&solid.faces[fi].role) {
            continue;
        }
        let Some(n) = plane_normal(solid, fi) else {
            continue;
        };
        let c = dot(n, ax).abs();
        if !(0.01..=0.9999).contains(&c) {
            continue;
        }
        let v = unit(cross(ax, n));
        if !out.iter().any(|o| dot(*o, v).abs() > 0.9999) {
            out.push(v);
        }
    }
    out
}

/// What the shop calls the section, from its skins: a flat or square
/// bar, a hollow section, a round bar or tube, an angle, a channel.
pub fn section_name(solid: &Solid, ax: P3, wall: Option<f64>, lang: super::text::Lang) -> String {
    let mm = super::text::mm;
    let outer: Vec<usize> = (0..solid.faces.len())
        .filter(|&i| solid.faces[i].role == "outerSkin")
        .collect();
    let inner: Vec<usize> = (0..solid.faces.len())
        .filter(|&i| solid.faces[i].role == "innerSkin")
        .collect();
    let normals: Vec<P3> = outer
        .iter()
        .filter_map(|&i| plane_normal(solid, i))
        .collect();
    let radius = |faces: &[usize]| {
        faces
            .iter()
            .filter_map(|&i| cylinder(solid, i).map(|c| c.1))
            .fold(0.0, f64::max)
    };
    if normals.is_empty() {
        let (r, ri) = (radius(&outer), radius(&inner));
        return if ri > 0.0 {
            format!("{} ⌀{} × {}", lang.t("bar_tube"), mm(2.0 * r), mm(r - ri))
        } else {
            format!("{} ⌀{}", lang.t("bar_round"), mm(2.0 * r))
        };
    }
    let (big, side) = section_axes(solid, ax).unwrap_or((normals[0], unit(cross(ax, normals[0]))));
    let (a, b) = (extent(solid, big), extent(solid, side));
    let t = web(solid);
    let (hi, lo) = if a >= b { (a, b) } else { (b, a) };
    let tapered = normals.iter().any(|n| {
        let c = dot(*n, big).abs();
        c > 0.01 && c < 0.9999
    });
    let sq = (hi - lo).abs() < 0.05;
    match (normals.len(), inner.is_empty(), wall) {
        (_, false, Some(t)) => format!("{} {} × {} × {}", lang.t("bar_box"), mm(hi), mm(lo), mm(t)),
        (4, true, _) if sq => format!("{} {}", lang.t("bar_square"), mm(hi)),
        (4, true, _) => format!("{} {} × {}", lang.t("bar_flat"), mm(hi), mm(lo)),
        (8, true, _) if tapered => format!("UPN {}", mm(hi)),
        (_, true, _) if t.and_then(|t| trade_name(hi, lo, t)).is_some() => {
            t.and_then(|t| trade_name(hi, lo, t)).unwrap_or_default()
        }
        (n, true, _) => {
            let kind = match n {
                6 => "bar_angle",
                8 => "bar_channel",
                _ => "bar_section",
            };
            match t {
                Some(t) => format!("{} {} × {} × {}", lang.t(kind), mm(hi), mm(lo), mm(t)),
                None => format!("{} {} × {}", lang.t(kind), mm(hi), mm(lo)),
            }
        }
        _ => format!("{} {} × {}", lang.t("bar_section"), mm(hi), mm(lo)),
    }
}

/// Rolled I and H sections by height, flange width and web (EN 10365,
/// mm): a section that matches one is named by it.
const ROLLED: &[(&str, f64, f64, f64)] = &[
    ("IPE 80", 80.0, 46.0, 3.8),
    ("IPE 100", 100.0, 55.0, 4.1),
    ("IPE 120", 120.0, 64.0, 4.4),
    ("IPE 140", 140.0, 73.0, 4.7),
    ("IPE 160", 160.0, 82.0, 5.0),
    ("IPE 180", 180.0, 91.0, 5.3),
    ("IPE 200", 200.0, 100.0, 5.6),
    ("IPE 220", 220.0, 110.0, 5.9),
    ("IPE 240", 240.0, 120.0, 6.2),
    ("IPE 270", 270.0, 135.0, 6.6),
    ("IPE 300", 300.0, 150.0, 7.1),
    ("IPE 330", 330.0, 160.0, 7.5),
    ("IPE 360", 360.0, 170.0, 8.0),
    ("IPE 400", 400.0, 180.0, 8.6),
    ("IPE 450", 450.0, 190.0, 9.4),
    ("IPE 500", 500.0, 200.0, 10.2),
    ("HEA 100", 96.0, 100.0, 5.0),
    ("HEA 120", 114.0, 120.0, 5.0),
    ("HEA 140", 133.0, 140.0, 5.5),
    ("HEA 160", 152.0, 160.0, 6.0),
    ("HEA 180", 171.0, 180.0, 6.0),
    ("HEA 200", 190.0, 200.0, 6.5),
    ("HEA 220", 210.0, 220.0, 7.0),
    ("HEA 240", 230.0, 240.0, 7.5),
    ("HEA 260", 250.0, 260.0, 7.5),
    ("HEA 280", 270.0, 280.0, 8.0),
    ("HEA 300", 290.0, 300.0, 8.5),
    ("HEA 320", 310.0, 300.0, 9.0),
    ("HEA 340", 330.0, 300.0, 9.5),
    ("HEA 360", 350.0, 300.0, 10.0),
    ("HEA 400", 390.0, 300.0, 11.0),
    ("HEA 450", 440.0, 300.0, 11.5),
    ("HEA 500", 490.0, 300.0, 12.0),
    ("HEB 100", 100.0, 100.0, 6.0),
    ("HEB 120", 120.0, 120.0, 6.5),
    ("HEB 140", 140.0, 140.0, 7.0),
    ("HEB 160", 160.0, 160.0, 8.0),
    ("HEB 180", 180.0, 180.0, 8.5),
    ("HEB 200", 200.0, 200.0, 9.0),
    ("HEB 220", 220.0, 220.0, 9.5),
    ("HEB 240", 240.0, 240.0, 10.0),
    ("HEB 260", 260.0, 260.0, 10.0),
    ("HEB 280", 280.0, 280.0, 10.5),
    ("HEB 300", 300.0, 300.0, 11.0),
    ("HEB 320", 320.0, 300.0, 11.5),
    ("HEB 340", 340.0, 300.0, 12.0),
    ("HEB 360", 360.0, 300.0, 12.5),
    ("HEB 400", 400.0, 300.0, 13.5),
];

/// The trade name of a rolled section `a` × `b` with web `t`, in either
/// order of its two sides.
fn trade_name(a: f64, b: f64, t: f64) -> Option<String> {
    let near = |x: f64, y: f64| (x - y).abs() <= 0.3;
    ROLLED
        .iter()
        .find(|(_, h, w, tw)| {
            near(t, *tw) && ((near(a, *h) && near(b, *w)) || (near(a, *w) && near(b, *h)))
        })
        .map(|(n, _, _, _)| n.to_string())
}

/// The bar as the lists and the title block name it, the same on both:
/// its section with the wall of a hollow one, and its length.
pub fn label(solid: &Solid, ax: P3, lang: super::text::Lang) -> String {
    let topo = super::project::topology(solid);
    let wall = super::folded::analyse(solid, &topo, 0.0)
        .ok()
        .and_then(|a| a.wall.map(|w| w.0))
        .or_else(|| hollow_wall(solid));
    format!(
        "{}, {} = {}",
        section_name(solid, ax, wall, lang),
        lang.t("bar_length"),
        super::text::mm(length(solid, ax))
    )
}

/// A plate cut from a bar ([`plate`]): `Plaat 50 × 50 × 4`.
pub fn plate_label(solid: &Solid, n: P3, t: f64, lang: super::text::Lang) -> String {
    let mm = super::text::mm;
    if let Some(r) = round(solid) {
        return format!("{} ⌀{} × {}", lang.t("plate"), mm(2.0 * r), mm(t));
    }
    let (a, b) = section_axes(solid, n).unwrap_or(([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
    let (x, y) = (extent(solid, a), extent(solid, b));
    let (hi, lo) = if x >= y { (x, y) } else { (y, x) };
    format!("{} {} × {} × {}", lang.t("plate"), mm(hi), mm(lo), mm(t))
}

/// The two directions across the bar the section is measured along: of
/// the outer skins' normals, the one whose box round the section is the
/// smallest, and the direction square to it. The sheet's views look along
/// the same ones.
pub fn section_axes(solid: &Solid, ax: P3) -> Option<(P3, P3)> {
    (0..solid.faces.len())
        .filter(|&i| solid.faces[i].role == "outerSkin")
        .filter_map(|i| plane_normal(solid, i))
        .map(|n| (n, unit(cross(ax, n))))
        .min_by(|x, y| {
            let area = |(a, b): &(P3, P3)| extent(solid, *a) * extent(solid, *b);
            area(x).total_cmp(&area(y))
        })
}

/// The smallest size across the bar: a flat bar's thickness, a round
/// bar's diameter.
pub fn section_min(solid: &Solid, ax: P3) -> f64 {
    match section_axes(solid, ax) {
        Some((a, b)) => extent(solid, a).min(extent(solid, b)),
        None => {
            let t = if ax[2].abs() < 0.9 {
                [0.0, 0.0, 1.0]
            } else {
                [1.0, 0.0, 0.0]
            };
            let u = unit(cross(ax, t));
            // A round section's vertices may lie on its seam only.
            let topo = super::project::topology(solid);
            super::project::rounds(solid, &topo, &["outerSkin"])
                .iter()
                .map(|r| 2.0 * r.radius)
                .fold(extent(solid, u), f64::max)
        }
    }
}

/// The wall of an open section: the least distance between two outer
/// skins that face away from each other.
pub fn web(solid: &Solid) -> Option<f64> {
    let planes: Vec<(P3, f64)> = (0..solid.faces.len())
        .filter(|&i| solid.faces[i].role == "outerSkin")
        .filter_map(|i| {
            let n = plane_normal(solid, i)?;
            match solid.surfaces.get(solid.faces[i].surface)? {
                Surface::Plane { origin, .. } => Some((n, dot(*origin, n))),
                _ => None,
            }
        })
        .collect();
    let mut best: Option<f64> = None;
    for (k, (na, da)) in planes.iter().enumerate() {
        for (nb, db) in &planes[k + 1..] {
            if dot(*na, *nb) < -0.9999 {
                let gap = (da + db).abs();
                if gap > 0.1 && best.is_none_or(|b| gap < b) {
                    best = Some(gap);
                }
            }
        }
    }
    best
}

/// The wall of a closed box section with sharp corners, which the folded
/// analysis leaves out: the least gap between an outer skin plane and an
/// inner skin plane facing back at it.
pub fn hollow_wall(solid: &Solid) -> Option<f64> {
    let planes = |role: &str| -> Vec<(P3, P3)> {
        (0..solid.faces.len())
            .filter(|&i| solid.faces[i].role == role)
            .filter_map(|i| {
                let n = plane_normal(solid, i)?;
                match solid.surfaces.get(solid.faces[i].surface)? {
                    Surface::Plane { origin, .. } => Some((n, *origin)),
                    _ => None,
                }
            })
            .collect()
    };
    let inner = planes("innerSkin");
    let mut best: Option<f64> = None;
    for (n, o) in planes("outerSkin") {
        for (m, q) in &inner {
            if dot(n, *m) < -0.9999 {
                let gap = (dot(o, n) - dot(*q, n)).abs();
                if gap > 0.1 && best.is_none_or(|b| gap < b) {
                    best = Some(gap);
                }
            }
        }
    }
    best
}

/// The bar's length over its long points.
pub fn length(solid: &Solid, ax: P3) -> f64 {
    extent(solid, ax)
}

/// The bar's volume in mm³, from its end cuts: a prism cut by planes holds
/// the section's area times the distance between the cuts' centroids
/// along the axis (the divergence of x·d over the closed skin). The skins
/// add nothing; the bores of the holes are left in, as a saw list's
/// kg per metre leaves them in.
pub fn volume(solid: &Solid, ax: P3) -> Option<f64> {
    let mut v = 0.0;
    let mut ends = 0;
    for fi in 0..solid.faces.len() {
        if skin(&solid.faces[fi].role) {
            continue;
        }
        let Some(n) = plane_normal(solid, fi) else {
            continue;
        };
        let c = dot(n, ax);
        if c.abs() < 0.01 {
            continue;
        }
        let (area, centroid) = planar_area(solid, fi, n)?;
        v += dot(centroid, ax) * c * area;
        ends += 1;
    }
    (ends >= 2 && v > 0.0).then_some(v)
}

/// A planar face's area and centroid from its loops, holes taken out.
fn planar_area(solid: &Solid, fi: usize, n: P3) -> Option<(f64, P3)> {
    let mut total = 0.0;
    let mut moment = [0.0; 3];
    for lp in &solid.faces[fi].loops {
        let mut pts: Vec<P3> = Vec::new();
        for le in lp {
            let mut s = super::project::sample_edge(solid, le.edge, 2.0).pts;
            if !le.forward {
                s.reverse();
            }
            pts.extend(s.into_iter().skip(usize::from(!pts.is_empty())));
        }
        if pts.len() < 3 {
            continue;
        }
        let o = pts[0];
        for k in 1..pts.len() - 1 {
            let a = [pts[k][0] - o[0], pts[k][1] - o[1], pts[k][2] - o[2]];
            let b = [
                pts[k + 1][0] - o[0],
                pts[k + 1][1] - o[1],
                pts[k + 1][2] - o[2],
            ];
            let t = dot(cross(a, b), n) / 2.0;
            total += t;
            for i in 0..3 {
                moment[i] += t * (o[i] + pts[k][i] + pts[k + 1][i]) / 3.0;
            }
        }
    }
    if total.abs() < 1e-9 {
        return None;
    }
    let c = [moment[0] / total, moment[1] / total, moment[2] / total];
    Some((total.abs(), c))
}

#[cfg(test)]
mod trade_tests {
    use super::trade_name;

    #[test]
    fn rolled_sections_by_trade_name() {
        assert_eq!(trade_name(310.0, 300.0, 9.0).as_deref(), Some("HEA 320"));
        assert_eq!(trade_name(300.0, 310.0, 9.0).as_deref(), Some("HEA 320"));
        assert_eq!(trade_name(200.0, 100.0, 5.6).as_deref(), Some("IPE 200"));
        assert_eq!(trade_name(200.0, 200.0, 9.0).as_deref(), Some("HEB 200"));
        assert_eq!(trade_name(310.0, 300.0, 12.0), None);
    }
}
