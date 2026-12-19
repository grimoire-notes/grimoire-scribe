"""A writer's everyday notes as donated rows: each labelled line of a page as the page reader finds it
(pagereader.segment), with a person's transcription of it.

    notes.py LABELS.jsonl --writer WRITER --roots DIR[:DIR...] --out DATA/real/WRITER.jsonl [--test TRUTH.jsonl]

LABELS holds a page a line: {"id", "notebook" (its folder's name), "page" (from 1), "labels": [one for each line
pagereader.segment finds on the page, top to bottom: the line's text as written, or null for a line left out (a
drawing, a struck word, a line found wrong)], "unsure": [the lines whose reading the transcriber guessed], "finder": the
line finder they were made against (FINDERS; 1 when absent: every label file before 2026-12-18)}. The
notebooks are looked for under the --roots folders (copies of the devices' Grimoire folders).

Refused: a page whose labels do not count the lines the reader finds there (the reader changed after the page was
transcribed, and every label would sit on another line's ink), a notebook not found, and a page of a --test
truth file (notescore.py's), which is never trained on. Unsure lines and null labels are left out.

The rows are collect.py's, of set "notes": "sheet" is the page's place in LABELS, "row" the line's on its page, and
data.donated_units takes their text as given, as there is no sheet to hold it to; its held-out rule is the sheets'."""
import argparse
import json
import os
import sys

import pagereader as PR
import pages


# The line finders a page's labels may have been made against ("finder", 1 when absent): their labels count that
# finder's lines. 1: before 2026-12-18 (long straight strokes were writing); 2: pagereader.segment as it is.
FINDERS = {1: dict(rule=0), 2: {}}


def find(roots, notebook):
    for r in roots:
        for dp, dn, fn in os.walk(r):
            if os.path.basename(dp) == notebook and "notebook.ini" in fn:
                return dp
    raise SystemExit("%s: no such notebook under %s" % (notebook, ":".join(roots)))


def rows(labels, writer, roots, test=()):
    """The donated rows of LABELS' pages, in order. test: (notebook, page) pairs never to train on."""
    out = []
    for n, t in enumerate(labels):
        where = "%s (%s, page %d)" % (t["id"], t["notebook"], t["page"])
        if (t["notebook"], t["page"]) in test:
            raise SystemExit("%s: a page of the test" % where)
        w, h, ink = PR.ink_of(pages.notebook_pages(find(roots, t["notebook"]))[t["page"] - 1])
        finder = t.get("finder", 1)
        if finder not in FINDERS:
            raise SystemExit("%s: no line finder %r" % (where, finder))
        lines = PR.segment(ink, **FINDERS[finder])
        if len(lines) != len(t["labels"]):
            raise SystemExit("%s: %d labels for the %d lines the page reader finds" % (where, len(t["labels"]), len(lines)))
        unsure = set(t.get("unsure", []))
        for r, (L, text) in enumerate(zip(lines, t["labels"])):
            if text is None or r in unsure:
                continue
            out.append({"writer": writer, "set": "notes", "sheet": n, "row": r, "kind": "notes", "text": text,
                        "page": [w, h], "source": {"id": t["id"], "notebook": t["notebook"], "page": t["page"]},
                        "strokes": [[[round(float(v), 2) for v in p] for p in ink[j]] for j in L], "flags": []})
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("labels")
    ap.add_argument("--writer", required=True)
    ap.add_argument("--roots", required=True, help="folders the notebooks are under, colon separated")
    ap.add_argument("--out", required=True)
    ap.add_argument("--test", help="a truth file (notescore.py's) whose pages are refused")
    a = ap.parse_args()
    labels = [json.loads(line) for line in open(a.labels)]
    test = {(t["notebook"], t["page"]) for t in map(json.loads, open(a.test))} if a.test else set()
    out = rows(labels, a.writer, [os.path.expanduser(r) for r in a.roots.split(":")], test)
    tmp = a.out + ".part"
    with open(tmp, "w") as f:
        f.write("".join(json.dumps(u) + "\n" for u in out))
    os.replace(tmp, a.out)
    print("%s: %d lines of %d pages (%d characters)" % (a.out, len(out), len(labels), sum(len(u["text"]) for u in out)),
          file=sys.stderr)


if __name__ == "__main__":
    main()
