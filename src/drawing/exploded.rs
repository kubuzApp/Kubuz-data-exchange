//! The exploded view of the approval drawing (0.19.0): the assembly in
//! isometric with its parts moved away from the middle, so a customer
//! sees each part the parts list names, also those hidden inside. A unit
//! (in practice one kind of part, a row of the parts list) moves along the
//! line from the centre of all units to its own centre, by a fixed share
//! of that distance; a unit at the centre stays.

use super::assembly::{self, Instance};
use super::section::P3;

/// How far a part moves, as a share of its distance from the centre.
pub const SPREAD: f64 = 0.7;
/// Above this many moving units the picture is noise.
pub const MAX_UNITS: usize = 80;

fn centre(b: [f64; 6]) -> P3 {
    [
        (b[0] + b[3]) / 2.0,
        (b[1] + b[4]) / 2.0,
        (b[2] + b[5]) / 2.0,
    ]
}

/// The instances moved apart, unit by unit (`units[i]` is instance
/// `i`'s), or `None` when there is nothing to spread: fewer than two
/// units that can be drawn, more than [`MAX_UNITS`], or all of them on
/// one centre.
pub fn spread<'a>(instances: &[Instance<'a>], units: &[usize]) -> Option<Vec<Instance<'a>>> {
    let mut distinct = units.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    if instances.len() < 2 || distinct.len() > MAX_UNITS {
        return None;
    }
    let n = distinct.last().map_or(0, |m| m + 1);
    let mut boxes: Vec<Option<[f64; 6]>> = vec![None; n];
    for (inst, &u) in instances.iter().zip(units) {
        let Some((sc, _, _)) = assembly::scene(std::slice::from_ref(inst)) else {
            continue;
        };
        let e = sc.extents();
        let b = boxes[u].get_or_insert(e);
        for k in 0..3 {
            b[k] = b[k].min(e[k]);
            b[k + 3] = b[k + 3].max(e[k + 3]);
        }
    }
    let centres: Vec<Option<P3>> = boxes.iter().map(|b| b.map(centre)).collect();
    let known: Vec<P3> = centres.iter().flatten().copied().collect();
    if known.len() < 2 {
        return None;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for c in &known {
        for k in 0..3 {
            lo[k] = lo[k].min(c[k]);
            hi[k] = hi[k].max(c[k]);
        }
    }
    let mid = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.0);
    let span = (0..3).map(|k| hi[k] - lo[k]).fold(0.0, f64::max);
    if span < 1.0 {
        return None;
    }
    Some(
        instances
            .iter()
            .zip(units)
            .map(|(inst, &u)| {
                let mut moved = *inst;
                if let Some(c) = centres[u] {
                    for k in 0..3 {
                        moved.position[k] += (c[k] - mid[k]) * SPREAD;
                    }
                }
                moved
            })
            .collect(),
    )
}
