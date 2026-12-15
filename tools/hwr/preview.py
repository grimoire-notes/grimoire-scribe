"""Draw synthetic ink to a PNG, to look at what the generator writes (issue #404).

    preview.py --data DIR --out sheet.png [--n 24] [--seed 1] [--font NAME] [--source uji] [--aug 1]

Each unit is drawn twice: its strokes as generated (pen-downs in alternating grays), and the points
features.py resamples it to. --source uji writes words in the UJI training writers' characters in
place of a font; --aug P bends that share of the units as training does (augment.py, its default
strengths). Needs Pillow.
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


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--n", type=int, default=24)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--font")
    ap.add_argument("--source", default="fonts", choices=["fonts", "uji"])
    ap.add_argument("--aug", type=float, default=0.0)
    a = ap.parse_args()
    rng = np.random.default_rng(a.seed)
    fs = fonts.load_fonts(os.path.join(a.data, "fonts"))
    if a.font:
        fs = [f for f in fs if f.name == a.font]
    corpus = text.corpus_from(os.path.join(a.data, "text"))
    if a.source == "uji":
        import data as D
        real = D.Uji(a.data)
    row, width = 150, 2000
    img = Image.new("L", (width, row * a.n), 255)
    d = ImageDraw.Draw(img)
    for i in range(a.n):
        words = []
        if a.source == "uji":
            got = None
            while got is None:
                got = real.sample(rng, text.MAX_CHARS)
            strokes, t, words = got
            name = "uji"
        else:
            t = text.sample(corpus, rng)
            f = synth.pick_font(t, fs, rng)
            strokes = synth.ink(t, f, rng, words)
            name = f.name
        if rng.random() < a.aug:
            strokes = augment.apply(strokes, rng, words)
            name += ", bent"
        pts = np.concatenate(strokes)
        lo, hi = pts.min(0), pts.max(0)
        k = min(0.5 * width / max(hi[0] - lo[0], 1), 0.6 * row / max(hi[1] - lo[1], 1), 3.0)
        y0 = i * row + 30
        for j, s in enumerate(strokes):
            q = [(20 + (p[0] - lo[0]) * k, y0 + (p[1] - lo[1]) * k) for p in s]
            if len(q) == 1:
                d.ellipse([q[0][0] - 1, q[0][1] - 1, q[0][0] + 1, q[0][1] + 1], fill=0)
            else:
                d.line(q, fill=0 if j % 2 == 0 else 110, width=2)
        # The resampled points, rebuilt from the features alone.
        fe = features.features(strokes)
        a0, b0, s0 = features.frame(strokes)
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
        d.text((20, i * row + 4), "%s  [%s]  T=%d" % (t, name, len(fe)), fill=90)
    img.save(a.out)


if __name__ == "__main__":
    main()
