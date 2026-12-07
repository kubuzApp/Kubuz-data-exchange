//! A marking on the ENGRAVE layer: a short text (the part's position,
//! `02.1`) in single strokes, so the laser marks it with one pass per line.
//! It goes on the flat part of the blank, clear of every cut, hole, mill
//! opening and bend zone, as near the middle of the blank as it fits;
//! where no place is free the blank gets no marking.
//!
//! The strokes read from the side the file shows (the outer skin). The
//! font covers the digits, `.`, `-` and the capitals; any other character
//! is left out.

use super::blank::{arc_point, Blank, Seg, P2};

/// Glyph cell: 4 units wide, 6 high; the advance leaves 2 units between letters.
const CELL_W: f64 = 4.0;
const CELL_H: f64 = 6.0;
const ADVANCE: f64 = 6.0;
/// Text heights tried, largest first (mm).
const HEIGHTS: [f64; 3] = [6.0, 4.0, 2.5];
/// Free space around the text, to cuts and bend zones (mm).
const CLEAR: f64 = 3.0;

type Stroke = &'static [(f64, f64)];

fn glyph(c: char) -> Option<&'static [Stroke]> {
    Some(match c {
        '0' => &[
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 6.0), (0.0, 6.0), (0.0, 0.0)],
            &[(0.0, 0.0), (4.0, 6.0)],
        ],
        '1' => &[
            &[(1.0, 5.0), (2.0, 6.0), (2.0, 0.0)],
            &[(1.0, 0.0), (3.0, 0.0)],
        ],
        '2' => &[&[
            (0.0, 6.0),
            (4.0, 6.0),
            (4.0, 3.0),
            (0.0, 3.0),
            (0.0, 0.0),
            (4.0, 0.0),
        ]],
        '3' => &[
            &[(0.0, 6.0), (4.0, 6.0), (4.0, 0.0), (0.0, 0.0)],
            &[(0.0, 3.0), (4.0, 3.0)],
        ],
        '4' => &[
            &[(0.0, 6.0), (0.0, 3.0), (4.0, 3.0)],
            &[(4.0, 6.0), (4.0, 0.0)],
        ],
        '5' => &[&[
            (4.0, 6.0),
            (0.0, 6.0),
            (0.0, 3.0),
            (4.0, 3.0),
            (4.0, 0.0),
            (0.0, 0.0),
        ]],
        '6' => &[&[
            (4.0, 6.0),
            (0.0, 6.0),
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 3.0),
            (0.0, 3.0),
        ]],
        '7' => &[&[(0.0, 6.0), (4.0, 6.0), (1.0, 0.0)]],
        '8' => &[
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 6.0), (0.0, 6.0), (0.0, 0.0)],
            &[(0.0, 3.0), (4.0, 3.0)],
        ],
        '9' => &[&[
            (4.0, 3.0),
            (0.0, 3.0),
            (0.0, 6.0),
            (4.0, 6.0),
            (4.0, 0.0),
            (0.0, 0.0),
        ]],
        '.' => &[&[(1.5, 0.0), (2.5, 0.0), (2.5, 1.0), (1.5, 1.0), (1.5, 0.0)]],
        '-' => &[&[(0.5, 3.0), (3.5, 3.0)]],
        'A' => &[
            &[(0.0, 0.0), (0.0, 4.0), (2.0, 6.0), (4.0, 4.0), (4.0, 0.0)],
            &[(0.0, 3.0), (4.0, 3.0)],
        ],
        'B' => &[
            &[
                (0.0, 0.0),
                (0.0, 6.0),
                (3.0, 6.0),
                (4.0, 5.0),
                (4.0, 4.0),
                (3.0, 3.0),
                (0.0, 3.0),
            ],
            &[(3.0, 3.0), (4.0, 2.0), (4.0, 1.0), (3.0, 0.0), (0.0, 0.0)],
        ],
        'C' => &[&[(4.0, 6.0), (0.0, 6.0), (0.0, 0.0), (4.0, 0.0)]],
        'D' => &[&[
            (0.0, 0.0),
            (0.0, 6.0),
            (3.0, 6.0),
            (4.0, 5.0),
            (4.0, 1.0),
            (3.0, 0.0),
            (0.0, 0.0),
        ]],
        'E' => &[
            &[(4.0, 6.0), (0.0, 6.0), (0.0, 0.0), (4.0, 0.0)],
            &[(0.0, 3.0), (3.0, 3.0)],
        ],
        'F' => &[
            &[(4.0, 6.0), (0.0, 6.0), (0.0, 0.0)],
            &[(0.0, 3.0), (3.0, 3.0)],
        ],
        'G' => &[&[
            (4.0, 6.0),
            (0.0, 6.0),
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 3.0),
            (2.0, 3.0),
        ]],
        'H' => &[
            &[(0.0, 0.0), (0.0, 6.0)],
            &[(4.0, 0.0), (4.0, 6.0)],
            &[(0.0, 3.0), (4.0, 3.0)],
        ],
        'I' => &[
            &[(1.0, 6.0), (3.0, 6.0)],
            &[(2.0, 6.0), (2.0, 0.0)],
            &[(1.0, 0.0), (3.0, 0.0)],
        ],
        'J' => &[&[(4.0, 6.0), (4.0, 0.0), (0.0, 0.0), (0.0, 2.0)]],
        'K' => &[
            &[(0.0, 0.0), (0.0, 6.0)],
            &[(4.0, 6.0), (0.0, 3.0), (4.0, 0.0)],
        ],
        'L' => &[&[(0.0, 6.0), (0.0, 0.0), (4.0, 0.0)]],
        'M' => &[&[(0.0, 0.0), (0.0, 6.0), (2.0, 3.0), (4.0, 6.0), (4.0, 0.0)]],
        'N' => &[&[(0.0, 0.0), (0.0, 6.0), (4.0, 0.0), (4.0, 6.0)]],
        'O' => &[&[(0.0, 0.0), (4.0, 0.0), (4.0, 6.0), (0.0, 6.0), (0.0, 0.0)]],
        'P' => &[&[(0.0, 0.0), (0.0, 6.0), (4.0, 6.0), (4.0, 3.0), (0.0, 3.0)]],
        'Q' => &[
            &[(0.0, 0.0), (4.0, 0.0), (4.0, 6.0), (0.0, 6.0), (0.0, 0.0)],
            &[(2.5, 1.5), (4.0, -0.5)],
        ],
        'R' => &[&[
            (0.0, 0.0),
            (0.0, 6.0),
            (4.0, 6.0),
            (4.0, 3.0),
            (0.0, 3.0),
            (4.0, 0.0),
        ]],
        'S' => &[&[
            (4.0, 6.0),
            (0.0, 6.0),
            (0.0, 3.0),
            (4.0, 3.0),
            (4.0, 0.0),
            (0.0, 0.0),
        ]],
        'T' => &[&[(0.0, 6.0), (4.0, 6.0)], &[(2.0, 6.0), (2.0, 0.0)]],
        'U' => &[&[(0.0, 6.0), (0.0, 0.0), (4.0, 0.0), (4.0, 6.0)]],
        'V' => &[&[(0.0, 6.0), (2.0, 0.0), (4.0, 6.0)]],
        'W' => &[&[(0.0, 6.0), (1.0, 0.0), (2.0, 3.0), (3.0, 0.0), (4.0, 6.0)]],
        'X' => &[&[(0.0, 0.0), (4.0, 6.0)], &[(0.0, 6.0), (4.0, 0.0)]],
        'Y' => &[
            &[(0.0, 6.0), (2.0, 3.0), (4.0, 6.0)],
            &[(2.0, 3.0), (2.0, 0.0)],
        ],
        'Z' => &[&[(0.0, 6.0), (4.0, 6.0), (0.0, 0.0), (4.0, 0.0)]],
        _ => return None,
    })
}

fn shown(text: &str) -> Vec<&'static [Stroke]> {
    text.chars()
        .filter_map(|c| glyph(c.to_ascii_uppercase()))
        .collect()
}

/// Width and height (mm) of `text` at cap height `h`.
fn size(glyphs: usize, h: f64) -> (f64, f64) {
    let s = h / CELL_H;
    (((glyphs as f64 - 1.0) * ADVANCE + CELL_W) * s, h)
}

/// The text's strokes as line segments, its box's lower-left corner at `at`.
fn strokes(glyphs: &[&'static [Stroke]], h: f64, at: P2) -> Vec<(P2, P2)> {
    let s = h / CELL_H;
    let mut out = Vec::new();
    for (k, g) in glyphs.iter().enumerate() {
        let x0 = at[0] + k as f64 * ADVANCE * s;
        for stroke in g.iter() {
            for w in stroke.windows(2) {
                out.push((
                    [x0 + w[0].0 * s, at[1] + w[0].1 * s],
                    [x0 + w[1].0 * s, at[1] + w[1].1 * s],
                ));
            }
        }
    }
    out
}

/// A segment as a polyline, arcs and circles in steps of at most 5°.
fn sampled(seg: &Seg) -> Vec<P2> {
    let arc = |c: P2, r: f64, start: f64, end: f64| {
        let mut sweep = end - start;
        while sweep <= 0.0 {
            sweep += 360.0;
        }
        let n = (sweep / 5.0).ceil().max(1.0) as usize;
        (0..=n)
            .map(|i| arc_point(c, r, start + sweep * i as f64 / n as f64))
            .collect::<Vec<_>>()
    };
    match *seg {
        Seg::Line { a, b } => vec![a, b],
        Seg::Arc { c, r, start, end } => arc(c, r, start, end),
        Seg::Circle { c, r } => arc(c, r, 0.0, 360.0),
    }
}

pub(super) fn polygon(segs: &[Seg]) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for seg in segs {
        for p in sampled(seg) {
            if out
                .last()
                .is_none_or(|q| (q[0] - p[0]).abs() > 1e-9 || (q[1] - p[1]).abs() > 1e-9)
            {
                out.push(p);
            }
        }
    }
    out
}

pub(super) fn area(poly: &[P2]) -> f64 {
    (0..poly.len())
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

pub(super) fn inside(poly: &[P2], p: P2) -> bool {
    let mut odd = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// Whether segment `a`-`b` comes within the box `[x0, y0, x1, y1]`.
fn touches_box(a: P2, b: P2, r: [f64; 4]) -> bool {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    let d = [b[0] - a[0], b[1] - a[1]];
    for (p, q) in [
        (-d[0], a[0] - r[0]),
        (d[0], r[2] - a[0]),
        (-d[1], a[1] - r[1]),
        (d[1], r[3] - a[1]),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return false;
            }
        }
    }
    true
}

/// The marking of `text` on `blank`: line segments for the ENGRAVE layer,
/// or none when the text has no glyph or no place on the blank is free.
pub fn place(blank: &Blank, text: &str) -> Vec<(P2, P2)> {
    let glyphs = shown(text);
    if glyphs.is_empty() || blank.loops.is_empty() {
        return Vec::new();
    }
    let loops: Vec<Vec<P2>> = blank
        .loops
        .iter()
        .map(|l| polygon(l))
        .filter(|p| p.len() >= 3)
        .collect();
    let Some(outer) = loops
        .iter()
        .max_by(|a, b| area(a).abs().total_cmp(&area(b).abs()))
    else {
        return Vec::new();
    };
    let holes: Vec<&Vec<P2>> = loops.iter().filter(|p| !std::ptr::eq(*p, outer)).collect();
    let mut edges: Vec<(P2, P2)> = Vec::new();
    for poly in &loops {
        for i in 0..poly.len() {
            edges.push((poly[i], poly[(i + 1) % poly.len()]));
        }
    }
    for m in &blank.mills {
        let poly = polygon(&m.segs);
        for i in 0..poly.len() {
            edges.push((poly[i], poly[(i + 1) % poly.len()]));
        }
    }
    let centre = [
        (blank.min[0] + blank.max[0]) / 2.0,
        (blank.min[1] + blank.max[1]) / 2.0,
    ];
    for h in HEIGHTS {
        let (w, th) = size(glyphs.len(), h);
        let step = (h / 2.0).max(1.0);
        let mut best: Option<(f64, P2)> = None;
        let mut y = blank.min[1] + CLEAR;
        while y + th + CLEAR <= blank.max[1] {
            let mut x = blank.min[0] + CLEAR;
            while x + w + CLEAR <= blank.max[0] {
                let r = [x - CLEAR, y - CLEAR, x + w + CLEAR, y + th + CLEAR];
                let corners = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
                let free = corners.iter().all(|&c| inside(outer, c))
                    && !holes.iter().any(|h| inside(h, corners[0]))
                    && !edges.iter().any(|&(a, b)| touches_box(a, b, r))
                    && !blank.bends.iter().any(|b| {
                        let band = b.allowance.max(0.0) / 2.0;
                        touches_box(
                            b.a,
                            b.b,
                            [r[0] - band, r[1] - band, r[2] + band, r[3] + band],
                        )
                    });
                if free {
                    let mid = [x + w / 2.0, y + th / 2.0];
                    let d = (mid[0] - centre[0]).hypot(mid[1] - centre[1]);
                    if best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, [x, y]));
                    }
                }
                x += step;
            }
            y += step;
        }
        if let Some((_, at)) = best {
            return strokes(&glyphs, h, at);
        }
    }
    Vec::new()
}
