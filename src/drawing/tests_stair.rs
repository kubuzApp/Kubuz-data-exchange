use serde_json::{json, Value};

use super::{write_drawings, Meta};
use crate::view::View;

/// Five grating treads, each 275 further along x and 176 higher.
fn flight() -> View {
    let json = std::fs::read_to_string("fixtures/grating_flat.view.json").unwrap();
    let v: Value = serde_json::from_str(&json).unwrap();
    let parts: Vec<Value> = (0..5)
        .map(|k| {
            let mut p = v["parts"][0].clone();
            p["id"] = json!(format!("T{k}"));
            p["position"] = json!([275.0 * k as f64, 0.0, 176.0 * k as f64]);
            p
        })
        .collect();
    serde_json::from_value(json!({
        "units": "mm",
        "solids": v["solids"],
        "parts": parts,
    }))
    .unwrap()
}

#[test]
fn a_flight_gets_its_rise_going_and_pitch() {
    let out = write_drawings(&flight(), &Meta::default()).unwrap();
    let arr = out.arrangement.expect("arrangement");
    let dims: Vec<(String, String)> = arr
        .dimensions
        .iter()
        .map(|d| (d.kind.clone(), d.text.clone()))
        .collect();
    let has = |k: &str, t: &str| dims.iter().any(|(a, b)| a == k && b == t);
    assert!(has("rise", "4 × 176 (=704)"), "{dims:?}");
    assert!(has("going", "4 × 275 (=1100)"), "{dims:?}");
    assert!(has("pitch", "32,6°"), "{dims:?}");
    assert!(has("tread-width", "994"), "{dims:?}");
}

#[test]
fn a_flat_row_of_plates_is_no_flight() {
    let mut v = flight();
    for p in &mut v.parts {
        p.position[2] = 0.0;
    }
    let out = write_drawings(&v, &Meta::default()).unwrap();
    let arr = out.arrangement.expect("arrangement");
    assert!(arr.dimensions.iter().all(|d| d.kind != "rise"));
}

fn solids(name: &str) -> Vec<crate::view::Solid> {
    let json = std::fs::read_to_string(format!("fixtures/{name}.view.json")).unwrap();
    let v: View = serde_json::from_str(&json).unwrap();
    v.solids
}

#[test]
fn sheets_are_no_bars_and_a_frame_has_tubes() {
    for name in ["mill_plate", "grating_flat", "four_down_flat"] {
        for s in solids(name) {
            assert!(super::bar::axis(&s).is_none(), "{name} taken for a bar");
        }
    }
    let tubes: Vec<String> = solids("frame_cabinet")
        .iter()
        .filter_map(|s| {
            let ax = super::bar::axis(s)?;
            Some(super::bar::section_name(
                s,
                ax,
                Some(2.0),
                super::text::Lang::Nl,
            ))
        })
        .collect();
    assert!(!tubes.is_empty());
    assert!(tubes.iter().all(|t| !t.is_empty()), "{tubes:?}");
}
