"""Scores whole pages of everyday notes: each page read as a free page (pagereader.segment) by a model and a
language model, its lines joined with spaces, against a person's transcription of the page joined the same way, so
a line found wrong costs what it costs the reading.

    notescore.py TRUTH.jsonl MODEL LM|- [key=value ...] [--floor F] [--show] --roots DIR[:DIR...]

TRUTH holds a page a line: {"id", "notebook" (its folder's name), "page" (from 1), "lines": [the page's text, line by
line, as written]}, with "unsure" (words the transcriber guessed) and "note" for a reader. The notebooks are looked
for under the --roots folders (copies of the devices' Grimoire folders). LM "-" reads by best path; key=value pairs are
the reading's constants (decode.reader_for). A line whose characters the network names with less than
--floor confidence (decode.confidence; decode.DRAWING_FLOOR when not given, 0: none) is a drawing and is left out. The owner's first set, n01 (8 pages, 173 lines, 3,758 characters, 2026-12-18),
is private: DATA/real/n01-truth.jsonl."""
import json, os, sys, multiprocessing
sys.path.insert(0, os.getcwd())
import data as D, decode, export, features, pages, pagereader as PR
ROOTS = []
G = {}
def find(nb):
    for r in ROOTS:
        for dp, dn, fn in os.walk(r):
            if os.path.basename(dp) == nb and "notebook.ini" in fn:
                return dp
def init(model, lm, k, roots, floor=decode.DRAWING_FLOOR):
    ROOTS[:] = roots
    G["floor"] = floor
    G["m"] = export.read_model(model)
    G["rd"] = decode.reader_for(lm, **k) if lm != "-" else None
def page(t):
    cfg, alphabet, tensors, _ = G["m"]
    w, h, ink = PR.ink_of(pages.notebook_pages(find(t["notebook"]))[t["page"] - 1])
    got = []
    for L in PR.segment(ink):
        lp = export.run(cfg, tensors, features.features([ink[j] for j in L]))
        if G["floor"] and decode.confidence(lp) < G["floor"]:
            continue                                                # a drawing
        got.append(G["rd"].read(lp) if G["rd"] else export.best_path(lp, alphabet))
    a, b = " ".join(" ".join(got).split()), " ".join(" ".join(t["lines"]).split())
    return t["id"], len(got), len(t["lines"]), D.edit_distance(a, b), len(b), got
if __name__ == "__main__":
    truth, model, lm = sys.argv[1:4]
    k = {kv.split("=")[0]: float(kv.split("=")[1]) for kv in sys.argv[4:] if "=" in kv and not kv.startswith("-")}
    roots = [os.path.expanduser(r) for r in sys.argv[sys.argv.index("--roots") + 1].split(":")]
    floor = float(sys.argv[sys.argv.index("--floor") + 1]) if "--floor" in sys.argv else decode.DRAWING_FLOOR
    rows = [json.loads(l) for l in open(truth)]
    with multiprocessing.get_context("spawn").Pool(8, init, (model, lm, k, roots, floor)) as pool:
        res = pool.map(page, rows)
    E = N = 0
    per = []
    for (pid, nf, nt, e, n, got), t in zip(res, rows):
        E += e; N += n
        per.append("%s %.1f%% (%d/%d lines)" % (pid, 100.0 * e / n, nf, nt))
        if "--show" in sys.argv:
            print("==", pid); print("\n".join("   " + g for g in got))
    print("CER %.2f%% over %d characters | %s" % (100.0 * E / N, N, ", ".join(per)))
