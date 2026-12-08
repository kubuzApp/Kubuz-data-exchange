"""Prepare and check the visual review of drawing dossiers.

    python -I judge/review_sheets.py prepare --out review/ dossier.pdf [more.pdf ...]
    python -I judge/review_sheets.py check review/

`prepare` renders the sheets a reviewer has to look at as PNG files and
writes `review/review.md`: per sheet its file, its kind, the rules a
person has to judge on it (every rule of `rules/rules.json` that applies
to that kind of sheet, the measured ones too, since the reviewer sees
what a measurement misses) and what `judge_rules.py` already found there.
Part sheets with the same name are shown once unless the judge flagged
one of them, so a 66-sheet staircase gives about 30 pictures.

The reviewer, an agent briefed with `rules/visual-review.md`, writes its
verdict to `review/review.json`. `check` reads it back: every prepared
sheet judged, every finding naming a rule that exists, and exits with the
number of findings marked `fout` (0 = the round may go to Dennis).
"""

import argparse
import json
import os
import sys
from collections import defaultdict

import pymupdf

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import judge_rules  # noqa: E402

APPLIES = {
    "cover": {"K01", "K07", "M02", "S05", "S08"},
    "assembly": {"K01", "K02", "K04", "K05", "K06", "K07", "S03", "S05", "A01", "A02", "A04", "A07", "L04"},
    "subassembly": {"K01", "K02", "K05", "K06", "K07", "S02", "A05"},
    "arrangement": {"K01", "K02", "K05", "A03", "A04", "L04", "M01", "M02", "M09", "M11", "A06", "T01", "T02", "T03"},
    "bom": {"K01", "K07", "M02", "S04", "S05", "S06"},
    "laser": {"K01", "K07", "M01", "S04", "S09"},
    "bend": {"K01", "K07", "M01"},
    "saw": {"K01", "K07", "M01", "P01"},
    "part": {"K01", "K02", "K03", "K04", "K05", "K06", "K08", "L01", "L02", "L03", "M01", "M02", "M03", "M04", "M05", "M06", "M07", "M08", "M09", "M10", "M11", "P01", "P02", "P03", "P04", "S01", "S03", "S06", "S07", "S10"},
}


def prepare(a):
    rules = judge_rules.load_rules()
    os.makedirs(a.out, exist_ok=True)
    lines = [
        "# Visual review",
        "",
        "Judge every sheet below as the workshop chief would, against the rules listed for it",
        "(`judge/rules/regelboek.md` has them in full). Brief: `judge/rules/visual-review.md`.",
        "Write the verdict to `review.json` in this folder.",
        "",
    ]
    sheets = []
    for path in a.pdfs:
        name = os.path.splitext(os.path.basename(path))[0]
        doc = pymupdf.open(path)
        pages = [judge_rules.Page(doc[i], i) for i in range(len(doc))]
        findings = defaultdict(list)
        for f in judge_rules.judge(path):
            findings[f["page"]].append(f)
        seen = set()
        lines += [f"## {name}", ""]
        for p in pages:
            if p.kind == "other":
                continue
            if p.kind in ("bom", "laser", "bend", "saw") and any(q.kind == p.kind and q.index < p.index for q in pages):
                continue
            if p.kind == "part" and not a.all_parts:
                title = max((s for s in p.spans if p.in_title_block(s.cx, s.cy)), key=lambda s: s.h, default=None)
                key = title.text if title else ""
                flagged = any(f["rule"] != "K03" for f in findings.get(p.index + 1, []))
                if key in seen and not flagged:
                    continue
                seen.add(key)
            file = f"{name}-{p.index + 1:03d}.png"
            doc[p.index].get_pixmap(dpi=a.dpi).save(os.path.join(a.out, file))
            ids = sorted(APPLIES.get(p.kind, set()))
            sheets.append({"file": file, "dossier": name, "page": p.index + 1, "label": p.label, "kind": p.kind, "rules": ids})
            lines.append(f"### {file} · {p.label} ({p.kind})")
            lines.append("")
            lines.append("Rules: " + ", ".join(ids))
            for f in findings.get(p.index + 1, []):
                lines.append(f"- judge: {f['rule']} {f['what']}")
            lines.append("")
    lines += ["## The rules", ""]
    for rid, r in rules.items():
        lines.append(f"- **{rid}** ({r['check']}): {r['rule']}")
    with open(os.path.join(a.out, "review.md"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    with open(os.path.join(a.out, "sheets.json"), "w", encoding="utf-8") as f:
        json.dump(sheets, f, ensure_ascii=False, indent=1)
    print(f"{len(sheets)} sheets in {a.out}")
    return 0


def check(a):
    rules = judge_rules.load_rules()
    with open(os.path.join(a.dir, "sheets.json"), encoding="utf-8") as f:
        sheets = {s["file"]: s for s in json.load(f)}
    path = os.path.join(a.dir, "review.json")
    if not os.path.exists(path):
        print("review.json is missing: the review has not been done")
        return 99
    with open(path, encoding="utf-8") as f:
        review = json.load(f)
    problems = []
    judged = {s["file"] for s in review.get("sheets", [])}
    for file in sheets:
        if file not in judged:
            problems.append(f"{file}: not judged")
    fails = 0
    for s in review.get("sheets", []):
        for f in s.get("findings", []):
            if f.get("rule") not in rules and f.get("rule") != "X00":
                problems.append(f"{s.get('file')}: unknown rule {f.get('rule')}")
            if f.get("verdict") == "fout":
                fails += 1
                print(f"FOUT {s.get('file')} {f.get('rule')}: {f.get('what')}")
    for new in review.get("new_rules", []):
        print(f"VOORSTEL nieuwe regel: {new}")
    for p in problems:
        print(p)
    print(f"{len(judged)} sheets judged, {fails} findings fout")
    return fails + len(problems)


def main():
    ap = argparse.ArgumentParser()
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("prepare")
    p.add_argument("--out", required=True)
    p.add_argument("--dpi", type=int, default=100)
    p.add_argument("--all-parts", action="store_true")
    p.add_argument("pdfs", nargs="+")
    c = sub.add_parser("check")
    c.add_argument("dir")
    a = ap.parse_args()
    return prepare(a) if a.cmd == "prepare" else check(a)


if __name__ == "__main__":
    sys.exit(main())
