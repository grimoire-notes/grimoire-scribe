"""Augmentation for real pens (issue #404).

A unit's strokes, from any training source, bent the way one person's writing differs from
another's and one digitizer's from another's, before features.py reads them. It works on strokes
in page pixels, so the feature spec and the runtime are unchanged.

Lengths are in units of the unit's scale s (features.frame), so a strength means the same for a
word written 20 pixels high and one written 80. Every change has its own strength; 0 turns it off.
A unit draws its own amount of each change between none and the strength, as a writer would.

    slant       the shear x -= k y; k from a normal of this deviation (0.12 is about 7 degrees)
    size        letters grow and shrink along the line: heights times 1 + up to this, in a slow wave
    aspect      the width times exp of a normal of this deviation
    wander      the baseline rises and falls by up to this, in a slow wave along the line
    rotate      the whole unit turned by a normal of this many degrees
    spacing     the pen's sampling distance, drawn per stroke between these two and changing along
                the stroke as a hand speeds up and slows down
    jitter      noise on every sampled point, up to this deviation
    drop        up to this share of the dots over the letters (i's and j's) left out
    drop_len    the longest stroke that counts as a dot
    join        up to this share of the pen lifts inside a word drawn as a joining stroke
    join_reach  the longest gap a join crosses (half of it when the source cannot say where the
                words are)
    split       this share of strokes broken in two where the pen skipped
"""

import numpy as np

import features

DEFAULTS = dict(slant=0.12, size=0.12, aspect=0.1, wander=0.1, rotate=2.5, spacing=(0.015, 0.1), jitter=0.006,
                drop=0.3, drop_len=0.15, join=0.6, join_reach=1.0, split=0.03)
TAU = 6.283185307179586


def _length(p):
    if len(p) < 2:
        return 0.0
    d = p[1:] - p[:-1]
    return float(np.hypot(d[:, 0], d[:, 1]).sum())


def _wave(rng, lo, hi):
    """A slow wave along x, in -1..1: two sines of wavelengths between lo and hi."""
    w = rng.uniform(0.3, 1.0)
    l1, l2 = rng.uniform(lo, hi, 2)
    p1, p2 = rng.uniform(0.0, TAU, 2)
    return lambda x: w * np.sin(TAU * x / l1 + p1) + (1.0 - w) * np.sin(TAU * x / l2 + p2)


def _connector(a, b, rng):
    """The points strictly between a and b of a joining stroke: a curve that sags below the
    straight line, as a cursive join leaves the bottom of one letter for the next."""
    gap = float(np.hypot(*(b - a)))
    mid = (a + b) * 0.5 + [0.0, rng.uniform(0.0, 0.45) * gap]
    t = np.linspace(0.0, 1.0, max(3, int(gap / 0.05)))[1:-1, None]
    return (1 - t) ** 2 * a + 2 * (1 - t) * t * mid + t ** 2 * b


def _respace(p, step, rng):
    """Points along the stroke about `step` apart, the distance changing smoothly along it."""
    if len(p) < 2:
        return p
    d = p[1:] - p[:-1]
    c = np.concatenate(([0.0], np.cumsum(np.hypot(d[:, 0], d[:, 1]))))
    if c[-1] <= step:
        return p[[0, -1]]
    n = int(c[-1] / (0.6 * step)) + 2
    wl, ph = rng.uniform(1.0, 4.0), rng.uniform(0.0, TAU)
    steps = step * np.exp(0.35 * np.sin(TAU * np.arange(n) * step / wl + ph))
    at = np.concatenate(([0.0], np.cumsum(steps)))
    at = at[at < c[-1]]
    if c[-1] - at[-1] > 0.25 * step:
        at = np.append(at, c[-1])
    else:
        at[-1] = c[-1]
    return np.stack([np.interp(at, c, p[:, 0]), np.interp(at, c, p[:, 1])], axis=1)


def apply(strokes, rng, words=None, **strength):
    """The strokes bent and resampled, in page pixels. `words` (each stroke's word number, from
    synth.ink or uji.compose) keeps joins inside a word; without it joins reach half as far."""
    c = dict(DEFAULTS, **strength)
    keep = [i for i, s in enumerate(strokes) if len(s)]
    pts = [np.asarray(strokes[i], dtype=np.float64).reshape(-1, 2)[:, :2] for i in keep]
    if not pts:
        return []
    wid = [words[i] for i in keep] if words is not None and len(words) == len(strokes) else None
    a, b, s = features.frame(pts)
    x0 = min(p[:, 0].min() for p in pts)
    # x along the line from the ink's left edge, y over the middle line (y down), in units of s.
    pts = [np.stack([(p[:, 0] - x0) / s, (p[:, 1] - a - b * p[:, 0]) / s], axis=1) for p in pts]
    width = max(p[:, 0].max() for p in pts)

    size = _wave(rng, 4.0, 20.0) if c["size"] > 0 else None
    wander = _wave(rng, 3.0, 15.0) if c["wander"] > 0 else None
    size_amp = rng.uniform(0.0, c["size"]) if size else 0.0
    wander_amp = rng.uniform(0.0, c["wander"]) if wander else 0.0
    shear = rng.normal(0.0, c["slant"]) if c["slant"] > 0 else 0.0
    stretch = float(np.exp(rng.normal(0.0, c["aspect"]))) if c["aspect"] > 0 else 1.0
    turn = np.radians(rng.normal(0.0, c["rotate"])) if c["rotate"] > 0 else 0.0
    cos, sin, cx = np.cos(turn), np.sin(turn), 0.5 * width
    bent = []
    for p in pts:
        x, y = p[:, 0], p[:, 1]
        if size:
            y = y * (1.0 + size_amp * size(x))
        if wander:
            y = y + wander_amp * wander(x)
        x = (x - shear * y) * stretch
        x, y = cx + (x - cx) * cos - y * sin, (x - cx) * sin + y * cos
        bent.append(np.stack([x, y], axis=1))
    pts = bent

    # Dots over the letters left out: short strokes well above the middle line. Marks on the
    # baseline (periods, commas, colons) say something and stay.
    if c["drop"] > 0 and len(pts) > 1:
        share = rng.uniform(0.0, c["drop"])
        out = [i for i, p in enumerate(pts)
               if not (_length(p) < c["drop_len"] and p[:, 1].mean() < -0.5 and rng.random() < share)]
        if out:
            pts = [pts[i] for i in out]
            wid = [wid[i] for i in out] if wid else None

    # Pen lifts inside a word drawn as joins, when the pen moves on to the right and not far.
    if c["join"] > 0 and len(pts) > 1:
        share = rng.uniform(0.0, c["join"])
        reach = c["join_reach"] * (1.0 if wid else 0.5)
        out, out_w = [pts[0]], [wid[0] if wid else 0]
        for i in range(1, len(pts)):
            p, prev = pts[i], out[-1]
            w = wid[i] if wid else 0
            gap = p[0] - prev[-1]
            if (w == out_w[-1] and gap[0] > -0.3 and float(np.hypot(*gap)) < reach
                    and _length(p) >= c["drop_len"] and _length(prev) >= c["drop_len"]
                    and rng.random() < share):
                out[-1] = np.concatenate([prev, _connector(prev[-1], p[0], rng), p])
            else:
                out.append(p)
                out_w.append(w)
        pts = out

    if c["spacing"]:
        lo, hi = c["spacing"]
        pts = [_respace(p, float(np.exp(rng.uniform(np.log(lo), np.log(hi)))), rng) for p in pts]
    if c["jitter"] > 0:
        j = rng.uniform(0.0, c["jitter"])
        pts = [p + rng.normal(0.0, j, p.shape) if len(p) > 1 else p for p in pts]

    if c["split"] > 0:
        out = []
        for p in pts:
            if len(p) >= 8 and rng.random() < c["split"]:
                k = int(rng.integers(2, len(p) - 4))
                out += [p[:k + 1], p[k + 1 + int(rng.integers(1, 3)):]]
            else:
                out.append(p)
        pts = out

    px = rng.uniform(18.0, 70.0)
    return [np.stack([p[:, 0] * px + 300.0, (p[:, 1] + b * p[:, 0]) * px + 900.0], axis=1) for p in pts]
