# A dossier round that checks itself

Dennis reviews the drawing dossier by eye. Many remarks came back more
than once, so every remark is now a numbered rule
([`regelboek.md`](regelboek.md), source [`rules.json`](rules.json)) and a
round reaches Dennis only when it already passes them. The agent working
on the dossier runs this loop itself, until it is green or stuck.

## The loop

1. **Change** the drawing code in `src/drawing/` for the round's remarks.
2. **Draw the fixtures and judge them.**

   ```bash
   cargo build --release --example view2pdf --example view2dxf
   # draw every fixture as CI does (.github/workflows/ci.yml, "Draw and judge every dossier")
   python -I judge/judge_pdf.py --dxf out/dxf --views fixtures out/pdf/*.pdf
   python -I judge/judge_rules.py --baseline judge/rules/baseline.json --marks out/marks out/pdf/*.pdf
   ```

   `judge_pdf.py` checks the dossier is true to the part. `judge_rules.py`
   checks it is drawn the way Dennis wants: every finding names its rule
   and page, and `--marks` writes the flagged pages as PNG with the place
   circled in red. A finding marked `NEW` is a step back: fix it. When a
   rule starts to hold, the judge says the baseline can shrink: run it
   with `--write-baseline judge/rules/baseline.json` and commit the file.
   The baseline never grows without a reason written in the pull request.

3. **Draw the real products** through CPQ with the new build: at least
   the products the round is about, and always the staircase, the
   interior stair, the frame cabinet and the roller conveyor (they have
   every kind of sheet). The Playwright script in project files
   `drawing-dossier/tools/dossier-per-product.cjs` does it as a customer
   would. Judge them with `judge_rules.py` without a baseline: what it
   finds there is what Dennis would find.
4. **Visual review.** `python -I judge/review_sheets.py prepare --out
   out/review <the CPQ pdfs>`, then hand `out/review` to a second agent
   with [`visual-review.md`](visual-review.md) as its brief. It must not
   be the agent that wrote the change: it judges the sheets, not the
   code. `python -I judge/review_sheets.py check out/review` exits 0 when
   nothing is `fout`.
5. **Fix and repeat** from step 1 until steps 2 to 4 are green. Stop after
   five turns without progress on the same finding and tell Dennis what
   is stuck and why (often a fact the view does not carry yet, such as
   the storey height or a profile's weight: that is CPQ work).
6. **Hand the round to Dennis**: the PDFs, one line per rule that changed,
   and the findings still open with their rule number (a rule in the
   baseline is not done, say so). Never call a round done with a `fout`
   still open.

## A new remark from Dennis

Every remark becomes a rule before it is built, so it cannot come back:

1. Add it to `rules.json` with the next number in its group, the date and
   `check: "visual"`, and to the table in `regelboek.md`, in his words.
2. If it can be measured in the PDF (a line type, a position, a text in
   the title block, a count), add a check to `judge_rules.py`, mark the
   rule `auto`, and run it on the last round's PDFs: it must find what
   Dennis found. Keep the check strict enough to catch the fault and
   loose enough to pass a good sheet; run it on every fixture and look
   at the `--marks` pictures before trusting it.
3. Build the fix, run the loop.

A remark that undoes an older rule replaces it: change the rule's text
and date, do not keep both.
