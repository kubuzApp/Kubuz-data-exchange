use serde_json::{json, Value};

use super::{write_drawings, Meta};
use crate::view::View;

/// Every point of a solid's JSON moved by `d`.
fn moved(solid: &Value, d: [f64; 3]) -> Value {
    fn shift(p: &mut Value, d: [f64; 3]) {
        if let Some(a) = p.as_array_mut() {
            for (i, x) in a.iter_mut().enumerate().take(3) {
                *x = json!(x.as_f64().unwrap() + d[i]);
            }
        }
    }
    fn walk(v: &mut Value, d: [f64; 3]) {
        match v {
            Value::Object(m) => {
                for (k, x) in m.iter_mut() {
                    match k.as_str() {
                        "origin" | "center" => shift(x, d),
                        "vertices" | "controlPoints" | "line" => {
                            for p in x.as_array_mut().unwrap() {
                                shift(p, d);
                            }
                        }
                        _ => walk(x, d),
                    }
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| walk(x, d)),
            _ => {}
        }
    }
    let mut s = solid.clone();
    walk(&mut s, d);
    s
}

/// The four-down tray twice: once as written, once as a second solid
/// moved 1500 mm along x (a kernel source per tray bakes its place into
/// its solid), each in its own group.
fn two_trays() -> View {
    let json = std::fs::read_to_string("fixtures/four_down_flat.view.json").unwrap();
    let v: Value = serde_json::from_str(&json).unwrap();
    let a = v["solids"][0].clone();
    let mut b = moved(&a, [1500.0, 0.0, 0.0]);
    b["id"] = json!("solid-1");
    let part = |id: &str, solid: &str, group: &str| {
        let mut p = v["parts"][0].clone();
        p["id"] = json!(id);
        p["solid"] = json!(solid);
        p["group"] = json!(group);
        p["position"] = json!([0.0, 0.0, 0.0]);
        p
    };
    serde_json::from_value(json!({
        "units": "mm",
        "solids": [a, b],
        "parts": [part("A", "solid-0", "left"), part("B", "solid-1", "right")],
    }))
    .unwrap()
}

#[test]
fn identical_parts_of_two_groups_share_one_sheet() {
    let out = write_drawings(&two_trays(), &Meta::default()).unwrap();
    assert_eq!(out.sheets.len(), 1);
    assert_eq!(out.sheets[0].quantity, 2);
    assert_eq!(out.sheets[0].part_ids, vec!["A", "B"]);
}

#[test]
fn a_longer_part_keeps_its_own_sheet() {
    let mut v = two_trays();
    // Stretch the second tray's far end: no longer the same part.
    let s = &mut v.solids[1];
    let max_x = s.vertices.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
    for p in &mut s.vertices {
        if (p[0] - max_x).abs() < 1e-6 {
            p[0] += 10.0;
        }
    }
    let out = write_drawings(&v, &Meta::default()).unwrap();
    assert_eq!(out.sheets.len(), 2);
}
