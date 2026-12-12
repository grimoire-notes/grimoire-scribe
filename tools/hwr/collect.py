"""Turn a notebook written on the handwriting sheets into labeled ink (issue #404).

    collect.py --notebook FOLDER --writer NAME --out FILE.jsonl

FOLDER is a notebook's own folder as the device keeps it (notebook.ini and its p<id>.qpg files),
copied to this computer: the notebook the PDF of prompts.py became. Each row of each sheet becomes
one line of JSON: the text the row asked for and the strokes written in it, in the order they were
written. The output holds a person's handwriting: keep it outside the repository.

    {"writer": "...", "sheet": 0, "row": 3, "kind": "sentence", "text": "...", "page": [w, h],
     "strokes": [[[x, y, pressure, t_ms], ...], ...], "flags": ["erased"]}

Flags: "erased" when an erase stroke crosses the row (ink may show that is no longer on the page),
"empty" when nothing was written.
"""

import argparse
import json
import os

import pages
import prompts


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--notebook", required=True)
    ap.add_argument("--writer", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    rows = prompts.rows()
    files = pages.notebook_pages(a.notebook)
    written = 0
    with open(a.out, "w") as out:
        for sheet, path in enumerate(files):
            if sheet * prompts.ROWS >= len(rows) or not os.path.exists(path):
                continue
            w, h, strokes = pages.read_page(path)
            ink = [[] for _ in range(prompts.ROWS)]
            erased = set()
            for tool, ext, pts in strokes:
                if len(pts) == 0 or pts[:, 0].max() < -1000:
                    continue
                lo = prompts.row_at(pts[:, 1].min() / h)
                hi = prompts.row_at(pts[:, 1].max() / h)
                if tool == pages.ERASER:
                    erased.update(r for r in range(prompts.ROWS) if (lo or 0) <= r <= (hi if hi is not None else -1))
                    continue
                if not pages.is_writing(tool, ext):
                    continue
                r = prompts.row_at(pts[:, 1].mean() / h)
                if r is not None:
                    ink[r].append(pts.round(2).tolist())
            for r in range(prompts.ROWS):
                _, _, kind, text = rows[sheet * prompts.ROWS + r]
                flags = (["erased"] if r in erased else []) + ([] if ink[r] else ["empty"])
                out.write(json.dumps({"writer": a.writer, "sheet": sheet, "row": r, "kind": kind, "text": text,
                                      "page": [w, h], "strokes": ink[r], "flags": flags}) + "\n")
                written += bool(ink[r])
    print("%d rows with ink, of %d asked for" % (written, len(rows)))


if __name__ == "__main__":
    main()
