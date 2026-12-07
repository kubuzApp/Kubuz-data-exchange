use serde_json::{json, Value};

use super::{write_drawings, Meta};
use crate::view::View;

/// Five grating treads, each 275 further along x and 176 higher; the
/// floor they arrive on is one rise above the last.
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
    assert!(has("rise", "5 × 176 (=880)"), "{dims:?}");
    assert!(has("storey", "910"), "{dims:?}");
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

#[test]
fn a_bar_weighs_its_section_times_its_length() {
    for s in solids("frame_cabinet") {
        let Some(ax) = super::bar::axis(&s) else {
            continue;
        };
        let v = super::bar::volume(&s, ax).expect("volume");
        let l = super::bar::length(&s, ax);
        let a = v / l;
        eprintln!(
            "{} {:.1} mm² over {:.1}",
            super::bar::section_name(&s, ax, None, super::text::Lang::En),
            a,
            l
        );
        assert!(a > 50.0 && a < 5000.0, "section {a}");
    }
}

#[test]
fn a_bought_grating_gets_no_sheet_and_no_dxf() {
    let mut v = flight();
    for p in v.parts.iter_mut().take(4) {
        p.bought = true;
        p.weight = Some(21.5);
    }
    let out = write_drawings(&v, &Meta::default()).unwrap();
    assert_eq!(out.sheets.len(), 1, "only the cut tread has a sheet");
    let dxf = crate::dxf::write_dxf(&v).unwrap();
    assert_eq!(dxf.files.len(), 1);
    assert_eq!(dxf.files[0].part_ids, vec!["T4".to_string()]);
}

#[test]
fn concrete_glass_and_wood_weigh_as_themselves() {
    assert_eq!(super::flat::density("Concrete C25/30"), Some(2400.0));
    assert_eq!(super::flat::density("Gelaagd glas 8.8.2"), Some(2500.0));
    assert_eq!(super::flat::density("MDF"), Some(750.0));
    assert_eq!(super::flat::density("S235JR"), Some(7850.0));
    assert!(super::flat::metal("S235JR"));
    assert!(!super::flat::metal("Oak veneer MDF"));
    assert!(!super::flat::metal("Wood"));
}

#[test]
fn a_cap_cut_short_from_a_bar_is_a_plate_and_bars_name_their_wall() {
    let lang = super::text::Lang::Nl;
    for s in solids("frame_cabinet") {
        if let Some((n, t)) = super::bar::plate(&s) {
            assert!(super::bar::axis(&s).is_none());
            assert!(super::bar::plate_label(&s, n, t, lang).starts_with("Plaat "));
        }
        if let Some(ax) = super::bar::axis(&s) {
            let l = super::bar::label(&s, ax, lang);
            assert!(l.contains(", L = "), "{l}");
            if s.faces.iter().any(|f| f.role == "innerSkin") && !l.contains('⌀') {
                assert_eq!(l.matches(" × ").count(), 2, "wall missing in {l}");
            }
        }
    }
}

#[test]
fn a_times_sign_between_numbers_gets_its_spaces() {
    let t = super::text::times;
    assert_eq!(t("Wandstijl 60×100"), "Wandstijl 60 × 100");
    assert_eq!(t("Koppeling 40x40x3"), "Koppeling 40 × 40 × 3");
    assert_eq!(t("Boxed 2 × 3"), "Boxed 2 × 3");
    assert_eq!(t("Box"), "Box");
}

#[test]
fn plastics_weigh_as_themselves_and_are_no_metal() {
    assert_eq!(super::flat::density("PE zwart"), Some(950.0));
    assert_eq!(super::flat::density("PA6"), Some(1140.0));
    assert_eq!(super::flat::density("Plexiglas"), Some(1190.0));
    assert!(!super::flat::metal("PE zwart"));
    assert!(super::flat::metal("S235JR"));
}

#[test]
fn a_short_round_part_is_weighed_along_its_axis() {
    let weighed = solids("frame_cabinet")
        .iter()
        .filter(|s| super::bar::axis(s).is_none() && super::bar::plate(s).is_none())
        .filter_map(|s| super::bar::extrusion(s).and_then(|d| super::bar::volume(s, d)))
        .count();
    assert!(weighed > 0, "no foot, nut or disc weighed");
}

#[test]
fn holes_on_a_bars_middle_get_a_centre_line_not_an_ordinate() {
    use super::features::Ordinate;
    let o = |v: f64, s: &str| Ordinate {
        value: v,
        sources: vec![s.into()],
        points: vec![],
    };
    let mut ords = vec![o(0.0, "extent"), o(50.0, "circle-0"), o(100.0, "extent")];
    let mut mids = Vec::new();
    super::folded::mid_holes(
        &mut ords,
        1,
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [2688.0, 100.0],
        &mut mids,
    );
    assert_eq!(ords.len(), 2);
    assert_eq!(mids, vec![[[0.0, 50.0], [2688.0, 50.0]]]);
    // Off the middle the hole keeps its ordinate.
    let mut ords = vec![o(30.0, "circle-0")];
    let mut mids = Vec::new();
    super::folded::mid_holes(
        &mut ords,
        1,
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [2688.0, 100.0],
        &mut mids,
    );
    assert_eq!(ords.len(), 1);
    assert!(mids.is_empty());
}

#[test]
fn a_cap_cut_short_from_a_bar_has_a_flat_blank() {
    let mut caps = 0;
    for s in solids("cap_plates") {
        if super::bar::plate(&s).is_some() {
            caps += 1;
            let b = crate::dxf::blank::flat_blank(&s, false, 1.0);
            assert!(b.is_ok(), "{:?}", b.err());
        }
    }
    assert!(caps > 0);
}

#[test]
fn a_flat_bar_shorter_than_three_widths_is_a_plate() {
    let s = &solids("base_plate")[0];
    assert!(super::bar::axis(s).is_none());
    let (_, t) = super::bar::plate(s).expect("a base plate is cut from plate");
    assert!((t - 15.0).abs() < 1e-6, "{t}");
    assert!(crate::dxf::blank::flat_blank(s, false, 1.0).is_ok());
}

#[test]
fn a_disc_is_a_plate_a_short_round_a_bar_and_a_bolt_head_neither() {
    let s = solids("discs");
    let (_, t) = super::bar::plate(&s[0]).expect("a rosette is cut from plate");
    assert!((t - 6.0).abs() < 1e-6, "{t}");
    assert!(crate::dxf::blank::flat_blank(&s[0], false, 1.0).is_ok());
    assert!(super::bar::axis(&s[1]).is_some(), "a foot ⌀30 × 25 is sawn");
    assert!(super::bar::axis(&s[2]).is_none() && super::bar::plate(&s[2]).is_none());
    assert!(super::bar::solid_round(&s[2]));
}

#[test]
fn a_sharp_cornered_box_section_has_its_wall() {
    let s = &solids("box_tube")[0];
    let w = super::bar::hollow_wall(s).expect("a box section has a wall");
    assert!((w - 2.0).abs() < 1e-6, "{w}");
}

#[test]
fn a_blind_hole_is_located_and_called_out_with_its_depth() {
    let s = &solids("mill_plate_flat")[0];
    let blank = crate::dxf::blank::flat_blank(s, false, 1.0).unwrap();
    let f = super::features::features(&blank);
    assert_eq!(f.pockets.len(), 1);
    assert!(f
        .xs
        .iter()
        .any(|o| o.sources.iter().any(|t| t == "circle:pocket0")));
    let lo = super::dims::layout(&f, &blank.bends, 1.0, super::text::Lang::Nl);
    assert!(
        lo.callouts.iter().any(|c| c.text.contains("diep")),
        "{:?}",
        lo.callouts.iter().map(|c| &c.text).collect::<Vec<_>>()
    );
}

#[test]
fn a_run_that_doubles_back_along_its_chord_keeps_its_far_end() {
    let run = [
        [-12.0, 12.0],
        [12.0, -12.0],
        [15.0, -15.0],
        [12.0, -12.0],
        [-12.0, 12.0],
        [-15.0, 15.0],
    ];
    let t = super::project::thin(&run, 0.04);
    assert!(t.iter().any(|p| (p[0] - 15.0).abs() < 1e-9), "{t:?}");
}
