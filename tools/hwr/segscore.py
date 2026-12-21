"""Scores the line finder (pagereader.segment) against whole pages whose written lines carry boxes.

    segscore.py TRUTH.jsonl --roots DIR[:DIR...] [key=value ...] [--show]

TRUTH holds a page a line, as notescore.py's (id, notebook, page, lines) with "boxes": for each written line, in the
same order, [x0, y0, x1, y1] around its ink in the page's own coordinates (pagereader.ink_of's), roughly. A word added
above or below a line is a line of its own with its own box. key=value pairs are segment()'s constants (rule=0: the
finder before 2026-12-18). The owner's development set, d01 (12 pages, 191 lines, 2026-12-18), is private:
DATA/real/d01-truth.jsonl; the line finder is tuned on it, never on notescore's test (n01).

Each stroke belongs to the written line whose box (grown by a quarter of the page's letter height) holds its middle
across and its median height, the one whose middle height is nearest when several do; a stroke no box holds is not
text. Each found line belongs to the written line holding most of its ink (points). Counted over the pages:
  exact     written lines that one found line holds at least WHOLE of, and that found line is not merged
  split     written lines more than one found line belongs to (the extra ones: fragments)
  merged    found lines another written line holds at least SECOND of
  lost      written lines no found line belongs to
  textless  found lines holding no written line's ink (a drawing read as writing)"""
import json
import os
import sys

import numpy as np

import pagereader as PR
import pages

SECOND = 0.25
WHOLE = 0.85
KEYS = ("written", "found", "exact", "split", "frags", "merged", "lost", "textless")


def owner(stroke, boxes, grow):
    """The written line a stroke belongs to (an index into boxes), or None."""
    xm, ym = float(np.median(stroke[:, 0])), float(np.median(stroke[:, 1]))
    best, bn = None, None
    for n, (x0, y0, x1, y1) in enumerate(boxes):
        if not (x0 - grow <= xm <= x1 + grow and y0 - grow <= ym <= y1 + grow):
            continue
        d = abs(ym - (y0 + y1) / 2)
        if best is None or d < best:
            best, bn = d, n
    return bn


def score(ink, boxes, found):
    """The counts (KEYS) for a page's strokes, its written lines' boxes and the lines found (lists of stroke indices)."""
    H = PR.scale_of(ink)
    own = [owner(s, boxes, 0.25 * H) for s in ink]
    M = np.zeros((len(found), len(boxes)))
    for f, L in enumerate(found):
        for j in L:
            if own[j] is not None:
                M[f, own[j]] += len(ink[j])
    dom, merged = [], []
    for f in range(len(found)):
        row = M[f]
        order = np.argsort(-row)
        dom.append(int(order[0]) if row.sum() > 0 else None)
        merged.append(row.sum() > 0 and len(order) > 1 and row[order[1]] >= SECOND * row.sum())
    per = [[f for f in range(len(found)) if dom[f] == w] for w in range(len(boxes))]
    whole = M.sum(axis=0)
    return dict(written=len(boxes), found=len(found),
                exact=sum(1 for w, fs in enumerate(per)
                          if len(fs) == 1 and not merged[fs[0]] and whole[w] > 0 and M[fs[0], w] >= WHOLE * whole[w]),
                split=sum(1 for fs in per if len(fs) > 1), frags=sum(max(0, len(fs) - 1) for fs in per),
                merged=sum(merged), lost=sum(1 for fs in per if not fs), textless=sum(1 for d in dom if d is None))


def find(roots, notebook):
    for r in roots:
        for dp, dn, fn in os.walk(r):
            if os.path.basename(dp) == notebook and "notebook.ini" in fn:
                return dp
    raise SystemExit("%s: no such notebook under %s" % (notebook, ":".join(roots)))


def main():
    args, roots, kw, show, truth = sys.argv[1:], [], {}, False, None
    i = 0
    while i < len(args):
        if args[i] == "--roots":
            roots, i = args[i + 1].split(":"), i + 2
            continue
        if args[i] == "--show":
            show = True
        elif "=" in args[i]:
            k, v = args[i].split("=", 1)
            kw[k] = float(v)
        else:
            truth = args[i]
        i += 1
    if not truth or not roots:
        raise SystemExit(__doc__.split("\n\n")[1])
    tot = dict.fromkeys(KEYS, 0)
    for line in open(truth):
        if not line.strip():
            continue
        t = json.loads(line)
        if len(t["boxes"]) != len(t["lines"]):
            raise SystemExit("%s: %d boxes for %d lines" % (t["id"], len(t["boxes"]), len(t["lines"])))
        w, h, ink = PR.ink_of(pages.notebook_pages(find(roots, t["notebook"]))[t["page"] - 1])
        r = score(ink, t["boxes"], PR.segment(ink, **kw))
        for k in KEYS:
            tot[k] += r[k]
        if show:
            print("%-5s " % t["id"] + " ".join("%s %d" % (k, r[k]) for k in KEYS))
    print("lines written %d found %d: exact %d (%.1f%%), split %d (+%d fragments), merged %d, lost %d, textless %d" % (
        tot["written"], tot["found"], tot["exact"], 100.0 * tot["exact"] / max(1, tot["written"]), tot["split"],
        tot["frags"], tot["merged"], tot["lost"], tot["textless"]))


if __name__ == "__main__":
    main()
