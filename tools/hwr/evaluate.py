"""Measure a trained recognizer (issue #404).

    evaluate.py --data DIR --run NAME                 the test sets, on the CPU
    evaluate.py --data DIR --run NAME --ink FILE.jsonl   labeled real ink (collect.py's output)
    evaluate.py --model FOLDER/model.bin --ink FILE.jsonl   the same, from an exported package
    evaluate.py --data DIR --run NAME --val           the validation sets (for tuning the reading)

Reading: CTC's best path by default. --lm FILE adds decode.py's beam search with that language
model and word list, at the constants in the file unless --beam, --alpha, --beta, --oov or --prune
say otherwise; --beam N alone is the beam search without a language model. With a beam, both
readings are measured on the same output of the network.

--grid "alpha=0.3,0.5;oov=0,2" measures every combination of the constants listed, one line each,
on the sets chosen (with --val, the validation sets), and nothing else.

Prints the character error rate (edit distance to the label, over the label's length) and the
share of units read with no error, overall and by kind, and with --show N the first N readings.

The test sets: the training fonts and the held-out fonts on the held-out books' text, and words
set in the characters of the UJI set's 20 test writers (when it was fetched). The validation sets,
which nothing is trained on and which share no text with the language model: the validation
books' text (lm.VAL_BOOKS) in the held-out fonts and in the characters of the UJI set's 40
training writers. Neither a validation set nor a test set is ever written by w01's hand.
"""

import argparse
import collections
import itertools
import json
import multiprocessing
import os

import numpy as np

import data as D
import decode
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


def cer(rows):
    """Character error rate of (label, reading) pairs."""
    return sum(D.edit_distance(r, t) for t, r in rows) / max(sum(len(t) for t, _ in rows), 1)


def report(rows, show):
    """rows: (kind, label, best path, beam reading or None)."""
    beam = rows and rows[0][3] is not None
    by = collections.defaultdict(lambda: [0, 0, 0, 0, 0, 0])
    for kind, t, r, b in rows:
        for k in (kind, "all"):
            e = D.edit_distance(r, t)
            by[k][0] += e
            by[k][1] += len(t)
            by[k][2] += e == 0
            by[k][3] += 1
            if beam:
                e = D.edit_distance(b, t)
                by[k][4] += e
                by[k][5] += e == 0
    for k, (e, n, ok, units, eb, okb) in sorted(by.items()):
        line = "%-14s units %5d  chars %6d  CER %6.2f%%  exact %5.1f%%" % (
            k, units, n, 100.0 * e / max(n, 1), 100.0 * ok / units)
        if beam:
            line += "   beam: CER %6.2f%%  exact %5.1f%%" % (100.0 * eb / max(n, 1), 100.0 * okb / units)
        print(line)
    for kind, t, r, b in rows[:show]:
        print("  %-10s %r -> %r" % (kind, t, r) + ("  beam %r" % b if beam else ""))


# ---------------------------------------------------------------------------------------------
# The network's output

def load_run(data, run):
    import torch
    import model as M
    ck = torch.load(os.path.join(data, "runs", run, "best.pt"), map_location="cpu")
    net = M.Recognizer(**ck["cfg"])
    net.load_state_dict(ck["state"])
    net.eval()
    print("%s: checkpoint at step %d, %d parameters" % (run, ck["step"], ck["params"]))
    return net


def log_probs(net, xs, batch=100):
    """The network's log-probabilities for each unit's feature rows, in batches of like length."""
    import torch
    out = [None] * len(xs)
    order = sorted(range(len(xs)), key=lambda i: len(xs[i]))
    with torch.no_grad():
        for i in range(0, len(order), batch):
            part = order[i:i + batch]
            x = np.zeros((len(part), max(len(xs[j]) for j in part), features.N_FEATURES), dtype=np.float32)
            for r, j in enumerate(part):
                x[r, :len(xs[j])] = xs[j]
            logp, n = net(torch.from_numpy(x), torch.tensor([len(xs[j]) for j in part]))
            for r, j in enumerate(part):
                out[j] = logp[r, :int(n[r])].numpy().astype(np.float32)
    return out


# ---------------------------------------------------------------------------------------------
# Reading, in parallel

_reader = None


def _init(lm_path, k):
    global _reader
    _reader = decode.reader_for(lm_path, **k)


def _read(logp):
    return _reader.read(logp)


def read_all(logps, lm_path, k, workers):
    """Every unit read by decode.py's beam search with these constants."""
    if workers <= 1:
        _init(lm_path, k)
        return [_read(v) for v in logps]
    with multiprocessing.get_context("spawn").Pool(workers, _init, (lm_path, k)) as pool:
        return pool.map(_read, logps, chunksize=8)


# ---------------------------------------------------------------------------------------------
# The sets

def test_sets(data, n):
    """(name, [(features, label)]) for each test set."""
    out = [("training fonts, held-out text", D.test_set(data, False, n, 1001)),
           ("held-out fonts, held-out text", D.test_set(data, True, n, 1002))]
    if os.path.exists(os.path.join(data, "uji", "ujipenchars2.txt")):
        import uji
        out.append(("real characters, 20 held-out writers, held-out text", uji.units(data, n, 2001)))
    return out


def val_sets(data, n):
    """(name, [(features, label)]) for each validation set: the validation books' text, which the
    language model does not hold, in the held-out fonts and in UJI's 40 training writers' hands."""
    import fonts as F
    import lm
    import uji
    folder = os.path.join(data, "text")
    corpus = text.Corpus([os.path.join(folder, f) for f in sorted(lm.VAL_BOOKS)])
    fs = [f for f in F.load_fonts(os.path.join(data, "fonts")) if f.name in D.HELD_FONTS]
    rng = np.random.default_rng(3002)
    held = [D.one(fs, corpus, rng) for _ in range(n)]
    writers = uji.load(os.path.join(data, "uji", "ujipenchars2.txt"))
    names = sorted(w for w in writers if not w.startswith(uji.TEST_WRITERS))
    rng = np.random.default_rng(3001)
    real = []
    while len(real) < n:
        t = text.sample(corpus, rng)
        ink = uji.compose(t, writers[names[rng.integers(0, len(names))]], rng)
        if ink:
            real.append((features.features(ink), t))
    return [("held-out fonts, validation text", held),
            ("real characters, 40 training writers, validation text", real)]


def ink_set(path):
    """[(kind, features, label)] of labeled real ink (collect.py's output)."""
    out = []
    for line in open(path):
        u = json.loads(line)
        if not u["strokes"] or "erased" in u["flags"]:
            continue
        strokes = [np.asarray(s)[:, :2] for s in u["strokes"]]
        out.append((u["kind"], features.features(strokes), u["text"]))
    return out


def parse_grid(s):
    """"alpha=0.3,0.5;oov=0,2" -> every combination, as dicts."""
    axes = []
    for part in s.split(";"):
        k, v = part.split("=")
        axes.append([(k.strip(), float(x)) for x in v.split(",")])
    return [dict(c) for c in itertools.product(*axes)]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data")
    ap.add_argument("--run")
    ap.add_argument("--model")
    ap.add_argument("--ink")
    ap.add_argument("--val", action="store_true")
    ap.add_argument("--n", type=int, default=2000)
    ap.add_argument("--show", type=int, default=0)
    ap.add_argument("--lm", help="a language model file (lm.py): read by beam search with it")
    ap.add_argument("--beam", type=int)
    ap.add_argument("--alpha", type=float)
    ap.add_argument("--beta", type=float)
    ap.add_argument("--oov", type=float)
    ap.add_argument("--prune", type=float)
    ap.add_argument("--grid")
    ap.add_argument("--workers", type=int, default=6)
    a = ap.parse_args()
    k = dict(beam=a.beam, alpha=a.alpha, beta=a.beta, oov=a.oov, prune=a.prune)
    beam = bool(a.lm or a.beam or a.grid)

    if a.model:
        cfg, alphabet, tensors, _ = export.read_model(a.model)
        forward = lambda xs: [export.run(cfg, tensors, x) for x in xs]
    else:
        net = load_run(a.data, a.run)
        forward = lambda xs: log_probs(net, xs)

    if a.ink:
        units = ink_set(a.ink)
        sets = [(a.ink, [(x, t) for _, x, t in units])]
        kinds = [[kd for kd, _, _ in units]]
    else:
        sets = val_sets(a.data, a.n) if a.val else test_sets(a.data, a.n)
        kinds = [[kind_of(t) for _, t in items] for _, items in sets]
    outs = [forward([x for x, _ in items]) for _, items in sets]

    if a.grid:
        for g in parse_grid(a.grid):
            kk = dict(k, **g)
            got = [cer([(t, r) for (_, t), r in zip(items, read_all(o, a.lm, kk, a.workers))])
                   for (_, items), o in zip(sets, outs)]
            print(json.dumps(dict(g, cer=[round(100 * v, 2) for v in got], mean=round(100 * sum(got) / len(got), 2))),
                  flush=True)
        return
    for (name, items), o, kd in zip(sets, outs, kinds):
        best = [decode.best_path(v) for v in o]
        read = read_all(o, a.lm, k, a.workers) if beam else [None] * len(o)
        print(name)
        report([(kind, t, r, b) for kind, (_, t), r, b in zip(kd, items, best, read)], a.show)


if __name__ == "__main__":
    main()
