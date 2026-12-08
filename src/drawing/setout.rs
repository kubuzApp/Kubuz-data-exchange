//! Setting out on the general arrangement: the posts and columns a product
//! stands on, measured on the plan from one zero point (the corner of
//! their grid), and the heights that matter on site as level marks from
//! the floor at 0 (ISO 129-1 coordinate dimensions; level symbol after
//! ISO 7519 / ISO 4067-2).

use super::iso::Scene;
use super::text;
use crate::pdf::{font, Content};

/// A post is at least this share of the product's height tall.
const TALL: f64 = 0.3;
/// A post is at least this many times taller than wide.
const SLENDER: f64 = 3.0;
/// A post is at least this wide both ways (mm): a column, not a strip.
const STOUT: f64 = 40.0;
/// A post's foot is at most this high above the floor (mm): it stands on
/// a base plate or goes into the ground.
const FOOT: f64 = 20.0;
/// Centres closer than this (mm) are one line of the grid.
const SAME: f64 = 1.0;

/// The posts' grid on the plan and their tops.
#[derive(Clone, Debug, PartialEq)]
pub struct SetOut {
    /// The zero point: the lowest x and y of the posts' centres.
    pub zero: [f64; 2],
    /// The distinct centres along x and y, ascending.
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    /// The heights worth a level, ascending, one per height: the posts'
    /// tops and the underside and top of what hangs between them.
    pub tops: Vec<f64>,
}

fn distinct(mut v: Vec<f64>, tol: f64) -> Vec<f64> {
    v.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for x in v {
        if out.last().is_none_or(|l| x - l > tol) {
            out.push(x);
        }
    }
    out
}

/// Whether a part reaches the floor itself or through the parts under its
/// centre `c` (a levelling foot: threaded rod on a foot plate), at most
/// `depth` parts down.
fn stands(all: &[[f64; 6]], b: &[f64; 6], c: [f64; 2], depth: usize) -> bool {
    if b[2] <= FOOT {
        return true;
    }
    depth > 0
        && all.iter().any(|o| {
            o[2] < b[2] - 1.0
                && o[5] >= b[2] - 5.0
                && o[0] <= c[0] + 1.0
                && o[3] >= c[0] - 1.0
                && o[1] <= c[1] + 1.0
                && o[4] >= c[1] - 1.0
                && stands(all, o, c, depth - 1)
        })
}

/// One post per place: a post whose plan comes closer to a bigger one
/// than its own width is part of it (a mast with a sleeve or a second
/// tube beside it), so it gives no line of the grid.
fn apart(mut posts: Vec<[f64; 6]>) -> Vec<[f64; 6]> {
    let area = |b: &[f64; 6]| (b[3] - b[0]) * (b[4] - b[1]);
    posts.sort_by(|a, b| area(b).total_cmp(&area(a)));
    let mut out: Vec<[f64; 6]> = Vec::new();
    for b in posts {
        let w = (b[3] - b[0]).min(b[4] - b[1]);
        let near = out.iter().any(|o| {
            let gx = (o[0] - b[3]).max(b[0] - o[3]);
            let gy = (o[1] - b[4]).max(b[1] - o[4]);
            gx.max(gy) < w
        });
        if !near {
            out.push(b);
        }
    }
    out
}

/// The underside and top of what hangs between the posts clear of the
/// floor (a gate's leaves: their clearance and height, ISO 129-1 levels):
/// parts within the posts' grid on the plan whose feet stand higher than
/// a post's foot may.
fn hung(all: &[[f64; 6]], posts: &[[f64; 6]]) -> Vec<f64> {
    let lo = |k: usize| posts.iter().map(|b| b[k]).fold(f64::INFINITY, f64::min);
    let hi = |k: usize| posts.iter().map(|b| b[k]).fold(f64::NEG_INFINITY, f64::max);
    let (x0, y0, x1, y1, top) = (lo(0), lo(1), hi(3), hi(4), hi(5));
    let between: Vec<&[f64; 6]> = all
        .iter()
        .filter(|b| !posts.contains(b))
        .filter(|b| {
            b[0] >= x0 - SAME && b[3] <= x1 + SAME && b[1] >= y0 - SAME && b[4] <= y1 + SAME
        })
        .filter(|b| b[2] > FOOT && b[5] < top - SAME)
        .collect();
    if between.is_empty() {
        return Vec::new();
    }
    let under = between.iter().map(|b| b[2]).fold(f64::INFINITY, f64::min);
    let over = between
        .iter()
        .map(|b| b[5])
        .fold(f64::NEG_INFINITY, f64::max);
    vec![under, over]
}

/// The posts of a product standing on the floor (the view's z = 0), when
/// it has two or more.
pub fn find(scene: &Scene) -> Option<SetOut> {
    let e = scene.extents();
    if e[2] > 0.5 || e[5] <= 0.5 {
        return None;
    }
    let lz = e[5] - e[2];
    let all: Vec<[f64; 6]> = (0..scene.objects()).map(|i| scene.bounds(i)).collect();
    let posts: Vec<[f64; 6]> = all
        .iter()
        .filter(|b| {
            let (dx, dy, dz) = (b[3] - b[0], b[4] - b[1], b[5] - b[2]);
            dz >= TALL * lz
                && dz >= SLENDER * dx.max(dy)
                && dx.min(dy) >= STOUT
                && b[5] > FOOT
                && stands(&all, b, [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0], 3)
        })
        .copied()
        .collect();
    let posts = apart(posts);
    let xs = distinct(posts.iter().map(|b| (b[0] + b[3]) / 2.0).collect(), SAME);
    let ys = distinct(posts.iter().map(|b| (b[1] + b[4]) / 2.0).collect(), SAME);
    if posts.len() < 2 || xs.len() * ys.len() < 2 {
        return None;
    }
    let mut tops: Vec<f64> = posts.iter().map(|b| b[5]).collect();
    tops.extend(hung(&all, &posts));
    let tops = distinct(tops, 5.0);
    Some(SetOut {
        zero: [xs[0], ys[0]],
        xs,
        ys,
        tops,
    })
}

/// A level's value from the floor: `±0`, `+2703`, `-700`.
pub fn level_text(z: f64) -> String {
    let t = text::mm(z.abs());
    if t == "0" {
        "±0".into()
    } else if z > 0.0 {
        format!("+{t}")
    } else {
        format!("-{t}")
    }
}

/// The levels worth a mark, ascending: the floor, the deepest point when
/// the product goes into the ground, the given heights (post tops,
/// landings) and the top, closer ones than `tol` taken once.
pub fn levels(ext: &[f64; 6], heights: &[f64], tol: f64, top: bool) -> Vec<f64> {
    let mut v = vec![0.0];
    if top {
        v.push(ext[5]);
    }
    if ext[2] < -0.5 {
        v.push(ext[2]);
    }
    for z in heights {
        if *z > ext[2] - 0.5 && *z < ext[5] + 0.5 && v.iter().all(|w| (w - z).abs() > tol) {
            v.push(*z);
        }
    }
    v.sort_by(f64::total_cmp);
    v
}

/// The levels drawn at a scale: one closer than `tol` (model mm) to a
/// level kept already is left out; the floor, the top and the deepest
/// point are kept first, then the others from the highest down.
pub fn thin(levels: &[f64], ext: &[f64; 6], tol: f64) -> Vec<f64> {
    let fixed = |z: f64| z.abs() < 1e-9 || (z - ext[5]).abs() < 1e-9 || (z - ext[2]).abs() < 1e-9;
    let mut kept: Vec<f64> = levels.iter().copied().filter(|z| fixed(*z)).collect();
    let mut rest: Vec<f64> = levels.iter().copied().filter(|z| !fixed(*z)).collect();
    rest.sort_by(|a, b| b.total_cmp(a));
    for z in rest {
        if kept.iter().all(|k| (k - z).abs() >= tol) {
            kept.push(z);
        }
    }
    kept.sort_by(f64::total_cmp);
    kept
}

/// Lettering of set-out values and levels.
pub const H: f64 = super::dims::H;
/// The room an x set-out row takes under a view, above the overall
/// dimension's value.
const X_ROOM: f64 = 6.0;
/// A projection line ends this far beyond its value.
const TICK: f64 = 1.5;
/// The level symbol: an open triangle, point down on the level line.
const TRI_H: f64 = 2.5;
const TRI_W: f64 = 2.9;

/// How far a band of coordinates with these values reaches from the
/// view: projection line, value and a gap.
pub fn band(texts: &[String]) -> f64 {
    let tw = texts.iter().map(|t| font::width(t, H)).fold(0.0, f64::max);
    1.0 + tw + TICK + 1.0
}

/// The set-out values of one axis, from the zero point.
pub fn texts(vals: &[f64], zero: f64) -> Vec<String> {
    vals.iter().map(|v| text::mm(v - zero)).collect()
}

/// X coordinates under a view, in the room above the overall dimension
/// below it: a short projection line down from `y_edge` (the view's
/// lower edge) and the value beside it, right of the line or, where that
/// meets another line or the next value, left of it. `ps` are the paper x
/// of the centres, ascending; `keep` paper x of other lines running down
/// through the room (the overall dimension's extension lines). Returns
/// the paper boxes of the values.
pub fn x_ordinates(
    c: &mut Content,
    ps: &[f64],
    texts: &[String],
    y_edge: f64,
    keep: &[f64],
) -> Vec<[f64; 4]> {
    let top = y_edge - 1.0;
    let base = y_edge - X_ROOM + 0.5;
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    for (k, (p, t)) in ps.iter().zip(texts).enumerate() {
        let tw = font::width(t, H);
        let next = ps.get(k + 1).copied().unwrap_or(f64::INFINITY);
        let prev = boxes.last().map_or(f64::NEG_INFINITY, |b| b[2]);
        let clear = |a: f64, b: f64| {
            !keep.iter().any(|q| *q > a - 0.3 && *q < b + 0.3) && a > prev + 0.8 && b < next - 0.3
        };
        let right = [p + 0.6, p + 0.6 + tw];
        let left = [p - 0.6 - tw, p - 0.6];
        let r = if clear(right[0], right[1]) || !clear(left[0], left[1]) {
            right
        } else {
            left
        };
        c.line([*p, top], [*p, base - 0.5]);
        c.text([r[0], base], H, 0.0, t);
        boxes.push([r[0], base, r[1], base + H]);
    }
    boxes
}

/// Y coordinates left of a view: a projection line from `x_edge` (the
/// view's left edge) out past its value, the value on it, right-aligned.
pub fn y_ordinates(
    c: &mut Content,
    ps: &[f64],
    texts: &[String],
    x_edge: f64,
    keep: &[f64],
) -> Vec<[f64; 4]> {
    let depth = band(texts);
    let mut boxes = Vec::new();
    let mut last_top = f64::NEG_INFINITY;
    for (p, t) in ps.iter().zip(texts) {
        let tw = font::width(t, H);
        let above = [p + 0.5, p + 0.5 + H];
        let below = [p - 0.5 - H, p - 0.5];
        let hits = |r: [f64; 2]| keep.iter().any(|k| *k > r[0] - 0.3 && *k < r[1] + 0.3);
        let flip = hits(above) && !hits(below);
        let r = if flip { below } else { above };
        let r = if r[0] < last_top + 0.5 {
            [last_top + 0.5, last_top + 0.5 + H]
        } else {
            r
        };
        let end = x_edge - 1.0;
        c.line([end, *p], [x_edge - depth, *p]);
        let right = end - 1.0;
        c.text_right(right, r[0], H, t);
        boxes.push([right - tw, r[0], right, r[1]]);
        last_top = r[1];
    }
    boxes
}

/// A level mark at paper height `y`: a level line from `x` to the right,
/// an open triangle standing on it with its point on the line, the value
/// beside the triangle above the line.
pub fn level_mark(c: &mut Content, x: f64, y: f64, t: &str) -> [f64; 4] {
    let tw = font::width(t, H);
    let tx = x + 1.0 + TRI_W + 1.0;
    c.line([x, y], [tx + tw + 0.5, y]);
    let apex = [x + 1.0 + TRI_W / 2.0, y];
    c.polyline(
        &[
            apex,
            [apex[0] - TRI_W / 2.0, y + TRI_H],
            [apex[0] + TRI_W / 2.0, y + TRI_H],
        ],
        true,
    );
    c.text([tx, y + 0.8], H, 0.0, t);
    [x, y, tx + tw + 0.5, y + 0.8 + H]
}

/// The width a level mark with this value takes.
pub fn mark_w(t: &str) -> f64 {
    1.0 + TRI_W + 1.0 + font::width(t, H) + 0.5
}

/// Level marks stacked in columns so no two touch: each mark goes in the
/// first column where it keeps `H + 1,5` from the marks already there,
/// the highest first, so a lower mark's leader passes under the marks
/// before it. Returns each mark's column.
pub fn columns(ys: &[f64]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..ys.len()).collect();
    order.sort_by(|a, b| ys[*b].total_cmp(&ys[*a]));
    let mut cols: Vec<Vec<f64>> = Vec::new();
    let mut out = vec![0; ys.len()];
    for i in order {
        let y = ys[i];
        let k = cols
            .iter()
            .position(|col| col.iter().all(|o| (o - y).abs() >= H + 1.5))
            .unwrap_or(cols.len());
        if k == cols.len() {
            cols.push(Vec::new());
        }
        cols[k].push(y);
        out[i] = k;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_read_from_the_floor() {
        assert_eq!(level_text(0.0), "±0");
        assert_eq!(level_text(2703.0), "+2703");
        assert_eq!(level_text(-700.0), "-700");
    }

    #[test]
    fn a_post_top_next_to_the_top_gives_way() {
        let ext = [0.0, 0.0, -700.0, 3600.0, 100.0, 1704.0];
        assert_eq!(
            levels(&ext, &[1700.0], 10.0, true),
            vec![-700.0, 0.0, 1704.0]
        );
        assert_eq!(
            levels(&ext, &[1200.0], 10.0, false),
            vec![-700.0, 0.0, 1200.0]
        );
    }

    #[test]
    fn levels_that_would_touch_on_paper_are_one_the_highest() {
        let ext = [0.0, 0.0, 0.0, 6000.0, 6000.0, 2703.0];
        let all = [0.0, 2388.0, 2400.6, 2443.9, 2703.0];
        assert_eq!(thin(&all, &ext, 150.0), vec![0.0, 2443.9, 2703.0]);
    }

    #[test]
    fn a_lower_mark_moves_out_a_column_under_the_higher() {
        assert_eq!(columns(&[0.0, 30.0, 31.0, 32.0]), vec![0, 2, 1, 0]);
    }

    #[test]
    fn a_tube_beside_a_mast_is_part_of_it() {
        let mast = [0.0, 0.0, 0.0, 200.0, 200.0, 4000.0];
        let tube = [230.0, 50.0, 0.0, 290.0, 110.0, 1500.0];
        let other = [4000.0, 0.0, 0.0, 4200.0, 200.0, 4000.0];
        assert_eq!(apart(vec![tube, mast, other]), vec![mast, other]);
    }
}
