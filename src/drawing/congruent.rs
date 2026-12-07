//! Whether two solids are the same part: the one is the other turned and
//! moved. Identical parts get one sheet in the dossier, whatever solid
//! the view gives each of them (a kernel source per tread bakes the tread's
//! place into its solid; two balustrades each write their own baluster).
//!
//! A mirror image is not the same part: it keeps its own sheet, named as
//! the mirror of the other.

use std::collections::HashMap;

use crate::view::{Curve, Solid, P3};

/// `b = r · a + t` for every vertex of `a`.
#[derive(Clone, Copy, Debug)]
pub struct Fit {
    pub r: [P3; 3],
    pub t: P3,
}

/// Vertices closer than this are the same point, in mm.
const TOL: f64 = 0.01;

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn mul(r: &[P3; 3], v: P3) -> P3 {
    [dot(r[0], v), dot(r[1], v), dot(r[2], v)]
}

fn det(r: &[P3; 3]) -> f64 {
    r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[0][1] * (r[1][0] * r[2][2] - r[1][2] * r[2][0])
        + r[0][2] * (r[1][0] * r[2][1] - r[1][1] * r[2][0])
}

fn centroid(v: &[P3]) -> P3 {
    let n = v.len().max(1) as f64;
    let mut c = [0.0; 3];
    for p in v {
        for i in 0..3 {
            c[i] += p[i] / n;
        }
    }
    c
}

/// What a turn and a move leave unchanged: the counts, the circle radii
/// and the distances of the vertices from their centre, sorted.
struct Invariants {
    counts: [usize; 6],
    radii: Vec<f64>,
    spread: Vec<f64>,
}

fn invariants(s: &Solid) -> Invariants {
    let mut radii: Vec<f64> = s
        .curves
        .iter()
        .filter_map(|c| match c {
            Curve::Circle { radius, .. } => Some(*radius),
            _ => None,
        })
        .collect();
    radii.sort_by(f64::total_cmp);
    let c = centroid(&s.vertices);
    let mut spread: Vec<f64> = s
        .vertices
        .iter()
        .map(|v| dot(sub(*v, c), sub(*v, c)).sqrt())
        .collect();
    spread.sort_by(f64::total_cmp);
    Invariants {
        counts: [
            s.vertices.len(),
            s.edges.len(),
            s.faces.len(),
            s.curves.len(),
            s.bends.len(),
            s.mills.len(),
        ],
        radii,
        spread,
    }
}

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= TOL)
}

/// The 24 turns that map the axes onto the axes.
fn axis_turns(sign: f64) -> Vec<[P3; 3]> {
    let perms = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let mut out = Vec::with_capacity(24);
    for p in perms {
        for signs in 0..8 {
            let mut r = [[0.0; 3]; 3];
            for (i, &j) in p.iter().enumerate() {
                r[i][j] = if signs & (1 << i) == 0 { 1.0 } else { -1.0 };
            }
            if det(&r) * sign > 0.0 {
                out.push(r);
            }
        }
    }
    out
}

/// Eigenvalues and eigenvectors (as columns) of a symmetric 3 × 3 matrix,
/// by Jacobi rotations, eigenvalues ascending.
fn eigen(mut a: [P3; 3]) -> ([f64; 3], [P3; 3]) {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..50 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs()).max(1e-300) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in a.iter_mut() {
                let (akp, akq) = (row[p], row[q]);
                row[p] = c * akp - s * akq;
                row[q] = s * akp + c * akq;
            }
            let (rp, rq) = (a[p], a[q]);
            for k in 0..3 {
                a[p][k] = c * rp[k] - s * rq[k];
                a[q][k] = s * rp[k] + c * rq[k];
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&i, &j| a[i][i].total_cmp(&a[j][j]));
    let vals = idx.map(|i| a[i][i]);
    let mut vecs = [[0.0; 3]; 3];
    for (col, &i) in idx.iter().enumerate() {
        for row in 0..3 {
            vecs[row][col] = v[row][i];
        }
    }
    (vals, vecs)
}

/// The turns that carry the principal axes of `a` onto those of `b`, when
/// each solid's three axes are distinct.
fn principal_turns(a: &[P3], b: &[P3], sign: f64) -> Vec<[P3; 3]> {
    let axes = |v: &[P3]| {
        let c = centroid(v);
        let mut m = [[0.0; 3]; 3];
        for p in v {
            let d = sub(*p, c);
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] += d[i] * d[j];
                }
            }
        }
        eigen(m)
    };
    let (la, ea) = axes(a);
    let (lb, eb) = axes(b);
    let distinct = |l: [f64; 3]| {
        let scale = l[2].abs().max(1e-12);
        (l[1] - l[0]) > 1e-6 * scale && (l[2] - l[1]) > 1e-6 * scale
    };
    if !distinct(la) || !distinct(lb) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for signs in 0..8 {
        let s = [0, 1, 2].map(|i| if signs & (1 << i) == 0 { 1.0 } else { -1.0 });
        // r = Eb · S · Eaᵀ
        let mut r = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = (0..3).map(|k| eb[i][k] * s[k] * ea[j][k]).sum();
            }
        }
        if det(&r) * sign > 0.0 {
            out.push(r);
        }
    }
    out
}

type Cell = (i64, i64, i64);

fn cell(p: P3) -> Cell {
    let q = |x: f64| (x / (4.0 * TOL)).floor() as i64;
    (q(p[0]), q(p[1]), q(p[2]))
}

/// Whether every vertex of `a`, turned by `r` and moved by `t`, lands on a
/// distinct vertex of `b` (given as a grid).
fn lands(a: &[P3], grid: &HashMap<Cell, Vec<(usize, P3)>>, r: &[P3; 3], t: P3) -> bool {
    let mut used = vec![false; a.len()];
    for p in a {
        let q = mul(r, *p);
        let q = [q[0] + t[0], q[1] + t[1], q[2] + t[2]];
        let (cx, cy, cz) = cell(q);
        let mut hit = None;
        'search: for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(list) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &(k, v) in list {
                            if !used[k] && dot(sub(v, q), sub(v, q)) <= TOL * TOL {
                                hit = Some(k);
                                break 'search;
                            }
                        }
                    }
                }
            }
        }
        match hit {
            Some(k) => used[k] = true,
            None => return false,
        }
    }
    true
}

/// A solid that only has faces (no mesh) can be compared.
fn comparable(s: &Solid) -> bool {
    s.mesh.is_none() && !s.vertices.is_empty() && !s.faces.is_empty()
}

/// Remembers what it has compared, since a dossier asks about the same
/// pairs of solids again and again.
pub struct Matcher<'a> {
    solids: &'a [Solid],
    inv: HashMap<usize, Invariants>,
    seen: HashMap<(usize, usize), Option<Fit>>,
}

impl<'a> Matcher<'a> {
    pub fn new(solids: &'a [Solid]) -> Self {
        Matcher {
            solids,
            inv: HashMap::new(),
            seen: HashMap::new(),
        }
    }

    /// The turn and move that carry solid `a` onto solid `b`, if `b` is
    /// `a` turned and moved.
    pub fn fit(&mut self, a: usize, b: usize) -> Option<Fit> {
        if a == b {
            return Some(Fit {
                r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                t: [0.0; 3],
            });
        }
        if let Some(f) = self.seen.get(&(a, b)) {
            return *f;
        }
        let f = self.compute(a, b, 1.0);
        self.seen.insert((a, b), f);
        f
    }

    /// Whether solid `b` is the mirror image of solid `a`, turned and
    /// moved: two parts the model builds apart, a left and a right.
    pub fn mirrored(&mut self, a: usize, b: usize) -> bool {
        a != b && self.compute(a, b, -1.0).is_some()
    }

    fn compute(&mut self, a: usize, b: usize, sign: f64) -> Option<Fit> {
        let (sa, sb) = (&self.solids[a], &self.solids[b]);
        if !comparable(sa) || !comparable(sb) {
            return None;
        }
        for i in [a, b] {
            if !self.inv.contains_key(&i) {
                let v = invariants(&self.solids[i]);
                self.inv.insert(i, v);
            }
        }
        let (ia, ib) = (&self.inv[&a], &self.inv[&b]);
        if ia.counts != ib.counts || !close(&ia.radii, &ib.radii) || !close(&ia.spread, &ib.spread)
        {
            return None;
        }
        let mut grid: HashMap<Cell, Vec<(usize, P3)>> = HashMap::new();
        for (k, v) in sb.vertices.iter().enumerate() {
            grid.entry(cell(*v)).or_default().push((k, *v));
        }
        let (ca, cb) = (centroid(&sa.vertices), centroid(&sb.vertices));
        let try_turn = |r: [P3; 3]| {
            let rc = mul(&r, ca);
            let t = sub(cb, rc);
            lands(&sa.vertices, &grid, &r, t).then_some(Fit { r, t })
        };
        axis_turns(sign).into_iter().find_map(try_turn).or_else(|| {
            principal_turns(&sa.vertices, &sb.vertices, sign)
                .into_iter()
                .find_map(try_turn)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block(at: P3, size: P3, turn: Option<[P3; 3]>) -> Solid {
        let mut vertices = Vec::new();
        for i in 0..8 {
            let p = [
                if i & 1 == 0 { 0.0 } else { size[0] },
                if i & 2 == 0 { 0.0 } else { size[1] },
                if i & 4 == 0 { 0.0 } else { size[2] },
            ];
            let p = match &turn {
                Some(r) => mul(r, p),
                None => p,
            };
            vertices.push([p[0] + at[0], p[1] + at[1], p[2] + at[2]]);
        }
        let mut s: Solid = serde_json::from_value(json!({
            "id": "s",
            "vertices": vertices,
            "curves": [{"kind": "line"}],
            "edges": [{"start": 0, "end": 1, "curve": 0}],
            "surfaces": [],
            "faces": [{"surface": 0, "loops": [[{"edge": 0, "forward": true}]], "sameSense": true}],
        }))
        .unwrap();
        s.id = format!("{at:?}");
        s
    }

    #[test]
    fn a_left_and_a_right_are_mirrors_not_the_same_part() {
        // Three arms of different lengths along x, y and z (a corner no
        // turn makes into its mirror), and its mirror across x = 0.
        let l = |sx: f64| {
            let mut s = block([0.0; 3], [100.0, 20.0, 5.0], None);
            for (at, size) in [
                ([0.0, 20.0, 0.0], [20.0, 60.0, 5.0]),
                ([0.0, 0.0, 5.0], [20.0, 20.0, 35.0]),
            ] {
                s.vertices.extend(block(at, size, None).vertices);
            }
            for v in &mut s.vertices {
                v[0] *= sx;
            }
            s
        };
        let solids = vec![l(1.0), l(-1.0)];
        let mut m = Matcher::new(&solids);
        assert!(m.fit(0, 1).is_none());
        assert!(m.mirrored(0, 1));
    }

    #[test]
    fn a_moved_block_is_the_same_part() {
        let solids = vec![
            block([0.0; 3], [295.0, 896.0, 6.0], None),
            block([265.0, 0.0, 0.0], [295.0, 896.0, 6.0], None),
        ];
        let mut m = Matcher::new(&solids);
        let f = m.fit(0, 1).expect("same part");
        assert!((f.t[0] - 265.0).abs() < 1e-9);
    }

    #[test]
    fn a_turned_block_is_the_same_part_and_a_longer_one_is_not() {
        let quarter = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let solids = vec![
            block([0.0; 3], [100.0, 40.0, 10.0], None),
            block([500.0, 20.0, 3.0], [100.0, 40.0, 10.0], Some(quarter)),
            block([0.0; 3], [100.5, 40.0, 10.0], None),
        ];
        let mut m = Matcher::new(&solids);
        let f = m.fit(0, 1).expect("turned");
        for (k, p) in solids[0].vertices.iter().enumerate() {
            let q = mul(&f.r, *p);
            let q = [q[0] + f.t[0], q[1] + f.t[1], q[2] + f.t[2]];
            assert!(
                solids[1]
                    .vertices
                    .iter()
                    .any(|v| dot(sub(*v, q), sub(*v, q)) < 1e-12),
                "vertex {k}"
            );
        }
        assert!(m.fit(0, 2).is_none());
    }

    #[test]
    fn an_oblique_turn_is_found_by_the_principal_axes() {
        let (c, s) = (0.6f64, 0.8f64);
        let turn = [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]];
        let solids = vec![
            block([0.0; 3], [100.0, 40.0, 10.0], None),
            block([7.0, 8.0, 9.0], [100.0, 40.0, 10.0], Some(turn)),
        ];
        let mut m = Matcher::new(&solids);
        assert!(m.fit(0, 1).is_some());
    }
}
