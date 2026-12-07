//! Step 2: an order for a part whose bends all run parallel. Bends on one
//! line with the same fold are one stroke. The search tries the outermost
//! stroke first and, among strokes equally far out, one that keeps the
//! sheet the same side up; each stroke is checked against the tools in
//! its section ([`super::section`]), and a dead end steps back. Sets of
//! made bends known to lead nowhere are remembered, so each is tried once.

use std::collections::HashSet;

use super::check::BendCheck;
use super::section::{stroke_hits, Section};
use super::{dot, len, sub, Finding, PressBrake, Step};
use crate::dxf::blank::{Blank, P2};
use crate::dxf::engrave::polygon;
use crate::view::BendDirection;

/// More strokes than this are left to the bender.
const MAX_STROKES: usize = 16;
/// Stroke checks before the search gives up.
const MAX_CHECKS: usize = 20_000;

pub enum Outcome {
    Steps(Vec<Step>),
    /// No order proposed; the finding says why (not blocking).
    Manual(Finding),
    /// Every order runs into the tools; the finding names the stroke
    /// where the deepest attempt stopped (blocking).
    Stuck(Finding),
}

struct Stroke {
    bends: Vec<String>,
    pos: f64,
    angle_deg: f64,
    direction: BendDirection,
    die: f64,
}

fn manual(code: &'static str) -> Outcome {
    Outcome::Manual(Finding {
        code,
        bend: String::new(),
        blocking: false,
        values: Vec::new(),
    })
}

pub fn order(blank: &Blank, thickness: f64, brake: &PressBrake, checks: &[BendCheck]) -> Outcome {
    let first = &blank.bends[0];
    let d0 = sub(first.b, first.a);
    let l0 = len(d0).max(1e-12);
    let dir: P2 = [d0[0] / l0, d0[1] / l0];
    let nrm: P2 = [-dir[1], dir[0]];
    let parallel = blank.bends.iter().all(|b| {
        let d = sub(b.b, b.a);
        (d[0] * dir[1] - d[1] * dir[0]).abs() / len(d).max(1e-12) < 0.0087
    });
    if !parallel {
        return manual("not-parallel");
    }

    let mut strokes: Vec<Stroke> = Vec::new();
    for (bend, chk) in blank.bends.iter().zip(checks) {
        let mid = [(bend.a[0] + bend.b[0]) / 2.0, (bend.a[1] + bend.b[1]) / 2.0];
        let pos = dot(mid, nrm);
        let die = chk.die.unwrap_or(0.0);
        match strokes.iter_mut().find(|s| (s.pos - pos).abs() < 0.2) {
            Some(s) => {
                if (s.angle_deg - bend.angle_deg).abs() > 0.1 || s.direction != bend.direction {
                    return manual("mixed-line");
                }
                s.bends.push(bend.id.clone());
                s.die = s.die.min(die);
            }
            None => strokes.push(Stroke {
                bends: vec![bend.id.clone()],
                pos,
                angle_deg: bend.angle_deg,
                direction: bend.direction,
                die,
            }),
        }
    }
    if strokes.len() > MAX_STROKES {
        return manual("too-many-bends");
    }
    strokes.sort_by(|a, b| a.pos.total_cmp(&b.pos));

    let ws: Vec<f64> = blank
        .loops
        .iter()
        .flat_map(|l| polygon(l))
        .map(|p| dot(p, nrm))
        .collect();
    let lo = ws.iter().copied().fold(f64::MAX, f64::min);
    let hi = ws.iter().copied().fold(f64::MIN, f64::max);
    let mut knots = vec![lo];
    knots.extend(strokes.iter().map(|s| s.pos));
    knots.push(hi);
    let sign = |d: BendDirection| if d == BendDirection::Up { 1.0 } else { -1.0 };
    let sec = Section {
        knots,
        turns: strokes
            .iter()
            .map(|s| sign(s.direction) * s.angle_deg.to_radians())
            .collect(),
    };
    // Distance in to the nearest edge, in whole millimetres: outer first.
    let depth: Vec<i64> = strokes
        .iter()
        .map(|s| (s.pos - lo).min(hi - s.pos).round() as i64)
        .collect();

    let mut search = Search {
        sec: &sec,
        strokes: &strokes,
        depth: &depth,
        brake,
        thickness,
        dead: HashSet::new(),
        checks: 0,
        deepest: None,
    };
    let mut formed = vec![false; strokes.len()];
    let mut path = Vec::new();
    if search.go(&mut formed, &mut path, 0.0) {
        let mut last = 0.0;
        let steps = path
            .iter()
            .map(|&k| {
                let s = &strokes[k];
                let sg = sign(s.direction);
                let turn = last != 0.0 && sg != last;
                last = sg;
                Step {
                    bends: s.bends.clone(),
                    angle_deg: s.angle_deg,
                    direction: s.direction,
                    die: s.die,
                    turn,
                }
            })
            .collect();
        return Outcome::Steps(steps);
    }
    if search.checks >= MAX_CHECKS {
        return manual("search-limit");
    }
    let (_, k, hit) = search.deepest.unwrap_or((0, 0, "punch"));
    Outcome::Stuck(Finding {
        code: match hit {
            "beam" => "collision-beam",
            "die" => "collision-die",
            "table" => "collision-table",
            _ => "collision-punch",
        },
        bend: strokes[k].bends[0].clone(),
        blocking: true,
        values: Vec::new(),
    })
}

struct Search<'a> {
    sec: &'a Section,
    strokes: &'a [Stroke],
    depth: &'a [i64],
    brake: &'a PressBrake,
    thickness: f64,
    dead: HashSet<u32>,
    checks: usize,
    /// Bends made, stroke and obstacle of the deepest failed stroke.
    deepest: Option<(usize, usize, &'static str)>,
}

impl Search<'_> {
    fn go(&mut self, formed: &mut [bool], path: &mut Vec<usize>, last: f64) -> bool {
        if path.len() == formed.len() {
            return true;
        }
        let mask = formed
            .iter()
            .enumerate()
            .fold(0u32, |m, (i, &f)| if f { m | 1 << i } else { m });
        if self.dead.contains(&mask) {
            return false;
        }
        let mut next: Vec<usize> = (0..formed.len()).filter(|&k| !formed[k]).collect();
        next.sort_by_key(|&k| {
            let same = (self.sec.turns[k].signum() == last) as i64;
            (self.depth[k], 1 - same, k as i64)
        });
        for k in next {
            if self.checks >= MAX_CHECKS {
                return false;
            }
            self.checks += 1;
            let die = self.strokes[k].die;
            if let Some(hit) = stroke_hits(self.sec, formed, k, self.brake, self.thickness, die) {
                if self.deepest.is_none_or(|(n, _, _)| path.len() >= n) {
                    self.deepest = Some((path.len(), k, hit));
                }
                continue;
            }
            formed[k] = true;
            path.push(k);
            if self.go(formed, path, self.sec.turns[k].signum()) {
                return true;
            }
            path.pop();
            formed[k] = false;
        }
        self.dead.insert(mask);
        false
    }
}
