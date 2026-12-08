//! A straight flight of steps found in the placed parts: three or more
//! flat parts of one position whose centres climb by one step (the same
//! rise and going each time). The general arrangement then gives it what
//! a stair drawing gives (DIN 18065): the treads numbered along the
//! walking line, the rise and going chains, the pitch and the widths.

use super::dims;
use super::iso::Scene;
use super::text;
use crate::dxf::blank::P2;
use crate::pdf::{font, Content};

/// Steps are equal within this, mm.
const SAME: f64 = 0.5;

#[derive(Clone, Debug)]
pub struct Flight {
    /// The treads' extents, bottom to top.
    pub treads: Vec<[f64; 6]>,
    /// The horizontal direction the flight climbs in (unit).
    pub u: [f64; 2],
    pub rise: f64,
    pub going: f64,
    /// Tread size across and along the climb.
    pub width: f64,
    pub depth: f64,
    /// The top of the floor or landing the flight arrives on, when it is
    /// one rise above the last tread.
    pub arrival: Option<f64>,
    /// The top of the landing the flight starts from, when it is one
    /// rise under the first tread; else the flight starts on the floor.
    pub start: Option<f64>,
}

impl Flight {
    /// The pitch, degrees.
    pub fn angle(&self) -> f64 {
        self.rise.atan2(self.going).to_degrees()
    }

    pub fn top(&self, i: usize) -> f64 {
        self.treads[i][5]
    }

    /// Where a tread's nosing (its front edge, toward the bottom of the
    /// flight) stands along the climb, at the flight's middle across it.
    pub fn nose(&self, i: usize) -> [f64; 3] {
        let b = self.treads[i];
        let c = [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0];
        [
            c[0] - self.u[0] * self.depth / 2.0,
            c[1] - self.u[1] * self.depth / 2.0,
            b[5],
        ]
    }

    pub fn centre(&self, i: usize) -> [f64; 3] {
        let b = self.treads[i];
        [(b[0] + b[3]) / 2.0, (b[1] + b[4]) / 2.0, b[5]]
    }
}

fn centre(b: &[f64; 6]) -> [f64; 3] {
    [
        (b[0] + b[3]) / 2.0,
        (b[1] + b[4]) / 2.0,
        (b[2] + b[5]) / 2.0,
    ]
}

fn flat(b: &[f64; 6]) -> bool {
    let (dx, dy, dz) = (b[3] - b[0], b[4] - b[1], b[5] - b[2]);
    dz < 0.5 * dx.min(dy)
}

/// The flights of a scene: per position (`owner_row`), its flat parts
/// that climb by one step. Where two positions make one flight (a steel
/// tray under a wooden tread), the upper one stays.
pub fn flights(scene: &Scene, owner_row: &[usize]) -> Vec<Flight> {
    let n_rows = owner_row.iter().copied().max().map_or(0, |m| m + 1);
    let mut out: Vec<Flight> = Vec::new();
    for row in 0..n_rows {
        let objs: Vec<[f64; 6]> = (0..owner_row.len())
            .filter(|&i| owner_row[i] == row)
            .map(|i| scene.bounds(i))
            .collect();
        let mut objs: Vec<[f64; 6]> = objs.into_iter().filter(flat).collect();
        if objs.len() < 3 {
            continue;
        }
        objs.sort_by(|a, b| centre(a)[2].total_cmp(&centre(b)[2]));
        let c: Vec<[f64; 3]> = objs.iter().map(centre).collect();
        let d = |i: usize| {
            [
                c[i + 1][0] - c[i][0],
                c[i + 1][1] - c[i][1],
                c[i + 1][2] - c[i][2],
            ]
        };
        // A dog-leg stair is one position in two flights: cut the row
        // where the step changes.
        let mut i = 0;
        while i + 1 < c.len() {
            let step = d(i);
            let mut j = i + 1;
            while j + 1 < c.len() && (0..3).all(|k| (d(j)[k] - step[k]).abs() <= SAME) {
                j += 1;
            }
            let going = step[0].hypot(step[1]);
            if j - i >= 2 && step[2] >= 30.0 && going >= 50.0 {
                let u = [step[0] / going, step[1] / going];
                let b = objs[i];
                let (ex, ey) = (b[3] - b[0], b[4] - b[1]);
                // Tread size along the climb and across it (a straight
                // flight runs along x or y; otherwise the box is all we
                // know).
                let (depth, width) = if u[0].abs() >= u[1].abs() {
                    (ex, ey)
                } else {
                    (ey, ex)
                };
                out.push(Flight {
                    treads: objs[i..=j].to_vec(),
                    u,
                    rise: step[2],
                    going,
                    width,
                    depth,
                    arrival: None,
                    start: None,
                });
            }
            i = j;
        }
    }
    // One flight per staircase: a position stacked on another one's
    // treads (same steps, same places) wins over it.
    out.sort_by(|a, b| b.top(0).total_cmp(&a.top(0)));
    let mut kept: Vec<Flight> = Vec::new();
    for f in out {
        let twin = kept.iter().any(|k| {
            k.treads.len() == f.treads.len()
                && (k.rise - f.rise).abs() <= SAME
                && (k.going - f.going).abs() <= SAME
                && {
                    let (a, b) = (k.centre(0), f.centre(0));
                    (a[0] - b[0]).hypot(a[1] - b[1]) <= k.depth.max(f.depth)
                }
        });
        if !twin {
            kept.push(f);
        }
    }
    // The arrival: a flat part one rise above the last tread, further up
    // the climb; the start: one a rise under the first, further down.
    for f in &mut kept {
        let last = f.treads.len() - 1;
        let along = |p: [f64; 3]| p[0] * f.u[0] + p[1] * f.u[1];
        let level = |want: f64, beyond: &dyn Fn(f64) -> bool| {
            (0..scene.objects())
                .map(|i| scene.bounds(i))
                .find(|b| flat(b) && (b[5] - want).abs() <= 2.0 && beyond(along(centre(b))))
                .map(|b| b[5])
        };
        let (hi, lo) = (along(f.centre(last)), along(f.centre(0)));
        let half = f.depth / 2.0;
        f.arrival = level(f.top(last) + f.rise, &|a| a > hi + half);
        f.start = level(f.top(0) - f.rise, &|a| a < lo - half);
    }
    kept.sort_by(|a, b| a.top(0).total_cmp(&b.top(0)));
    kept
}

/// Levels as a chain: equal steps in a row become one piece
/// `(from, to, count)`.
pub fn compress(levels: &[f64]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < levels.len() {
        let d = levels[i + 1] - levels[i];
        let mut j = i + 1;
        while j + 1 < levels.len() && ((levels[j + 1] - levels[j]) - d).abs() <= SAME {
            j += 1;
        }
        out.push((i, j));
        i = j;
    }
    out
}

/// Which elevation shows a flight on its true pitch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Front,
    Left,
}

impl Flight {
    pub fn on(&self) -> On {
        if self.u[0].abs() >= self.u[1].abs() {
            On::Front
        } else {
            On::Left
        }
    }

    /// Whether the flight climbs to the right in its elevation (the left
    /// view looks along +x, so -y is to the right).
    pub fn climbs_right(&self) -> bool {
        match self.on() {
            On::Front => self.u[0] > 0.0,
            On::Left => self.u[1] < 0.0,
        }
    }

    fn along(&self, p: [f64; 3], d: f64) -> [f64; 3] {
        [p[0] + self.u[0] * d, p[1] + self.u[1] * d, p[2]]
    }
}

/// Where a flight's dimensions go on the sheet: each a direction away
/// from the view and the paper level of its line along it.
pub struct Place {
    pub rise: (P2, f64),
    pub going: (P2, f64),
    pub width: (P2, f64),
}

/// A dimension the flight got, for the report.
pub struct Dim {
    pub kind: &'static str,
    pub axis: usize,
    pub view: &'static str,
    pub text: String,
    pub value: f64,
    pub count: usize,
    pub step: f64,
}

/// `n × step (=total)`, or the one value.
fn piece_text(n: usize, step: f64) -> String {
    if n > 1 {
        format!(
            "{} × {} (={})",
            n,
            text::mm_fine(step),
            text::mm(step * n as f64)
        )
    } else {
        text::mm(step)
    }
}

/// Chained pieces between the points of `values`, equal steps as one.
fn pieces(
    values: &[f64],
    pts: &[P2],
    kind: &'static str,
    axis: usize,
    view: &'static str,
    dims_out: &mut Vec<Dim>,
) -> Vec<(P2, P2, String)> {
    compress(values)
        .into_iter()
        .map(|(a, b)| {
            let n = b - a;
            let step = (values[b] - values[a]) / n as f64;
            let t = piece_text(n, step);
            dims_out.push(Dim {
                kind,
                axis,
                view,
                text: t.clone(),
                value: values[b] - values[a],
                count: n,
                step,
            });
            (pts[a], pts[b], t)
        })
        .collect()
}

/// Draws a chain of dimensions: pieces, the direction away from the
/// view and the paper level of the line.
pub type Chain<'a> = dyn Fn(&mut Content, &[(P2, P2, String)], P2, f64) + 'a;

/// Draw a flight's stair dimensions: in its elevation the rise chain
/// from the floor (or landing) over every tread to the arrival, the
/// going chain from nosing to nosing and the pitch at the floor; in the
/// top view the walking line (a circle where it starts, an arrow where
/// it arrives) with the treads numbered from `first_no`, and the tread
/// width.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    c: &mut Content,
    f: &Flight,
    first_no: usize,
    floor: f64,
    show_pitch: bool,
    place: &Place,
    side: &dyn Fn([f64; 3]) -> P2,
    top: &dyn Fn([f64; 3]) -> P2,
    chain: &Chain<'_>,
) -> Vec<Dim> {
    let mut out = Vec::new();
    let last = f.treads.len() - 1;
    let floor = f.start.unwrap_or(floor);
    let view = match f.on() {
        On::Front => "front",
        On::Left => "left",
    };
    let along_axis = if f.on() == On::Front { 0 } else { 1 };
    // The rise chain: floor, each tread's top at its nosing, arrival.
    let mut zs = vec![floor];
    let mut pts = vec![side([
        f.along(f.nose(0), -f.going)[0],
        f.along(f.nose(0), -f.going)[1],
        floor,
    ])];
    for i in 0..=last {
        zs.push(f.top(i));
        pts.push(side(f.nose(i)));
    }
    // Without a floor or landing found above the last tread, the flight
    // arrives one rise higher (DIN 18065: one rise more than treads); the
    // note says so.
    let a = f.arrival.unwrap_or(f.top(last) + f.rise);
    let p = f.along(f.nose(last), f.going);
    zs.push(a);
    pts.push(side([p[0], p[1], a]));
    let rise = pieces(&zs, &pts, "rise", 2, view, &mut out);
    chain(c, &rise, place.rise.0, place.rise.1);
    // The going chain, nosing to nosing, from under the treads.
    let mut ds = Vec::new();
    let mut gp = Vec::new();
    for i in 0..=last {
        let n = f.nose(i);
        ds.push(n[0] * f.u[0] + n[1] * f.u[1]);
        gp.push(side([n[0], n[1], f.treads[i][2]]));
    }
    if f.arrival.is_some() {
        let n = f.along(f.nose(last), f.going);
        ds.push(n[0] * f.u[0] + n[1] * f.u[1]);
        gp.push(side([n[0], n[1], f.treads[last][2] + f.rise]));
    }
    let going = pieces(&ds, &gp, "going", along_axis, view, &mut out);
    chain(c, &going, place.going.0, place.going.1);
    if show_pitch {
        pitch(c, f, floor, side, &mut out, view);
    }
    walking_line(c, f, first_no, top);
    // The tread width across its nosing.
    let b = f.treads[0];
    let nz = f.nose(0);
    let (p, q) = match f.on() {
        On::Front => (top([nz[0], b[1], nz[2]]), top([nz[0], b[4], nz[2]])),
        On::Left => (top([b[0], nz[1], nz[2]]), top([b[3], nz[1], nz[2]])),
    };
    let t = text::mm(f.width);
    chain(c, &[(p, q, t.clone())], place.width.0, place.width.1);
    out.push(Dim {
        kind: "tread-width",
        axis: 1 - along_axis,
        view: "top",
        text: t,
        value: f.width,
        count: 0,
        step: 0.0,
    });
    out
}

fn pitch(
    c: &mut Content,
    f: &Flight,
    floor: f64,
    side: &dyn Fn([f64; 3]) -> P2,
    out: &mut Vec<Dim>,
    view: &'static str,
) {
    // The pitch where the nosing line meets the floor, drawn as its
    // vertical angle under the floor in front of the flight, where
    // nothing else stands.
    let back = (f.top(0) - floor) * f.going / f.rise;
    let pf = side({
        let p = f.along(f.nose(0), -back);
        [p[0], p[1], floor]
    });
    let p0 = side(f.nose(0));
    let l = dims::dist(pf, p0).max(1e-9);
    let d = [(p0[0] - pf[0]) / l, (p0[1] - pf[1]) / l];
    let r = 10.0;
    let right = f.climbs_right();
    let h = if right { [-1.0, 0.0] } else { [1.0, 0.0] };
    c.line(pf, [pf[0] - d[0] * (r + 3.0), pf[1] - d[1] * (r + 3.0)]);
    c.line(pf, [pf[0] + h[0] * (r + 3.0), pf[1]]);
    let ad = (-d[1]).atan2(-d[0]).to_degrees().rem_euclid(360.0);
    let (a0, a1) = if right { (180.0, ad) } else { (ad, 360.0) };
    c.arc(pf, r, a0, a1);
    let at = |deg: f64, k: f64| {
        let t = deg.to_radians();
        [pf[0] + k * t.cos(), pf[1] + k * t.sin()]
    };
    let (s0, s1) = (a0.to_radians(), a1.to_radians());
    dims::arrow(c, at(a0, r), [s0.sin(), -s0.cos()]);
    dims::arrow(c, at(a1, r), [-s1.sin(), s1.cos()]);
    let angle = f.angle();
    let t = text::deg(angle);
    let tw = font::width(&t, dims::H);
    let m = at((a0 + a1) / 2.0, r + 1.5);
    c.text(
        [if right { m[0] - tw } else { m[0] }, m[1] - dims::H],
        dims::H,
        0.0,
        &t,
    );
    out.push(Dim {
        kind: "pitch",
        axis: 2,
        view,
        text: t,
        value: angle,
        count: 0,
        step: 0.0,
    });
}

/// The walking line over the treads' middles (a circle where it starts,
/// an arrow where it arrives), and the treads' numbers beside it.
fn walking_line(c: &mut Content, f: &Flight, first_no: usize, top: &dyn Fn([f64; 3]) -> P2) {
    let last = f.treads.len() - 1;
    let start = top(f.nose(0));
    let end = top(match f.arrival {
        Some(_) => f.along(f.nose(last), f.going),
        None => f.along(f.centre(last), f.depth / 2.0),
    });
    let l = dims::dist(start, end).max(1e-9);
    let w = [(end[0] - start[0]) / l, (end[1] - start[1]) / l];
    // A white edge keeps the line readable over a grating.
    c.save();
    c.stroke_gray(1.0);
    c.width(1.2);
    c.line(start, end);
    c.restore();
    c.circle(start, 1.0);
    c.line([start[0] + w[0], start[1] + w[1]], end);
    dims::arrow(c, end, w);
    let n = [-w[1], w[0]];
    let th = 2.5;
    for i in 0..=last {
        let t = format!("{}", first_no + i);
        let tw = font::width(&t, th);
        let p = top(f.centre(i));
        let q = [
            p[0] + n[0] * (1.0 + th / 2.0 + 0.5),
            p[1] + n[1] * (1.0 + th / 2.0 + 0.5),
        ];
        c.save();
        c.fill_gray(1.0);
        c.rect_fill(
            q[0] - tw / 2.0 - 0.4,
            q[1] - th / 2.0 - 0.4,
            tw + 0.8,
            th + 0.8,
        );
        c.restore();
        c.text([q[0] - tw / 2.0, q[1] - th / 2.0], th, 0.0, &t);
    }
}

/// The flight in words for the remarks: treads, rise, going, pitch, the
/// step length 2 × rise + going (DIN 18065 asks 590 to 650) and the
/// tread.
pub fn note(f: &Flight, first_no: usize, lang: text::Lang) -> String {
    let step = 2.0 * f.rise + f.going;
    format!(
        "{} {}-{}: {} {}, {} {}, {} {}, {} 2 × {} + {} = {}, {} {} × {}",
        lang.t("stair_treads"),
        first_no,
        first_no + f.treads.len() - 1,
        lang.t("stair_rise"),
        text::mm_fine(f.rise),
        lang.t("stair_going"),
        text::mm_fine(f.going),
        lang.t("stair_pitch"),
        text::deg(f.angle()),
        lang.t("stair_step"),
        text::mm_fine(f.rise),
        text::mm_fine(f.going),
        text::mm(step),
        lang.t("stair_tread"),
        text::mm(f.width),
        text::mm(f.depth),
    ) + &if f.arrival.is_none() {
        format!(
            "; {}",
            lang.t("stair_arrival_assumed")
                .replace("{}", &(first_no + f.treads.len() - 1).to_string())
        )
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::compress;

    #[test]
    fn equal_rises_are_one_piece() {
        let l = [0.0, 180.0, 360.0, 540.0, 700.0];
        assert_eq!(compress(&l), vec![(0, 3), (3, 4)]);
    }
}
