//! The cross-section of a part whose bends all run parallel, and whether
//! a stroke of the press runs the part into the tools.
//!
//! The section is the sheet's middle line across the bend lines: a chain
//! of straight runs between the bend positions, each bend a sharp kink of
//! its signed fold angle once it is made, flat before. For a stroke the
//! bend sits in the middle of the die, the sheet is turned so the fold
//! closes upward around the punch, and both sides rise by half the fold.
//! At a third, two thirds and the end of the stroke every point of the
//! sheet, grown by half the thickness and half a millimetre, is held
//! against the punch, the upper beam, the die and the lower beam.

use super::PressBrake;

#[derive(Clone, Debug)]
pub struct Section {
    /// Along the section: the blank's first edge, each stroke's bend
    /// position in order, the last edge.
    pub knots: Vec<f64>,
    /// Per stroke, the signed fold in radians (positive folds up).
    pub turns: Vec<f64>,
}

/// What a stroke runs into, if anything.
pub fn stroke_hits(
    sec: &Section,
    formed: &[bool],
    k: usize,
    brake: &PressBrake,
    thickness: f64,
    die: f64,
) -> Option<&'static str> {
    let theta = sec.turns[k];
    let p = &brake.punch;
    if std::f64::consts::PI - theta.abs() < p.tip_angle_deg.to_radians() - 1e-9 {
        return Some("punch");
    }
    let sign = theta.signum();
    let c = thickness / 2.0 + 0.5;
    for f in [1.0 / 3.0, 2.0 / 3.0, 1.0] {
        let half = theta.abs() * f / 2.0;
        let right = chain(sec, formed, k, half, sign, true);
        let left = chain(sec, formed, k, std::f64::consts::PI - half, sign, false);
        for side in [&right, &left] {
            for (n, w) in side.windows(2).enumerate() {
                if let Some(hit) = segment_hits(w[0], w[1], n == 0, brake, c, thickness, die) {
                    return Some(hit);
                }
            }
        }
    }
    None
}

/// The points of one side of stroke `k`, from the bend outward, starting
/// at `heading`. Made bends turn by their fold; seen from the other side
/// the turn is reversed. `sign` turns the sheet over for a downward fold.
fn chain(
    sec: &Section,
    formed: &[bool],
    k: usize,
    heading: f64,
    sign: f64,
    right: bool,
) -> Vec<[f64; 2]> {
    let mut pts = vec![[0.0, 0.0]];
    let mut h = heading;
    let (mut x, mut y) = (0.0, 0.0);
    let m = sec.turns.len();
    let mut i = k;
    loop {
        let (from, to) = if right {
            (sec.knots[i + 1], sec.knots[i + 2])
        } else {
            (sec.knots[i + 1], sec.knots[i])
        };
        let l = (to - from).abs();
        x += l * h.cos();
        y += l * h.sin();
        pts.push([x, y]);
        if right {
            if i + 1 >= m {
                break;
            }
            i += 1;
            if formed[i] {
                h += sec.turns[i] * sign;
            }
        } else {
            if i == 0 {
                break;
            }
            i -= 1;
            if formed[i] {
                h -= sec.turns[i] * sign;
            }
        }
    }
    pts
}

fn segment_hits(
    a: [f64; 2],
    b: [f64; 2],
    adjacent: bool,
    brake: &PressBrake,
    c: f64,
    t: f64,
    die: f64,
) -> Option<&'static str> {
    let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let n = (l / 2.0).ceil().max(1.0) as usize;
    let p = &brake.punch;
    let tan = (p.tip_angle_deg.to_radians() / 2.0).tan();
    let die_half = brake.die_width(die) / 2.0;
    let beam_half = brake.beam_width / 2.0;
    for s in 0..=n {
        let f = s as f64 / n as f64;
        let (x, y) = (a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f);
        let ax = x.abs();
        let top = y - t / 2.0;
        if top > p.height - c && ax < beam_half + c {
            return Some("beam");
        }
        if adjacent {
            continue;
        }
        if top > 0.0 && top < p.height && ax < (top * tan).min(p.width / 2.0) + c {
            return Some("punch");
        }
        let in_groove = ax < die / 2.0 && y > -die / 2.0;
        if y < -0.5 && y > -brake.die_height && ax < die_half + c && !in_groove {
            return Some("die");
        }
        if y < -brake.die_height + c && ax < beam_half + c {
            return Some("table");
        }
    }
    None
}
