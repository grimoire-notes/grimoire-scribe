"""Measure a trained recognizer (issue #404).

    evaluate.py --data DIR --run NAME [--hand 2]      the synthetic test sets, on the CPU
    evaluate.py --data DIR --run NAME --ink FILE.jsonl   labeled real ink (collect.py's output)
    evaluate.py --model FOLDER/model.bin --ink FILE.jsonl   the same, from an exported package
    evaluate.py --data DIR --run NAME --unipen val [--n N]  UNIPEN's validation writers (unipen.py),
                                                      by category; --unipen test once a round

Prints the character error rate (edit distance to the label, over the label's length) and the
share of units read with no error, overall and by kind, and with --show N the first N readings.
For UNIPEN, "joined" is the cursive words and the lines of text together, the round's primary
measure, and --n N reads at most N units of each category (0, the default there: all).
"""

import argparse
import collections
import json
import os

import numpy as np

import data as D
import export
import features
import text


def kind_of(t):
    if any(c.isdigit() for c in t):
        return "has digits"
    if " " in t:
        return "several words"
    if t.isalpha():
        return "one word"
    return "other"


def report(rows, show, extra=None):
    """rows: (kind, label, reading). `extra` maps a kind to one more group it is counted in."""
    by = collections.defaultdict(lambda: [0, 0, 0, 0])
    for kind, t, r in rows:
        for k in (kind, "all") + (((extra or {})[kind],) if kind in (extra or {}) else ()):
            e = D.edit_distance(r, t)
            by[k][0] += e
            by[k][1] += len(t)
            by[k][2] += e == 0
            by[k][3] += 1
    for k, (e, n, ok, units) in sorted(by.items()):
        print("%-14s units %5d  chars %6d  CER %6.2f%%  exact %5.1f%%" % (k, units, n, 100.0 * e / max(n, 1), 100.0 * ok / units))
    for kind, t, r in rows[:show]:
        print("  %-10s %r -> %r" % (kind, t, r))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data")
    ap.add_argument("--run")
    ap.add_argument("--model")
    ap.add_argument("--ink")
    ap.add_argument("--n", type=int, default=None)
    ap.add_argument("--show", type=int, default=0)
    ap.add_argument("--unipen", choices=("val", "test"))
    ap.add_argument("--hand", type=int, default=1, help="write the synthetic test sets in synth.py's hand 1 or 2")
    a = ap.parse_args()

    read_all = None
    if a.model:
        cfg, alphabet, tensors, _ = export.read_model(a.model)
        read = lambda x: export.best_path(export.run(cfg, tensors, x), alphabet)
    else:
        import torch
        import model as M
        ck = torch.load(os.path.join(a.data, "runs", a.run, "best.pt"), map_location="cpu")
        net = M.Recognizer(**ck["cfg"])
        net.load_state_dict(ck["state"])
        net.eval()
        print("checkpoint: step %d, %d parameters" % (ck["step"], ck["params"]))

        def read(x):
            with torch.no_grad():
                logp, n = net(torch.from_numpy(x)[None], torch.tensor([len(x)]))
            return text.decode(M.greedy(logp, n)[0])

        def read_all(xs, batch=100):
            """The same readings, in batches of like length."""
            out = [None] * len(xs)
            order = sorted(range(len(xs)), key=lambda i: len(xs[i]))
            for i in range(0, len(order), batch):
                part = order[i:i + batch]
                x, n, _, _ = D.collate([(xs[j], "") for j in part])
                with torch.no_grad():
                    logp, frames = net(x, n)
                for j, ids in zip(part, M.greedy(logp, frames)):
                    out[j] = text.decode(ids)
            return out

    if a.unipen:
        import unipen
        units = unipen.sample(a.data, a.unipen, n_per_cat=a.n or 0)
        xs = [features.features(s) for s, _, _ in units]
        reads = read_all(xs) if read_all else [read(x) for x in xs]
        print("UNIPEN %s writers, %d units" % (a.unipen, len(units)))
        report([(c, t, r) for (_, t, c), r in zip(units, reads)], a.show, {k: "joined" for k in unipen.JOINED})
        return

    if a.ink:
        rows = []
        for line in open(a.ink):
            u = json.loads(line)
            if not u["strokes"] or "erased" in u["flags"]:
                continue
            strokes = [np.asarray(s)[:, :2] for s in u["strokes"]]
            rows.append((u["kind"], u["text"], read(features.features(strokes))))
        report(rows, a.show)
        return
    for name, held in (("training fonts, held-out text", False), ("held-out fonts, held-out text", True)):
        print(name)
        report([(kind_of(t), t, read(x)) for x, t in D.test_set(a.data, held, a.n or 2000, 1002 if held else 1001, a.hand)], a.show)


if __name__ == "__main__":
    main()
