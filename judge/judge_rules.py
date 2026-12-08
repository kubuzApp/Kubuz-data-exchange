"""Judge drawing dossiers against Dennis's drafting rules.

    python -I judge/judge_rules.py out/pdf/*.pdf
    python -I judge/judge_rules.py --baseline judge/rules/baseline.json out/pdf/*.pdf
    python -I judge/judge_rules.py --write-baseline judge/rules/baseline.json out/pdf/*.pdf

`judge_pdf.py` checks that a dossier is true to the part (every value a
coordinate of the metal). This judge checks that it is drawn the way the
workshop wants it: the rules in `judge/rules/rules.json`, collected from
Dennis's reviews (`judge/rules/regelboek.md` has them in words). It reads
the PDF alone, so it judges a dossier downloaded from CPQ as well as one
drawn from a fixture; a `<name>.report.json` beside the PDF is not needed.

Every finding names its rule, its page and what was measured. With
`--baseline` the exit code counts only findings the baseline does not
hold yet, per file, rule and page, so CI stays green on rules still being
built and turns red the moment a rule that holds starts to fail. Without
it, the exit code is the number of files with a finding.

`--json out.json` writes every finding; `--rules K07,L01` judges those
rules alone.
"""

import argparse
import json
import math
import os
import re
import sys
from collections import Counter, defaultdict

import pymupdf

PT = 25.4 / 72.0
HERE = os.path.dirname(os.path.abspath(__file__))

LABELS = {
    "cover": ("Voorblad", "Cover sheet", "Page de garde"),
    "assembly": ("Samenstelling", "Assembly", "Ensemble"),
    "bom": ("Stuklijst", "Parts list", "Nomenclature"),
    "subassembly": ("Deelsamenstelling", "Sub-assembly", "Sous-ensemble"),
    "arrangement": ("Samenstellingstekening", "General arrangement drawing", "Plan d'ensemble"),
    "laser": ("Laserlijst", "Laser list", "Liste laser"),
    "bend": ("Plooilijst", "Bend list", "Liste de pliage"),
    "saw": ("Zaaglijst", "Saw list", "Liste de sciage"),
    "part": ("Pos",),
}
FIELDS = {
    "material": ("Materiaal:", "Material:", "Matériau:"),
    "thickness": ("Dikte:", "Thickness:", "Épaisseur:"),
    "weight": ("Gewicht:", "Weight:", "Poids:"),
    "extents": ("Afmetingen:", "Extents:", "Encombrement:"),
    "quantity": ("Aantal:", "Quantity:", "Quantité:"),
    "scale": ("Schaal:", "Scale:", "Échelle:"),
    "format": ("Formaat:", "Format:", "Format:"),
    "sheet": ("Blad:", "Sheet:", "Feuille:"),
}
BELOW = ("scale", "format", "sheet")
VIEW_NAMES = re.compile(
    r"^(vooraanzicht|achteraanzicht|bovenaanzicht|onderaanzicht|zijaanzicht|linkeraanzicht|rechteraanzicht"
    r"|front view|rear view|top view|bottom view|side view|left view|right view"
    r"|vue de face|vue arrière|vue de dessus|vue de dessous|vue de côté|vue de gauche|vue de droite)\b",
    re.I,
)
BEND_WORDS = ("Plooi", "Bend", "Pli")
MIRROR_WORDS = ("Spiegelbeeld", "Mirror image", "Image miroir")
STAIR_WORDS = ("trede", "tread", "marche", "trapboom", "stringer", "limon")
NUMBER = re.compile(r"^-?\d+(,\d+)?$")
ANGLE = re.compile(r"(\d+(?:,\d+)?)\s*°")


def num(txt):
    return float(txt.replace(",", "."))


def page_kind(label):
    label = label or ""
    if label.startswith(LABELS["arrangement"]):
        return "arrangement"
    for kind in ("cover", "subassembly", "bom", "laser", "bend", "saw"):
        if label.startswith(LABELS[kind]):
            return kind
    if label.startswith(LABELS["assembly"]):
        return "assembly"
    if re.match(r"^Pos \d+", label):
        return "part"
    return "other"


# ---------------------------------------------------------------- reading


class Span:
    __slots__ = ("text", "x0", "y0", "x1", "y1", "h", "upright", "slanted")

    def __init__(self, text, bbox, size, direction=(1.0, 0.0)):
        self.text = text.strip()
        self.x0, self.y0, self.x1, self.y1 = (v * PT for v in bbox)
        self.h = size * PT
        self.upright = abs(direction[0]) >= abs(direction[1])
        self.slanted = min(abs(direction[0]), abs(direction[1])) > 0.05

    @property
    def cx(self):
        return (self.x0 + self.x1) / 2

    @property
    def cy(self):
        return (self.y0 + self.y1) / 2


class Stroke:
    """One straight piece of a stroked path, in mm, with its pen."""

    __slots__ = ("a", "b", "width", "grey", "dash")

    def __init__(self, a, b, width, grey, dash):
        self.a, self.b, self.width, self.grey, self.dash = a, b, width, grey, dash

    def length(self):
        return math.dist(self.a, self.b)

    def box(self):
        return (min(self.a[0], self.b[0]), min(self.a[1], self.b[1]), max(self.a[0], self.b[0]), max(self.a[1], self.b[1]))


class Page:
    def __init__(self, page, index):
        self.index = index
        self.label = page.get_label() or f"{index + 1}"
        self.kind = page_kind(self.label)
        self.w = page.rect.width * PT
        self.h = page.rect.height * PT
        self.spans = []
        for b in page.get_text("dict")["blocks"]:
            for line in b.get("lines", []):
                for s in line["spans"]:
                    if s["text"].strip():
                        self.spans.append(Span(s["text"], s["bbox"], s["size"], line.get("dir", (1.0, 0.0))))
        self.strokes = []
        self.circles = []
        self.white = []
        self.frame = None
        for d in page.get_drawings():
            fill = d.get("fill")
            if fill and sum(fill) > 2.9 and d.get("type") in ("f", "fs"):
                r = d["rect"]
                self.white.append((r.x0 * PT, r.y0 * PT, r.x1 * PT, r.y1 * PT))
            if d.get("type") not in ("s", "fs"):
                continue
            width = (d.get("width") or 0) * PT
            col = d.get("color") or (0, 0, 0)
            grey = sum(col) / len(col)
            dash = dash_of(d.get("dashes"))
            items = d["items"]
            r = d["rect"]
            if items and all(it[0] == "c" for it in items) and abs(r.width - r.height) < 0.5 and r.width > 0.5:
                self.circles.append(((r.x0 + r.x1) / 2 * PT, (r.y0 + r.y1) / 2 * PT, r.width / 2 * PT, width, grey, dash))
                continue
            for it in items:
                if it[0] == "l":
                    self.strokes.append(Stroke((it[1].x * PT, it[1].y * PT), (it[2].x * PT, it[2].y * PT), width, grey, dash))
                elif it[0] == "re":
                    q = it[1]
                    x0, y0, x1, y1 = q.x0 * PT, q.y0 * PT, q.x1 * PT, q.y1 * PT
                    if width > 0.65 and x1 - x0 > self.w * 0.7:
                        self.frame = (x0, y0, x1, y1)
                    for a, b in (((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))):
                        self.strokes.append(Stroke(a, b, width, grey, dash))
                elif it[0] == "qu":
                    q = it[1]
                    pts = [(v.x * PT, v.y * PT) for v in (q.ul, q.ur, q.lr, q.ll)]
                    for i in range(4):
                        self.strokes.append(Stroke(pts[i], pts[(i + 1) % 4], width, grey, dash))
                elif it[0] == "c":
                    self.strokes.append(Stroke((it[1].x * PT, it[1].y * PT), (it[4].x * PT, it[4].y * PT), width, grey, dash))
        if self.frame is None:
            wide = [s for s in self.strokes if s.width > 0.65]
            if wide:
                xs = [p[0] for s in wide for p in (s.a, s.b)]
                ys = [p[1] for s in wide for p in (s.a, s.b)]
                self.frame = (min(xs), min(ys), max(xs), max(ys))
        self.title_block = self._title_block()
        self.fields = self._fields()

    def _title_block(self):
        anchor = next((s for s in self.spans if s.text in ("Tekenaar:", "Drawn by:", "Dessinateur:")), None)
        if anchor is None or self.frame is None:
            return None
        return (anchor.x0 - 1.5, anchor.y0 - 1.5, self.frame[2], self.frame[3])

    def in_title_block(self, x, y, pad=0.0):
        tb = self.title_block
        return tb is not None and tb[0] - pad <= x <= tb[2] + pad and tb[1] - pad <= y <= tb[3] + pad

    def _fields(self):
        out = {}
        if self.title_block is None:
            return out
        labels = [s for s in self.spans if s.text.endswith(":") and self.in_title_block(s.cx, s.cy)]
        for key, names in FIELDS.items():
            lab = next((s for s in labels if s.text in names), None)
            if lab is None:
                continue
            if key in BELOW:
                vals = [s for s in self.spans if s is not lab and lab.x0 - 1 <= s.x0 < lab.x0 + 20 and lab.y0 + 1.5 <= s.y0 < lab.y0 + 13 and not s.text.endswith(":")]
            else:
                right = [s.x0 for s in labels if s.x0 > lab.x1 and s.y0 > lab.y0 - 25 and s.y0 < lab.y0 + 25]
                limit = min(right) if right else lab.x0 + 62
                vals = [s for s in self.spans if s is not lab and abs(s.y0 - lab.y0) < 1.6 and lab.x1 - 0.5 <= s.x0 < limit and not s.text.endswith(":")]
            out[key] = " ".join(v.text for v in sorted(vals, key=lambda v: v.x0)).strip()
        return out

    def drawing_spans(self):
        return [s for s in self.spans if not self.in_title_block(s.cx, s.cy)]


def dash_of(d):
    if not d or d.startswith("[]"):
        return ()
    inner = d[d.index("[") + 1 : d.index("]")]
    return tuple(float(v) * PT for v in inner.split())


# ------------------------------------------------------------ geometry


def horizontal(s, tol=0.05):
    return abs(s.a[1] - s.b[1]) < tol and s.length() > 0.5


def vertical(s, tol=0.05):
    return abs(s.a[0] - s.b[0]) < tol and s.length() > 0.5


def tables(page):
    """Ruled tables: three or more horizontal rules sharing both ends, and
    the box they span. The title block and its inner cells are left out."""
    groups = defaultdict(list)
    for s in page.strokes:
        if not horizontal(s) or s.width > 0.65 or s.length() < 25:
            continue
        x0, x1 = sorted((s.a[0], s.b[0]))
        if page.in_title_block(x0 + 0.5, s.a[1]) and page.in_title_block(x1 - 0.5, s.a[1]):
            continue
        groups[(round(x0 * 2) / 2, round(x1 * 2) / 2)].append(s.a[1])
    out = []
    for (x0, x1), ys in groups.items():
        ys = sorted(set(round(y, 1) for y in ys))
        if len(ys) < 3:
            continue
        gaps = [b - a for a, b in zip(ys, ys[1:])]
        if max(gaps) > 12 or min(gaps) < 2.5:
            continue
        y0, y1 = min(ys), max(ys)
        sides = [v for v in page.strokes if vertical(v) and abs(min(v.a[1], v.b[1]) - y0) < 0.5 and abs(max(v.a[1], v.b[1]) - y1) < 0.5]
        if not (any(abs(v.a[0] - x0) < 0.5 for v in sides) and any(abs(v.a[0] - x1) < 0.5 for v in sides)):
            continue
        inside = sum(1 for t in page.spans if x0 < t.cx < x1 and y0 < t.cy < y1)
        if inside < 2:
            continue
        out.append((x0, y0, x1, y1))
    # Rows of one table come in pieces when columns split a rule; keep the
    # widest box of those that overlap.
    out.sort(key=lambda b: -(b[2] - b[0]))
    keep = []
    for b in out:
        if any(b[0] >= k[0] - 0.5 and b[2] <= k[2] + 0.5 and b[1] < k[3] + 1 and b[3] > k[1] - 1 for k in keep):
            continue
        keep.append(b)
    return keep


def point_seg_dist(p, a, b):
    ax, ay = a
    bx, by = b
    dx, dy = bx - ax, by - ay
    L = dx * dx + dy * dy
    if L == 0:
        return math.dist(p, a)
    t = max(0.0, min(1.0, ((p[0] - ax) * dx + (p[1] - ay) * dy) / L))
    return math.dist(p, (ax + t * dx, ay + t * dy))


def key_box(page):
    """Where the key picture and the notes sit: left of the title block on
    A3, the band above it on A4 (where the title block fills the width)."""
    tb = page.title_block
    if tb is None:
        return None
    fx0, fy0, fx1, fy1 = page.frame
    if tb[0] - fx0 < 5:
        return (fx0, tb[1] - 42, fx1, tb[1] + 0.5)
    return (fx0, tb[1] - 2, tb[0] + 1, fy1)


def in_box(p, box, pad=0.0):
    return box is not None and box[0] - pad <= p[0] <= box[2] + pad and box[1] - pad <= p[1] <= box[3] + pad


# ---------------------------------------------------------------- rules


def r_k01(doc, pages):
    out = []
    for p in pages:
        if p.frame is None:
            out.append((p, "geen kader gevonden"))
            continue
        x0, y0, x1, y1 = p.frame
        outside = [s.text for s in p.spans if not (x0 - 0.3 <= s.cx <= x1 + 0.3 and y0 - 0.3 <= s.cy <= y1 + 0.3)]
        if outside:
            out.append((p, f"tekst buiten de kader: {', '.join(outside[:6])}"))
        marks = [s for s in p.strokes if s.width <= 0.65 and not (x0 - 0.3 <= s.a[0] <= x1 + 0.3 and y0 - 0.3 <= s.a[1] <= y1 + 0.3) and not (x0 - 0.3 <= s.b[0] <= x1 + 0.3 and y0 - 0.3 <= s.b[1] <= y1 + 0.3)]
        if marks:
            out.append((p, f"{len(marks)} lijnen buiten de kader (centreer- of snijtekens)"))
    return out


def r_k02(doc, pages):
    out = []
    for p in pages:
        if p.kind in ("cover", "bom", "laser", "bend", "saw"):
            continue
        names = [s.text for s in p.drawing_spans() if VIEW_NAMES.match(s.text)]
        if names:
            out.append((p, f"naam onder een aanzicht: {', '.join(sorted(set(names)))}"))
        if p.frame is not None and p.title_block is not None:
            tb_texts = {s.text for s in p.spans if p.in_title_block(s.cx, s.cy) and len(s.text) > 3}
            x0, y0 = p.frame[0], p.frame[1]
            heads = [s.text for s in p.drawing_spans() if s.x0 < x0 + 40 and s.y0 < y0 + 20 and s.text in tb_texts]
            if heads:
                out.append((p, f"kop linksboven herhaalt de titelhoek: {heads[0]}"))
    return out


def r_k03(doc, pages):
    out = []
    for p in pages:
        if p.kind != "part":
            continue
        missing = [k for k in ("material", "thickness", "weight", "extents", "quantity", "scale", "format", "sheet") if not p.fields.get(k)]
        if "thickness" in missing and " = " in p.fields.get("extents", "") + p.fields.get("material", ""):
            missing.remove("thickness")
        if missing:
            out.append((p, "titelhoek leeg: " + ", ".join(NL_FIELD[k] for k in missing)))
    return out


NL_FIELD = {
    "material": "materiaal",
    "thickness": "dikte",
    "weight": "gewicht",
    "extents": "afmetingen",
    "quantity": "aantal",
    "scale": "schaal",
    "format": "formaat",
    "sheet": "blad",
}


def view_strokes(p, boxes=()):
    """Strokes of the drawing itself: not the frame, the title block, the
    key picture or a table."""
    kb = key_box(p)
    out = []
    for s in p.strokes:
        if s.width > 0.65:
            continue
        m = ((s.a[0] + s.b[0]) / 2, (s.a[1] + s.b[1]) / 2)
        if p.in_title_block(*m, pad=0.5) or in_box(m, kb) or any(in_box(m, b, 0.5) for b in boxes):
            continue
        out.append(s)
    return out


SCALE = re.compile(r"\b1\s?:\s?(\d+(?:[.,]\d+)?)\b")
# The drawing module's scale ladders (src/drawing/sheet.rs), as 1:N.
PART_LADDER = (0.2, 0.5, 1, 2, 3, 4, 5, 6, 8, 10, 12, 15, 20, 25, 30, 40, 50, 75, 100)
OVERVIEW_LADDER = (0.2, 0.5, 1, 2, 5, 10, 15, 20, 25, 30, 40, 50, 75, 100, 200)


def sheet_scale(p):
    """The scale 1:N written in the title block, or None."""
    if p.title_block is None:
        return None
    for sp in p.spans:
        cx, cy = (sp.x0 + sp.x1) / 2, (sp.y0 + sp.y1) / 2
        if p.in_title_block(cx, cy):
            m = SCALE.search(sp.text)
            if m:
                return float(m.group(1).replace(",", "."))
    return None


def at_largest_scale(p, box):
    """True when the next larger step of the scale ladder would not fit the
    picture inside the frame (3 mm margin each side): then a low fill is the
    best the sheet can do. Generous: the title block and tables are not
    taken off, so a picture that would only just fit still counts as fitting."""
    n = sheet_scale(p)
    if not n:
        return False
    ladder = PART_LADDER if p.kind == "part" else OVERVIEW_LADDER
    larger = [s for s in ladder if s < n - 1e-6]
    if not larger:
        return True
    f = n / max(larger)
    fx0, fy0, fx1, fy1 = p.frame
    return (box[2] - box[0]) * f > fx1 - fx0 - 6 or (box[3] - box[1]) * f > fy1 - fy0 - 6


def r_k05(doc, pages):
    out = []
    for p in pages:
        if p.kind not in ("part", "assembly", "subassembly", "arrangement") or p.frame is None or p.title_block is None:
            continue
        tabs = tables(p)
        # A sub-assembly sheet shows its group in black inside the grey rest:
        # the picture is the whole of it, grey context included.
        grey_max = 0.8 if p.kind == "subassembly" else 0.3
        strokes = [s for s in view_strokes(p, tabs) if s.grey <= grey_max]
        if not strokes:
            continue
        xs = [v[0] for s in strokes for v in (s.a, s.b)]
        ys = [v[1] for s in strokes for v in (s.a, s.b)]
        bx0, by0, bx1, by1 = min(xs), min(ys), max(xs), max(ys)
        fx0, fy0, fx1, fy1 = p.frame
        gap = min(bx0 - fx0, by0 - fy0, fx1 - bx1, fy1 - by1)
        if gap < 3.0:
            out.append((p, f"tekening op {gap:.1f} mm van de kader (marge minstens 3 mm)", [(bx0, by0, bx1, by1)]))
        free = (fx1 - fx0) * (fy1 - fy0) - (p.title_block[2] - p.title_block[0]) * (p.title_block[3] - p.title_block[1])
        fill = (bx1 - bx0) * (by1 - by0) / free
        if fill < 0.12 and not at_largest_scale(p, (bx0, by0, bx1, by1)):
            out.append((p, f"tekening vult {fill * 100:.0f} % van het blad (veel wit)", [(bx0, by0, bx1, by1)]))
    return out


def r_k06(doc, pages):
    out = []
    for p in pages:
        if p.kind not in ("assembly", "subassembly", "part") or p.frame is None:
            continue
        fx0, fy0, fx1, fy1 = p.frame
        tb = p.title_block
        for t in tables(p):
            x0, y0, x1, y1 = t
            right = abs(x1 - fx1) < 0.5
            left = abs(x0 - fx0) < 0.5
            top = abs(y0 - fy0) < 0.5
            on_tb = tb is not None and abs(y1 - tb[1]) < 2.5 and x1 > tb[0]
            if not ((right or left) and (top or on_tb)):
                out.append((p, f"tabel van {x1 - x0:.0f} mm breed staat niet in een hoek (links {x0 - fx0:.1f}, rechts {fx1 - x1:.1f}, boven {y0 - fy0:.1f} mm van de kader)", [t]))
    return out


def r_k07(doc, pages):
    out = []
    for p in pages:
        if p.frame is None:
            continue
        fx0, fy0, fx1, fy1 = p.frame
        for t in tables(p):
            x0, y0, x1, y1 = t
            dl, dr, dt = x0 - fx0, fx1 - x1, y0 - fy0
            if p.kind == "cover":
                if abs(dl - dr) > 1.0 and not (dl < 0.5 and dr < 0.5):
                    out.append((p, f"tabel niet gecentreerd: links {dl:.1f} mm, rechts {dr:.1f} mm", [t]))
                continue
            wide = (x1 - x0) > 0.6 * (fx1 - fx0)
            if not wide:
                continue
            flush = dl < 0.5 and dr < 0.5
            inset = abs(dl - dr) < 0.5 and dl < 15 and (dt > 15 or abs(dt - dl) < 0.5)
            if not (flush or inset):
                out.append((p, f"tabel sluit niet gelijk: links {dl:.1f} mm, rechts {dr:.1f} mm van de kader", [t]))
    return out


def r_k08(doc, pages):
    parts = [p for p in pages if p.kind == "part"]
    if len(parts) < 2:
        return []
    out = []
    for p in parts:
        kb = key_box(p)
        grey = [s for s in p.strokes if s.grey > 0.3 and in_box(((s.a[0] + s.b[0]) / 2, (s.a[1] + s.b[1]) / 2), kb)]
        black = [s for s in p.strokes if s.grey <= 0.3 and s.width < 0.45 and in_box(((s.a[0] + s.b[0]) / 2, (s.a[1] + s.b[1]) / 2), kb) and not p.in_title_block((s.a[0] + s.b[0]) / 2, (s.a[1] + s.b[1]) / 2, 0.5)]
        if len(grey) < 3:
            out.append((p, "geen sleutelbeeld van de samenstelling naast de titelhoek"))
        elif not black:
            out.append((p, "sleutelbeeld zonder dit stuk in het zwart"))
    return out


def is_chain(s):
    return len(s.dash) >= 4 and min(s.dash) < 0.6


def is_axis(s, strokes):
    """A thin line midway between the two nearest parallel outlines that
    run along it: the axis of a bar, tube or turned part."""
    if not (horizontal(s) or vertical(s)) or s.length() < 8 or s.width > 0.3:
        return False
    k = 1 if horizontal(s) else 0
    lo, hi = sorted((s.a[1 - k], s.b[1 - k]))
    at = s.a[k]
    above, below = [], []
    L = hi - lo
    for o in strokes:
        if o is s or o.dash or o.width < 0.3 or o.grey > 0.3:
            continue
        if not (horizontal(o) if k == 1 else vertical(o)):
            continue
        olo, ohi = sorted((o.a[1 - k], o.b[1 - k]))
        if min(hi, ohi) - max(lo, olo) < 0.8 * L or not 0.7 * L <= (ohi - olo) <= 1.15 * L:
            continue
        d = o.a[k] - at
        if d > 0.05:
            above.append(d)
        elif d < -0.05:
            below.append(-d)
    if not above or not below:
        return False
    u, v = min(above), min(below)
    return u >= 2.0 and abs(u - v) < 0.2


def centre_lines(p):
    """Lines that work as centre lines: through a circle's centre and past
    its rim on both sides, or along the axis of a bar or tube."""
    out = []
    kb = key_box(p)
    for s in p.strokes:
        if s.width > 0.3 or p.in_title_block(*s.a):
            continue
        # The key picture is a small isometric of the whole: its thin lines are outlines, not axes.
        if in_box(((s.a[0] + s.b[0]) / 2, (s.a[1] + s.b[1]) / 2), kb):
            continue
        hit = False
        for c in p.circles:
            cx, cy, r = c[0], c[1], c[2]
            if r < 0.8 or s.length() < 2 * r:
                continue
            if point_seg_dist((cx, cy), s.a, s.b) > 0.15:
                continue
            da, db = math.dist(s.a, (cx, cy)), math.dist(s.b, (cx, cy))
            if da > r + 0.5 and db > r + 0.5 and abs(da - db) < max(1.0, 0.25 * r):
                hit = True
                break
        if hit or is_axis(s, p.strokes):
            out.append(s)
    return out


def r_l01(doc, pages):
    out = []
    for p in pages:
        if p.kind != "part":
            continue
        bad = [s for s in centre_lines(p) if not is_chain(s)]
        if bad:
            kinds = "streeplijn" if all(s.dash for s in bad) else "doorlopende lijn"
            out.append((p, f"{len(bad)} hartlijnen als {kinds} in plaats van streep-punt", [(s.a, s.b) for s in bad]))
    return out


def clusters(strokes, gap=2.0):
    boxes = [list(s.box()) for s in strokes]
    merged = True
    while merged:
        merged = False
        out = []
        for b in boxes:
            for o in out:
                if b[0] <= o[2] + gap and o[0] <= b[2] + gap and b[1] <= o[3] + gap and o[1] <= b[3] + gap:
                    o[0], o[1], o[2], o[3] = min(o[0], b[0]), min(o[1], b[1]), max(o[2], b[2]), max(o[3], b[3])
                    merged = True
                    break
            else:
                out.append(list(b))
        boxes = out
    return boxes


def r_l02(doc, pages):
    out = []
    for p in pages:
        if p.kind != "part":
            continue
        tabs = tables(p)
        strokes = view_strokes(p, tabs)
        black = [s for s in strokes if s.grey <= 0.3 and s.width >= 0.45 and not s.dash]
        grey = [s for s in strokes if s.grey > 0.3 and not s.dash]
        if not grey:
            continue
        views = clusters(black)
        bad = 0
        marks = []
        for s in grey:
            m = ((s.a[0] + s.b[0]) / 2, (s.a[1] + s.b[1]) / 2)
            home = [v for v in views if in_box(m, v, 3.0)]
            if not home:
                continue
            v = home[0]
            on_edge = (vertical(s) and (abs(m[0] - v[0]) < 0.3 or abs(m[0] - v[2]) < 0.3)) or (
                horizontal(s) and (abs(m[1] - v[1]) < 0.3 or abs(m[1] - v[3]) < 0.3)
            )
            outside = not in_box(m, v, 0.3)
            if on_edge or outside:
                covered = any(point_seg_dist(m, b.a, b.b) < 0.1 for b in black)
                if not covered:
                    bad += 1
                    marks.append((s.a, s.b))
        if bad:
            out.append((p, f"{bad} grijze lijnen op de buitenrand van een aanzicht", marks))
    return out


DECIMAL_POINT = re.compile(r"(?<![\w.,-])\d+\.\d+(?![\w.])")
LONG_DECIMAL = re.compile(r"(?<![\w.,])\d+,\d{3,}(?!\d)")


def r_m01(doc, pages):
    out = []
    for p in pages:
        bad = []
        for s in p.spans:
            if DECIMAL_POINT.search(s.text) or LONG_DECIMAL.search(s.text):
                bad.append(s.text)
        if bad:
            out.append((p, f"maten met punt of te veel decimalen: {', '.join(bad[:5])}"))
    return out


TIMES = re.compile(r"\d×\s*[\d⌀ØR]|\d\s*×[\d⌀ØR]|\d\s?x\s?[\d⌀Ø]")


def r_m02(doc, pages):
    out = []
    for p in pages:
        bad = [s.text for s in p.spans if TIMES.search(s.text)]
        if bad:
            out.append((p, f"maalteken zonder spaties: {', '.join(bad[:5])}"))
    return out


CALLOUT = re.compile(r"⌀|Ø|^R\s?\d|×\s*R\s?\d")


def r_m03(doc, pages):
    out = []
    for p in pages:
        if p.kind != "part":
            continue
        boxes = [(s.x0, s.y0, s.x1, s.y1) for s in p.drawing_spans() if CALLOUT.search(s.text)]
        if not boxes:
            continue
        bad = []
        marks = []
        for s in p.strokes:
            if s.dash or s.width > 0.3 or s.grey > 0.3 or s.length() < 4 or horizontal(s, 0.2) or vertical(s, 0.2):
                continue
            if not any(in_box(s.a, b, 1.2) or in_box(s.b, b, 1.2) for b in boxes):
                continue
            ang = math.degrees(math.atan2(abs(s.b[1] - s.a[1]), abs(s.b[0] - s.a[0])))
            off = abs(ang - 15 * round(ang / 15))
            if off > 1.5:
                bad.append(f"{ang:.0f}°")
                marks.append((s.a, s.b))
        if bad:
            out.append((p, f"verwijslijnen niet op een veelvoud van 15°: {', '.join(bad[:6])}", marks))
    return out


def is_profile(p):
    """A profile or tube sheet: the title block names the length (`L =`),
    or, before that, a part with no sheet thickness."""
    if p.fields.get("material") and not p.fields.get("thickness") and p.fields.get("extents"):
        return True
    return " L = " in " " + p.fields.get("extents", "") + " " + p.fields.get("material", "") or any(
        re.search(r",\s*L\s*=\s*\d", s.text) for s in p.spans if p.in_title_block(s.cx, s.cy)
    )


def r_p01(doc, pages):
    out = []
    for p in pages:
        if p.kind != "part" or not is_profile(p):
            continue
        angles = [num(m.group(1)) for s in p.drawing_spans() for m in ANGLE.finditer(s.text)]
        missing = sorted({a for a in angles if 0.05 < a < 89.95 and not any(abs(b - (90 - a)) < 0.15 for b in angles)})
        if missing:
            out.append((p, "zaaghoek zonder complement tot 90°: " + ", ".join(f"{a:g}°".replace(".", ",") for a in missing)))
    return out


def r_p02(doc, pages):
    out = []
    for p in pages:
        if p.kind == "part" and is_profile(p) and any(s.text.startswith(BEND_WORDS) for s in p.drawing_spans()):
            out.append((p, "profielblad met plooitabel"))
    return out


def r_s01(doc, pages):
    out = []
    sig = defaultdict(list)
    for p in pages:
        if p.kind != "part":
            continue
        if any(s.text.startswith(MIRROR_WORDS) for s in p.spans):
            continue
        nums = Counter(s.text for s in p.drawing_spans() if NUMBER.match(s.text) or ANGLE.search(s.text) or "⌀" in s.text)
        if len(nums) < 2:
            continue
        key = (p.fields.get("material"), p.fields.get("thickness"), p.fields.get("extents"), tuple(sorted(nums.items())))
        sig[key].append(p)
    for group in sig.values():
        if len(group) > 1:
            for p in group[1:]:
                out.append((p, f"zelfde maten, materiaal en afmetingen als {group[0].label}: identiek (één blad, aantallen samen) of spiegelbeeld (dan de notitie 'Spiegelbeeld van {group[0].label.lower()}')"))
    return out


def r_s02(doc, pages):
    seen = {}
    out = []
    for p in pages:
        if p.kind != "subassembly":
            continue
        name = p.label.split("·", 1)[-1].strip()
        if name in seen:
            out.append((p, f"deelsamenstelling '{name}' staat ook op {seen[name].label}"))
        else:
            seen[name] = p
    return out


def balloons(p):
    kb = key_box(p)
    found = []
    for c in p.circles:
        cx, cy, r = c[0], c[1], c[2]
        if not (2.5 <= r <= 7.0) or in_box((cx, cy), kb) or p.in_title_block(cx, cy):
            continue
        if any(s.text.isdigit() and math.dist((s.cx, s.cy), (cx, cy)) < r * 0.7 for s in p.spans):
            found.append(c)
    return found


def r_s03(doc, pages):
    out = []
    single = sum(1 for p in pages if p.kind == "part") == 1
    for p in pages:
        if p.kind == "part":
            if any(s.text.startswith(BEND_WORDS) for s in p.drawing_spans()):
                continue
            b = balloons(p)
            if b:
                out.append((p, f"{len(b)} ballon(nen) op een tekening van één stuk"))
        elif p.kind == "assembly" and single:
            b = balloons(p)
            if b:
                out.append((p, "ballon op de samenstelling van een dossier met één stuk"))
    return out


def r_a01(doc, pages):
    out = []
    for p in pages:
        if p.kind != "assembly":
            continue
        f = p.fields
        bad = []
        if f.get("quantity") != "1":
            bad.append(f"aantal '{f.get('quantity', '')}' in plaats van 1")
        if not f.get("material"):
            bad.append("materiaal leeg")
        if f.get("thickness") not in ("-", "–"):
            bad.append(f"dikte '{f.get('thickness', '')}' in plaats van –")
        if not f.get("weight"):
            bad.append("gewicht leeg")
        if not re.search(r"\d\s×\s\d.*\s×\s\d", f.get("extents", "")):
            bad.append(f"afmetingen '{f.get('extents', '')}' niet als L × B × H")
        if bad:
            out.append((p, "; ".join(bad)))
    return out


def is_stair(pages):
    words = " ".join(s.text.lower() for p in pages if p.kind in ("assembly", "bom") for s in p.spans)
    return any(w in words for w in STAIR_WORDS[:2]) or "trapboom" in words or "stringer" in words


def r_t01(doc, pages):
    if not is_stair(pages):
        return []
    out = []
    for p in pages:
        if p.kind != "arrangement":
            continue
        text = " ".join(s.text for s in p.spans)
        low = text.lower()
        missing = []
        runs = re.findall(r"\d+ × \d+(?:,\d+)? \(=\d", text)
        if len(runs) < 2:
            missing.append("optrede- en aantredeketting (n × maat (=totaal))")
        if not ANGLE.search(text):
            missing.append("hellingshoek")
        if not any(w in low for w in ("staplengte", "step length", "2 × ")):
            missing.append("staplengte 2 × optrede + aantrede")
        small = sorted({int(s.text) for s in p.drawing_spans() if s.text.isdigit() and 0 < int(s.text) < 60})
        if not (len(small) >= 3 and small[:3] == [1, 2, 3]):
            missing.append("genummerde treden")
        if not any(w in low for w in ("verdiepingshoogte", "floor-to-floor", "hauteur d'étage")):
            missing.append("verdiepingshoogte")
        if len(runs) < 3 and not any(w in low for w in ("spijl", "baluster", "balustre")):
            missing.append("spijlafstand")
        if missing:
            out.append((p, "trapmaten ontbreken: " + ", ".join(missing)))
    return out


BOUGHT = re.compile(r"^(\S*(rooster|grating|caillebotis)|(glas(ruit|plaat|paneel)?|glass|verre|beton\w*|concrete|béton)\b)", re.I)
BRANDS = re.compile(r"\b(locinox|staco|d\+d|dorma|hettich|blum|fapim|sapa)\b", re.I)


def is_bought(name):
    """A name that says the part is bought: a grating, or a supplier's brand."""
    return bool(BOUGHT.search(name) or BRANDS.search(name))
BOUGHT_MARK = re.compile(r"aankoop|bought|achat|koopdeel", re.I)
KG_HEAD = ("kg",)


def table_rows(p):
    """Rows of a parts list or laser list: a position number under the
    `Pos` heading, then the rest of the row by x. Returns dicts with pos,
    text, the spans and the kg cell (or None). Total rows are left out."""
    heads = [s for s in p.spans if s.text.strip() in ("Pos", "Pos.", "Item", "Rep.") and not p.in_title_block(s.cx, s.cy)]
    rows = []
    for head in heads:
        kg = [s for s in p.spans if s.text.strip() in KG_HEAD and abs(s.y0 - head.y0) < 8 and s.x0 > head.x1]
        kg_x1 = max((s.x1 for s in kg), default=None)
        cells = sorted(
            (s for s in p.spans if s.y0 > head.y1 and not p.in_title_block(s.cx, s.cy) and s.x0 >= head.x0 - 3 and (kg_x1 is None or s.x0 <= kg_x1 + 3)),
            key=lambda s: s.cy,
        )
        lines = []
        for s in cells:
            if lines and s.cy - lines[-1][0].cy < 1.5:
                lines[-1].append(s)
            else:
                lines.append([s])
        for ss in lines:
            ss.sort(key=lambda s: s.x0)
            first = ss[0]
            if not (first.text.strip().isdigit() and abs(first.x0 - head.x0) < 4):
                continue
            text = " ".join(t.text.strip() for t in ss[1:] if t.text.strip())
            if re.search(r"\b(Totaal|Total)\b", text):
                continue
            cell = None
            if kg_x1 is not None:
                cell = next((t for t in ss if abs(t.x1 - kg_x1) < 1.5 and (NUMBER.match(t.text.strip()) or re.fullmatch(r"<\s*0,01", t.text.strip()))), None)
            rows.append({"pos": int(first.text), "text": text, "spans": ss, "kg": cell, "box": (first.x0, first.y0, ss[-1].x1, first.y1)})
    return rows


def row_name(text):
    """The Benaming of a row: the text after the quantity."""
    m = re.match(r"^\d+\s+(.*)$", text)
    return m.group(1) if m else text


def r_s04(doc, pages):
    out = []
    bought = {}
    for p in pages:
        if p.kind not in ("bom", "assembly"):
            continue
        for r in table_rows(p):
            name = row_name(r["text"])
            if is_bought(name):
                bought[r["pos"]] = name
                if not BOUGHT_MARK.search(r["text"]):
                    out.append((p, f"pos {r['pos']} '{name[:40]}' is een aankoopdeel maar staat er niet als aankoopdeel", [r["box"]]))
    for p in pages:
        if p.kind == "laser":
            for r in table_rows(p):
                name = row_name(r["text"])
                if is_bought(name):
                    out.append((p, f"aankoopdeel in de laserlijst: pos {r['pos']} '{name[:40]}'", [r["box"]]))
        elif p.kind == "part":
            m = re.search(r"(\d+)", p.label)
            if m and int(m.group(1)) in bought:
                out.append((p, f"stuktekening van een aankoopdeel ('{bought[int(m.group(1))][:40]}')"))
    return out


def r_s05(doc, pages):
    out = []
    for p in pages:
        if p.kind in ("bom", "assembly"):
            if p.kind == "assembly" and not any(s.text.strip() in KG_HEAD for s in p.spans):
                continue
            miss = [r for r in table_rows(p) if r["kg"] is None and not is_bought(row_name(r["text"]))]
            if miss:
                out.append((p, "positie(s) zonder gewicht: " + ", ".join(str(r["pos"]) for r in miss[:12]) + (" …" if len(miss) > 12 else ""), [r["box"] for r in miss]))
        if p.kind in ("cover", "assembly"):
            w = p.fields.get("weight", "")
            if not re.search(r"\d", w):
                out.append((p, f"geen totaalgewicht in de titelhoek ('{w}')"))
        if p.kind == "cover":
            bare = [s.text for s in p.drawing_spans() if re.match(r"^\d+ (stuks|pieces|pièces)$", s.text.strip())]
            if bare:
                out.append((p, "materiaalgroep zonder gewicht op het voorblad: " + ", ".join(bare[:4])))
    return out


def seg_hits_box(a, b, box):
    """Liang-Barsky: does the segment a-b pass through the box."""
    x0, y0, x1, y1 = box
    dx, dy = b[0] - a[0], b[1] - a[1]
    t0, t1 = 0.0, 1.0
    for pv, qv in ((-dx, a[0] - x0), (dx, x1 - a[0]), (-dy, a[1] - y0), (dy, y1 - a[1])):
        if abs(pv) < 1e-12:
            if qv < 0:
                return False
            continue
        t = qv / pv
        if pv < 0:
            t0 = max(t0, t)
        else:
            t1 = min(t1, t)
        if t0 > t1:
            return False
    return True


DIM_TEXT = re.compile(r"\d")


def r_m09(doc, pages):
    out = []
    for p in pages:
        if p.kind not in ("part", "assembly", "subassembly", "arrangement") or p.title_block is None:
            continue
        tabs = tables(p)
        kb = key_box(p)
        texts = []
        for s in p.drawing_spans():
            t = s.text.strip()
            if not DIM_TEXT.search(t) or s.slanted or in_box((s.cx, s.cy), kb) or any(in_box((s.cx, s.cy), b, 0.5) for b in tabs):
                continue
            if any(math.dist((s.cx, s.cy), c[:2]) < c[2] for c in p.circles if 2.5 <= c[2] <= 7.0):
                continue
            w, h = s.x1 - s.x0, s.y1 - s.y0
            # Glyph core: the span box less its leading and side bearing.
            if s.upright:
                core = (s.x0 + 0.25, s.y0 + h * 0.3, s.x1 - 0.25, s.y1 - h * 0.3)
            else:
                core = (s.x0 + w * 0.3, s.y0 + 0.25, s.x1 - w * 0.3, s.y1 - 0.25)
            masked = any(b[0] <= core[0] and b[1] <= core[1] and b[2] >= core[2] and b[3] >= core[3] for b in p.white)
            if core[2] > core[0] and core[3] > core[1] and not masked:
                texts.append((s, core))
        touch, cross, marks = [], [], []
        for i, (s, c) in enumerate(texts):
            for t, d in texts[i + 1 :]:
                if c[0] < d[2] and d[0] < c[2] and c[1] < d[3] and d[1] < c[3]:
                    touch.append(f"'{s.text.strip()}' en '{t.text.strip()}'")
                    marks.append((min(c[0], d[0]), min(c[1], d[1]), max(c[2], d[2]), max(c[3], d[3])))
        for s in view_strokes(p, tabs):
            if s.grey > 0.7 or s.length() < 1.0:
                continue
            for t, c in texts:
                if seg_hits_box(s.a, s.b, c):
                    cross.append(f"'{t.text.strip()}'")
                    marks.append(c)
                    break
        if touch:
            out.append((p, "maatteksten raken elkaar: " + ", ".join(sorted(set(touch))[:5]), marks))
        if cross:
            out.append((p, "lijn door maattekst: " + ", ".join(sorted(set(cross))[:6]), marks))
    return out


NON_METAL = re.compile(r"\b(glas|glass|verre|hout|wood|timber|bois|mdf|hpl|beton|concrete|béton|rubber|epdm|pe|pvc|multiplex|plywood)\b", re.I)
BENT_ROUTE = re.compile(r"plooi|geplooid|bent|bend|pli", re.I)
BOUGHT_ROUTE = re.compile(r"aankoop|bought|achat", re.I)


def cover_routes(pages):
    """Position number -> (name, route) from the cover's contents table."""
    out = {}
    for p in pages:
        if p.kind != "cover":
            continue
        for s in p.spans:
            m = re.match(r"^Pos (\d+) · (.*)$", s.text)
            if not m:
                continue
            right = [t for t in p.spans if abs(t.cy - s.cy) < 1.2 and t.x0 > s.x1 + 5 and not t.text.isdigit()]
            route = " ".join(t.text for t in sorted(right, key=lambda t: t.x0))
            out[int(m.group(1))] = (m.group(2), route, p)
    return out


def r_s08(doc, pages):
    out = []
    routes = cover_routes(pages)
    sheets = {}
    for p in pages:
        m = re.match(r"^Pos (\d+)", p.label)
        if p.kind == "part" and m:
            sheets[int(m.group(1))] = p
    for pos, (name, route, cover) in sorted(routes.items()):
        sheet = sheets.get(pos)
        if not route.strip():
            out.append((cover, f"pos {pos} '{name[:40]}' zonder route"))
        elif is_bought(name) and not BOUGHT_ROUTE.search(route):
            out.append((cover, f"pos {pos} '{name[:40]}' is een aankoopdeel maar de route zegt '{route}'"))
        elif sheet is not None and BENT_ROUTE.search(route) and not any(t.text.startswith(BEND_WORDS) for t in sheet.drawing_spans()):
            what = "een profiel" if is_profile(sheet) else "een stuk zonder plooitabel"
            out.append((cover, f"pos {pos} '{name[:40]}' staat als '{route}' maar is {what}"))
    return out


def r_s09(doc, pages):
    out = []
    for p in pages:
        if p.kind != "laser":
            continue
        heads = [s.text for s in p.spans if "·" in s.text and NON_METAL.search(s.text)]
        bad = heads
        if bad:
            out.append((p, "niet-metaal in de laserlijst: " + ", ".join(bad[:6])))
    return out


def r_a05(doc, pages):
    out = []
    whole = next((p for p in pages if p.kind == "assembly"), None)
    if whole is None:
        return out
    for p in pages:
        if p.kind != "subassembly":
            continue
        same = [k for k in ("weight", "extents") if p.fields.get(k) and p.fields.get(k) == whole.fields.get(k)]
        # A sub-assembly can span the whole (a carport frame set by its foot plates): the same
        # extents count only when the weight is the whole's too or missing.
        if same == ["extents"] and re.search(r"\d", p.fields.get("weight", "")):
            same = []
        if same:
            names = {"weight": "gewicht", "extents": "afmetingen"}
            out.append((p, "titelhoek geeft " + " en ".join(f"{names[k]} van het geheel ({p.fields[k]})" for k in same) + " in plaats van die van de deelsamenstelling"))
    return out


EXECUTION = (
    ("uitvoeringsklasse EN 1090-2", re.compile(r"1090|EXC\s?\d", re.I)),
    ("lasklasse ISO 5817", re.compile(r"5817")),
    ("standaard keelnaad", re.compile(r"\ba\s?=\s?\d|a\s?min|keelnaad|throat|gorge", re.I)),
    ("afwerking en kleur", re.compile(r"afwerking|finish|finition|RAL\s?\d|verzinkt|galvani|galva|poedercoat|lak\b", re.I)),
    ("te behandelen oppervlakte", re.compile(r"\d\s?m²|\d\s?m2\b")),
)


def r_a07(doc, pages):
    out = []
    for p in pages:
        if p.kind != "assembly":
            continue
        text = " ".join(s.text for s in p.spans)
        missing = [name for name, pat in EXECUTION if not pat.search(text)]
        if not re.search(r"\d", p.fields.get("weight", "")):
            missing.append("totaalgewicht")
        if missing:
            out.append((p, "titelhoek of notities van de samenstelling missen: " + ", ".join(missing)))
    return out


RULES = {
    "K01": r_k01,
    "K02": r_k02,
    "K03": r_k03,
    "K05": r_k05,
    "K06": r_k06,
    "K07": r_k07,
    "K08": r_k08,
    "L01": r_l01,
    "L02": r_l02,
    "M01": r_m01,
    "M02": r_m02,
    "M03": r_m03,
    "M09": r_m09,
    "P01": r_p01,
    "P02": r_p02,
    "S01": r_s01,
    "S02": r_s02,
    "S03": r_s03,
    "S04": r_s04,
    "S05": r_s05,
    "S08": r_s08,
    "S09": r_s09,
    "A01": r_a01,
    "A05": r_a05,
    "A07": r_a07,
    "T01": r_t01,
}


def judge(path, only=None):
    doc = pymupdf.open(path)
    pages = [Page(doc[i], i) for i in range(len(doc))]
    findings = []
    for rid, fn in RULES.items():
        if only and rid not in only:
            continue
        for hit in fn(doc, pages):
            page, what = hit[0], hit[1]
            f = {"rule": rid, "page": page.index + 1, "label": page.label, "what": what}
            if len(hit) > 2:
                f["marks"] = [[round(v, 2) for v in (m[0] + m[1] if isinstance(m[0], tuple) else m)] for m in hit[2]]
            findings.append(f)
    return findings


def draw_marks(path, findings, out_dir, dpi=110):
    """Every page with a finding as a PNG, the measured places circled in
    red and the findings written in the margin: for a person or the
    visual reviewer to see what the judge saw."""
    os.makedirs(out_dir, exist_ok=True)
    doc = pymupdf.open(path)
    name = os.path.splitext(os.path.basename(path))[0]
    by_page = defaultdict(list)
    for f in findings:
        by_page[f["page"]].append(f)
    written = []
    for no, fs in sorted(by_page.items()):
        page = doc[no - 1]
        red = (0.85, 0.0, 0.0)
        for f in fs:
            for m in f.get("marks", []):
                if len(m) == 4 and (abs(m[0] - m[2]) < 1e-6 or abs(m[1] - m[3]) < 1e-6 or True):
                    a = pymupdf.Point(m[0] / PT, m[1] / PT)
                    b = pymupdf.Point(m[2] / PT, m[3] / PT)
                    if f["rule"] in ("K05", "K06", "K07", "S04", "S05", "M09"):
                        page.draw_rect(pymupdf.Rect(a, b), color=red, width=1.5)
                    else:
                        page.draw_line(a, b, color=red, width=2.5)
        y = 14
        for f in fs:
            page.insert_text(pymupdf.Point(62, y), f"{f['rule']}: {f['what']}"[:150], fontsize=7, color=red)
            y += 9
        file = os.path.join(out_dir, f"{name}-{no:03d}.png")
        page.get_pixmap(dpi=dpi).save(file)
        written.append(file)
    return written


def load_rules():
    with open(os.path.join(HERE, "rules", "rules.json"), encoding="utf-8") as f:
        return {r["id"]: r for r in json.load(f)["rules"]}


def counts(name, findings):
    c = Counter()
    for f in findings:
        c[f"{name} {f['rule']} {f['label']}"] += 1
    return c


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("pdfs", nargs="+")
    ap.add_argument("--baseline")
    ap.add_argument("--write-baseline")
    ap.add_argument("--json")
    ap.add_argument("--rules")
    ap.add_argument("--marks", help="write every page with a finding as a PNG with the findings marked in red")
    a = ap.parse_args()
    rules = load_rules()
    missing = [r for r in RULES if r not in rules or rules[r]["check"] != "auto"]
    if missing:
        print(f"rules.json does not mark these as auto: {missing}", file=sys.stderr)
        return 99
    only = set(a.rules.split(",")) if a.rules else None
    base = {}
    if a.baseline and os.path.exists(a.baseline):
        with open(a.baseline, encoding="utf-8") as f:
            base = json.load(f)["open"]
    total = Counter()
    every = {}
    failed = 0
    per_rule = Counter()
    for path in a.pdfs:
        name = os.path.splitext(os.path.basename(path))[0]
        findings = judge(path, only)
        every[name] = findings
        if a.marks:
            draw_marks(path, findings, a.marks)
        c = counts(name, findings)
        total.update(c)
        new = {k: v - base.get(k, 0) for k, v in c.items() if v > base.get(k, 0)}
        for f in findings:
            per_rule[f["rule"]] += 1
        print(json.dumps({"file": name, "findings": len(findings), "new": sum(new.values())}, ensure_ascii=False))
        for f in findings:
            key = f"{name} {f['rule']} {f['label']}"
            mark = "NEW " if key in new else "    "
            print(f"  {mark}{f['rule']} {f['label']}: {f['what']}")
        if (new if a.baseline else findings):
            failed += 1
    print()
    print("Per regel:")
    for rid in RULES:
        if only and rid not in only:
            continue
        n = per_rule.get(rid, 0)
        print(f"  {rid} {'OK ' if n == 0 else 'FOUT'} {n:4d}  {rules[rid]['rule'][:90]}")
    fixed = sorted(k for k in base if total.get(k, 0) < base[k])
    if fixed and a.baseline:
        print()
        print(f"{len(fixed)} punten uit de baseline zijn opgelost; schrijf de baseline opnieuw (--write-baseline).")
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(every, f, ensure_ascii=False, indent=1)
    if a.write_baseline:
        with open(a.write_baseline, "w", encoding="utf-8") as f:
            json.dump({"about": "Findings of judge_rules.py still open, per file, rule and page. CI fails only on more than these.", "open": dict(sorted(total.items()))}, f, ensure_ascii=False, indent=1)
            f.write("\n")
        return 0
    return failed


if __name__ == "__main__":
    sys.exit(main())
