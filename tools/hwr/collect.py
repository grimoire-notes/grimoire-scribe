"""Turn a notebook written on the handwriting sheets into labeled ink (issue #404).

    collect.py --notebook FOLDER --writer NAME --out FILE.jsonl [--set N]

FOLDER is a notebook's own folder as the device keeps it (notebook.ini and its p<id>.qpg files),
copied to this computer: the notebook the PDF of prompts.py became. --set names the set of lines
that PDF was made from (prompts.py --set; 1 by default). Each row of each sheet becomes one line of
JSON: the text the row asked for and the strokes written in it, in the order they were written.
The output holds a person's handwriting: keep it outside the repository.

    {"writer": "...", "sheet": 0, "row": 3, "kind": "sentence", "text": "...", "page": [w, h],
     "strokes": [[[x, y, pressure, t_ms], ...], ...], "flags": ["erased"]}

A row of a set above 1 also has "set": N, after "writer"; a row of set 1 is written as it always
was. Flags: "erased" when an erase stroke crosses the row (ink may show that is no longer on the
page), "empty" when nothing was written.

A notebook made from a PDF names that file's SHA-256 in its source.ini (docs/FORMAT.md, the file
record). When it is the PDF prompts.py makes for another set, the notebook is refused: its rows
would be labeled with the wrong lines.
"""

import argparse
import hashlib
import json
import os
import sys

import pages
import prompts


def made_from(folder):
    """The SHA-256 of the PDF the notebook was made from, as its source.ini records it, or None."""
    path = os.path.join(folder, "source.ini")
    if not os.path.exists(path):
        return None
    with open(path, encoding="utf-8", errors="replace") as lines:
        for line in lines:
            f = line.strip().split(":")
            if len(f) == 4 and f[0] == "file=sha256" and len(f[1]) == 64:
                return f[1]
    return None


def check_set(folder, wanted):
    """Refuses a notebook made from another set's PDF; warns about one made from no set's."""
    digest = made_from(folder)
    if digest is None:
        return
    sets = {hashlib.sha256(prompts.pdf_bytes(s)).hexdigest(): s for s in prompts.SETS}
    if digest not in sets:
        print("warning: %s was made from a PDF prompts.py does not make; its rows are labeled as set %d"
              % (folder, wanted), file=sys.stderr)
    elif sets[digest] != wanted:
        raise SystemExit("%s was made from the sheets of set %d: give --set %d" % (folder, sets[digest], sets[digest]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--notebook", required=True)
    ap.add_argument("--writer", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--set", type=int, default=1, choices=sorted(prompts.SETS),
                    help="the set of lines the notebook's PDF was made from (prompts.py --set)")
    a = ap.parse_args()
    check_set(a.notebook, a.set)
    rows = prompts.rows(a.set)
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
                u = {"writer": a.writer}
                if a.set != 1:
                    u["set"] = a.set
                u.update({"sheet": sheet, "row": r, "kind": kind, "text": text, "page": [w, h], "strokes": ink[r],
                          "flags": flags})
                out.write(json.dumps(u) + "\n")
                written += bool(ink[r])
    print("%d rows with ink, of %d asked for (set %d)" % (written, len(rows), a.set))


if __name__ == "__main__":
    main()
