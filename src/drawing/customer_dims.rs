//! The product's own dimensions on the approval arrangement (0.21.0):
//! the sizes the configurator shows the customer (CPQ template
//! `dimensions`), given in the view's frame, replace the overall sizes,
//! the runs and the bays. Each lands in the one of the three views that
//! shows its measuring direction at full length, on the side of that
//! view the layout keeps free for it, shortest nearest the view
//! (ISO 129-1).

use serde::Deserialize;

use crate::dxf::blank::P2;
use crate::view::P3;

use super::iso::Dir;
use super::text;

/// One linear or chain dimension as the configurator draws it, in the
/// view's frame (mm, z up).
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomerDim {
    /// The measured points, in order along the dimension (two for a
    /// linear dimension, more for a chain).
    pub points: Vec<P3>,
    /// The unit measuring direction.
    pub direction: P3,
    /// The unit direction from the points toward the dimension line.
    pub normal: P3,
    /// One value per segment, mm, as the configurator measured it.
    pub values: Vec<f64>,
    /// Decimals on the value; none: to a tenth, as the other sizes.
    pub decimals: Option<u32>,
    /// A symbol before the value (`R`, `Ø`).
    pub prefix: Option<String>,
}

/// The six sides of the three views that hold dimension rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    FrontUp,
    FrontLeft,
    /// In the gap between the front and the left view.
    FrontRight,
    /// In the gap between the front and the top view.
    FrontDown,
    TopDown,
    TopLeft,
    /// In the gap between the top and the front view.
    TopUp,
    LeftDown,
    LeftRight,
    LeftUp,
    /// In the gap between the left and the front view.
    LeftLeft,
}

/// Every side, in the order rows are counted.
pub const SIDES: [Side; 11] = [
    Side::FrontUp,
    Side::FrontLeft,
    Side::FrontRight,
    Side::FrontDown,
    Side::TopDown,
    Side::TopLeft,
    Side::TopUp,
    Side::LeftDown,
    Side::LeftRight,
    Side::LeftUp,
    Side::LeftLeft,
];

impl Side {
    pub fn view(self) -> Dir {
        match self {
            Side::FrontUp | Side::FrontLeft | Side::FrontRight | Side::FrontDown => Dir::Front,
            Side::TopDown | Side::TopLeft | Side::TopUp => Dir::Top,
            Side::LeftDown | Side::LeftRight | Side::LeftUp | Side::LeftLeft => Dir::Left,
        }
    }

    /// The paper direction away from the view.
    pub fn out(self) -> P2 {
        match self {
            Side::FrontUp | Side::TopUp | Side::LeftUp => [0.0, 1.0],
            Side::FrontLeft | Side::TopLeft | Side::LeftLeft => [-1.0, 0.0],
            Side::FrontDown | Side::TopDown | Side::LeftDown => [0.0, -1.0],
            Side::FrontRight | Side::LeftRight => [1.0, 0.0],
        }
    }
}

/// A dimension placed: its view side, its row on that side (1 nearest
/// the view), and what to write per segment.
#[derive(Clone, Debug)]
pub struct Placed {
    pub side: Side,
    pub row: usize,
    pub points: Vec<P3>,
    /// The paper direction of the measuring direction in its view.
    pub along: P2,
    pub texts: Vec<String>,
    pub values: Vec<f64>,
}

/// A direction seen in a view, in paper axes: the front view has x
/// right and z up, the top view x right and y up, the left view -y
/// right and z up.
pub fn on_paper(dir: Dir, p: P3) -> P2 {
    match dir {
        Dir::Front => [p[0], p[2]],
        Dir::Top => [p[0], p[1]],
        _ => [-p[1], p[2]],
    }
}

fn len(p: P2) -> f64 {
    p[0].hypot(p[1])
}

fn value_text(d: &CustomerDim, v: f64) -> String {
    let n = match d.decimals {
        None => text::mm(v),
        Some(0) => format!("{}", v.round() as i64),
        Some(k) => format!("{:.*}", k as usize, v).replace('.', ","),
    };
    format!("{}{}", d.prefix.as_deref().unwrap_or(""), n)
}

/// The view a dimension goes in: the one that shows its direction at
/// full length; between equals the one that also shows its normal, then
/// front, top, left. None when no view shows it nearly whole.
fn view_of(d: &CustomerDim) -> Option<Dir> {
    let mut best: Option<(Dir, f64, f64)> = None;
    for dir in [Dir::Front, Dir::Top, Dir::Left] {
        let shown = len(on_paper(dir, d.direction));
        let normal = len(on_paper(dir, d.normal));
        let better = match best {
            None => true,
            Some((_, s, n)) => shown > s + 1e-3 || (shown > s - 1e-3 && normal > n + 1e-3),
        };
        if better {
            best = Some((dir, shown, normal));
        }
    }
    best.filter(|&(_, shown, _)| shown > 0.98)
        .map(|(dir, _, _)| dir)
}

fn usable(d: &CustomerDim) -> bool {
    let finite = |p: &P3| p.iter().all(|v| v.is_finite());
    d.points.len() >= 2
        && d.values.len() + 1 == d.points.len()
        && d.points.iter().all(finite)
        && finite(&d.direction)
        && finite(&d.normal)
        && d.values.iter().all(|v| v.is_finite() && *v >= 0.0)
}

/// The side a size stands on: square to its direction, toward its normal
/// where the view has room there, else the view's usual side (above or
/// under for a horizontal size, left or right for an upright one).
fn side_of(dir: Dir, horizontal: bool, normal: P2) -> Side {
    let (first, second) = match (dir, horizontal) {
        (Dir::Front, true) => (Side::FrontUp, Side::FrontDown),
        (Dir::Front, false) => (Side::FrontLeft, Side::FrontRight),
        (Dir::Top, true) => (Side::TopDown, Side::TopUp),
        (Dir::Top, false) => (Side::TopLeft, Side::TopLeft),
        (_, true) => (Side::LeftDown, Side::LeftUp),
        (_, false) => (Side::LeftRight, Side::LeftLeft),
    };
    let toward = |side: Side| {
        let o = side.out();
        o[0] * normal[0] + o[1] * normal[1]
    };
    if toward(second) > toward(first) + 0.5 {
        second
    } else {
        first
    }
}

/// Every usable dimension in its view and row; the count of the ones
/// left out (malformed, or measured along a direction no view shows).
pub fn place(dims: &[CustomerDim]) -> (Vec<Placed>, usize) {
    let mut placed: Vec<Placed> = Vec::new();
    let mut left_out = 0;
    for d in dims {
        let Some(dir) = view_of(d).filter(|_| usable(d)) else {
            left_out += 1;
            continue;
        };
        let along = on_paper(dir, d.direction);
        let horizontal = along[0].abs() >= along[1].abs();
        let side = side_of(dir, horizontal, on_paper(dir, d.normal));
        placed.push(Placed {
            side,
            row: 0,
            points: d.points.clone(),
            along,
            texts: d.values.iter().map(|&v| value_text(d, v)).collect(),
            values: d.values.clone(),
        });
    }
    // Shortest nearest the view, the longest outside (ISO 129-1).
    placed.sort_by(|a, b| {
        let (ta, tb): (f64, f64) = (a.values.iter().sum(), b.values.iter().sum());
        ta.total_cmp(&tb)
    });
    for side in SIDES {
        let mut row = 0;
        for p in placed.iter_mut().filter(|p| p.side == side) {
            row += 1;
            p.row = row;
        }
    }
    (placed, left_out)
}

/// How many rows a side holds.
pub fn rows(placed: &[Placed], side: Side) -> f64 {
    placed.iter().filter(|p| p.side == side).count() as f64
}

/// The paper direction from the points to the dimension line: the side's
/// own for a dimension along a paper axis, else square to the dimension,
/// toward the side.
pub fn toward(p: &Placed) -> P2 {
    let a = p.along;
    let l = len(a).max(1e-9);
    let u = [a[0] / l, a[1] / l];
    let out = p.side.out();
    if u[0].abs() > 0.999 || u[1].abs() > 0.999 {
        return out;
    }
    let v = [-u[1], u[0]];
    if v[0] * out[0] + v[1] * out[1] >= 0.0 {
        v
    } else {
        [-v[0], -v[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dim(points: Vec<P3>, direction: P3, normal: P3, values: Vec<f64>) -> CustomerDim {
        CustomerDim {
            points,
            direction,
            normal,
            values,
            ..Default::default()
        }
    }

    #[test]
    fn a_width_goes_above_the_front_view_and_a_depth_under_the_left_view() {
        let width = dim(
            vec![[0.0, 0.0, 900.0], [1200.0, 0.0, 900.0]],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            vec![1200.0],
        );
        let depth = dim(
            vec![[0.0, 0.0, 0.0], [0.0, 600.0, 0.0]],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -1.0],
            vec![600.0],
        );
        let height = dim(
            vec![[0.0, 0.0, 0.0], [0.0, 0.0, 900.0]],
            [0.0, 0.0, 1.0],
            [-1.0, 0.0, 0.0],
            vec![900.0],
        );
        let (placed, left_out) = place(&[width, depth, height]);
        assert_eq!(left_out, 0);
        let sides: Vec<Side> = placed.iter().map(|p| p.side).collect();
        assert!(sides.contains(&Side::FrontUp));
        assert!(sides.contains(&Side::FrontLeft));
        assert!(sides.contains(&Side::LeftDown) || sides.contains(&Side::TopLeft));
    }

    #[test]
    fn a_size_stands_on_the_side_its_normal_points_to_where_there_is_room() {
        let near = dim(
            vec![[0.0, 0.0, 0.0], [1500.0, 0.0, 0.0]],
            [1.0, 0.0, 0.0],
            [0.0, -1.0, 0.0],
            vec![1500.0],
        );
        let mut far = near.clone();
        far.points = vec![[1500.0, 3000.0, 0.0], [0.0, 3000.0, 0.0]];
        far.direction = [-1.0, 0.0, 0.0];
        far.normal = [0.0, 1.0, 0.0];
        let side_leg = dim(
            vec![[1500.0, 0.0, 0.0], [1500.0, 3000.0, 0.0]],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            vec![3000.0],
        );
        let (placed, _) = place(&[near, far, side_leg]);
        let sides: Vec<Side> = placed.iter().map(|p| p.side).collect();
        assert!(
            sides.contains(&Side::TopDown) && sides.contains(&Side::TopUp),
            "{sides:?}"
        );
        assert!(sides.contains(&Side::TopLeft), "{sides:?}");
    }

    #[test]
    fn the_shorter_size_stands_nearer_the_view() {
        let a = dim(
            vec![[0.0, 0.0, 0.0], [400.0, 0.0, 0.0]],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            vec![400.0],
        );
        let b = dim(
            vec![[0.0, 0.0, 0.0], [1200.0, 0.0, 0.0]],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            vec![1200.0],
        );
        let (placed, _) = place(&[b, a]);
        let row_of = |v: f64| placed.iter().find(|p| p.values[0] == v).unwrap().row;
        assert_eq!((row_of(400.0), row_of(1200.0)), (1, 2));
    }

    #[test]
    fn a_slanted_size_is_drawn_square_to_itself_and_a_bad_one_is_left_out() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let slope = dim(
            vec![[0.0, 0.0, 0.0], [1000.0, 0.0, 1000.0]],
            [s, 0.0, s],
            [-s, 0.0, s],
            vec![1414.2],
        );
        let skew = dim(
            vec![[0.0, 0.0, 0.0], [1.0, 1.0, 1.0]],
            [0.577, 0.577, 0.577],
            [0.0, 0.0, 1.0],
            vec![1.7],
        );
        let broken = dim(
            vec![[0.0, 0.0, 0.0]],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            vec![],
        );
        let (placed, left_out) = place(&[slope, skew, broken]);
        assert_eq!((placed.len(), left_out), (1, 2));
        let v = toward(&placed[0]);
        assert!((v[0] * placed[0].along[0] + v[1] * placed[0].along[1]).abs() < 1e-9);
    }

    #[test]
    fn decimals_and_a_prefix_are_written_as_asked() {
        let mut d = dim(
            vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]],
            [1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            vec![12.345],
        );
        d.prefix = Some("Ø".into());
        d.decimals = Some(1);
        assert_eq!(value_text(&d, 12.345), "Ø12,3");
        d.decimals = Some(0);
        assert_eq!(value_text(&d, 1199.6), "Ø1200");
    }
}
