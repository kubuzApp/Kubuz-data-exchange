use super::approval::shows_as_much;
use super::assembly::{Instance, Shape};
use super::exploded::{spread, MAX_UNITS, SPREAD};
use super::iso::Iso;
use super::{write_drawings, Meta};
use crate::view::View;

fn view(name: &str) -> View {
    let json = std::fs::read_to_string(format!("fixtures/{name}.view.json")).unwrap();
    serde_json::from_str(&json).unwrap()
}

fn approval() -> Meta {
    Meta {
        profile: "approval".into(),
        ..Meta::default()
    }
}

const EYE: [[f64; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn at<'a>(shape: Shape<'a>, x: f64) -> Instance<'a> {
    Instance {
        row: 0,
        shape,
        matrix: EYE,
        position: [x, 0.0, 0.0],
        tag: None,
        clear: false,
    }
}

#[test]
fn an_assembly_gets_an_exploded_view_after_the_assembly_naming_at_least_as_much() {
    for name in ["balustrade", "frame_cabinet", "deck_splash_flat"] {
        let out = write_drawings(&view(name), &approval()).unwrap();
        let kinds: Vec<&str> = out.lists.iter().map(|l| l.kind.as_str()).collect();
        let a = kinds.iter().position(|k| *k == "assembly").unwrap();
        assert_eq!(kinds.get(a + 1), Some(&"exploded"), "{name}: {kinds:?}");
        assert_eq!(out.assemblies.len(), 2, "{name}");
        let pos = |i: usize| {
            let mut p: Vec<usize> = out.assemblies[i].balloons.iter().map(|b| b.pos).collect();
            p.sort_unstable();
            p.dedup();
            p
        };
        // Parts hidden inside the assembly come out: every item the
        // assembly names is named again, often with more.
        let (whole, apart) = (pos(0), pos(1));
        assert!(
            whole.iter().all(|p| apart.contains(p)),
            "{name}: {whole:?} {apart:?}"
        );
        if name == "frame_cabinet" {
            assert!(apart.len() > whole.len(), "{whole:?} {apart:?}");
        }
    }
}

#[test]
fn one_part_and_the_workshop_dossier_get_no_exploded_view() {
    let one = write_drawings(&view("short_flange"), &approval()).unwrap();
    assert!(one.lists.iter().all(|l| l.kind != "exploded"));
    let workshop = write_drawings(&view("frame_cabinet"), &Meta::default()).unwrap();
    assert!(workshop.lists.iter().all(|l| l.kind != "exploded"));
}

#[test]
fn parts_move_away_from_the_middle_and_the_middle_stays() {
    let v = view("frame_cabinet");
    let shape = Shape::Solid(&v.solids[0]);
    let moved = spread(
        &[at(shape, 0.0), at(shape, 500.0), at(shape, 1000.0)],
        &[0, 1, 2],
    )
    .unwrap();
    let x: Vec<f64> = moved.iter().map(|i| i.position[0]).collect();
    assert!((x[1] - 500.0).abs() < 1e-6, "{x:?}");
    assert!(
        (x[2] - x[0] - 1000.0 * (1.0 + SPREAD)).abs() < 1e-6,
        "{x:?}"
    );
}

#[test]
fn nothing_to_spread_gives_no_view() {
    let v = view("frame_cabinet");
    let shape = Shape::Solid(&v.solids[0]);
    assert!(spread(&[at(shape, 0.0)], &[0]).is_none());
    assert!(spread(&[at(shape, 0.0), at(shape, 0.0)], &[0, 1]).is_none());
    let many: Vec<Instance> = (0..=MAX_UNITS)
        .map(|i| at(shape, i as f64 * 100.0))
        .collect();
    let alone: Vec<usize> = (0..many.len()).collect();
    assert!(spread(&many, &alone).is_none());
    // The same parts in two groups move as two pieces.
    let two: Vec<usize> = (0..many.len())
        .map(|i| usize::from(i > MAX_UNITS / 2))
        .collect();
    let moved = spread(&many, &two).unwrap();
    let gap = |a: usize, b: usize| moved[b].position[0] - moved[a].position[0];
    assert!((gap(0, 1) - 100.0).abs() < 1e-6);
    assert!(gap(MAX_UNITS / 2, MAX_UNITS / 2 + 1) > 100.0);
}

#[test]
fn the_exploded_view_comes_before_the_parts_list_overflow() {
    let out = write_drawings(&view("kernelmesh_balustrade"), &approval()).unwrap();
    let order: Vec<(&str, usize)> = out
        .lists
        .iter()
        .map(|l| (l.kind.as_str(), l.page))
        .collect();
    let kinds: Vec<&str> = order.iter().map(|o| o.0).collect();
    assert_eq!(
        kinds,
        ["arrangement", "assembly", "exploded", "bom"],
        "{order:?}"
    );
    for (k, (_, page)) in order.iter().enumerate() {
        assert_eq!(*page, k, "{order:?}");
    }
    // A page left out or numbered twice fails in the writer itself: every
    // reserved page must be filled.
}

fn picture(owners: &[usize]) -> Iso {
    Iso {
        polylines: owners
            .iter()
            .map(|_| vec![[0.0, 0.0], [1.0, 1.0]])
            .collect(),
        owner: owners.to_vec(),
        thin: vec![false; owners.len()],
        bbox: [0.0, 0.0, 1.0, 1.0],
        hidden: Vec::new(),
        boxes: Vec::new(),
    }
}

#[test]
fn an_exploded_view_that_shows_fewer_rows_is_left_out() {
    let rows = [0, 1, 2];
    let (whole, apart) = (picture(&[0, 1, 2]), picture(&[0, 1]));
    assert!(!shows_as_much((&apart, &rows), (&whole, &rows)));
    assert!(shows_as_much((&whole, &rows), (&apart, &rows)));
    assert!(shows_as_much((&whole, &rows), (&whole, &rows)));
}

#[test]
fn the_unit_limit_counts_units_not_their_numbers() {
    let v = view("frame_cabinet");
    let shape = Shape::Solid(&v.solids[0]);
    let two = [at(shape, 0.0), at(shape, 1000.0)];
    assert!(spread(&two, &[0, 10 * MAX_UNITS]).is_some());
}
