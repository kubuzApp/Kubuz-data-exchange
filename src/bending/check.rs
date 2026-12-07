//! Step 1: can each bend be made on its own? The flanges either side of
//! the bend, measured on the blank from the bend's centre line, must rest
//! on the die's shoulders at the end of the stroke; the die is the one
//! nearest the preferred V opening for which they do. Holes too close to
//! a bend, a bend longer than the bed and a blank without a straight edge
//! for the back gauge are reported too.

use super::{dot, len, sub, Finding, PressBrake};
use crate::dxf::blank::{Blank, Seg, P2};
use crate::dxf::engrave::{area, polygon};

/// What step 1 found for one bend.
#[derive(Clone, Debug)]
pub struct BendCheck {
    pub id: String,
    /// The chosen die's V opening, when one fits.
    pub die: Option<f64>,
    /// The longest flat run on either side, from the centre line.
    pub flanges: [f64; 2],
    pub findings: Vec<Finding>,
}

/// The flange a die of opening `v` needs for a fold of `angle_deg`: the
/// flange turns up by half the fold, and its end must still lie on the
/// shoulder, `v / 2` from the middle. Past 120° the last part is closed by
/// flattening, so the 120° figure stands.
pub fn needed_flange(v: f64, angle_deg: f64) -> f64 {
    let half = angle_deg.clamp(0.0, 120.0).to_radians() / 2.0;
    v / 2.0 / half.cos()
}

pub fn check(blank: &Blank, thickness: f64, brake: &PressBrake) -> Vec<BendCheck> {
    let mut loops: Vec<(Vec<P2>, &[Seg])> = blank
        .loops
        .iter()
        .map(|l| (polygon(l), l.as_slice()))
        .collect();
    loops.sort_by(|a, b| area(&b.0).abs().total_cmp(&area(&a.0).abs()));
    let (outline, outline_segs): (Vec<P2>, &[Seg]) = match loops.first() {
        Some((o, segs)) => (o.clone(), segs),
        None => (Vec::new(), &[]),
    };
    let holes: Vec<Vec<P2>> = loops.iter().skip(1).map(|(p, _)| p.clone()).collect();
    let t = thickness.max(0.1);
    let mut dies: Vec<f64> = brake
        .dies
        .iter()
        .copied()
        .filter(|&v| v >= brake.v_range[0] * t - 1e-9 && v <= brake.v_range[1] * t + 1e-9)
        .collect();
    let pref = brake.v_per_thickness * t;
    dies.sort_by(|a, b| (a - pref).abs().total_cmp(&(b - pref).abs()));

    blank
        .bends
        .iter()
        .enumerate()
        .map(|(i, bend)| {
            let mut findings = Vec::new();
            let d = sub(bend.b, bend.a);
            let length = len(d);
            let dir = [d[0] / length.max(1e-12), d[1] / length.max(1e-12)];
            let nrm = [-dir[1], dir[0]];
            let others: Vec<(P2, P2)> = blank
                .bends
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .map(|(_, o)| (o.a, o.b))
                .collect();
            let flanges = [1.0, -1.0].map(|side| {
                (1..10)
                    .filter_map(|k| {
                        let s = k as f64 / 10.0;
                        let q = [bend.a[0] + d[0] * s, bend.a[1] + d[1] * s];
                        let ray = [nrm[0] * side, nrm[1] * side];
                        first_hit(q, ray, &outline, &others)
                    })
                    .fold(0.0f64, f64::max)
            });
            let short = flanges[0].min(flanges[1]);
            let die = dies
                .iter()
                .copied()
                .find(|&v| short >= needed_flange(v, bend.angle_deg) - 1e-6);
            if die.is_none() {
                match dies.iter().copied().reduce(f64::min) {
                    Some(v) => findings.push(Finding {
                        code: "flange-too-short",
                        bend: bend.id.clone(),
                        blocking: true,
                        values: vec![
                            ("flange", short),
                            ("needed", needed_flange(v, bend.angle_deg)),
                            ("die", v),
                        ],
                    }),
                    None => findings.push(Finding {
                        code: "no-die",
                        bend: bend.id.clone(),
                        blocking: true,
                        values: vec![("thickness", thickness)],
                    }),
                }
            }
            if length > brake.bed_length + 1e-6 {
                findings.push(Finding {
                    code: "longer-than-bed",
                    bend: bend.id.clone(),
                    blocking: true,
                    values: vec![("length", length), ("bed", brake.bed_length)],
                });
            }
            let needed = brake.hole_distance * t;
            if let Some(gap) = holes
                .iter()
                .filter_map(|h| hole_gap(h, bend.a, dir, nrm, length))
                .map(|g| g - bend.allowance / 2.0)
                .reduce(f64::min)
            {
                if gap < needed - 1e-6 {
                    findings.push(Finding {
                        code: "hole-near-bend",
                        bend: bend.id.clone(),
                        blocking: false,
                        values: vec![("distance", gap.max(0.0)), ("needed", needed)],
                    });
                }
            }
            if !has_gauge_edge(outline_segs, dir) {
                findings.push(Finding {
                    code: "no-gauge-edge",
                    bend: bend.id.clone(),
                    blocking: false,
                    values: Vec::new(),
                });
            }
            BendCheck {
                id: bend.id.clone(),
                die,
                flanges,
                findings,
            }
        })
        .collect()
}

/// Distance along `ray` from `q` to the first outline edge or other bend
/// line it meets.
fn first_hit(q: P2, ray: P2, outline: &[P2], others: &[(P2, P2)]) -> Option<f64> {
    let edges = (0..outline.len()).map(|k| (outline[k], outline[(k + 1) % outline.len()]));
    edges
        .chain(others.iter().copied())
        .filter_map(|(a, b)| ray_hit(q, ray, a, b))
        .filter(|&t| t > 1e-6)
        .reduce(f64::min)
}

fn ray_hit(q: P2, r: P2, a: P2, b: P2) -> Option<f64> {
    let e = sub(b, a);
    let den = r[0] * e[1] - r[1] * e[0];
    if den.abs() < 1e-12 {
        return None;
    }
    let w = sub(a, q);
    let t = (w[0] * e[1] - w[1] * e[0]) / den;
    let u = (w[0] * r[1] - w[1] * r[0]) / den;
    (-1e-9..=1.0 + 1e-9).contains(&u).then_some(t)
}

/// The closest a hole comes to the bend's centre line, among its points
/// beside the bend. A hole across the line is a relief, not a fault.
fn hole_gap(hole: &[P2], a: P2, dir: P2, nrm: P2, length: f64) -> Option<f64> {
    let beside: Vec<f64> = hole
        .iter()
        .filter(|p| {
            let s = dot(sub(**p, a), dir);
            (-1e-6..=length + 1e-6).contains(&s)
        })
        .map(|p| dot(sub(*p, a), nrm))
        .collect();
    let (lo, hi) = beside
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &w| (lo.min(w), hi.max(w)));
    if beside.is_empty() || (lo < 0.0 && hi > 0.0) {
        return None;
    }
    Some(lo.abs().min(hi.abs()))
}

/// A straight outline edge, at least 10 mm, parallel to the bend: what
/// the back gauge's fingers rest against.
fn has_gauge_edge(outline: &[Seg], dir: P2) -> bool {
    outline.iter().any(|seg| match *seg {
        Seg::Line { a, b } => {
            let e = sub(b, a);
            let l = len(e);
            l >= 10.0 && (e[0] * dir[1] - e[1] * dir[0]).abs() / l < 0.0175
        }
        _ => false,
    })
}
