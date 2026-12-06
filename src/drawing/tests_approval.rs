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
fn a_mesh_that_bakes_into_no_faces_is_reported() {
    let mut v = view("mesh_washers");
    for s in &mut v.solids {
        if let Some(m) = &mut s.mesh {
            m.triangles.clear();
        }
    }
    let out = write_drawings(&v, &approval());
    match out {
        Ok(o) => assert!(
            o.skipped
                .iter()
                .any(|s| s.message.contains("not in the picture")),
            "{:?}",
            o.skipped.iter().map(|s| &s.message).collect::<Vec<_>>()
        ),
        Err(e) => assert!(e.contains("no part can be drawn"), "{e}"),
    }
}
