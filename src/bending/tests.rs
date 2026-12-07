use super::*;
use crate::dxf::blank::{BendLine, Seg};

/// A `w` × `h` blank with bends across it at the given `y`: (y, fold,
/// direction).
fn blank(w: f64, h: f64, bends: &[(f64, f64, BendDirection)]) -> Blank {
    let c = [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]];
    let outline = (0..4)
        .map(|i| Seg::Line {
            a: c[i],
            b: c[(i + 1) % 4],
        })
        .collect();
    Blank {
        loops: vec![outline],
        bends: bends
            .iter()
            .enumerate()
            .map(|(i, &(y, angle, direction))| {
                line(&format!("b{i}"), [0.0, y], [w, y], angle, direction)
            })
            .collect(),
        max: [w, h],
        ..Blank::default()
    }
}

fn line(id: &str, a: [f64; 2], b: [f64; 2], angle: f64, direction: BendDirection) -> BendLine {
    BendLine {
        id: id.into(),
        zone_id: String::new(),
        angle_deg: angle,
        direction,
        inside_radius: 1.5,
        allowance: 3.0,
        a,
        b,
    }
}

use BendDirection::{Down, Up};

fn codes(p: &BendPlan) -> Vec<&'static str> {
    p.findings.iter().map(|f| f.code).collect()
}

#[test]
fn no_bends_no_plan() {
    assert!(plan(&blank(100.0, 50.0, &[]), 1.5, &PressBrake::default()).is_none());
}

#[test]
fn angle_one_stroke_with_the_preferred_die() {
    let p = plan(
        &blank(200.0, 100.0, &[(30.0, 90.0, Up)]),
        1.5,
        &PressBrake::default(),
    )
    .unwrap();
    assert_eq!(p.status, Status::Planned, "{:?}", p.findings);
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].die, 12.0);
    assert!(!p.steps[0].turn);
}

#[test]
fn short_flange_takes_a_smaller_die() {
    // 7 mm from the centre line: V 12 needs 8.5 mm, V 10 needs 7.1, V 8 needs 5.7.
    let p = plan(
        &blank(200.0, 100.0, &[(7.0, 90.0, Up)]),
        1.5,
        &PressBrake::default(),
    )
    .unwrap();
    assert_eq!(p.status, Status::Planned);
    assert_eq!(p.steps[0].die, 8.0);
}

#[test]
fn flange_too_short_for_any_die_blocks() {
    let p = plan(
        &blank(200.0, 100.0, &[(4.0, 90.0, Up)]),
        1.5,
        &PressBrake::default(),
    )
    .unwrap();
    assert_eq!(p.status, Status::Blocked);
    assert_eq!(codes(&p), ["flange-too-short"]);
    assert!(p.steps.is_empty());
}

#[test]
fn bend_longer_than_the_bed_blocks() {
    let p = plan(
        &blank(3500.0, 100.0, &[(30.0, 90.0, Up)]),
        1.5,
        &PressBrake::default(),
    )
    .unwrap();
    assert_eq!(p.status, Status::Blocked);
    assert_eq!(codes(&p), ["longer-than-bed"]);
}

#[test]
fn hole_near_a_bend_warns() {
    let mut b = blank(200.0, 100.0, &[(30.0, 90.0, Up)]);
    b.loops.push(vec![Seg::Circle {
        c: [100.0, 36.0],
        r: 2.0,
    }]);
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Planned);
    assert_eq!(codes(&p), ["hole-near-bend"]);
    // Hole edge 4 mm from the line, 2.5 from the tangent line; 3 needed.
    let gap = p.findings[0].values[0].1;
    assert!((gap - 2.5).abs() < 0.05, "{gap}");
}

#[test]
fn relief_across_a_bend_is_no_fault() {
    let mut b = blank(200.0, 100.0, &[(30.0, 90.0, Up)]);
    b.loops.push(vec![Seg::Circle {
        c: [100.0, 30.0],
        r: 3.0,
    }]);
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert!(p.findings.is_empty(), "{:?}", p.findings);
}

#[test]
fn hat_profile_outer_bends_first_one_side_up() {
    let b = blank(
        300.0,
        200.0,
        &[
            (20.0, 90.0, Down),
            (50.0, 90.0, Up),
            (150.0, 90.0, Up),
            (180.0, 90.0, Down),
        ],
    );
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Planned, "{:?}", p.findings);
    let order: Vec<&str> = p.steps.iter().map(|s| s.bends[0].as_str()).collect();
    assert_eq!(order, ["b0", "b3", "b1", "b2"]);
    let turns: Vec<bool> = p.steps.iter().map(|s| s.turn).collect();
    assert_eq!(turns, [false, false, true, false]);
    assert_eq!(p.step_of("b2"), Some(4));
}

#[test]
fn narrow_deep_channel_runs_into_the_punch() {
    // 10 mm inside, 150 mm legs: no 16 mm punch fits between the legs.
    let b = blank(300.0, 310.0, &[(150.0, 90.0, Up), (160.0, 90.0, Up)]);
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Blocked, "{:?}", p.steps);
    assert_eq!(codes(&p), ["collision-punch"]);
}

#[test]
fn narrow_hat_runs_its_first_wall_into_the_punch() {
    // A 40 mm top between 30 mm walls: the first wall leans over the
    // punch when the second is made.
    let b = blank(
        300.0,
        140.0,
        &[
            (20.0, 90.0, Down),
            (50.0, 90.0, Up),
            (90.0, 90.0, Up),
            (120.0, 90.0, Down),
        ],
    );
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Blocked);
}

#[test]
fn wide_channel_fits() {
    let b = blank(300.0, 220.0, &[(60.0, 90.0, Up), (160.0, 90.0, Up)]);
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Planned, "{:?}", p.findings);
}

#[test]
fn tall_leg_hits_the_upper_beam() {
    // A 250 mm leg rises at 45° at the end of the stroke, past the 100 mm
    // punch, within reach of the beam only when it comes back over it:
    // here the second leg of a U swings back over the punch.
    let b = blank(300.0, 520.0, &[(250.0, 90.0, Up), (270.0, 90.0, Up)]);
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Blocked);
}

#[test]
fn bends_on_one_line_are_one_stroke() {
    let mut b = blank(300.0, 100.0, &[]);
    b.bends
        .push(line("left", [0.0, 30.0], [120.0, 30.0], 90.0, Up));
    b.bends
        .push(line("right", [180.0, 30.0], [300.0, 30.0], 90.0, Up));
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Planned);
    assert_eq!(p.steps.len(), 1);
    assert_eq!(p.steps[0].bends, ["left", "right"]);
}

#[test]
fn tray_is_left_to_the_bender() {
    let mut b = blank(300.0, 200.0, &[(30.0, 90.0, Up)]);
    b.bends
        .push(line("side", [30.0, 0.0], [30.0, 200.0], 90.0, Up));
    let p = plan(&b, 1.5, &PressBrake::default()).unwrap();
    assert_eq!(p.status, Status::Manual);
    assert_eq!(codes(&p), ["not-parallel"]);
}

#[test]
fn obtuse_punch_cannot_close_a_sharp_fold() {
    let brake = PressBrake {
        punch: Punch {
            tip_angle_deg: 88.0,
            ..Punch::default()
        },
        ..PressBrake::default()
    };
    let p = plan(&blank(200.0, 100.0, &[(30.0, 120.0, Up)]), 1.5, &brake).unwrap();
    assert_eq!(p.status, Status::Blocked);
    assert_eq!(codes(&p), ["collision-punch"]);
}

#[test]
fn json_shape() {
    let p = plan(
        &blank(200.0, 100.0, &[(30.0, 90.0, Down)]),
        1.5,
        &PressBrake::default(),
    )
    .unwrap();
    let j = p.to_json();
    assert_eq!(j["status"], "planned");
    assert_eq!(j["steps"][0]["nr"], 1);
    assert_eq!(j["steps"][0]["direction"], "down");
    assert_eq!(j["steps"][0]["die"], 12.0);
}

#[test]
fn press_brake_from_json_fills_defaults() {
    let b: PressBrake =
        serde_json::from_str(r#"{"bedLength": 2000, "punch": {"height": 67}}"#).unwrap();
    assert_eq!(b.bed_length, 2000.0);
    assert_eq!(b.punch.height, 67.0);
    assert_eq!(b.punch.width, 16.0);
    assert_eq!(b.dies.len(), 12);
}
