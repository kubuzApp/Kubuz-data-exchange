//! Dimensions for the folded views (the first composer). Along both axes
//! a view gets its overall size as an ordinary dimension line, and every
//! coordinate between the ends as a coordinate dimension (ISO 129-1): a
//! short projection line with the value written along it, measured from
//! the view's lower-left corner, which carries the origin circle once.
//! Values that would touch are staggered to a further level. Holes and
//! radii get one callout per size (`4 × ⌀9`, `2 × R5`) with a leader to one
//! member; bend lines a numbered tag beside their end.
//!
//! Everything here is in paper millimetres relative to the model origin's
//! place on the sheet; the scale `s` maps model to paper.

use super::features::{arc_mid, Features};
use super::text;
use crate::dxf::blank::{Seg, P2};
use crate::pdf::{font, Content};

/// Lettering height of dimensions (ISO 129-1: ten times the narrow line).
pub const H: f64 = 2.5;
/// Distance of the dimension line from the blank.
pub const D: f64 = 10.0;
/// A coordinate's projection line ends this far outside the view.
const TICK: f64 = 4.0;
/// Label box across the projection line.
const ARROW: f64 = 2.5;
const ARROW_HALF: f64 = 0.67;
const OVERSHOOT: f64 = 2.0;
const CALLOUT_PITCH: f64 = 6.0;
const CALLOUT_GAP: f64 = 12.0;
const TAG_R: f64 = 2.5;
const TAG_PITCH: f64 = 5.6;
pub const WIDE: f64 = 0.5;
pub const NARROW: f64 = 0.25;

/// ISO 128-2 line type 04.1, the narrow long-dashed dotted line of centre
/// lines and pitch circles: long dash 24 d, gap 3 d, dot, gap 3 d with
/// d = 0,25 mm. Drawn with round caps, which add d/2 at each end of a dash
/// and make the zero-length dash a dot.
pub const CHAIN: [f64; 4] = [5.75, 1.0, 0.0, 1.0];

/// Use the centre-line pattern (round caps), starting with a long dash.
pub fn chain(c: &mut Content) {
    c.caps_round();
    c.dash(&CHAIN, 0.0);
}

/// Back to continuous lines with butt caps.
pub fn unchain(c: &mut Content) {
    c.solid();
    c.caps_butt_joins_round();
}

/// A centre line from `a` to `b` that starts and ends with a long dash
/// (ISO 128-2): drawn from both ends to the middle.
pub fn centre_line(c: &mut Content, a: P2, b: P2) {
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    chain(c);
    c.line(a, m);
    c.line(b, m);
    unchain(c);
}

/// The two centre lines of a circle at `cc`, each `e` from the centre;
/// they cross on their long dashes (ISO 128-2).
pub fn centre_cross(c: &mut Content, cc: P2, e: f64) {
    chain(c);
    for d in [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]] {
        c.line(cc, [cc[0] + d[0] * e, cc[1] + d[1] * e]);
    }
    unchain(c);
}

#[derive(Clone, Debug)]
pub struct Label {
    pub value: f64,
    /// Paper coordinate along the axis.
    pub p: f64,
    pub level: usize,
    pub text: String,
    /// Where the projection line starts (model).
    pub from: P2,
    pub sources: Vec<String>,
    /// The far end of the view: drawn as an ordinary dimension line.
    pub overall: bool,
    /// The value stands on the other side of its projection line, clear
    /// of the overall dimension's extension line right beside it.
    pub flip: bool,
}

#[derive(Clone, Debug)]
pub struct Callout {
    /// Paper point the leader starts from, at the text's edge.
    pub from: P2,
    pub text: String,
    pub kind: &'static str,
    pub value: f64,
    pub count: usize,
    /// Model point the leader's arrow lands on, and the centre it points at.
    pub anchor: P2,
    pub centre: P2,
    /// Paper start of the text (baseline).
    pub at: P2,
}

#[derive(Clone, Debug)]
pub struct Tag {
    pub nr: usize,
    /// Paper ends of the drawn (extended) bend line.
    pub line: [P2; 2],
    /// Paper centre of the circle.
    pub at: P2,
    /// Unit direction out along the line, in which the tag moves when it
    /// sits on something.
    pub u: P2,
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub s: f64,
    pub xs: Vec<Label>,
    pub ys: Vec<Label>,
    pub x_levels: usize,
    pub y_levels: usize,
    pub x_lmax: f64,
    pub y_lmax: f64,
    /// Paper distance of the overall dimension lines below and left of
    /// the view.
    pub x_line: f64,
    pub y_line: f64,
    /// Where the coordinates' projection lines end, below and left.
    pub x_tick: f64,
    pub y_tick: f64,
    pub callouts: Vec<Callout>,
    pub tags: Vec<Tag>,
    /// Paper mm beyond the scaled blank: left, bottom, right, top.
    pub margin: [f64; 4],
}

/// Callouts of one kind and size: (kind, value, (anchor, centre) members).
type Group = (&'static str, f64, Vec<(P2, P2)>);

/// How far a local callout's leader runs out from the feature's edge.
const LEADER: f64 = 5.0;

fn dist(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn inside(b: [f64; 4], p: P2) -> bool {
    p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3]
}

fn overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Points along a model segment, in paper mm, about one per millimetre.
pub(crate) fn sample(seg: &Seg, s: f64, out: &mut Vec<P2>) {
    match *seg {
        Seg::Line { a, b } => sample_line([a[0] * s, a[1] * s], [b[0] * s, b[1] * s], out),
        Seg::Arc { c, r, start, end } => {
            let sweep = (end - start).rem_euclid(360.0);
            let sweep = if sweep < 1e-9 { 360.0 } else { sweep };
            let n = ((r * s * sweep.to_radians()).ceil() as usize).max(2);
            for i in 0..=n {
                let a = (start + sweep * i as f64 / n as f64).to_radians();
                out.push([(c[0] + r * a.cos()) * s, (c[1] + r * a.sin()) * s]);
            }
        }
        Seg::Circle { c, r } => {
            let n = ((2.0 * std::f64::consts::PI * r * s).ceil() as usize).max(8);
            for i in 0..n {
                let a = 2.0 * std::f64::consts::PI * i as f64 / n as f64;
                out.push([(c[0] + r * a.cos()) * s, (c[1] + r * a.sin()) * s]);
            }
        }
    }
}

pub(crate) fn sample_line(a: P2, b: P2, out: &mut Vec<P2>) {
    let n = (dist(a, b).ceil() as usize).max(1);
    for i in 0..=n {
        let t = i as f64 / n as f64;
        out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
    }
}

pub fn layout(f: &Features, s: f64, lang: text::Lang) -> Layout {
    layout_clear(f, s, lang, [0.0, 0.0])
}

/// The layout with the coordinates starting `clear` mm further out below
/// and left of the view, past what else is drawn there (angle arcs).
pub fn layout_clear(f: &Features, s: f64, lang: text::Lang, clear: [f64; 2]) -> Layout {
    let _ = lang;
    let (xs, x_levels, x_lmax) = labels(&f.xs, s, true, f.max[0]);
    let (ys, y_levels, y_lmax) = labels(&f.ys, s, false, f.max[1]);
    let (mut x_tick, mut y_tick) = (TICK + clear[1], TICK + clear[0]);
    // A view too thin for a value to stand between the overall
    // dimension's two extension lines: the overall line goes next to the
    // view and the coordinates are written past it.
    let squeezed = |ls: &[Label], size: f64| {
        ls.iter().any(|l| l.overall)
            && ls
                .iter()
                .any(|l| !l.overall && l.p - 0.5 - H < 0.5 && l.p + 0.5 + H > size - 0.5)
    };
    let x_far = squeezed(&xs, f.max[0] * s);
    let y_far = squeezed(&ys, f.max[1] * s);
    // The overall dimension lines: at the usual distance, or past the
    // coordinates written between the view and them.
    let x_line = if x_levels == 0 || x_far {
        D.max(clear[1] + H + 3.5)
    } else {
        x_tick + 1.0 + x_levels as f64 * (x_lmax + 2.0) + H + 2.5
    };
    let y_line = if y_levels == 0 || y_far {
        D.max(clear[0] + 3.0)
    } else {
        y_tick + 1.0 + y_levels as f64 * (y_lmax + 2.0) + 3.0
    };
    if x_far {
        x_tick = x_line + OVERSHOOT + 0.5;
    }
    if y_far {
        y_tick = y_line + OVERSHOOT + 0.5;
    }
    let w = f.max[0] * s;
    let h = f.max[1] * s;

    // Obstacles a callout text may not sit on: the outline, the bend
    // lines and the projection lines, sampled every millimetre on paper.
    let mut obstacles: Vec<P2> = Vec::new();
    for seg in f.loops.iter().flatten() {
        sample(seg, s, &mut obstacles);
    }
    for b in &f.bends {
        sample(&Seg::Line { a: b.a, b: b.b }, s, &mut obstacles);
    }
    super::dims::slant_extensions(f, s, &mut obstacles);
    // The centre marks of the holes and the centre lines over the view,
    // as `draw` and the folded sheet draw them (3 mm past each end).
    for ci in &f.circles {
        let (cc, e) = ([ci.c[0] * s, ci.c[1] * s], (ci.r * s + 2.0).max(2.0));
        sample_line([cc[0] - e, cc[1]], [cc[0] + e, cc[1]], &mut obstacles);
        sample_line([cc[0], cc[1] - e], [cc[0], cc[1] + e], &mut obstacles);
    }
    for m in &f.marks {
        let (a, b) = ([m[0][0] * s, m[0][1] * s], [m[1][0] * s, m[1][1] * s]);
        let l = dist(a, b).max(1e-9);
        let u = [(b[0] - a[0]) / l * 3.0, (b[1] - a[1]) / l * 3.0];
        sample_line(
            [a[0] - u[0], a[1] - u[1]],
            [b[0] + u[0], b[1] + u[1]],
            &mut obstacles,
        );
    }
    for l in &xs {
        sample_line(
            [l.p, l.from[1] * s],
            [l.p, -line_reach(l, x_lmax, x_line, x_tick, true)],
            &mut obstacles,
        );
    }
    for l in &ys {
        sample_line(
            [l.from[0] * s, l.p],
            [-line_reach(l, y_lmax, y_line, y_tick, false), l.p],
            &mut obstacles,
        );
    }
    overall_lines(&xs, &ys, [x_line, y_line], &mut obstacles);
    // The dimension values are placed first; callouts and tags keep
    // clear of them.
    let mut boxes: Vec<[f64; 4]> = label_boxes_of(
        &xs,
        &ys,
        [x_lmax, y_lmax],
        [x_line, y_line],
        [x_tick, y_tick],
    );

    // Callouts: one per size, next to its feature when a corner of the
    // sheet around it is free, else in a column down the right side.
    let mut callouts = Vec::new();
    let mut groups: Vec<Group> = Vec::new();
    // A bore through a tube shows its two holes as one circle.
    let mut through: Vec<P2> = Vec::new();
    for (i, c) in f.circles.iter().enumerate() {
        if f.circles[..i]
            .iter()
            .any(|o| dist(o.c, c.c) < 0.05 && (o.r - c.r).abs() < 0.05)
        {
            through.push(c.c);
            continue;
        }
        let d = (c.r * 2.0 * 10.0).round() / 10.0;
        let anchor = [c.c[0] + c.r, c.c[1]];
        push_group(&mut groups, "diameter", d, (anchor, c.c));
    }
    for a in &f.arcs {
        let r = (a.r * 10.0).round() / 10.0;
        push_group(&mut groups, "radius", r, (arc_mid(a), a.c));
    }
    let mut column = 0usize;
    for (kind, value, members) in &groups {
        let n = members.len();
        let sym = if *kind == "diameter" { "⌀" } else { "R" };
        let mut t = if n > 1 {
            format!("{n} × {sym}{}", text::mm(*value))
        } else {
            format!("{sym}{}", text::mm(*value))
        };
        if *kind == "diameter"
            && members
                .iter()
                .all(|m| through.iter().any(|c| dist(*c, m.1) < 0.05))
        {
            t = format!("{t} {}", lang.t("through"));
        }
        let tw = font::width(&t, H);
        // The members, the one nearest the top right first: a callout
        // reads best there. The leader leaves a hole at 45°, else at
        // another multiple of 15°, and grows until its text finds room.
        let mut order: Vec<(P2, P2)> = members.clone();
        order.sort_by(|a, b| (b.1[0] + 0.25 * b.1[1]).total_cmp(&(a.1[0] + 0.25 * a.1[1])));
        let mut placed: Option<(P2, P2, P2, P2)> = None;
        'search: for reach in [1.0, 2.0, 3.5, 6.0, 10.0] {
            for &(anchor, centre) in order.iter().take(4) {
                let r =
                    ((anchor[0] - centre[0]).powi(2) + (anchor[1] - centre[1]).powi(2)).sqrt() * s;
                let pc = [centre[0] * s, centre[1] * s];
                let dirs: Vec<P2> = if *kind == "diameter" {
                    let mut v = Vec::new();
                    for deg in [45.0f64, 60.0, 30.0, 75.0] {
                        let (sn, cs) = deg.to_radians().sin_cos();
                        v.extend([[cs, sn], [-cs, sn], [cs, -sn], [-cs, -sn]]);
                    }
                    v
                } else {
                    let arc = f
                        .arcs
                        .iter()
                        .find(|a| dist(a.c, centre) < 1e-9 && (a.r - r / s).abs() < 1e-6)
                        .cloned();
                    match arc {
                        Some(a) => {
                            let sweep = (a.end - a.start).rem_euclid(360.0);
                            let sweep = if sweep < 1e-9 { 360.0 } else { sweep };
                            [0.5, 0.25, 0.75]
                                .iter()
                                .map(|t| {
                                    let ang = (a.start + sweep * t).to_radians();
                                    [ang.cos(), ang.sin()]
                                })
                                .collect()
                        }
                        None => vec![],
                    }
                };
                for u in dirs {
                    let len = r + LEADER * reach;
                    let end = [pc[0] + u[0] * len, pc[1] + u[1] * len];
                    let at = if u[0] >= 0.0 {
                        [end[0] + 1.0, end[1] - H / 2.0]
                    } else {
                        [end[0] - 1.0 - tw, end[1] - H / 2.0]
                    };
                    let bx = [at[0] - 0.8, at[1] - 0.8, at[0] + tw + 0.8, at[1] + H + 0.8];
                    if bx[0] < 0.0 || bx[1] < 0.0 {
                        continue;
                    }
                    if obstacles.iter().any(|p| inside(bx, *p))
                        || boxes.iter().any(|b| overlap(bx, *b))
                    {
                        continue;
                    }
                    // A longer leader may not run through a value.
                    if reach > 1.0 {
                        let mut pts = Vec::new();
                        sample_line(pc, end, &mut pts);
                        if pts.iter().any(|p| boxes.iter().any(|b| inside(*b, *p))) {
                            continue;
                        }
                    }
                    let from = end;
                    placed = Some((at, from, anchor, centre));
                    break 'search;
                }
            }
        }
        let (at, from, anchor, centre) = placed.unwrap_or_else(|| {
            let (anchor, centre) = order[0];
            let at = [w + CALLOUT_GAP, h - H - CALLOUT_PITCH * column as f64];
            column += 1;
            (at, [at[0] - 0.8, at[1] + H / 2.0], anchor, centre)
        });
        boxes.push([at[0] - 0.8, at[1] - 0.8, at[0] + tw + 0.8, at[1] + H + 0.8]);
        callouts.push(Callout {
            from,
            text: t,
            kind,
            value: *value,
            count: n,
            anchor,
            centre,
            at,
        });
    }

    // Bend tags beyond the far end of each line, spread apart where lines
    // sit close together.
    let mut right: Vec<usize> = Vec::new();
    let mut top: Vec<usize> = Vec::new();
    let mut tags = Vec::new();
    for b in &f.bends {
        let (a, e) = ([b.a[0] * s, b.a[1] * s], [b.b[0] * s, b.b[1] * s]);
        let d = [e[0] - a[0], e[1] - a[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-9);
        let u = [d[0] / l, d[1] / l];
        let horizontal = u[1].abs() < 1e-6;
        // The far end: right for a horizontal line, top otherwise.
        let far_first = if horizontal { a[0] > e[0] } else { a[1] > e[1] };
        let (near_end, far_end, u) = if far_first {
            (e, a, [-u[0], -u[1]])
        } else {
            (a, e, u)
        };
        let line = [
            [
                near_end[0] - u[0] * OVERSHOOT,
                near_end[1] - u[1] * OVERSHOOT,
            ],
            [far_end[0] + u[0] * OVERSHOOT, far_end[1] + u[1] * OVERSHOOT],
        ];
        let at = [
            far_end[0] + u[0] * (OVERSHOOT + 1.5 + TAG_R),
            far_end[1] + u[1] * (OVERSHOOT + 1.5 + TAG_R),
        ];
        if horizontal {
            right.push(tags.len());
        } else {
            top.push(tags.len());
        }
        tags.push(Tag {
            nr: b.nr,
            line,
            at,
            u,
        });
    }
    spread(&mut tags, &right, 1);
    spread(&mut tags, &top, 0);
    // Where a tag lands on another, on a callout or on the drawing, move
    // it further out along its line.
    for _ in 0..30 {
        let mut moved = false;
        for i in 0..tags.len() {
            let at = tags[i].at;
            let hit = (0..tags.len()).any(|j| j != i && dist(at, tags[j].at) < 2.0 * TAG_R + 0.5)
                || boxes.iter().any(|b| {
                    overlap(
                        *b,
                        [at[0] - TAG_R, at[1] - TAG_R, at[0] + TAG_R, at[1] + TAG_R],
                    )
                })
                || obstacles.iter().any(|p| dist(at, *p) < TAG_R + 0.4);
            if hit {
                let u = tags[i].u;
                tags[i].at = [at[0] + u[0] * 2.0, at[1] + u[1] * 2.0];
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }

    let mut left = y_line + H + 3.0;
    let mut bottom = x_line + OVERSHOOT + 1.5;
    if y_far {
        left = left.max(y_tick + 1.0 + y_levels as f64 * (y_lmax + 2.0) + 1.0);
    }
    if x_far {
        bottom = bottom.max(x_tick + 1.0 + x_levels as f64 * (x_lmax + 2.0) + 1.0);
    }
    let mut right_m: f64 = 3.0;
    if !right.is_empty() {
        right_m = right_m.max(OVERSHOOT + 1.5 + 2.0 * TAG_R + 1.0);
    }
    for b in &boxes {
        right_m = right_m.max(b[2] + 1.0 - w);
    }
    let mut top_m: f64 = 3.0;
    for b in &boxes {
        top_m = top_m.max(b[3] + 1.0 - h);
    }
    for t in &tags {
        right_m = right_m.max(t.at[0] + TAG_R + 1.0 - w);
        top_m = top_m.max(t.at[1] + TAG_R + 1.0 - h);
    }
    let mut bottom_m = bottom;
    for b in &boxes {
        bottom_m = bottom_m.max(1.0 - b[1]);
    }
    for b in &boxes {
        left = left.max(1.0 - b[0]);
    }
    for t in &tags {
        bottom_m = bottom_m.max(TAG_R + 1.0 - t.at[1]);
        left = left.max(TAG_R + 1.0 - t.at[0]);
    }
    Layout {
        s,
        xs,
        ys,
        x_levels,
        y_levels,
        x_lmax,
        y_lmax,
        x_line,
        y_line,
        x_tick,
        y_tick,
        callouts,
        tags,
        margin: [left, bottom_m, right_m, top_m],
    }
}

fn push_group(groups: &mut Vec<Group>, kind: &'static str, v: f64, m: (P2, P2)) {
    for g in groups.iter_mut() {
        if g.0 == kind && (g.1 - v).abs() < 1e-9 {
            g.2.push(m);
            return;
        }
    }
    groups.push((kind, v, vec![m]));
}

/// Labels along one axis with their levels: each coordinate between the
/// ends takes the lowest level no closer one already uses; the far end is
/// the overall dimension and the origin gets no value. Returns the labels,
/// the level count of the coordinates and their longest text.
fn labels(
    ords: &[super::features::Ordinate],
    s: f64,
    x_axis: bool,
    max: f64,
) -> (Vec<Label>, usize, f64) {
    let mut out: Vec<Label> = Vec::new();
    let mut lmax: f64 = 0.0;
    for o in ords {
        if o.value.abs() < 1e-6 {
            continue;
        }
        let overall = (o.value - max).abs() < 1e-6;
        let p = o.value * s;
        let text = text::mm(o.value);
        // The value stands beside its projection line: above (left for
        // an x value), or on the other side when the overall dimension's
        // extension line would run through it there.
        let flip = !overall
            && if x_axis {
                p < H + 1.0
            } else {
                (max * s - p) > -0.5 && (max * s - p) < H + 1.0
            };
        let span = |p: f64, flip: bool| {
            if flip != x_axis {
                (p - 0.5 - H, p - 0.5)
            } else {
                (p + 0.5, p + 0.5 + H)
            }
        };
        let mut level = 0;
        if !overall {
            lmax = lmax.max(font::width(&text, H));
            let (lo, hi) = span(p, flip);
            loop {
                let clash = out.iter().any(|l| {
                    let (a, b) = span(l.p, l.flip);
                    !l.overall && l.level == level && lo < b + 0.6 && a < hi + 0.6
                });
                if !clash {
                    break;
                }
                level += 1;
            }
        }
        // Start the projection line at the source nearest the dimension
        // line: lowest for an x value, leftmost for a y value.
        let from = *o
            .points
            .iter()
            .min_by(|a, b| {
                let (ka, kb) = if x_axis { (a[1], b[1]) } else { (a[0], b[0]) };
                ka.total_cmp(&kb)
            })
            .unwrap();
        out.push(Label {
            value: o.value,
            p,
            level,
            text,
            from,
            sources: o.sources.clone(),
            overall,
            flip,
        });
    }
    let levels = out
        .iter()
        .filter(|l| !l.overall)
        .map(|l| l.level + 1)
        .max()
        .unwrap_or(0);
    (out, levels, lmax)
}

/// Push the tags in `which` apart along axis `axis` (0 = x, 1 = y) so
/// their circles never overlap.
fn spread(tags: &mut [Tag], which: &[usize], axis: usize) {
    let mut order: Vec<usize> = which.to_vec();
    order.sort_by(|a, b| tags[*a].at[axis].total_cmp(&tags[*b].at[axis]));
    for w in 1..order.len() {
        let prev = tags[order[w - 1]].at[axis];
        let i = order[w];
        if tags[i].at[axis] < prev + TAG_PITCH {
            tags[i].at[axis] = prev + TAG_PITCH;
        }
    }
}

/// The level of an x coordinate decides how far below the view its text
/// starts; the text runs upward along the projection line.
fn x_text_bottom(level: usize, lmax: f64, tick: f64) -> f64 {
    -tick - 1.0 - (level as f64 + 1.0) * (lmax + 2.0) + 2.0
}

fn y_text_right(level: usize, lmax: f64, tick: f64) -> f64 {
    -tick - 1.0 - level as f64 * (lmax + 2.0)
}

/// The overall dimensions' own lines, sampled: the extension lines from
/// the origin and the dimension lines.
pub fn overall_lines(lo_xs: &[Label], lo_ys: &[Label], line: [f64; 2], out: &mut Vec<P2>) {
    for l in lo_xs.iter().filter(|l| l.overall) {
        sample_line([0.0, -1.0], [0.0, -line[0] - OVERSHOOT], out);
        sample_line([-ARROW - 2.0, -line[0]], [l.p + ARROW + 2.0, -line[0]], out);
    }
    for l in lo_ys.iter().filter(|l| l.overall) {
        sample_line([-1.0, 0.0], [-line[1] - OVERSHOOT, 0.0], out);
        sample_line([-line[1], -ARROW - 2.0], [-line[1], l.p + ARROW + 2.0], out);
    }
}

/// How far outside the view a label's projection line ends.
pub fn line_reach(l: &Label, lmax: f64, line: f64, tick: f64, x_axis: bool) -> f64 {
    if l.overall {
        line + OVERSHOOT
    } else if x_axis {
        -x_text_bottom(l.level, lmax, tick)
    } else {
        -y_text_right(l.level, lmax, tick) + font::width(&l.text, H)
    }
}

/// How an overall value sits on its dimension line of `len` mm: between
/// the arrows, between the projection lines with the arrows outside, or
/// past the end.
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    Inside,
    ArrowsOut,
    TextOut,
}

fn fit(text: &str, len: f64, far: bool) -> Fit {
    let tw = font::width(text, H);
    // Coordinates written past the dimension line cross it between the
    // projection lines, so the value stands past the end.
    if far {
        Fit::TextOut
    } else if tw + 2.0 * ARROW + 2.0 <= len {
        Fit::Inside
    } else if tw + 1.5 <= len {
        Fit::ArrowsOut
    } else {
        Fit::TextOut
    }
}

fn label_boxes_of(
    xs: &[Label],
    ys: &[Label],
    lmax: [f64; 2],
    line: [f64; 2],
    tick: [f64; 2],
) -> Vec<[f64; 4]> {
    let ([x_lmax, y_lmax], [x_line, y_line]) = (lmax, line);
    let mut v = Vec::new();
    for l in xs {
        let w = font::width(&l.text, H);
        if l.overall {
            let y = -x_line + 1.0;
            if fit(&l.text, l.p, tick[0] > x_line) == Fit::TextOut {
                v.push([l.p + ARROW + 1.0, y, l.p + ARROW + 1.0 + w, y + H]);
            } else {
                v.push([l.p / 2.0 - w / 2.0, y, l.p / 2.0 + w / 2.0, y + H]);
            }
            continue;
        }
        let bottom = x_text_bottom(l.level, x_lmax, tick[0]);
        let left = if l.flip { l.p + 0.5 } else { l.p - 0.5 - H };
        v.push([left, bottom, left + H, bottom + w]);
    }
    for l in ys {
        let w = font::width(&l.text, H);
        if l.overall {
            let x = -y_line - 1.0;
            if fit(&l.text, l.p, tick[1] > y_line) == Fit::TextOut {
                v.push([x - H, l.p + ARROW + 1.0, x, l.p + ARROW + 1.0 + w]);
            } else {
                v.push([x - H, l.p / 2.0 - w / 2.0, x, l.p / 2.0 + w / 2.0]);
            }
            continue;
        }
        let right = y_text_right(l.level, y_lmax, tick[1]);
        let low = if l.flip { l.p - 0.5 - H } else { l.p + 0.5 };
        v.push([right - w, low, right, low + H]);
    }
    v
}

/// Paper boxes of the dimensions' texts, relative to the model origin,
/// for whoever places more text on the view.
pub fn label_boxes(lo: &Layout) -> Vec<[f64; 4]> {
    label_boxes_of(
        &lo.xs,
        &lo.ys,
        [lo.x_lmax, lo.y_lmax],
        [lo.x_line, lo.y_line],
        [lo.x_tick, lo.y_tick],
    )
}

/// A closed filled arrowhead with its tip at `tip`, pointing along `u`.
pub fn arrow(c: &mut Content, tip: P2, u: P2) {
    let n = [-u[1], u[0]];
    let base = [tip[0] - u[0] * ARROW, tip[1] - u[1] * ARROW];
    c.move_to(tip);
    c.line_to([base[0] + n[0] * ARROW_HALF, base[1] + n[1] * ARROW_HALF]);
    c.line_to([base[0] - n[0] * ARROW_HALF, base[1] - n[1] * ARROW_HALF]);
    c.close();
    c.fill();
}

/// The stretches of a projection line from `start` down to `end` (both
/// below zero, `end` the further) left free by the texts it would cross:
/// `across` gives a box's span along the line when the line runs through it.
fn open_runs(
    start: f64,
    end: f64,
    across: impl Fn(&[f64; 4]) -> Option<(f64, f64)>,
    boxes: &[[f64; 4]],
) -> Vec<(f64, f64)> {
    let mut cuts: Vec<(f64, f64)> = boxes
        .iter()
        .filter_map(&across)
        .map(|(lo, hi)| (hi + 0.4, lo - 0.4))
        .filter(|(hi, lo)| *lo < start && *hi > end)
        .collect();
    cuts.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut runs = Vec::new();
    let mut at = start;
    for (hi, lo) in cuts {
        if hi < at - 0.3 {
            runs.push((at, hi.max(end)));
        }
        at = at.min(lo);
        if at <= end {
            break;
        }
    }
    if at > end + 0.3 {
        runs.push((at, end));
    }
    runs
}

/// Draw the dimensions with the model origin at paper `o`.
pub fn draw(lo: &Layout, f: &Features, c: &mut Content, o: P2) {
    let s = lo.s;
    let pp = |p: P2| [o[0] + p[0], o[1] + p[1]];
    let pm = |p: P2| [o[0] + p[0] * s, o[1] + p[1] * s];
    c.save();
    c.width(NARROW);
    c.solid();

    // Centre marks on holes.
    for ci in &f.circles {
        let cc = pm(ci.c);
        let e = (ci.r * s + 2.0).max(2.0);
        centre_cross(c, cc, e);
    }

    // The origin of the coordinates: the view's lower-left corner.
    if lo.xs.iter().chain(&lo.ys).any(|l| !l.overall) {
        c.circle(pp([0.0, 0.0]), 1.25);
    }
    let boxes = label_boxes(lo);
    // X axis: every coordinate a short projection line with its value
    // along it; the overall length an ordinary dimension line below.
    for l in &lo.xs {
        let top = if l.from[1] * s < 0.5 {
            o[1] - 1.0
        } else {
            pm(l.from)[1]
        };
        if l.overall {
            let yd = -lo.x_line;
            c.line(pp([0.0, -1.0]), pp([0.0, yd - OVERSHOOT]));
            c.line([o[0] + l.p, top], pp([l.p, yd - OVERSHOOT]));
            let tw = font::width(&l.text, H);
            match fit(&l.text, l.p, lo.x_tick > lo.x_line) {
                Fit::Inside => {
                    c.line(pp([0.0, yd]), pp([l.p, yd]));
                    arrow(c, pp([0.0, yd]), [-1.0, 0.0]);
                    arrow(c, pp([l.p, yd]), [1.0, 0.0]);
                    c.text_centred(o[0] + l.p / 2.0, o[1] + yd + 1.0, H, &l.text);
                }
                // Too short for value and arrows: the arrows from outside.
                Fit::ArrowsOut => {
                    c.line(pp([-ARROW - 2.0, yd]), pp([l.p + ARROW + 2.0, yd]));
                    arrow(c, pp([0.0, yd]), [1.0, 0.0]);
                    arrow(c, pp([l.p, yd]), [-1.0, 0.0]);
                    c.text_centred(o[0] + l.p / 2.0, o[1] + yd + 1.0, H, &l.text);
                }
                // Too short for the value too: it goes past the end.
                Fit::TextOut => {
                    c.line(pp([-ARROW - 2.0, yd]), pp([l.p + ARROW + 2.0 + tw, yd]));
                    arrow(c, pp([0.0, yd]), [1.0, 0.0]);
                    arrow(c, pp([l.p, yd]), [-1.0, 0.0]);
                    c.text(pp([l.p + ARROW + 1.0, yd + 1.0]), H, 0.0, &l.text);
                }
            }
            continue;
        }
        // The projection line runs on beside its value.
        let bottom = x_text_bottom(l.level, lo.x_lmax, lo.x_tick);
        // A value set further out keeps its line down to it, broken where
        // a nearer row's value stands across it.
        for (a, b) in open_runs(
            -lo.x_tick,
            bottom,
            |b| (b[0] < l.p && l.p < b[2]).then_some((b[1], b[3])),
            &boxes,
        ) {
            let from = if a >= -lo.x_tick - 1e-9 {
                [o[0] + l.p, top]
            } else {
                pp([l.p, a])
            };
            c.line(from, pp([l.p, b]));
        }
        let base = if l.flip { l.p + 0.5 + H } else { l.p - 0.5 };
        c.text(pp([base, bottom]), H, 90.0, &l.text);
    }

    // Y axis: the same, left of the view.
    for l in &lo.ys {
        let right = if l.from[0] * s < 0.5 {
            o[0] - 1.0
        } else {
            pm(l.from)[0]
        };
        if l.overall {
            let xd = -lo.y_line;
            c.line(pp([-1.0, 0.0]), pp([xd - OVERSHOOT, 0.0]));
            c.line([right, o[1] + l.p], pp([xd - OVERSHOOT, l.p]));
            let tw = font::width(&l.text, H);
            match fit(&l.text, l.p, lo.y_tick > lo.y_line) {
                Fit::Inside => {
                    c.line(pp([xd, 0.0]), pp([xd, l.p]));
                    arrow(c, pp([xd, 0.0]), [0.0, -1.0]);
                    arrow(c, pp([xd, l.p]), [0.0, 1.0]);
                    c.text(pp([xd - 1.0, l.p / 2.0 - tw / 2.0]), H, 90.0, &l.text);
                }
                Fit::ArrowsOut => {
                    c.line(pp([xd, -ARROW - 2.0]), pp([xd, l.p + ARROW + 2.0]));
                    arrow(c, pp([xd, 0.0]), [0.0, 1.0]);
                    arrow(c, pp([xd, l.p]), [0.0, -1.0]);
                    c.text(pp([xd - 1.0, l.p / 2.0 - tw / 2.0]), H, 90.0, &l.text);
                }
                Fit::TextOut => {
                    c.line(pp([xd, -ARROW - 2.0]), pp([xd, l.p + ARROW + 2.0 + tw]));
                    arrow(c, pp([xd, 0.0]), [0.0, 1.0]);
                    arrow(c, pp([xd, l.p]), [0.0, -1.0]);
                    c.text(pp([xd - 1.0, l.p + ARROW + 1.0]), H, 90.0, &l.text);
                }
            }
            continue;
        }
        let end = y_text_right(l.level, lo.y_lmax, lo.y_tick);
        let tw = font::width(&l.text, H);
        for (a, b) in open_runs(
            -lo.y_tick,
            end - tw,
            |b| (b[1] < l.p && l.p < b[3]).then_some((b[0], b[2])),
            &boxes,
        ) {
            let from = if a >= -lo.y_tick - 1e-9 {
                [right, o[1] + l.p]
            } else {
                pp([a, l.p])
            };
            c.line(from, pp([b, l.p]));
        }
        let base = if l.flip { l.p - 0.5 - H } else { l.p + 0.5 };
        c.text_right(o[0] + end, o[1] + base, H, &l.text);
    }

    // Callouts with leaders ending in an arrow on the feature.
    for co in &lo.callouts {
        let at = pp(co.at);
        let start = pp(co.from);
        let centre = pm(co.centre);
        let d = [centre[0] - start[0], centre[1] - start[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-9);
        let u = [d[0] / l, d[1] / l];
        // The arrow lands where the leader meets the circle or arc.
        let r = ((co.anchor[0] - co.centre[0]).powi(2) + (co.anchor[1] - co.centre[1]).powi(2))
            .sqrt()
            * s;
        let tip = [centre[0] - u[0] * r, centre[1] - u[1] * r];
        c.line(start, tip);
        arrow(c, tip, u);
        c.text(at, H, 0.0, &co.text);
    }

    // Bend lines, extended past the outline, and their tags.
    for t in &lo.tags {
        c.line(pp(t.line[0]), pp(t.line[1]));
        let at = pp(t.at);
        let far = pp(t.line[1]);
        let d = [at[0] - far[0], at[1] - far[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if l > TAG_R + 0.6 {
            let u = [d[0] / l, d[1] / l];
            c.line(far, [at[0] - u[0] * TAG_R, at[1] - u[1] * TAG_R]);
        }
        c.circle(at, TAG_R);
        c.text_centred(at[0], at[1] - H / 2.0, H, &t.nr.to_string());
    }
    c.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::blank::{Blank, Seg};

    #[test]
    fn running_close_values_take_further_levels() {
        // A 50 × 30 plate whose top-right corner is cut back 2 mm: x = 48
        // and x = 50 are too close for one row of labels.
        let blank = Blank {
            loops: vec![vec![
                Seg::Line {
                    a: [0.0, 0.0],
                    b: [50.0, 0.0],
                },
                Seg::Line {
                    a: [50.0, 0.0],
                    b: [50.0, 20.0],
                },
                Seg::Line {
                    a: [50.0, 20.0],
                    b: [48.0, 30.0],
                },
                Seg::Line {
                    a: [48.0, 30.0],
                    b: [0.0, 30.0],
                },
                Seg::Line {
                    a: [0.0, 30.0],
                    b: [0.0, 0.0],
                },
            ]],
            bends: vec![],
            zones: vec![],
            min: [0.0, 0.0],
            max: [50.0, 30.0],
            ..Default::default()
        };
        let f = super::super::features::features(&blank);
        let lo = layout(&f, 1.0, text::Lang::Nl);
        // 48 is the only coordinate between the ends along x, 20 along y;
        // 50 and 30 are the overall dimensions.
        assert_eq!(lo.x_levels, 1, "{:?}", lo.xs);
        assert_eq!(lo.y_levels, 1);
        assert!(lo.xs.iter().any(|l| l.overall && l.text == "50"));
        assert!(lo.xs.iter().all(|l| l.text != "0"));
        assert!(lo.margin[1] > lo.margin[0]);
        let mut c = Content::new();
        draw(&lo, &f, &mut c, [50.0, 100.0]);
        assert!(c.as_str().contains(" Tj ET"));
    }
}
