//! A proposed bend sequence for one flat blank on a press brake, the way a
//! bender would plan it: which bend first, which die, when the sheet is
//! turned over, and a clear finding when a part is probably not bendable
//! (flange too short for the die, hole too close to a bend, longer than
//! the bed, or every order runs into the punch, the upper beam or the die).
//!
//! It is a proposal: the bender decides. Nothing here is a press brake
//! programme, and springback is left to the machine.
//!
//! Three steps, each on its own:
//! 1. [`check`]: per bend, the die that fits the flanges, holes near the
//!    bend, the bed length and a straight edge for the back gauge.
//! 2. [`order`]: for a part whose bends all run parallel (L, U, Z, hat,
//!    splash plates, rims), an order by bender's rules (outer bends
//!    first, bends of one direction together, bends on one line in one
//!    stroke), each step checked for collisions in [`section`].
//! 3. Parts with bends in two directions (trays, boxes) get step 1 and the
//!    status `manual`: the bender chooses the order.
//!
//! The tooling comes from the view's `pressBrake` (the shop's machine);
//! without it a generic set is assumed ([`PressBrake::default`]).

use serde::Deserialize;

use crate::dxf::blank::{Blank, P2};
use crate::view::BendDirection;

pub mod check;
pub mod order;
pub mod section;

/// The press brake and its tools, in millimetres.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PressBrake {
    /// Longest bend the bed takes.
    pub bed_length: f64,
    /// V openings of the dies the shop has.
    pub dies: Vec<f64>,
    /// Width of a die block at its top, as a multiple of its V opening
    /// plus a fixed shoulder: `v + max(shoulder, v)`.
    pub die_shoulder: f64,
    /// Height of the die above the lower beam.
    pub die_height: f64,
    pub punch: Punch,
    /// Width of the upper beam (the clamping) that holds the punch.
    pub beam_width: f64,
    /// Preferred V opening as a multiple of the thickness.
    pub v_per_thickness: f64,
    /// Smallest and largest V opening allowed, as a multiple of the
    /// thickness.
    pub v_range: [f64; 2],
    /// Closest a hole edge may come to a bend's tangent line, as a
    /// multiple of the thickness.
    pub hole_distance: f64,
}

/// A straight punch: a tip of `tip_angle_deg`, widening to `width`, up to
/// `height` under the beam.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Punch {
    pub height: f64,
    pub width: f64,
    pub tip_angle_deg: f64,
}

impl Default for Punch {
    fn default() -> Self {
        Punch {
            height: 120.0,
            width: 16.0,
            tip_angle_deg: 60.0,
        }
    }
}

impl Default for PressBrake {
    fn default() -> Self {
        PressBrake {
            bed_length: 3000.0,
            dies: vec![
                6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 25.0, 32.0, 40.0, 50.0, 63.0, 80.0,
            ],
            die_shoulder: 16.0,
            die_height: 60.0,
            punch: Punch::default(),
            beam_width: 60.0,
            v_per_thickness: 8.0,
            v_range: [5.0, 12.0],
            hole_distance: 2.0,
        }
    }
}

impl PressBrake {
    /// The die block's top width for V opening `v`.
    pub fn die_width(&self, v: f64) -> f64 {
        v + self.die_shoulder.max(v)
    }
}

/// What a part's sequence is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// A collision-free order was found.
    Planned,
    /// The bends are checked one by one; the bender chooses the order.
    Manual,
    /// A bend cannot be made with this tooling, or no order is free of
    /// collisions.
    Blocked,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Planned => "planned",
            Status::Manual => "manual",
            Status::Blocked => "blocked",
        }
    }
}

/// One stroke of the press: the bends on one line, made together.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub bends: Vec<String>,
    pub angle_deg: f64,
    pub direction: BendDirection,
    /// V opening of the die.
    pub die: f64,
    /// The sheet is turned over before this stroke.
    pub turn: bool,
}

/// A finding on one bend (or on the part when `bend` is empty). `code`
/// is fixed, `values` carry the numbers; the app writes the sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub code: &'static str,
    pub bend: String,
    /// Blocks the part (else a warning).
    pub blocking: bool,
    pub values: Vec<(&'static str, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BendPlan {
    pub status: Status,
    pub steps: Vec<Step>,
    pub findings: Vec<Finding>,
}

impl BendPlan {
    /// `{ status, steps: [{ nr, bends, angleDeg, direction, die, turn }],
    /// findings: [{ code, bend, blocking, ...values }] }`.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "status": self.status.label(),
            "steps": self.steps.iter().enumerate().map(|(i, s)| serde_json::json!({
                "nr": i + 1,
                "bends": s.bends,
                "angleDeg": s.angle_deg,
                "direction": s.direction.label().to_lowercase(),
                "die": s.die,
                "turn": s.turn,
            })).collect::<Vec<_>>(),
            "findings": self.findings.iter().map(|f| {
                let mut v = serde_json::json!({
                    "code": f.code,
                    "bend": f.bend,
                    "blocking": f.blocking,
                });
                for (k, x) in &f.values {
                    v[*k] = serde_json::json!((x * 100.0).round() / 100.0);
                }
                v
            }).collect::<Vec<_>>(),
        })
    }

    /// The step (1-based) each bend id is made in.
    pub fn step_of(&self, bend: &str) -> Option<usize> {
        self.steps
            .iter()
            .position(|s| s.bends.iter().any(|b| b == bend))
            .map(|i| i + 1)
    }
}

/// The proposed sequence for `blank`, a sheet `thickness` thick. `None`
/// for a blank without bends.
pub fn plan(blank: &Blank, thickness: f64, brake: &PressBrake) -> Option<BendPlan> {
    if blank.bends.is_empty() {
        return None;
    }
    let checks = check::check(blank, thickness, brake);
    let mut findings: Vec<Finding> = Vec::new();
    for f in checks.iter().flat_map(|c| c.findings.iter()) {
        if !findings
            .iter()
            .any(|g| g.code == f.code && g.bend == f.bend)
        {
            findings.push(f.clone());
        }
    }
    let blocked = findings.iter().any(|f| f.blocking);
    let steps = if blocked {
        Vec::new()
    } else {
        match order::order(blank, thickness, brake, &checks) {
            order::Outcome::Steps(steps) => steps,
            order::Outcome::Manual(f) => {
                findings.push(f);
                Vec::new()
            }
            order::Outcome::Stuck(f) => {
                findings.push(f);
                Vec::new()
            }
        }
    };
    let status = if findings.iter().any(|f| f.blocking) {
        Status::Blocked
    } else if steps.is_empty() {
        Status::Manual
    } else {
        Status::Planned
    };
    Some(BendPlan {
        status,
        steps,
        findings,
    })
}

pub(crate) fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

pub(crate) fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

pub(crate) fn len(a: P2) -> f64 {
    dot(a, a).sqrt()
}

#[cfg(test)]
mod tests;
