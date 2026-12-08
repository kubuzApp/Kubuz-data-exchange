//! The general arrangement sheet (ISO 128-30, first angle): the placed
//! parts seen from the front, from above (below the front view) and from
//! the left (right of the front view), with the overall length, width
//! and height and, for every position whose parts stand at one pitch
//! along an axis, the run `n × p (=total)` from the first to the last
//! centre, chained to the edges (ISO 129-1). A cabinet or a rack
//! (uprights dividing the front into bays) gets the upright centres
//! chained above the front view and each bay's levels chained from the
//! floor inside the bay, in place of the height runs.

use serde::Serialize;

use super::bays::{self, Bays};
use super::customer_dims::{self as cd, Side};
use super::dims::{self, D};
use super::iso::{Dir, Iso, Scene};
use super::lists::{self, Row};
use super::setout;
use super::sheet::Paper;
use super::stair::{self, On};
use super::text::{self, Lang};
use super::Meta;

type Pieces = Vec<(P2, P2, String)>;
use crate::dxf::blank::P2;
use crate::pdf::{font, Content, Doc};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewReport {
    /// `front`, `top` or `left`.
    pub name: String,
    /// Where model `(0, 0)` of the view's picture plane sits on the
    /// sheet, mm.
    pub origin: [f64; 2],
    /// The view's extents on the sheet, mm.
    pub bbox: [f64; 4],
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DimReport {
    /// `overall` (the extents along the axis), `run` (equal spaces
    /// between the centres of one position's parts), `bay` (from one
    /// upright centre to the next) or `level` (a bay's floor or level to
    /// its next level; `first` is where it starts, `pitch` the bay's
    /// left upright centre).
    pub kind: String,
    /// `x`, `y` or `z`.
    pub axis: String,
    /// Which view carries it.
    pub view: String,
    pub text: String,
    /// The measured length.
    pub value: f64,
    /// For a run: the position, how many spaces, the pitch and the first
    /// centre's coordinate along the axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pos: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArrangementReport {
    pub page: usize,
    pub paper: String,
    pub scale: String,
    pub scale_factor: f64,
    /// The assembly's extents `[x0, y0, z0, x1, y1, z1]`, mm.
    pub extents: [f64; 6],
    pub views: Vec<ViewReport>,
    pub dimensions: Vec<DimReport>,
    /// Where the bays and levels come from: `view` (the parts'
    /// `arrangement`) or `guessed` (the parts' proportions); missing
    /// when the sheet has no bays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bays: Option<String>,
    /// The product's own dimensions the sheet could not draw (0.21.0):
    /// malformed, or measured along a direction no view shows whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dimensions_left_out: Option<usize>,
}

/// A run of one position's parts at one pitch along an axis.
struct Run {
    pos: usize,
    axis: usize,
    first: f64,
    last: f64,
    count: usize,
    pitch: f64,
    /// The parts' extent across the axis the run is dimensioned from
    /// (where the extension lines start).
    edge: f64,
    /// For a run that climbs (balusters along a flight), where the last
    /// part's extension line starts.
    edge_last: f64,
    /// The height of the last part's centre (a climbing run's next bay
    /// must lie on the same slope).
    last_z: f64,
    /// Each part's scene object and the point its extension line ends on.
    ends: Vec<(usize, [f64; 3])>,
}

/// The three views and the runs, ready to lay out.
pub struct Plan {
    front: Iso,
    top: Iso,
    left: Iso,
    ext: [f64; 6],
    runs: Vec<Run>,
    bays: Option<Bays>,
    flights: Vec<super::stair::Flight>,
    /// The posts a product stands on, to set out on the plan.
    setout: Option<super::setout::SetOut>,
    /// What the export should say about the bays.
    pub notes: Vec<super::Note>,
}

const GAP: f64 = 12.0;
/// A value's baseline above its dimension line.
const TEXT_UP: f64 = 1.5;
/// A dimension row: the line and its text.
const ROW: f64 = D;

/// Equal spaces are equal within this, and centres on one line within
/// ten times this.
const SAME: f64 = 0.05;

/// Whether a visible line of object `obj` passes within `tol` of `q`.
fn lands(view: &Iso, obj: usize, q: [f64; 2], tol: f64) -> bool {
    view.polylines.iter().zip(&view.owner).any(|(pl, &o)| {
        o == obj
            && pl.windows(2).any(|w| {
                let (a, b) = (w[0], w[1]);
                let ab = [b[0] - a[0], b[1] - a[1]];
                let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-12);
                let t = (((q[0] - a[0]) * ab[0] + (q[1] - a[1]) * ab[1]) / l2).clamp(0.0, 1.0);
                let d = [a[0] + ab[0] * t - q[0], a[1] + ab[1] * t - q[1]];
                d[0].hypot(d[1]) <= tol
            })
    })
}

/// The runs: for every row, the groups of three or more parts whose
/// centres stand on one line along an axis at one pitch (an L-shaped
/// balustrade has a run on each leg).
fn runs(
    scene: &Scene,
    owner_row: &[usize],
    rows: &[Row],
    flights: &[super::stair::Flight],
) -> Vec<Run> {
    let mut out = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        let objs: Vec<usize> = (0..owner_row.len())
            .filter(|&i| owner_row[i] == ri)
            .collect();
        if objs.len() < 3 {
            continue;
        }
        let bounds: Vec<[f64; 6]> = objs.iter().map(|&i| scene.bounds(i)).collect();
        let centres: Vec<[f64; 3]> = bounds
            .iter()
            .map(|b| {
                [
                    (b[0] + b[3]) / 2.0,
                    (b[1] + b[4]) / 2.0,
                    (b[2] + b[5]) / 2.0,
                ]
            })
            .collect();
        let mut taken = vec![false; centres.len()];
        for axis in 0..3 {
            let others = [(axis + 1) % 3, (axis + 2) % 3];
            // Lines along the axis: parts whose other two coordinates
            // agree.
            let mut lines: Vec<Vec<usize>> = Vec::new();
            for (i, c) in centres.iter().enumerate() {
                if taken[i] {
                    continue;
                }
                match lines.iter_mut().find(|l| {
                    let c0 = centres[l[0]];
                    others.iter().all(|&o| (c[o] - c0[o]).abs() <= 10.0 * SAME)
                }) {
                    Some(l) => l.push(i),
                    None => lines.push(vec![i]),
                }
            }
            for line in lines {
                if line.len() < 3 {
                    continue;
                }
                let mut along: Vec<f64> = line.iter().map(|&i| centres[i][axis]).collect();
                along.sort_by(f64::total_cmp);
                let pitch = (along[along.len() - 1] - along[0]) / (along.len() - 1) as f64;
                if pitch < 1.0 || along.windows(2).any(|w| (w[1] - w[0] - pitch).abs() > SAME) {
                    continue;
                }
                // The extension lines start at the parts' outer face
                // across the axis: above for x (the front view), left for
                // z (the front view), below for y (the left view).
                let bs = line.iter().map(|&i| bounds[i]);
                let edge = match axis {
                    0 => bs.map(|b| b[5]).fold(f64::NEG_INFINITY, f64::max),
                    2 => bs.map(|b| b[0]).fold(f64::INFINITY, f64::min),
                    _ => bs.map(|b| b[2]).fold(f64::INFINITY, f64::min),
                };
                for &i in &line {
                    taken[i] = true;
                }
                let ends = line
                    .iter()
                    .map(|&i| {
                        let (b, mut p) = (bounds[i], centres[i]);
                        match axis {
                            0 => p[2] = b[5],
                            2 => p[0] = b[0],
                            _ => p[2] = b[2],
                        }
                        (objs[i], p)
                    })
                    .collect();
                out.push(Run {
                    pos: row.pos,
                    axis,
                    first: along[0],
                    last: along[along.len() - 1],
                    count: along.len() - 1,
                    pitch,
                    edge,
                    edge_last: edge,
                    last_z: 0.0,
                    ends,
                });
            }
        }
        // Climbing runs: four or more upright parts along a flight, one horizontal
        // coordinate the same, the other and the height each stepping by
        // one pitch. Their extension lines start at each end part's top
        // (x, above the front view) or foot (y, under the left view).
        for axis in 0..2 {
            let other = 1 - axis;
            let mut lines: Vec<Vec<usize>> = Vec::new();
            for i in 0..centres.len() {
                let b = bounds[i];
                if taken[i] || b[5] - b[2] < (b[3] - b[0]).min(b[4] - b[1]) {
                    continue;
                }
                match lines
                    .iter_mut()
                    .find(|l| (centres[i][other] - centres[l[0]][other]).abs() <= 10.0 * SAME)
                {
                    Some(l) => l.push(i),
                    None => lines.push(vec![i]),
                }
            }
            for mut line in lines {
                line.sort_by(|&a, &b| centres[a][axis].total_cmp(&centres[b][axis]));
                let c = |k: usize| centres[line[k]];
                let step = |k: usize| (c(k + 1)[axis] - c(k)[axis], c(k + 1)[2] - c(k)[2]);
                // Posts break a balustrade into bays: the stretches at
                // one step whose posts stand in a baluster's place on the
                // same pitch are one run over the whole flight.
                let mut merged: Vec<Run> = Vec::new();
                let mut a = 0;
                while a + 1 < line.len() {
                    let (pitch, rise) = step(a);
                    let mut b = a + 1;
                    while b + 1 < line.len() && {
                        let (p, r) = step(b);
                        (p - pitch).abs() <= SAME && (r - rise).abs() <= SAME
                    } {
                        b += 1;
                    }
                    // A flight that climbs against the axis is one too.
                    let stair_part = flights.iter().any(|f| {
                        (f.going - pitch).abs() <= SAME && (f.rise - rise.abs()).abs() <= SAME
                    });
                    if b - a >= 3 && pitch >= 1.0 && rise.abs() > SAME && !stair_part {
                        let edge_of = |i: usize| {
                            if axis == 0 {
                                bounds[i][5]
                            } else {
                                bounds[i][2]
                            }
                        };
                        for &i in &line[a..=b] {
                            taken[i] = true;
                        }
                        let bay = (
                            c(a)[axis],
                            c(b)[axis],
                            b - a,
                            edge_of(line[a]),
                            edge_of(line[b]),
                        );
                        let joins = merged.last_mut().filter(|m| {
                            let gap = (bay.0 - m.last) / pitch;
                            (m.pitch - pitch).abs() <= SAME
                                && ((bay.0 - m.last) * rise / pitch - (c(a)[2] - m.last_z)).abs()
                                    <= 10.0 * SAME
                                && gap > 1.5
                                && (gap - gap.round()).abs() * pitch <= SAME
                        });
                        match joins {
                            Some(m) => {
                                m.last = bay.1;
                                m.count = ((bay.1 - m.first) / pitch).round() as usize;
                                m.edge_last = bay.4;
                                m.last_z = c(b)[2];
                            }
                            None => merged.push(Run {
                                pos: row.pos,
                                axis,
                                first: bay.0,
                                last: bay.1,
                                count: bay.2,
                                pitch,
                                edge: bay.3,
                                edge_last: bay.4,
                                last_z: c(b)[2],
                                ends: Vec::new(),
                            }),
                        }
                    }
                    a = b;
                }
                out.extend(merged);
            }
        }
    }
    // Two legs with the same run along one axis (an L-shaped balustrade
    // seen from the front) are one dimension.
    let mut kept: Vec<Run> = Vec::new();
    for r in out {
        if !kept.iter().any(|k| {
            k.axis == r.axis
                && k.count == r.count
                && (k.pitch - r.pitch).abs() <= SAME
                && ((k.first - r.first).abs() <= 10.0 * SAME
                    || (k.pos == r.pos && k.edge_last != k.edge))
        }) {
            kept.push(r);
        }
    }
    // A climbing balustrade with bays of other widths (at a landing)
    // keeps its longest bay: that one says the spacing.
    let longest = |r: &Run| {
        kept.iter()
            .filter(|k| k.pos == r.pos && k.axis == r.axis && k.edge_last != k.edge)
            .map(|k| k.count)
            .max()
            .unwrap_or(0)
    };
    let keep: Vec<bool> = kept
        .iter()
        .map(|r| r.edge_last == r.edge || r.count == longest(r))
        .collect();
    let mut kept: Vec<Run> = kept
        .into_iter()
        .zip(keep)
        .filter_map(|(r, k)| k.then_some(r))
        .collect();
    // Nearest the view the run that starts nearest the edge: the next
    // row's extension lines then pass its value by.
    kept.sort_by(|a, b| {
        a.axis
            .cmp(&b.axis)
            .then(a.first.total_cmp(&b.first))
            .then(a.pos.cmp(&b.pos))
    });
    kept
}

/// The views of a scene of two or more placed parts, or `None`. `tags`
/// is each object's layout tag from the view.
pub fn plan(
    scene: &Scene,
    owner_row: &[usize],
    tags: &[Option<crate::view::Arrangement>],
    rows: &[Row],
    min_objects: usize,
) -> Option<Plan> {
    if scene.objects() < min_objects.max(1) {
        return None;
    }
    let front = scene.render(Dir::Front)?;
    let top = scene.render(Dir::Top)?;
    let left = scene.render(Dir::Left)?;
    let (bays, notes) = bays::find(scene, tags);
    let flights = super::stair::flights(scene, owner_row);
    let mut runs = runs(scene, owner_row, rows, &flights);
    // Two runs at the same pitch along one axis (the rails of a door and
    // the glazing beads between them) say the same: the one whose
    // extension lines end on more drawn lines stays.
    let landed: Vec<usize> = runs
        .iter()
        .map(|r| {
            let (view, dir) = if r.axis == 1 {
                (&left, Dir::Left)
            } else {
                (&front, Dir::Front)
            };
            r.ends
                .iter()
                .filter(|&&(obj, p)| lands(view, obj, dir.project(p).0, 0.01 * r.pitch.max(10.0)))
                .count()
        })
        .collect();
    let same = |a: &Run, b: &Run| {
        a.axis == b.axis && a.count == b.count && (a.pitch - b.pitch).abs() <= SAME
    };
    let keep: Vec<bool> = (0..runs.len())
        .map(|i| {
            !(0..runs.len()).any(|j| {
                j != i && same(&runs[i], &runs[j]) && (landed[j], j < i) > (landed[i], false)
            })
        })
        .collect();
    let mut k = keep.iter();
    runs.retain(|_| *k.next().unwrap_or(&true));
    if bays.is_some() {
        // The levels chains say the heights bay by bay.
        runs.retain(|r| r.axis != 2);
    }
    Some(Plan {
        front,
        top,
        left,
        ext: scene.extents(),
        runs,
        setout: if bays.is_none() {
            super::setout::find(scene)
        } else {
            None
        },
        bays,
        flights,
        notes,
    })
}

thread_local! {
    /// Where extension lines of rows beyond the one being drawn leave the
    /// part: its values move along their pieces to keep clear of them.
    static AVOID: std::cell::RefCell<Vec<P2>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A chain of linear dimensions along `v` (unit, away from the part),
/// every line at `level` (paper coordinate along `v`), the pieces in
/// order from the chain's first end to its last. A value that does not
/// fit its piece goes beyond the chain's outer end (ISO 129-1): an end
/// piece's at its own end, a piece's in between after the last end's, as
/// a text row higher would stand among the extension lines of the rows
/// further out.
pub(super) fn chain(c: &mut Content, pieces: &[(P2, P2, String)], v: P2, level: f64) {
    let n = pieces.len();
    if n == 0 {
        return;
    }
    let along = |p: P2| p[0] * v[0] + p[1] * v[1];
    let on_line = |p: P2| {
        [
            p[0] + v[0] * (level - along(p)),
            p[1] + v[1] * (level - along(p)),
        ]
    };
    // The chain's own direction, from its first point to its last.
    let (a0, b1) = (on_line(pieces[0].0), on_line(pieces[n - 1].1));
    let l = (b1[0] - a0[0]).hypot(b1[1] - a0[1]).max(1e-9);
    let u = [(b1[0] - a0[0]) / l, (b1[1] - a0[1]) / l];
    let ur = dims::reading(u);
    let up = [-ur[1], ur[0]];
    let at = |p: P2, d: P2, k: f64| [p[0] + d[0] * k, p[1] + d[1] * k];
    let clear = dims::ARROW_L + 1.5;
    // How far beyond the last end the texts written there reach so far.
    let mut beyond = clear;
    let fits = |i: usize| {
        let (a, b) = (on_line(pieces[i].0), on_line(pieces[i].1));
        font::width(&pieces[i].2, dims::H) + 2.0 <= (b[0] - a[0]).hypot(b[1] - a[1])
    };
    if !fits(n - 1) {
        beyond += font::width(&pieces[n - 1].2, dims::H) + 3.0;
    }
    // A middle value that does not fit stands just past its piece, over a
    // neighbour whose own value moves aside to make room: on one line, or
    // with its total under the line.
    let mut beside: Vec<Option<(P2, P2, bool)>> = vec![None; n];
    let mut shifted: Vec<Option<P2>> = vec![None; n];
    let mut outside = vec![false; n];
    for i in 1..n.saturating_sub(1) {
        let (a, b) = (on_line(pieces[i].0), on_line(pieces[i].1));
        let tw = font::width(&pieces[i].2, dims::H);
        if tw + 2.0 <= (b[0] - a[0]).hypot(b[1] - a[1]) {
            continue;
        }
        let stack_w = pieces[i]
            .2
            .split_once(" (=")
            .map(|(h, tl)| font::width(h, dims::H).max(font::width(&format!("(={tl}"), dims::H)));
        // Count and pitch above the line, the total under it, in its own
        // piece: no neighbour need give room.
        if stack_w.is_some_and(|w| w + 2.0 <= (b[0] - a[0]).hypot(b[1] - a[1])) {
            continue;
        }
        for (j, from) in [(i + 1, b), (i - 1, a)] {
            if beside[j].is_some() || shifted[j].is_some() {
                continue;
            }
            let (na, nb) = (on_line(pieces[j].0), on_line(pieces[j].1));
            let far = if (na[0] - from[0]).hypot(na[1] - from[1]) < 1e-6 {
                nb
            } else {
                na
            };
            let len = (far[0] - from[0]).hypot(far[1] - from[1]);
            if len < 1e-6 {
                continue;
            }
            let out = [(far[0] - from[0]) / len, (far[1] - from[1]) / len];
            let nw = font::width(&pieces[j].2, dims::H);
            let avail = len - nw - 4.0;
            let need = if avail >= tw + clear {
                Some((tw, false))
            } else {
                stack_w.filter(|w| avail >= w + clear).map(|w| (w, true))
            };
            if let Some((w, stacked)) = need {
                beside[i] = Some((from, out, stacked));
                let k = w + clear + (len - w - clear) / 2.0;
                shifted[j] = Some(at(from, out, k));
                break;
            }
            // An end piece gives its whole length: its own value goes
            // beyond its outer end, as a value too long for it would.
            if j == 0 || j + 1 == n {
                let room = len - 2.0;
                let need = if room >= tw + clear {
                    Some(false)
                } else {
                    stack_w.filter(|w| room >= w + clear).map(|_| true)
                };
                if let Some(stacked) = need {
                    beside[i] = Some((from, out, stacked));
                    outside[j] = true;
                    if j + 1 == n && fits(j) {
                        beyond += nw + 3.0;
                    }
                    break;
                }
            }
        }
    }
    for (i, (p, q, text)) in pieces.iter().enumerate() {
        let (a, b) = (on_line(*p), on_line(*q));
        c.line(at(*p, v, dims::GAP), at(a, v, dims::EXT));
        c.line(at(*q, v, dims::GAP), at(b, v, dims::EXT));
        c.line(a, b);
        dims::terminators(c, a, b);
        let tw = font::width(text, dims::H);
        let span = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        // A run too long for its piece keeps its count and pitch above
        // the line and puts its total under it, when each fits.
        let split = text
            .split_once(" (=")
            .map(|(a, b)| (a.to_string(), format!("(={b}")));
        if let Some((head, tail)) = split.filter(|(h, tl)| {
            tw + 2.0 > span
                && font::width(h, dims::H) + 2.0 <= span
                && font::width(tl, dims::H) + 2.0 <= span
        }) {
            let angle = ur[1].atan2(ur[0]).to_degrees();
            let hw = font::width(&head, dims::H);
            c.text(
                at(at(mid, ur, -hw / 2.0), up, TEXT_UP),
                dims::H,
                angle,
                &head,
            );
            let lw = font::width(&tail, dims::H);
            let below = at(at(mid, ur, -lw / 2.0), up, -(1.2 + 0.8 * dims::H));
            c.text(below, dims::H, angle, &tail);
            continue;
        }
        if let Some((end, out, stacked)) = beside[i] {
            let angle = ur[1].atan2(ur[0]).to_degrees();
            let lines: Vec<(String, f64)> = match text.split_once(" (=") {
                Some((h, tl)) if stacked => vec![
                    (h.to_string(), TEXT_UP),
                    (format!("(={tl}"), -(TEXT_UP + dims::H)),
                ],
                _ => vec![(text.clone(), TEXT_UP)],
            };
            for (line, off) in lines {
                let w = font::width(&line, dims::H);
                let s = if ur[0] * out[0] + ur[1] * out[1] > 0.0 {
                    at(end, out, 1.5)
                } else {
                    at(end, out, 1.5 + w)
                };
                c.text(at(s, up, off), dims::H, angle, &line);
            }
            continue;
        }
        let mid = shifted[i].unwrap_or(mid);
        let start = if tw + 2.0 <= span && !outside[i] {
            at(
                at(clear_of_lines(mid, a, b, ur, tw, &on_line), ur, -tw / 2.0),
                up,
                TEXT_UP,
            )
        } else {
            // Beyond the outer end, clear of the arrowhead.
            let (end, out, k) = if i == 0 {
                (a, [-u[0], -u[1]], clear)
            } else if i + 1 == n {
                (b, u, clear)
            } else {
                let k = beyond;
                beyond += tw + 3.0;
                (b1, u, k)
            };
            let s = if ur[0] * out[0] + ur[1] * out[1] > 0.0 {
                at(end, out, k)
            } else {
                at(end, out, k + tw)
            };
            at(s, up, TEXT_UP)
        };
        c.text(start, dims::H, ur[1].atan2(ur[0]).to_degrees(), text);
    }
}

/// The middle of a value within its piece `a`..`b`, moved along `ur` off
/// the extension lines of rows beyond (`AVOID`), when it fits.
fn clear_of_lines(mid: P2, a: P2, b: P2, ur: P2, tw: f64, on_line: &dyn Fn(P2) -> P2) -> P2 {
    let along = |p: P2| p[0] * ur[0] + p[1] * ur[1];
    let lines: Vec<f64> = AVOID.with(|v| v.borrow().iter().map(|p| along(on_line(*p))).collect());
    let (lo, hi) = (along(a).min(along(b)), along(a).max(along(b)));
    let m = along(mid);
    let half = tw / 2.0 + 0.8;
    let free = |x: f64| {
        x - half >= lo + 0.5 && x + half <= hi - 0.5 && lines.iter().all(|l| (l - x).abs() > half)
    };
    if free(m) {
        return mid;
    }
    let mut best: Option<f64> = None;
    for l in &lines {
        for x in [l + half + 0.01, l - half - 0.01] {
            if free(x) && best.is_none_or(|bx| (x - m).abs() < (bx - m).abs()) {
                best = Some(x);
            }
        }
    }
    match best {
        Some(x) => [mid[0] + ur[0] * (x - m), mid[1] + ur[1] * (x - m)],
        None => mid,
    }
}

fn run_text(r: &Run) -> String {
    format!(
        "{} × {} (={})",
        r.count,
        text::mm_fine(r.pitch),
        text::mm(r.last - r.first)
    )
}

/// Draw the sheet into reserved page `page` (A3). Returns the report.
pub fn sheet(
    doc: &mut Doc,
    page: usize,
    pages: usize,
    meta: &Meta,
    lang: Lang,
    plan: &Plan,
) -> ArrangementReport {
    let paper = Paper::A3;
    // The product's own sizes on an approval drawing say it all: no
    // stair chains then.
    let flights: &[stair::Flight] = if meta.is_approval() && !meta.dimensions.is_empty() {
        &[]
    } else {
        &plan.flights
    };
    // Treads numbered on through the flights, bottom to top.
    let first_no: Vec<usize> = flights
        .iter()
        .scan(1, |n, f| {
            let k = *n;
            *n += f.treads.len();
            Some(k)
        })
        .collect();
    let mut notes: Vec<String> = vec![lang.t("arrangement_note").into()];
    if !flights.is_empty() {
        notes.push(lang.t("stair_note").into());
    }
    // The storey height, floor to the floor the last flight arrives on,
    // one row between the rise chains and the overall height.
    let storey = flights
        .iter()
        .map(|f| f.arrival.unwrap_or(f.top(f.treads.len() - 1) + f.rise))
        .fold(f64::NEG_INFINITY, f64::max);
    let ns = if flights.is_empty() { 0.0 } else { 1.0 };
    for (f, k) in flights.iter().zip(&first_no) {
        notes.push(stair::note(f, *k, lang));
    }
    if ns > 0.0 {
        notes.push(format!(
            "{} {}",
            lang.t("stair_storey"),
            text::mm(storey - plan.ext[2])
        ));
    }
    let note_refs: Vec<&str> = notes.iter().map(String::as_str).collect();
    let (mut c, area) = lists::begin(paper, lang, &note_refs);
    let ext = plan.ext;
    // The rows each flight's chains take: the rise beside its elevation
    // on the side it climbs to, the going under it, the tread width left
    // of the top view (a flight along x) or under it (along y).
    let count = |on: On, right: bool| {
        flights
            .iter()
            .filter(|f| f.on() == on && f.climbs_right() == right)
            .count() as f64
    };
    let (rise_fl, rise_fr) = (count(On::Front, false), count(On::Front, true));
    let (rise_ll, rise_lr) = (count(On::Left, false), count(On::Left, true));
    let going_f = rise_fl + rise_fr;
    let going_l = rise_ll + rise_lr;
    let (lx, ly, lz) = (ext[3] - ext[0], ext[4] - ext[1], ext[5] - ext[2]);
    // The product's own sizes take the place of the overall sizes, the
    // runs and the bays.
    let (custom, left_out) = if meta.is_approval() && !meta.dimensions.is_empty() {
        cd::place(&meta.dimensions)
    } else {
        (Vec::new(), 0)
    };
    let custom_on = !custom.is_empty();
    let runs: &[Run] = if custom_on { &[] } else { &plan.runs };
    let bays_shown = plan.bays.as_ref().filter(|_| !custom_on);
    // The posts set out from one zero point on the plan: x under the top
    // view, y left of it, each next to the view, the other rows further out.
    let setout = plan.setout.as_ref().filter(|_| !custom_on);
    let so_x: Vec<String> = setout.map_or_else(Vec::new, |so| setout::texts(&so.xs, so.zero[0]));
    let so_y: Vec<String> = setout.map_or_else(Vec::new, |so| setout::texts(&so.ys, so.zero[1]));
    let band_y_full = if so_y.len() > 1 {
        setout::band(&so_y)
    } else {
        0.0
    };
    // The levels from the floor at 0, as level marks right of the front
    // view: the posts' tops, the landings, the top and the foundations.
    let lvls: Vec<f64> = if custom_on || ext[2] > 0.5 || ext[5] <= 0.5 {
        Vec::new()
    } else if !flights.is_empty() {
        let mut hs = vec![storey];
        for f in flights {
            hs.extend([f.start, f.arrival].into_iter().flatten());
        }
        setout::levels(&ext, &hs, 10.0, false)
    } else if let Some(so) = setout {
        setout::levels(&ext, &so.tops, 10.0, true)
    } else {
        Vec::new()
    };
    let mark_w = lvls
        .iter()
        .map(|z| setout::level_text(*z))
        .collect::<Vec<_>>()
        .iter()
        .map(|t| setout::mark_w(t))
        .fold(0.0, f64::max);
    // Levels that would draw on one another at the scale are one.
    let lvls_at = |s: f64| setout::thin(&lvls, &ext, 2.0 / s);
    let lvl_cols = |s: f64| {
        let ys: Vec<f64> = lvls_at(s).iter().map(|z| z * s).collect();
        setout::columns(&ys)
    };
    let lvl_w = |s: f64| {
        if lvls.is_empty() {
            0.0
        } else {
            let n = lvl_cols(s).into_iter().max().unwrap_or(0) as f64 + 1.0;
            n * (mark_w + 1.5) + 5.0
        }
    };
    let nx = runs.iter().filter(|r| r.axis == 0).count() as f64;
    let ny = runs.iter().filter(|r| r.axis == 1).count() as f64;
    let nz = runs.iter().filter(|r| r.axis == 2).count() as f64;
    // Paper space around the views: the label and the x runs above the
    // front view, the z runs and the height left of it, the length under
    // the top view, the y runs and the width under the left view.
    // A run row's text reaches dims::H + 1,5 above its line.
    let nb = if bays_shown.is_some() { 1.0 } else { 0.0 };
    let nu = (nx + nb + cd::rows(&custom, Side::FrontUp)).max(cd::rows(&custom, Side::LeftUp));
    let above = if nu > 0.0 {
        nu * ROW + 2.0 + 2.0 * (dims::H + 1.5) + 1.0
    } else {
        0.0
    };
    // The levels of the first bay stand left of the front view, those of
    // the last bay right of it; only the bays between keep theirs inside.
    let leveled: Vec<usize> = bays_shown
        .iter()
        .flat_map(|b| b.bays.iter().enumerate())
        .filter(|(_, bay)| !bay.levels.is_empty())
        .map(|(i, _)| i)
        .collect();
    let n_bays = bays_shown.map_or(0, |b| b.bays.len());
    let levels_left = leveled.contains(&0);
    let levels_right = n_bays > 1 && leveled.contains(&(n_bays - 1));
    let nl = if levels_left { 1.0 } else { 0.0 };
    // A product size's end value that does not fit goes beyond its end too.
    let custom_w = custom
        .iter()
        .flat_map(|p| p.texts.iter())
        .map(|t| font::width(t, dims::H) + dims::ARROW_L + 3.0)
        .fold(0.0, f64::max);
    let (left_of, below_top, below_left, right) = if custom_on {
        let n = |side| cd::rows(&custom, side);
        let lr = n(Side::LeftRight);
        (
            n(Side::FrontLeft).max(n(Side::TopLeft)) * ROW + 4.0 + custom_w,
            n(Side::TopDown) * ROW + 4.0,
            n(Side::LeftDown) * ROW + 4.0,
            if lr > 0.0 {
                lr * ROW + 4.0 + custom_w
            } else {
                0.0
            },
        )
    } else {
        (
            (nz + nl + rise_fl + ns + 1.0) * ROW + 4.0,
            (1.0 + going_l) * ROW + 4.0,
            (ny + going_l + 1.0) * ROW + 4.0,
            rise_lr * ROW + if rise_lr > 0.0 { 2.0 } else { 0.0 },
        )
    };
    let top = area[3];
    let (aw, ah) = (area[2] - area[0], top - area[1]);
    // A chain's end value that does not fit its piece is written beyond
    // the chain's end, into the gap between the views: the gaps grow to
    // take the widest such value (and the view name above the top view).
    let end_w = |r: &Run, first: bool| {
        let v = if first {
            match r.axis {
                0 => r.first - ext[0],
                1 => ext[4] - r.last,
                _ => r.first - ext[2],
            }
        } else {
            match r.axis {
                0 => ext[3] - r.last,
                1 => r.first - ext[1],
                _ => ext[5] - r.last,
            }
        };
        font::width(&text::mm(v), dims::H) + dims::ARROW_L + 1.5 + 1.5
    };
    let reach = |axis: usize, first: bool| {
        runs.iter()
            .filter(|r| r.axis == axis)
            .map(|r| end_w(r, first))
            .fold(0.0, f64::max)
    };
    // Rows of product sizes that stand in a gap between two views.
    let in_gap = |n: f64| if n > 0.0 { n * ROW + 4.0 } else { 0.0 };
    let gap_h = GAP.max(reach(1, true)).max(reach(0, false)).max(custom_w)
        + if levels_right { ROW + 4.0 } else { 0.0 }
        + in_gap(cd::rows(&custom, Side::FrontRight) + cd::rows(&custom, Side::LeftLeft))
        + (rise_fr + rise_ll) * ROW;
    // A bay's first level, from the floor, is often too short for its
    // value, which then stands under the floor line.
    let floor_w = bays_shown
        .iter()
        .flat_map(|b| &b.bays)
        .filter_map(|b| b.levels.first())
        .map(|z| font::width(&text::mm(z - ext[2]), dims::H) + dims::ARROW_L + 3.0)
        .fold(0.0, f64::max);
    let gap_v = GAP.max(reach(2, true).max(floor_w) + 2.5).max(custom_w)
        + in_gap(cd::rows(&custom, Side::FrontDown) + cd::rows(&custom, Side::TopUp))
        + going_f * ROW;
    // The y set-out takes room left of the plan beside the stair widths.
    let extra_y = if band_y_full > 0.0 {
        (band_y_full + going_f * ROW + 4.0 - left_of).max(0.0)
    } else {
        0.0
    };
    let fits = |s: f64, y: bool, l: bool| {
        let w = left_of
            + if y { extra_y } else { 0.0 }
            + lx * s
            + gap_h
            + if l { lvl_w(s) } else { 0.0 }
            + ly * s
            + right
            + 4.0;
        let h = above + lz * s + (gap_v + ly * s + below_top).max(below_left) + 1.0;
        w <= aw && h <= ah
    };
    let scale_for = |y: bool, l: bool| {
        super::sheet::OVERVIEW_SCALES
            .iter()
            .copied()
            .find(|&s| fits(s, y, l))
            .unwrap_or(0.01)
    };
    // The y set-out and the levels never cost the views their scale: what
    // does not fit at the scale without them is left out.
    let s = scale_for(false, false);
    let (use_y, use_l) = [(true, true), (true, false), (false, true)]
        .into_iter()
        .find(|&(y, l)| scale_for(y, l) >= s)
        .unwrap_or((false, false));
    let use_y = use_y && band_y_full > 0.0;
    let use_l = use_l && !lvls.is_empty();
    let band_y = if use_y { band_y_full } else { 0.0 };
    let left_of = left_of + if use_y { extra_y } else { 0.0 };
    let scale_text = text::scale(s);
    let gap_h = gap_h + if use_l { lvl_w(s) } else { 0.0 };
    let w = left_of + lx * s + gap_h + ly * s + right + 4.0;
    let h = above + lz * s + (gap_v + ly * s + below_top).max(below_left) + 1.0;
    // The white that is left goes in three: before the views, between
    // them and after them, so the views spread over the sheet.
    let (spare_w, spare_h) = ((aw - w).max(0.0), (ah - h).max(0.0));
    let gap_h = gap_h + spare_w / 3.0;
    let gap_v = gap_v + spare_h / 3.0;
    let x0 = area[0] + spare_w / 3.0;
    let y1 = top - spare_h / 3.0;
    // The front view: x right, z up.
    let fx0 = x0 + left_of;
    let fx1 = fx0 + lx * s;
    let fy1 = y1 - above;
    let fy0 = fy1 - lz * s;
    // The top view under it: x right, y up.
    let ty1 = fy0 - gap_v;
    let ty0 = ty1 - ly * s;
    // The left view right of it: -y right, z up.
    let lx0 = fx1 + gap_h;
    let lx1 = lx0 + ly * s;
    let origins = [
        (Dir::Front, [fx0 - ext[0] * s, fy0 - ext[2] * s]),
        (Dir::Top, [fx0 - ext[0] * s, ty0 - ext[1] * s]),
        (Dir::Left, [lx0 + ext[4] * s, fy0 - ext[2] * s]),
    ];
    let boxes = [
        [fx0, fy0, fx1, fy1],
        [fx0, ty0, fx1, ty1],
        [lx0, fy0, lx1, fy1],
    ];
    let mut views = Vec::new();
    for ((dir, o), bx) in origins.iter().zip(boxes) {
        let iso = match dir {
            Dir::Front => &plan.front,
            Dir::Top => &plan.top,
            _ => &plan.left,
        };
        super::assembly::draw_lines(
            &mut c,
            iso,
            &|q| [o[0] + q[0] * s, o[1] + q[1] * s],
            &|_| true,
            None,
        );
        views.push(ViewReport {
            name: dir.name().into(),
            origin: *o,
            bbox: bx,
        });
    }
    // No view names: first-angle projection says which view is which.
    // The floor lines, dashed across the elevations: the floor, and for
    // stairs every landing a flight arrives on. A height dimension's
    // extension line that would run along one starts at its end instead.
    let (floor_zs, floor_pad): (Vec<f64>, f64) = if !flights.is_empty() {
        let mut floors = vec![ext[2], storey];
        for f in flights {
            for z in [f.start, f.arrival].into_iter().flatten() {
                if !floors.iter().any(|x| (x - z).abs() < 1.0) {
                    floors.push(z);
                }
            }
        }
        (floors, 3.0)
    } else if ext[2] <= 0.5 && ext[5] > 0.5 {
        (vec![0.0], 6.0)
    } else {
        (Vec::new(), 0.0)
    };
    let floor_ys: Vec<f64> = floor_zs.iter().map(|z| fy0 + (z - ext[2]) * s).collect();
    let spans = [
        [fx0 - floor_pad, fx1 + floor_pad],
        [lx0 - floor_pad, lx1 + floor_pad],
    ];
    let off_floor = |pieces: &mut [(P2, P2, String)], v: P2| {
        if v[1].abs() > 1e-9 {
            return;
        }
        for piece in pieces.iter_mut() {
            for p in [&mut piece.0, &mut piece.1] {
                if !floor_ys.iter().any(|y| (p[1] - y).abs() < 0.05) {
                    continue;
                }
                let off = |sp: &[f64; 2]| (sp[0] - p[0]).max(p[0] - sp[1]).max(0.0);
                if let Some(sp) = spans.iter().min_by(|a, b| off(a).total_cmp(&off(b))) {
                    let end = if v[0] < 0.0 { sp[0] } else { sp[1] };
                    if (end - p[0]) * v[0] > 0.0 {
                        p[0] = end;
                    }
                }
            }
        }
    };

    // Dimensions.
    c.width(dims::NARROW);
    let mut dimensions = Vec::new();
    let fp = |x: f64, z: f64| [fx0 + (x - ext[0]) * s, fy0 + (z - ext[2]) * s];
    let tp = |x: f64, y: f64| [fx0 + (x - ext[0]) * s, ty0 + (y - ext[1]) * s];
    let lp = |y: f64, z: f64| [lx0 + (ext[4] - y) * s, fy0 + (z - ext[2]) * s];
    let overall = |c: &mut crate::pdf::Content, axis: usize, p: P2, q: P2, v: P2, level: f64| {
        let value = [lx, ly, lz][axis];
        let t = text::mm(value);
        chain(c, &[(p, q, t.clone())], v, level);
        DimReport {
            kind: "overall".into(),
            axis: ["x", "y", "z"][axis].into(),
            view: match axis {
                0 => "top",
                1 => "left",
                _ => "front",
            }
            .into(),
            text: t,
            value,
            pos: None,
            count: None,
            pitch: None,
            first: None,
        }
    };
    if custom_on {
        let boxes_of = |side: Side| match side.view() {
            Dir::Front => boxes[0],
            Dir::Top => boxes[1],
            _ => boxes[2],
        };
        for p in &custom {
            let to_paper = |q: &[f64; 3]| match p.side.view() {
                Dir::Front => fp(q[0], q[2]),
                Dir::Top => tp(q[0], q[1]),
                _ => lp(q[1], q[2]),
            };
            let pieces: Pieces = p
                .points
                .windows(2)
                .zip(&p.texts)
                .map(|(w, t)| (to_paper(&w[0]), to_paper(&w[1]), t.clone()))
                .collect();
            let v = cd::toward(p);
            let bx = boxes_of(p.side);
            let corners = [
                [bx[0], bx[1]],
                [bx[2], bx[1]],
                [bx[0], bx[3]],
                [bx[2], bx[3]],
            ];
            // Clear of the view for a size along a paper axis, clear of its
            // own points for a slanted one, and never behind a point.
            let dot = |q: &P2| q[0] * v[0] + q[1] * v[1];
            let own = pieces
                .iter()
                .flat_map(|(a, b, _)| [dot(a), dot(b)])
                .fold(f64::MIN, f64::max);
            let base = if v == p.side.out() {
                corners.iter().map(dot).fold(own, f64::max)
            } else {
                own
            };
            let level = base + p.row as f64 * ROW + 2.0;
            let mut pieces = pieces;
            off_floor(&mut pieces, v);
            chain(&mut c, &pieces, v, level);
            let a = p.along;
            let axis = if a[0].abs() > 0.999 || a[1].abs() > 0.999 {
                match (p.side.view(), a[0].abs() > a[1].abs()) {
                    (Dir::Left, true) => "y",
                    (_, true) => "x",
                    (Dir::Top, false) => "y",
                    (_, false) => "z",
                }
            } else {
                "aligned"
            };
            dimensions.push(DimReport {
                kind: "customer".into(),
                axis: axis.into(),
                view: p.side.view().name().into(),
                text: p.texts.join(" + "),
                value: p.values.iter().sum(),
                pos: None,
                count: None,
                pitch: None,
                first: None,
            });
        }
    } else {
        // Length under the top view, width under the left view, height left
        // of the front view (outermost).
        dimensions.push(overall(
            &mut c,
            0,
            tp(ext[0], ext[1]),
            tp(ext[3], ext[1]),
            [0.0, -1.0],
            -(ty0 - ROW * 1.0 - 2.0),
        ));
        dimensions.push(overall(
            &mut c,
            1,
            lp(ext[4], ext[2]),
            lp(ext[1], ext[2]),
            [0.0, -1.0],
            -(fy0 - (ny + going_l + 1.0) * ROW - 2.0),
        ));
        dimensions.push(overall(
            &mut c,
            2,
            fp(ext[0], ext[2]),
            fp(ext[0], ext[5]),
            [-1.0, 0.0],
            -(fx0 - (nz + nl + rise_fl + ns + 1.0) * ROW - 2.0),
        ));
        if ns > 0.0 {
            let t = text::mm(storey - ext[2]);
            chain(
                &mut c,
                &[(fp(ext[0], ext[2]), fp(ext[0], storey), t.clone())],
                [-1.0, 0.0],
                -(fx0 - (nz + nl + rise_fl + 1.0) * ROW - 2.0),
            );
            dimensions.push(DimReport {
                kind: "storey".into(),
                axis: "z".into(),
                view: "front".into(),
                text: t,
                value: storey - ext[2],
                pos: None,
                count: None,
                pitch: None,
                first: None,
            });
        }
        // The runs, one row each, inside the overall dimension.
        let (mut kx, mut ky, mut kz) = (0.0, 0.0, 0.0);
        // Drawn once all are known: a row's values keep clear of the
        // extension lines of the rows beyond it.
        let mut rows: Vec<(Pieces, P2, f64)> = Vec::new();
        for r in &plan.runs {
            let t = run_text(r);
            let (pieces, v, level, view): (Pieces, P2, f64, &str) = match r.axis {
                0 => {
                    kx += 1.0;
                    (
                        [(
                            fp(ext[0], ext[5]),
                            fp(r.first, r.edge),
                            text::mm(r.first - ext[0]),
                        )]
                        .into_iter()
                        .chain([(fp(r.first, r.edge), fp(r.last, r.edge_last), t.clone())])
                        .chain([(
                            fp(r.last, r.edge_last),
                            fp(ext[3], ext[5]),
                            text::mm(ext[3] - r.last),
                        )])
                        .collect(),
                        [0.0, 1.0],
                        fy1 + kx * ROW + 2.0,
                        "front",
                    )
                }
                1 => {
                    ky += 1.0;
                    (
                        [(
                            lp(ext[4], ext[2]),
                            lp(r.last, r.edge_last),
                            text::mm(ext[4] - r.last),
                        )]
                        .into_iter()
                        .chain([(lp(r.last, r.edge_last), lp(r.first, r.edge), t.clone())])
                        .chain([(
                            lp(r.first, r.edge),
                            lp(ext[1], ext[2]),
                            text::mm(r.first - ext[1]),
                        )])
                        .collect(),
                        [0.0, -1.0],
                        -(fy0 - ky * ROW - 2.0),
                        "left",
                    )
                }
                _ => {
                    kz += 1.0;
                    (
                        vec![
                            (
                                fp(ext[0], ext[2]),
                                fp(r.edge, r.first),
                                text::mm(r.first - ext[2]),
                            ),
                            (fp(r.edge, r.first), fp(r.edge, r.last), t.clone()),
                            (
                                fp(r.edge, r.last),
                                fp(ext[0], ext[5]),
                                text::mm(ext[5] - r.last),
                            ),
                        ],
                        [-1.0, 0.0],
                        -(fx0 - kz * ROW - 2.0),
                        "front",
                    )
                }
            };
            let mut pieces = pieces;
            off_floor(&mut pieces, v);
            rows.push((pieces, v, level));
            dimensions.push(DimReport {
                kind: "run".into(),
                axis: ["x", "y", "z"][r.axis].into(),
                view: view.into(),
                text: t,
                value: r.last - r.first,
                pos: Some(r.pos),
                count: Some(r.count),
                pitch: Some(r.pitch),
                first: Some(r.first),
            });
        }
        for (k, (pieces, v, level)) in rows.iter().enumerate() {
            let crossing: Vec<P2> = rows
                .iter()
                .enumerate()
                .filter(|(j, (_, w, l))| *j != k && w == v && l > level)
                .flat_map(|(_, (ps, _, _))| ps.iter().flat_map(|p| [p.0, p.1]))
                .collect();
            AVOID.with(|a| *a.borrow_mut() = crossing);
            chain(&mut c, pieces, *v, *level);
        }
        AVOID.with(|a| a.borrow_mut().clear());
    }

    if let Some(b) = bays_shown {
        // The upright centres, chained above the runs.
        let pieces: Pieces = b
            .centres
            .windows(2)
            .map(|w| (fp(w[0], b.top), fp(w[1], b.top), text::mm(w[1] - w[0])))
            .collect();
        chain(&mut c, &pieces, [0.0, 1.0], fy1 + (nx + 1.0) * ROW + 2.0);
        for w in b.centres.windows(2) {
            dimensions.push(DimReport {
                kind: "bay".into(),
                axis: "x".into(),
                view: "front".into(),
                text: text::mm(w[1] - w[0]),
                value: w[1] - w[0],
                pos: None,
                count: None,
                pitch: None,
                first: Some(w[0]),
            });
        }
        // Each bay's levels from the floor: the first bay's left of the
        // view, the last bay's right of it, a bay between them inside
        // near its left upright, the extension lines along the levels.
        for (i, bay) in b.bays.iter().enumerate() {
            if bay.levels.is_empty() {
                continue;
            }
            let room = (bay.inner[1] - bay.inner[0]) * s;
            let off = (0.25 * room).max(dims::H + 3.0).min(room / 2.0);
            let (edge, v, line) = if i == 0 && levels_left {
                (ext[0], [-1.0, 0.0], -(fx0 - (nz + 1.0) * ROW - 2.0))
            } else if i + 1 == n_bays && levels_right {
                (ext[3], [1.0, 0.0], fx1 + ROW + 2.0)
            } else {
                (bay.inner[0], [1.0, 0.0], fp(bay.inner[0], 0.0)[0] + off)
            };
            let mut from = ext[2];
            let mut pieces = Vec::new();
            for &z in &bay.levels {
                let t = text::mm(z - from);
                pieces.push((fp(edge, from), fp(edge, z), t.clone()));
                dimensions.push(DimReport {
                    kind: "level".into(),
                    axis: "z".into(),
                    view: "front".into(),
                    text: t,
                    value: z - from,
                    pos: None,
                    count: None,
                    pitch: Some(bay.x0),
                    first: Some(from),
                });
                from = z;
            }
            off_floor(&mut pieces, v);
            chain(&mut c, &pieces, v, line);
        }
    }

    // The floor (the view's z = 0) where the product stands on it or goes
    // into it (posts, footings), dashed across the elevations.
    if flights.is_empty() && ext[2] <= 0.5 && ext[5] > 0.5 {
        c.save();
        c.dash(&[4.0, 1.5], 0.0);
        c.line([fx0 - 6.0, fp(0.0, 0.0)[1]], [fx1 + 6.0, fp(0.0, 0.0)[1]]);
        c.line([lx0 - 6.0, lp(0.0, 0.0)[1]], [lx1 + 6.0, lp(0.0, 0.0)[1]]);
        c.restore();
    }

    // The stairs: the floor and every landing a flight arrives on as a
    // dashed line across the elevations, then each flight's chains.
    if !flights.is_empty() {
        c.save();
        c.dash(&[4.0, 1.5], 0.0);
        for z in &floor_zs {
            c.line(fp(ext[0], *z), [fx1 + 3.0, fp(0.0, *z)[1]]);
            c.line([fx0 - 3.0, fp(0.0, *z)[1]], fp(ext[0], *z));
            c.line([lx0 - 3.0, lp(0.0, *z)[1]], [lx1 + 3.0, lp(0.0, *z)[1]]);
        }
        c.restore();
        let (mut k_fl, mut k_fr, mut k_ll, mut k_lr, mut k_gf, mut k_gl, mut k_wx, mut k_wy) =
            (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        let lr_rows = if levels_right { 1.0 } else { 0.0 };
        for (k, (f, first)) in flights.iter().zip(&first_no).enumerate() {
            // A second flight at the same pitch does not repeat it.
            let show_pitch = !flights[..k]
                .iter()
                .any(|g| (g.rise - f.rise).abs() < 0.5 && (g.going - f.going).abs() < 0.5);
            let right = f.climbs_right();
            let rise = match (f.on(), right) {
                (On::Front, false) => {
                    k_fl += 1.0;
                    ([-1.0, 0.0], -(fx0 - (nz + nl + k_fl) * ROW - 2.0))
                }
                (On::Front, true) => {
                    k_fr += 1.0;
                    ([1.0, 0.0], fx1 + (lr_rows + k_fr) * ROW + 2.0)
                }
                (On::Left, false) => {
                    k_ll += 1.0;
                    ([-1.0, 0.0], -(lx0 - reach(1, true) - k_ll * ROW - 2.0))
                }
                (On::Left, true) => {
                    k_lr += 1.0;
                    ([1.0, 0.0], lx1 + k_lr * ROW + 2.0)
                }
            };
            let going = match f.on() {
                On::Front => {
                    k_gf += 1.0;
                    ([0.0, -1.0], -(fy0 - k_gf * ROW - 2.0))
                }
                On::Left => {
                    k_gl += 1.0;
                    ([0.0, -1.0], -(fy0 - (ny + k_gl) * ROW - 2.0))
                }
            };
            let width = match f.on() {
                On::Front => {
                    k_wx += 1.0;
                    ([-1.0, 0.0], -(fx0 - band_y - k_wx * ROW - 2.0))
                }
                On::Left => {
                    k_wy += 1.0;
                    ([0.0, -1.0], -(ty0 - (1.0 + k_wy) * ROW - 2.0))
                }
            };
            let place = stair::Place { rise, going, width };
            let side = |p: [f64; 3]| match f.on() {
                On::Front => fp(p[0], p[2]),
                On::Left => lp(p[1], p[2]),
            };
            let top = |p: [f64; 3]| tp(p[0], p[1]);
            let chain_off = |c: &mut Content, pieces: &[(P2, P2, String)], v: P2, line: f64| {
                let mut pieces = pieces.to_vec();
                off_floor(&mut pieces, v);
                chain(c, &pieces, v, line);
            };
            let drawn = stair::draw(
                &mut c, f, *first, ext[2], show_pitch, &place, &side, &top, &chain_off,
            );
            for d in drawn {
                dimensions.push(DimReport {
                    kind: d.kind.into(),
                    axis: ["x", "y", "z"][d.axis].into(),
                    view: d.view.into(),
                    text: d.text,
                    value: d.value,
                    pos: None,
                    count: (d.count > 0).then_some(d.count),
                    pitch: (d.count > 0).then_some(d.step),
                    first: None,
                });
            }
        }
    }

    if let Some(so) = setout {
        c.width(dims::NARROW);
        c.circle(tp(so.zero[0], so.zero[1]), 1.25);
        if so_x.len() > 1 {
            let ps: Vec<f64> = so.xs.iter().map(|x| tp(*x, 0.0)[0]).collect();
            setout::x_ordinates(&mut c, &ps, &so_x, ty0, &[fx0, fx1]);
        }
        if use_y {
            let ps: Vec<f64> = so.ys.iter().map(|y| tp(0.0, *y)[1]).collect();
            setout::y_ordinates(&mut c, &ps, &so_y, fx0, &[]);
        }
        for (axis, (vals, texts)) in [(&so.xs, &so_x), (&so.ys, &so_y)].into_iter().enumerate() {
            if texts.len() < 2 || (axis == 1 && !use_y) {
                continue;
            }
            for (v, t) in vals.iter().zip(texts) {
                dimensions.push(DimReport {
                    kind: "setout".into(),
                    axis: ["x", "y"][axis].into(),
                    view: "top".into(),
                    text: t.clone(),
                    value: v - so.zero[axis],
                    pos: None,
                    count: None,
                    pitch: None,
                    first: None,
                });
            }
        }
    }
    if use_l {
        c.width(dims::NARROW);
        let cols = lvl_cols(s);
        let lvls = lvls_at(s);
        let lvl_texts: Vec<String> = lvls.iter().map(|z| setout::level_text(*z)).collect();
        let right_rows = if levels_right { ROW + 4.0 } else { 0.0 } + rise_fr * ROW;
        let x0 = (fx1 + right_rows + 3.0).max(fx1 + floor_pad + 1.0);
        for ((z, t), k) in lvls.iter().zip(&lvl_texts).zip(cols) {
            let x = x0 + k as f64 * (mark_w + 1.5);
            let y = fp(0.0, *z)[1];
            let on_floor = floor_zs.iter().any(|f| (f - z).abs() < 0.5);
            let from = if on_floor { fx1 + floor_pad } else { fx1 + 1.0 };
            if x > from {
                c.line([from, y], [x, y]);
            }
            setout::level_mark(&mut c, x, y, t);
            dimensions.push(DimReport {
                kind: "level".into(),
                axis: "z".into(),
                view: "front".into(),
                text: t.clone(),
                value: *z,
                pos: None,
                count: None,
                pitch: None,
                first: None,
            });
        }
    }

    lists::finish(
        doc,
        page,
        paper,
        lang,
        meta,
        c,
        lang.t("arrangement_title"),
        &scale_text,
        pages,
        lang.t("arrangement_title"),
    );
    ArrangementReport {
        page,
        paper: paper.name().into(),
        scale: scale_text,
        scale_factor: s,
        extents: ext,
        views,
        dimensions,
        bays: bays_shown.map(|b| b.source.name().to_string()),
        dimensions_left_out: (left_out > 0).then_some(left_out),
    }
}
