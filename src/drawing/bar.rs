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
/// holds it or a cylinder about it. A plate (two parallel skins) and a
/// short rolled ring are not bars.
pub fn axis(solid: &Solid) -> Option<P3> {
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
    if round_only {
        // A rolled sheet is open along its seam; a bar or tube closes.
        let topo = super::project::topology(solid);
        if super::project::rounds(solid, &topo, &["outerSkin"]).is_empty() {
            return None;
        }
        let r = skins
            .iter()
            .filter_map(|&i| cylinder(solid, i).map(|c| c.1))
            .fold(0.0, f64::max);
        if extent(solid, d) < 3.0 * r {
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
    // The section's two main directions: the first face's normal and the
    // one square to it and the bar.
    let big = normals[0];
    let side = unit(cross(ax, big));
    let (a, b) = (extent(solid, big), extent(solid, side));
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
        (6, true, _) => format!("{} {} × {}", lang.t("bar_angle"), mm(hi), mm(lo)),
        (8, true, _) if tapered => format!("UPN {}", mm(hi)),
        (8, true, _) => format!("{} {} × {}", lang.t("bar_channel"), mm(hi), mm(lo)),
        _ => format!("{} {} × {}", lang.t("bar_section"), mm(hi), mm(lo)),
    }
}

/// The bar's length over its long points.
pub fn length(solid: &Solid, ax: P3) -> f64 {
    extent(solid, ax)
}
