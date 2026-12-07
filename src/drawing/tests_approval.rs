use super::{write_drawings, Meta};
use crate::view::View;

fn view(name: &str) -> View {
    let json = std::fs::read_to_string(format!("fixtures/{name}.view.json")).unwrap();
    serde_json::from_str(&json).unwrap()
}

fn approval() -> Meta {
    Meta {
        profile: "approval".into(),
        status: "Ter goedkeuring".into(),
        ..Meta::default()
    }
}

#[test]
fn an_assembly_gets_the_arrangement_then_the_assembly_and_nothing_for_the_workshop() {
    for name in ["balustrade", "frame_cabinet", "deck_splash_flat"] {
        let out = write_drawings(&view(name), &approval()).unwrap();
        assert!(out.sheets.is_empty(), "{name}: no part sheets");
        let kinds: Vec<&str> = out.lists.iter().map(|l| l.kind.as_str()).collect();
        assert_eq!(kinds.first(), Some(&"arrangement"), "{name}: {kinds:?}");
        assert!(kinds.contains(&"assembly"), "{name}: {kinds:?}");
        assert!(
            !kinds.iter().any(|k| ["cover", "laser", "bend"].contains(k)),
            "{name}: {kinds:?}"
        );
        let arrangement = out.arrangement.as_ref().unwrap();
        let overall: Vec<&str> = arrangement
            .dimensions
            .iter()
            .filter(|d| d.kind == "overall")
            .map(|d| d.axis.as_str())
            .collect();
        for axis in ["x", "y", "z"] {
            assert!(overall.contains(&axis), "{name}: overall {axis} missing");
        }
        assert!(out.pdf.starts_with(b"%PDF-1.7"), "{name}");
    }
}

#[test]
fn one_part_gets_its_three_views_on_the_approval_drawing() {
    let out = write_drawings(&view("short_flange"), &approval()).unwrap();
    let workshop = write_drawings(&view("short_flange"), &Meta::default()).unwrap();
    assert!(workshop.arrangement.is_none());
    assert_eq!(out.arrangement.as_ref().unwrap().views.len(), 3);
}

#[test]
fn a_part_without_a_flat_pattern_is_drawn_as_its_solid_not_left_out() {
    let workshop = write_drawings(&view("mesh_washers"), &Meta::default());
    let out = write_drawings(&view("mesh_washers"), &approval()).unwrap();
    let left_out = workshop.map(|w| w.skipped.len()).unwrap_or(usize::MAX);
    assert!(out.skipped.len() <= left_out);
    assert!(out.assembly.is_some() || out.arrangement.is_some());
    // The washers bake into faces: every part is in the picture.
    assert!(
        out.skipped.is_empty(),
        "{:?}",
        out.skipped.iter().map(|s| &s.message).collect::<Vec<_>>()
    );
}

#[test]
fn a_mirrored_folded_part_is_in_the_approval_picture() {
    let out = write_drawings(&view("four_down_mirrored"), &approval()).unwrap();
    assert!(
        out.skipped.is_empty(),
        "{:?}",
        out.skipped.iter().map(|s| &s.message).collect::<Vec<_>>()
    );
    assert!(out.assembly.is_some() || out.arrangement.is_some());
}

/// Every content stream of the PDF, inflated, as one string.
fn contents(pdf: &[u8]) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some(start) = find(&pdf[at..], b"stream\n").map(|i| at + i + 7) {
        let Some(end) = find(&pdf[start..], b"endstream").map(|i| start + i) else {
            break;
        };
        if let Ok(data) =
            miniz_oxide::inflate::decompress_to_vec_zlib(pdf[start..end].trim_ascii_end())
        {
            out.push_str(&String::from_utf8_lossy(&data));
        }
        at = end + b"endstream".len();
    }
    out
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

#[test]
fn the_customer_parts_list_names_a_mirrored_folded_part() {
    let out = write_drawings(&view("four_down_mirrored"), &approval()).unwrap();
    let mirror = crate::pdf::font::encode("Spiegelbeeld");
    let text = contents(&out.pdf);
    assert!(text.contains(" Tj"), "no text found in the content streams");
    assert!(
        text.contains(mirror.trim_matches(['<', '>'])),
        "no mirror note in the parts list"
    );
}

#[test]
fn a_scaled_mirrored_folded_part_still_names_its_twin() {
    let mut v = view("four_down");
    let solid = v.solids.iter().find(|s| s.id == v.parts[0].solid).unwrap();
    assert!(
        crate::drawing::folded::is_folded(solid),
        "the fixture must take the folded path"
    );
    v.parts[0].matrix = Some([[3.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 3.0]]);
    let mut twin = v.parts[0].clone();
    twin.id = "Twin".into();
    twin.matrix = Some([[3.0, 0.0, 0.0], [0.0, -3.0, 0.0], [0.0, 0.0, 3.0]]);
    v.parts.push(twin);
    let out = write_drawings(&v, &approval()).unwrap();
    assert!(
        out.skipped.is_empty(),
        "{:?}",
        out.skipped.iter().map(|s| &s.message).collect::<Vec<_>>()
    );
    let mirror = crate::pdf::font::encode("Spiegelbeeld");
    assert!(contents(&out.pdf).contains(mirror.trim_matches(['<', '>'])));
}

#[test]
fn a_mirrored_folded_part_is_no_twin_of_a_part_at_another_scale() {
    let mut v = view("four_down");
    let mut twin = v.parts[0].clone();
    twin.id = "Twin".into();
    twin.matrix = Some([[3.0, 0.0, 0.0], [0.0, -3.0, 0.0], [0.0, 0.0, 3.0]]);
    v.parts.push(twin);
    let out = write_drawings(&v, &approval()).unwrap();
    let mirror = crate::pdf::font::encode("Spiegelbeeld");
    assert!(!contents(&out.pdf).contains(mirror.trim_matches(['<', '>'])));
}

#[test]
fn a_mesh_that_bakes_into_no_faces_is_reported() {
    let mut v = view("mesh_washers");
    // A second washer shares the first one's group: every id of a group must be reported.
    let mut second = v.parts.iter().find(|p| p.id == "Washer").unwrap().clone();
    second.id = "Washer 2".into();
    v.parts.push(second);
    let mut meshes = Vec::new();
    for s in &mut v.solids {
        if let Some(m) = &mut s.mesh {
            m.triangles.clear();
            meshes.push(s.id.clone());
        }
    }
    let mesh_parts: Vec<String> = v
        .parts
        .iter()
        .filter(|p| meshes.contains(&p.solid))
        .map(|p| p.id.clone())
        .collect();
    assert!(!mesh_parts.is_empty());
    let out = write_drawings(&v, &approval()).unwrap();
    for id in &mesh_parts {
        assert!(
            out.skipped
                .iter()
                .any(|s| &s.id == id && s.message.contains("not in the picture")),
            "{id}: {:?}",
            out.skipped
                .iter()
                .map(|s| (&s.id, &s.message))
                .collect::<Vec<_>>()
        );
    }
}

fn overall(out: &super::DrawingsExport) -> Vec<f64> {
    let mut v: Vec<f64> = out
        .arrangement
        .as_ref()
        .unwrap()
        .dimensions
        .iter()
        .filter(|d| d.kind == "overall")
        .map(|d| d.value)
        .collect();
    v.sort_by(f64::total_cmp);
    v
}

#[test]
fn a_rolled_part_is_drawn_as_made_when_the_view_gives_it_formed() {
    let formed = view("transition_flat_formed");
    let mut flat = formed.clone();
    for p in &mut flat.parts {
        p.formed = None;
    }
    // The flat blank alone draws the unrolled sector.
    let sector = overall(&write_drawings(&flat, &approval()).unwrap());
    assert!(sector.iter().any(|&x| x > 800.0), "{sector:?}");
    let out = write_drawings(&formed, &approval()).unwrap();
    let made = overall(&out);
    assert_eq!(made.len(), 3);
    for (got, want) in made.iter().zip([300.5, 402.9, 402.9]) {
        assert!((got - want).abs() < 0.1, "{made:?}");
    }
    // The parts list still weighs the blank.
    let kg = crate::pdf::font::encode("3,54");
    assert!(contents(&out.pdf).contains(kg.trim_matches(['<', '>'])));
}

#[test]
fn the_workshop_keeps_the_flat_pattern_of_a_formed_part() {
    let formed = view("transition_flat_formed");
    let mut flat = formed.clone();
    for p in &mut flat.parts {
        p.formed = None;
    }
    let a = write_drawings(&formed, &Meta::default()).unwrap();
    let b = write_drawings(&flat, &Meta::default()).unwrap();
    assert_eq!(a.sheets.len(), b.sheets.len());
    assert!(!a.sheets.is_empty());
}

#[test]
fn a_bent_sheet_is_folded_from_its_blank_whatever_formed_says() {
    let mut v = view("four_down_flat");
    let mut base = v.clone();
    // A formed solid far away: a bent sheet keeps its own fold.
    let far = v.solids[0].id.clone();
    for p in &mut v.parts {
        p.formed = Some(crate::view::Formed {
            solid: far.clone(),
            position: [5000.0, 0.0, 0.0],
            matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        });
    }
    for p in &mut base.parts {
        p.formed = None;
    }
    let a = overall(&write_drawings(&v, &approval()).unwrap());
    let b = overall(&write_drawings(&base, &approval()).unwrap());
    assert_eq!(a, b);
}

#[test]
fn an_unknown_formed_solid_is_an_error() {
    let mut v = view("transition_flat_formed");
    v.parts[0].formed.as_mut().unwrap().solid = "nope".into();
    let err = write_drawings(&v, &approval()).unwrap_err();
    assert!(err.contains("unknown formed solid nope"), "{err}");
}

#[test]
fn a_plate_placed_by_its_neutral_plane_is_drawn_where_the_app_shows_it() {
    // Three cabinet plates the app shows flat (18 and 10 mm): 3200 wide
    // and 460 deep over their outer faces, as the 3D model has them.
    let neutral = view("cabinet_sides_neutral");
    let mut skin = neutral.clone();
    for p in &mut skin.parts {
        assert!(p.neutral);
        p.neutral = false;
    }
    let sizes = |v: &View| overall(&write_drawings(v, &approval()).unwrap());
    let got = sizes(&neutral);
    assert!(
        (got[0] - 460.0).abs() < 0.1 && (got[2] - 3200.0).abs() < 0.1,
        "{got:?}"
    );
    // Read as folded poses, each plate moves half its thickness.
    let off = sizes(&skin);
    assert!(
        (off[0] - 465.0).abs() < 0.1 && (off[2] - 3209.0).abs() < 0.1,
        "{off:?}"
    );
}

#[test]
fn a_formed_part_is_placed_by_its_own_pose() {
    let mut v = view("transition_flat_formed");
    let mut moved = v.parts[0].clone();
    moved.id = "Second".into();
    // Same flat solid and pose, but made 1000 mm further along x (its axis, 300.5 long).
    moved.formed.as_mut().unwrap().position[0] += 1000.0;
    v.parts.push(moved);
    let made = overall(&write_drawings(&v, &approval()).unwrap());
    assert!(made.iter().any(|&x| (x - 1300.5).abs() < 0.5), "{made:?}");
}

#[test]
fn a_formed_matrix_that_shears_is_an_error() {
    let mut v = view("transition_flat_formed");
    v.parts[0].formed.as_mut().unwrap().matrix =
        [[1.0, 0.5, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let err = write_drawings(&v, &approval()).unwrap_err();
    assert!(err.contains("formed matrix"), "{err}");
}

#[test]
fn a_formed_mesh_without_faces_is_reported() {
    let mut v = view("transition_flat_formed");
    let mut empty = v.solids[0].clone();
    empty.id = "empty".into();
    empty.faces.clear();
    v.solids.push(empty);
    v.parts[0].formed.as_mut().unwrap().solid = "empty".into();
    let out = write_drawings(&v, &approval());
    let reported = match out {
        Ok(o) => o
            .skipped
            .iter()
            .any(|s| s.message.contains("not in the picture")),
        Err(e) => e.contains("not in the picture") || e.contains("no part"),
    };
    assert!(reported);
}

#[test]
fn the_products_own_sizes_replace_the_overall_sizes_runs_and_bays() {
    use super::customer_dims::CustomerDim;
    let plain = write_drawings(&view("frame_cabinet"), &approval()).unwrap();
    let ext = plain.arrangement.as_ref().unwrap().extents;
    let width = ext[3] - ext[0];
    let height = ext[5] - ext[2];
    let mut meta = approval();
    meta.dimensions = vec![
        CustomerDim {
            points: vec![[ext[0], ext[1], ext[5]], [ext[3], ext[1], ext[5]]],
            direction: [1.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            values: vec![width],
            ..Default::default()
        },
        CustomerDim {
            points: vec![[ext[0], ext[1], ext[2]], [ext[0], ext[1], ext[5]]],
            direction: [0.0, 0.0, 1.0],
            normal: [-1.0, 0.0, 0.0],
            values: vec![height],
            decimals: Some(0),
            ..Default::default()
        },
        CustomerDim {
            points: vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
            direction: [0.577, 0.577, 0.577],
            normal: [0.0, 0.0, 1.0],
            values: vec![1.7],
            ..Default::default()
        },
    ];
    let out = write_drawings(&view("frame_cabinet"), &meta).unwrap();
    let arrangement = out.arrangement.as_ref().unwrap();
    let kinds: Vec<&str> = arrangement
        .dimensions
        .iter()
        .map(|d| d.kind.as_str())
        .collect();
    assert_eq!(kinds, ["customer", "customer"]);
    assert_eq!(arrangement.bays, None);
    assert_eq!(arrangement.dimensions_left_out, Some(1));
    let views: Vec<(&str, &str)> = arrangement
        .dimensions
        .iter()
        .map(|d| (d.view.as_str(), d.axis.as_str()))
        .collect();
    assert!(
        views.contains(&("front", "x")) && views.contains(&("front", "z")),
        "{views:?}"
    );
    let workshop = write_drawings(
        &view("frame_cabinet"),
        &Meta {
            dimensions: meta.dimensions.clone(),
            ..Meta::default()
        },
    )
    .unwrap();
    assert!(workshop
        .arrangement
        .as_ref()
        .is_none_or(|a| a.dimensions.iter().all(|d| d.kind != "customer")));
}
