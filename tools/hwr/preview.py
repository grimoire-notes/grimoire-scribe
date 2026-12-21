"""Draw ink to a PNG, to look at what the recognizer is given (issue #404).

    preview.py --data DIR --out sheet.png [--n 24] [--seed 1] [--font NAME] [--hand 2] [--text "words"]
                                          [--source uji|chars|unipen_chars] [--aug 1]
    preview.py --data DIR --out sheet.png --unipen CATEGORY|all [--n 12] [--split train] [--aug 1]

The first draws synthetic ink in synth.py's hand 1 or 2 (--text writes one text in every row, in a
new writer each time), or with --source uji words in the UJI training writers' characters in place
of a font, with --source chars the chars source's units (characters alone or apart and numbers, at
a tight writer's gaps; data.Chars at its defaults), with --source unipen_chars the UNIPEN training
people's characters written alone; the second real units from UNIPEN (unipen.py --build first), --n of each
category. --aug P bends that share of the units as training does (augment.py, its default
strengths). Each unit is drawn twice: its strokes as given (pen-downs in alternating grays, a
small circle where each starts), and the points features.py resamples it to, rebuilt from the
feature rows alone, so the second shows what the network sees, the right way up or not. Needs Pillow.
"""

import argparse
import os

import numpy as np
from PIL import Image, ImageDraw

import augment
import features
import fonts
import synth
import text


def draw(d, strokes, top, row, width, title):
    """One unit in a band `row` pixels high starting at `top`: the strokes on the left half, the
    resampled points on the right."""
    pts = np.concatenate(strokes)
    lo, hi = pts.min(0), pts.max(0)
    k = min(0.45 * width / max(hi[0] - lo[0], 1), 0.6 * row / max(hi[1] - lo[1], 1), 3.0)
    y0 = top + 30
    for j, s in enumerate(strokes):
        q = [(20 + (p[0] - lo[0]) * k, y0 + (p[1] - lo[1]) * k) for p in s]
        if len(q) == 1:
            d.ellipse([q[0][0] - 1, q[0][1] - 1, q[0][0] + 1, q[0][1] + 1], fill=0)
        else:
            d.line(q, fill=0 if j % 2 == 0 else 110, width=2)
            d.ellipse([q[0][0] - 3, q[0][1] - 3, q[0][0] + 3, q[0][1] + 3], outline=0 if j % 2 == 0 else 110)
    # The resampled points, rebuilt from the features alone.
    fe = features.features(strokes)
    a0, b0, s0 = features.frame([np.asarray(s, dtype=np.float64) for s in strokes])
    x = y = 0.0
    for r in fe:
        if r[2] > 0.5:
            x, y = x + r[0] * s0, y + r[1] * s0
        else:
            x, y = x + r[0] * features.STEP * s0, y + r[1] * features.STEP * s0
        px = width / 2 + 20 + x * k
        py = y0 + (strokes[0][0][1] - lo[1]) * k + y * k
        d.point((px, py), fill=0)
        d.point((px + 1, py), fill=0)
    d.text((20, top + 4), "%s  T=%d" % (title, len(fe)), fill=90)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--n", type=int, default=24)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--font")
    ap.add_argument("--hand", type=int, default=1, choices=synth.HANDS)
    ap.add_argument("--text", help="write this text in every row, in a new writer each time")
    ap.add_argument("--source", default="fonts", choices=["fonts", "uji", "chars", "unipen_chars"])
    ap.add_argument("--aug", type=float, default=0.0)
    ap.add_argument("--unipen", help="a UNIPEN category, or all")
    ap.add_argument("--split", default="train", choices=("train", "val"))   # test: retired 2026-12-15
    a = ap.parse_args()
    rng = np.random.default_rng(a.seed)
    units = []          # (strokes, label, source, each stroke's word number or None)
    if a.unipen:
        import unipen
        cats = unipen.CATS if a.unipen == "all" else (a.unipen,)
        rows = unipen.load(a.data, (a.split,), cats)
        for c in cats:
            v = [r for r in rows if r[2] == c]
            for i in sorted(rng.permutation(len(v))[:a.n]):
                s, t, _, _ = v[i]
                units.append((s, t, c, None))
    elif a.source in ("uji", "chars", "unipen_chars"):
        import data as D
        real = {"uji": D.Uji, "chars": lambda d: D.Chars(d, uji=0.3), "unipen_chars": D.UnipenChars}[a.source](a.data)
        for _ in range(a.n):
            got = None
            while got is None:
                got = real.sample(rng, text.MAX_CHARS)
            units.append(got[:2] + (a.source, got[2]))
    else:
        fs = fonts.load_fonts(os.path.join(a.data, "fonts"))
        if a.font:
            fs = [f for f in fs if f.name == a.font]
        corpus = text.corpus_from(os.path.join(a.data, "text"))
        for _ in range(a.n):
            t = a.text or text.sample(corpus, rng)
            f = synth.pick_font(t, fs, rng)
            if f is None:
                continue
            words = []
            units.append((synth.ink(t, f, rng, words, hand=a.hand), t, f.name, words))
    row, width = 150, 2000
    img = Image.new("L", (width, row * len(units)), 255)
    d = ImageDraw.Draw(img)
    for i, (strokes, t, name, words) in enumerate(units):
        if rng.random() < a.aug:
            strokes = augment.apply(strokes, rng, words)
            name += ", bent"
        draw(d, strokes, i * row, row, width, "%s  [%s]" % (t, name))
    img.save(a.out)


if __name__ == "__main__":
    main()
