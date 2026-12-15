"""Words put together from real, separately written characters (issue #404).

The UJI Pen Characters set (version 2) holds 11,640 characters written one at a time by 60 people
on a tablet, as pen paths, each in a box with a baseline and an x-height guide. Setting a writer's
characters side by side on the baseline gives unjoined words in a real hand: not handwriting as it
is written in a line, but real pen strokes, which no font has. The set is under CC BY 4.0 (the
repository's label); fetch_data.py fetches it and README.md gives the credit it asks for.

    uji.py --data DIR --run NAME [--n 2000]     the error rate of a trained model on such words
"""

import argparse
import os

import numpy as np

GUIDE_TOP_MM, BASELINE_MM = 7.5, 12.7
TEST_WRITERS = "tst"          # the set's own split: 20 writers, by their id's prefix


def load(path):
    """{writer: {char: [strokes, ...]}}: strokes in x-heights, baseline 0, y down, ink starting at x 0."""
    out = {}
    lines = open(path, encoding="latin-1").read().split("\n")
    i = 0
    while i < len(lines):
        parts = lines[i].split()
        i += 1
        if len(parts) != 3 or parts[0] != "WORD":
            continue
        ch, ident = parts[1], parts[2]
        n = int(lines[i].split()[1])
        i += 1
        strokes = []
        for _ in range(n):
            v = lines[i].split("#")[1].split()
            i += 1
            strokes.append(np.asarray(v, dtype=np.float64).reshape(-1, 2))
        if len(ch) != 1 or not 32 < ord(ch) < 127:
            continue
        # One site's files count 152 units to the millimetre, the other's 100.
        per_mm = 152.0 if "_UPV_" in ident else 100.0
        xh = (BASELINE_MM - GUIDE_TOP_MM) * per_mm
        x0 = min(s[:, 0].min() for s in strokes)
        strokes = [np.stack([(s[:, 0] - x0) / xh, (s[:, 1] - BASELINE_MM * per_mm) / xh], axis=1) for s in strokes]
        out.setdefault(ident.rsplit("-", 1)[0], {}).setdefault(ch, []).append(strokes)
    return out


def compose(text, glyphs, rng, px=None, bend=False):
    """`text` in one writer's characters, as strokes in page pixels, or None when a character is
    missing. `bend` (for training) also varies the slant, the width, the line's slope and each
    character's size, as synth.py does for a font."""
    px = px or rng.uniform(22.0, 60.0)
    gap, space = rng.uniform(0.08, 0.3), rng.uniform(0.7, 1.4)
    slant, wide, slope, size = 0.0, 1.0, 0.0, 0.0
    if bend:
        slant, wide = rng.normal(0.0, 0.15), rng.uniform(0.85, 1.2)
        slope, size, gap = rng.normal(0.0, 0.02), rng.uniform(0.0, 0.08), rng.uniform(0.0, 0.35)
    x, out = 0.0, []
    for ch in text:
        if ch == " ":
            x += space
            continue
        if ch not in glyphs:
            return None
        g = glyphs[ch][rng.integers(0, len(glyphs[ch]))]
        k = 1.0 + rng.normal(0.0, size)
        w = k * max(s[:, 0].max() for s in g)
        dy = rng.normal(0.0, 0.03)
        for s in g:
            s = s * k + [x, dy]
            sx = (s[:, 0] - slant * s[:, 1]) * wide
            out.append(np.stack([sx, s[:, 1] + slope * sx], axis=1) * px + [300.0, 900.0])
        x += w + gap * (1.0 + rng.normal(0.0, 0.3))
    return out


def units(data, n, seed, test_only=True):
    """n units: (features, text), text from the held-out books, each in one writer's characters."""
    import data as D
    import features
    import text
    writers = load(os.path.join(data, "uji", "ujipenchars2.txt"))
    names = sorted(w for w in writers if w.startswith(TEST_WRITERS) or not test_only)
    _, corpus = D.load(data, False, True)
    rng = np.random.default_rng(seed)
    out = []
    while len(out) < n:
        t = text.sample(corpus, rng)
        ink = compose(t, writers[names[rng.integers(0, len(names))]], rng)
        if ink:
            out.append((features.features(ink), t))
    return out


def main():
    import torch
    import evaluate
    import model as M
    import text
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--run", required=True)
    ap.add_argument("--n", type=int, default=2000)
    ap.add_argument("--show", type=int, default=0)
    ap.add_argument("--all-writers", action="store_true")
    a = ap.parse_args()
    ck = torch.load(os.path.join(a.data, "runs", a.run, "best.pt"), map_location="cpu")
    net = M.Recognizer(**ck["cfg"])
    net.load_state_dict(ck["state"])
    net.eval()
    rows = []
    for x, t in units(a.data, a.n, 2001, not a.all_writers):
        with torch.no_grad():
            logp, n = net(torch.from_numpy(x)[None], torch.tensor([len(x)]))
        rows.append((evaluate.kind_of(t), t, text.decode(M.greedy(logp, n)[0]), None))
    evaluate.report(rows, a.show)


if __name__ == "__main__":
    main()
