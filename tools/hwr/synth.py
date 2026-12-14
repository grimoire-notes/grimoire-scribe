"""Synthetic ink (issue #404): a line of text set in a single-line font and bent until it looks
written: a writer's slant, width and spacing, wandering baselines, joined letters, dots and bars
added after the word, rounded corners, a digitizer's spacing and noise.

The output has the shape of ink read from a page file: a list of strokes, each an (n, 2) array of
x, y in page pixels, y down, in writing order. It goes through features.py as real ink does.
"""

import numpy as np

JOIN_REACH = 1.6      # x-heights: the longest gap a join crosses


def _bar_or_dot(ch, strokes):
    """The indexes of a glyph's strokes a hand may add after the word: i's and j's dot, t's and
    f's bar."""
    if len(strokes) < 2:
        return set()
    if ch in "ij":
        size = [float(np.ptp(s[:, 0]) + np.ptp(s[:, 1])) for s in strokes]
        return {int(np.argmin(size))}
    if ch in "tf":
        k = len(strokes) - 1
        s = strokes[k]
        if np.ptp(s[:, 0]) > 1.5 * np.ptp(s[:, 1]):
            return {k}
    return set()


def _chaikin(s, w):
    """Corner cutting: each corner is replaced by two points a fraction w along its sides."""
    if len(s) < 3:
        return s
    p, q = s[:-1], s[1:]
    a = p + (q - p) * w
    b = p + (q - p) * (1 - w)
    out = np.empty((2 * len(p), 2))
    out[0::2], out[1::2] = a, b
    return np.concatenate([s[:1], out[1:-1], s[-1:]])


def _respace(s, step):
    d = s[1:] - s[:-1]
    c = np.concatenate(([0.0], np.cumsum(np.hypot(d[:, 0], d[:, 1]))))
    if c[-1] < step:
        return s[[0, -1]] if c[-1] > 0 else s[:1]
    at = np.linspace(0.0, c[-1], int(c[-1] / step) + 2)
    return np.stack([np.interp(at, c, s[:, 0]), np.interp(at, c, s[:, 1])], axis=1)


class Style:
    """One writer for one unit."""

    def __init__(self, font, rng):
        u, n = rng.uniform, rng.normal
        self.font = font
        self.slant = float(np.clip(n(0.12, 0.22), -0.45, 0.8))
        self.xscale = u(0.75, 1.35)
        self.track = n(0.0, 0.07)
        self.space = u(0.55, 1.9)
        self.asc = u(0.7, 1.3)
        self.desc = u(0.7, 1.3)
        self.slope = n(0.0, 0.025)
        self.glyph_size = u(0.0, 0.09)
        self.glyph_dy = u(0.0, 0.07)
        self.glyph_dx = u(0.0, 0.05)
        self.glyph_rot = u(0.0, 0.05)
        script = font.script
        r = rng.random()
        self.join = u(0.6, 1.0) if script and r < 0.8 else (0.0 if r < 0.45 else u(0.0, 0.7))
        self.delay = 0.0 if rng.random() < 0.5 else u(0.0, 1.0)
        self.round = int(rng.integers(0, 3))
        self.round_w = u(0.18, 0.3)
        self.warp = [(u(0.0, 0.07), u(2.0, 9.0), u(0, 6.283), u(0.0, 0.07), u(2.0, 9.0), u(0, 6.283))
                     for _ in range(2)]
        self.raw_step = u(0.04, 0.12)
        self.noise = u(0.0, 0.014)
        self.split = 0.03
        self.reverse = 0.03
        self.px = u(18.0, 70.0)
        self.origin = np.array([u(100.0, 1200.0), u(150.0, 2300.0)])


def _place(strokes, x, st, rng):
    s = 1.0 + rng.normal(0.0, st.glyph_size)
    rot = rng.normal(0.0, st.glyph_rot)
    c, sn = np.cos(rot), np.sin(rot)
    m = np.array([[c * s, sn * s], [-sn * s, c * s]])
    off = np.array([x + rng.normal(0.0, st.glyph_dx), rng.normal(0.0, st.glyph_dy)])
    return [g @ m + off for g in strokes]


def _word(text, x, st, rng):
    """A word's strokes in writing order and the pen's x after it."""
    font = st.font
    out, at_end, pending = [], [], []
    chain, prev = None, ""

    def close():
        nonlocal chain, pending
        if chain is not None:
            out.append(chain)
        for s in pending:
            (at_end if rng.random() < st.delay else out).append(s)
        chain, pending = None, []

    for ch in text:
        strokes, adv = font.glyphs[ch]
        placed = _place(strokes, x, st, rng)
        x += adv + st.track
        if not placed:
            prev = ch
            continue
        late = _bar_or_dot(ch, placed)
        main = [s for i, s in enumerate(placed) if i not in late]
        joined = (chain is not None and prev.islower() and ch.islower()
                  and rng.random() < st.join
                  and np.hypot(*(main[0][0] - chain[-1])) < JOIN_REACH)
        if joined:
            chain = np.concatenate([chain, main[0]])
        else:
            close()
            chain = main[0]
        for s in main[1:]:
            close()
            chain = s
        pending.extend(s for i, s in enumerate(placed) if i in late)
        if not ch.islower():
            close()
        prev = ch
    close()
    return out + at_end, x


def ink(text, font, rng, words=None):
    """The strokes of `text` written once. The font must have every character of it. A list passed
    as `words` is filled with each stroke's word number (augment.py joins strokes only inside a
    word); it changes nothing else, the random draws included."""
    st = Style(font, rng)
    strokes, x, ids = [], 0.0, []
    space = font.glyphs[" "][1] if " " in font.glyphs else 1.0
    for i, word in enumerate(text.split(" ")):
        if i:
            x += max(0.35, space * st.space * (1.0 + rng.normal(0.0, 0.2)))
        w, x = _word(word, x, st, rng)
        strokes.extend(w)
        ids.extend([i] * len(w))
    out, out_ids = [], []
    for s, wid in zip(strokes, ids):
        s = s.copy()
        for _ in range(st.round):
            s = _chaikin(s, st.round_w)
        x, y = s[:, 0], s[:, 1]
        # Taller or shorter ascenders and descenders than the font's.
        y = np.where(y < -1.0, -1.0 + (y + 1.0) * st.asc, np.where(y > 0.0, y * st.desc, y))
        x = x * st.xscale
        for ax, lx, px, ay, ly, py in st.warp:
            x = x + ax * np.sin(6.283185 * s[:, 0] / lx + px + 0.7 * y)
            y = y + ay * np.sin(6.283185 * s[:, 0] / ly + py)
        x = x - st.slant * y
        y = y + st.slope * x
        s = np.stack([x, y], axis=1)
        s = _respace(s, st.raw_step)
        if len(s) > 1:
            s = s + rng.normal(0.0, st.noise, s.shape)
        elif rng.random() < 0.5:
            # A dot is rarely one sample: the pen rests and moves a little.
            k = int(rng.integers(2, 5))
            s = s + np.cumsum(rng.normal(0.0, 0.02, (k, 2)), axis=0)
        if len(s) > 6 and rng.random() < st.split:
            k = int(rng.integers(2, len(s) - 2))
            parts = [s[:k + 1], s[k:]]
        else:
            parts = [s]
        for p in parts:
            if rng.random() < st.reverse:
                p = p[::-1]
            out.append(p * st.px + st.origin)
            out_ids.append(wid)
    if words is not None:
        words[:] = out_ids
    return out


def pick_font(text, fonts, rng):
    for _ in range(20):
        f = fonts[rng.integers(0, len(fonts))]
        if f.has(text):
            return f
    return None
