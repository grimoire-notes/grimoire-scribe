"""Measure a trained recognizer (issue #404).

    evaluate.py --data DIR --run NAME [--hand 2]      the test sets, on the CPU
    evaluate.py --data DIR --run NAME --ink FILE.jsonl   labeled real ink (collect.py's output)
    evaluate.py --model FOLDER/model.bin --ink FILE.jsonl   the same, from an exported package
    evaluate.py --data DIR --run NAME --val           the validation sets (for tuning the reading)
    evaluate.py --data DIR --run NAME --unipen val [--n N]  UNIPEN's validation writers (unipen.py),
                                                      by category and by kind
    evaluate.py --data DIR --run NAME --chars         characters alone or apart and numbers, held-out fonts
    evaluate.py --data DIR --run NAME --donated w02   the held-out rows of a writer's donated sheets
                                                      (data.py), by kind: personal validation

Reading: CTC's best path by default. --lm FILE adds decode.py's beam search with that language
model and word list, at the constants in the file unless --beam, --alpha, --beta, --oov, --prune
or the --chars-* constants (reading as characters, decode.Reader) say otherwise; --beam N alone is
the beam search without a language model. With a beam, both readings are measured on the same
output of the network.

--grid "alpha=0.3,0.5;oov=0,2" measures every combination of the constants listed, one line each,
on the sets chosen (with --val, the validation sets; with --unipen val, UNIPEN's validation
writers' joined writing), and nothing else. With --by-kind every unit is read, and each line also
holds each kind's and category's error ("kinds"); the constants of reading as characters are named
as decode.Reader names them ("chars_frames=0,16;chars_beta=-1,-2").

Prints the character error rate (edit distance to the label, over the label's length) and the
share of units read with no error, overall and by kind, and with --show N the first N readings.

The test sets: the training fonts and the held-out fonts on the held-out books' text (--hand 2:
written in synth.py's joined hand), and words set in the characters of the UJI set's 20 test
writers (when it was fetched); --n units each (2000). The validation sets: the validation books'
text (lm.VAL_BOOKS), which the language model does not hold, in the held-out fonts and in the
characters of the UJI set's 40 training writers. The network is not kept from either: the fonts and
UJI training sources write every book but the two held out (data.load), the validation books
included, and the UJI writers are training writers (34 of the 40 since uji.VAL_WRITERS, all 40 for
a2). So these sets tune the reading on network output for text and hands it was trained on;
UNIPEN's validation writers (--unipen val) are writers it never saw. Neither a validation set nor a
test set is ever written by the owner's hand: their sheets are read with --ink (with --ink-part test,
a set's test slice, data.test_row) and --donated.

UNIPEN: every unit of the split's writers, by category, and "joined", the cursive words and the
lines of text together, the round's primary measure; and by kind (unipen.KINDS): "kind:characters"
(capitals, small letters and marks written alone), "kind:digits" (digits written alone),
"kind:words" (cursive and other words) and "kind:lines" (lines of free text). --n N reads at most
N units of each category. The test writers are retired (unipen.RETIRED) and not read.

--chars: units of text.chars_sample (a character alone, characters each alone between spaces,
numbers) in the held-out fonts at a tight writer's gaps (data.chars_set), by kind (lone, spaced,
digits); --n units (2000).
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


def groups(kind, extra):
    """The groups a unit of `kind` is counted in: its kind, "all", and what `extra` adds (a group's
    name or a tuple of them)."""
    more = extra.get(kind, ())
    return (kind, "all") + ((more,) if isinstance(more, str) else tuple(more))


def report(rows, show, extra=None):
    """rows: (kind, label, best path, beam reading or None). `extra` maps a kind to more groups it
    is counted in: a group's name or a tuple of them."""
    extra = extra or {}
    beam = rows and rows[0][3] is not None
    by = collections.defaultdict(lambda: [0, 0, 0, 0, 0, 0])
    for kind, t, r, b in rows:
        for k in groups(kind, extra):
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
        line = "%-16s units %5d  chars %6d  CER %6.2f%%  exact %5.1f%%" % (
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
# The sets. Each is (name, [(features, label)], [kind], {kind: group}, the kinds a grid measures
# or None for all).

def test_sets(data, n, hand=1):
    """The test sets."""
    out = []
    for name, held, seed in (("training fonts, held-out text", False, 1001),
                             ("held-out fonts, held-out text", True, 1002)):
        if hand != 1:
            name += ", hand %d" % hand
        out.append((name, D.test_set(data, held, n, seed, hand)))
    if os.path.exists(os.path.join(data, "uji", "ujipenchars2.txt")):
        import uji
        out.append(("real characters, 20 held-out writers, held-out text", uji.units(data, n, 2001)))
    return [(name, items, [kind_of(t) for _, t in items], {}, None) for name, items in out]


def val_sets(data, n):
    """The validation sets: the validation books' text, which the language model does not hold,
    in the held-out fonts and in UJI's 40 training writers' hands."""
    import fonts as F
    import lm
    import uji
    folder = os.path.join(data, "text")
    D.pinned_books(folder)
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
    return [(name, items, [kind_of(t) for _, t in items], {}, None)
            for name, items in (("held-out fonts, validation text", held),
                                ("real characters, 40 training writers, validation text", real))]


def unipen_groups(unipen):
    """{category: groups}: "joined" for the joined writing, "kind:NAME" for each kind."""
    out = collections.defaultdict(tuple)
    for c in unipen.JOINED:
        out[c] += ("joined",)
    for k, cats in unipen.KINDS.items():
        for c in cats:
            out[c] += ("kind:" + k,)
    return dict(out)


def unipen_set(data, split, n):
    """UNIPEN's units of one split's writers, by category and by kind; at most n of each category
    when n. unipen.load refuses a retired split."""
    import unipen
    units = unipen.sample(data, split, n_per_cat=n or 0)
    items = [(features.features(s), t) for s, t, _ in units]
    return [("UNIPEN %s writers, %d units" % (split, len(units)), items, [c for _, _, c in units],
             unipen_groups(unipen), set(unipen.JOINED))]


def chars_sets(data, n):
    """Characters alone or apart and numbers in the held-out fonts (data.chars_set), by kind."""
    items, kinds = D.chars_set(data, n, 1004)
    return [("characters alone or apart and numbers, held-out fonts", items, kinds, {}, None)]


def ink_set(path, part=None):
    """[(kind, features, label)] of labeled real ink (collect.py's output): every row, or with part
    "test" a set's test slice alone (D.test_row: from set 3 on, the rows no round trains or
    validates on)."""
    out = []
    for line in open(path):
        u = json.loads(line)
        if not u["strokes"] or "erased" in u["flags"]:
            continue
        if part == "test" and not D.test_row(u.get("set", 1), u["sheet"], u["row"]):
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
    ap.add_argument("--ink-part", choices=("test",), help="with --ink: the set's test slice alone (data.test_row)")
    ap.add_argument("--val", action="store_true")
    ap.add_argument("--unipen", choices=("val",),
                    help="UNIPEN's validation writers (its test writers were retired on 2026-12-15)")
    ap.add_argument("--chars", action="store_true", help="characters alone or apart and numbers, held-out fonts")
    ap.add_argument("--donated", help="a writer of donated sheets: the held-out rows, by kind")
    ap.add_argument("--hand", type=int, default=1, help="write the synthetic test sets in synth.py's hand 1 or 2")
    ap.add_argument("--n", type=int, default=None, help="units per set (2000); UNIPEN: per category (all)")
    ap.add_argument("--show", type=int, default=0)
    ap.add_argument("--lm", help="a language model file (lm.py): read by beam search with it")
    ap.add_argument("--beam", type=int)
    ap.add_argument("--alpha", type=float)
    ap.add_argument("--beta", type=float)
    ap.add_argument("--oov", type=float)
    ap.add_argument("--prune", type=float)
    ap.add_argument("--chars-frames", type=int, help="read a unit of at most this many frames as characters (0: never)")
    ap.add_argument("--chars-spaced", type=int, help="1: read a unit whose best path is characters alone as characters")
    ap.add_argument("--chars-alpha", type=float, help="alpha when reading as characters")
    ap.add_argument("--chars-beta", type=float, help="beta when reading a character alone")
    ap.add_argument("--chars-spaced-beta", type=float, help="beta when reading characters apart")
    ap.add_argument("--grid")
    ap.add_argument("--by-kind", action="store_true", help="with --grid: read every unit, report each kind")
    ap.add_argument("--workers", type=int, default=6)
    a = ap.parse_args()
    k = dict(beam=a.beam, alpha=a.alpha, beta=a.beta, oov=a.oov, prune=a.prune, chars_frames=a.chars_frames,
             chars_spaced=a.chars_spaced, chars_alpha=a.chars_alpha, chars_beta=a.chars_beta,
             chars_spaced_beta=a.chars_spaced_beta)
    beam = bool(a.lm or a.beam or a.grid)

    if a.model:
        cfg, alphabet, tensors, _ = export.read_model(a.model)
        forward = lambda xs: [export.run(cfg, tensors, x) for x in xs]
    else:
        net = load_run(a.data, a.run)
        forward = lambda xs: log_probs(net, xs)

    if a.ink:
        units = ink_set(a.ink, a.ink_part)
        if not units:
            raise SystemExit("%s: no rows to read%s" % (a.ink, " in its test slice" if a.ink_part else ""))
        sets = [(a.ink, [(x, t) for _, x, t in units], [kd for kd, _, _ in units], {}, None)]
    elif a.unipen:
        sets = unipen_set(a.data, a.unipen, a.n)
    elif a.chars:
        sets = chars_sets(a.data, a.n or 2000)
    elif a.donated:
        units = D.donated_units(a.data, a.donated, "val")
        sets = [("%s, held-out rows" % a.donated, [(features.features(s), t) for s, t, _ in units],
                 [kd for _, _, kd in units], {}, None)]
    elif a.val:
        sets = val_sets(a.data, a.n or 2000)
    else:
        sets = test_sets(a.data, a.n or 2000, a.hand)
    outs = [forward([x for x, _ in items]) for _, items, _, _, _ in sets]

    if a.grid:
        # Each set's units the grid measures, and their outputs; with --by-kind, every unit.
        picked = []
        for (_, items, kinds, extra, only), o in zip(sets, outs):
            keep = [i for i, kd in enumerate(kinds) if a.by_kind or only is None or kd in only]
            picked.append(([items[i] for i in keep], [o[i] for i in keep], [kinds[i] for i in keep], extra, only))
        for g in parse_grid(a.grid):
            kk = dict(k, **g)
            got, by = [], collections.defaultdict(lambda: [0, 0])
            for items, o, kinds, extra, only in picked:
                read = read_all(o, a.lm, kk, a.workers)
                got.append(cer([(t, r) for (_, t), r, kd in zip(items, read, kinds) if only is None or kd in only]))
                if a.by_kind:
                    for (_, t), r, kd in zip(items, read, kinds):
                        for grp in groups(kd, extra):
                            by[grp][0] += D.edit_distance(r, t)
                            by[grp][1] += len(t)
            line = dict(g, cer=[round(100 * v, 2) for v in got], mean=round(100 * sum(got) / len(got), 2))
            if a.by_kind:
                line["kinds"] = {grp: round(100.0 * e / max(n, 1), 2) for grp, (e, n) in sorted(by.items())}
            print(json.dumps(line), flush=True)
        return
    for (name, items, kinds, extra, _), o in zip(sets, outs):
        best = [decode.best_path(v) for v in o]
        read = read_all(o, a.lm, k, a.workers) if beam else [None] * len(o)
        print(name)
        report([(kind, t, r, b) for kind, (_, t), r, b in zip(kinds, items, best, read)], a.show, extra)


if __name__ == "__main__":
    main()
