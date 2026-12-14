"""Joined lowercase letters for the synthetic hand (issue #404): the looped and cursive forms that
single-line fonts rarely have, as pen paths drawn from the common school and adult forms of joined
writing, and the strokes that join letters to each other.

A form is drawn in the font frame of synth.py: x-height units, baseline at y 0, y down. It starts
where a joined hand's own path for the letter starts once the connecting upstroke has arrived (the
upstroke itself is the connector, `connect`), and it ends at the letter's exit: on the baseline
heading up and right for most letters, at the x-height heading right for b, o, v and w. A writer's
proportions (`Shape`) set the loops' height and width, the e's eye, the humps' width.

Nothing here is fitted to anyone's writing: the forms are the textbook ones, bent per writer.
"""

import numpy as np

# Letters with a joined form here. Each has one or more variants; a writer picks one per letter.
VARIANTS = {
    "a": ["a"], "b": ["b_loop", "b_stick"], "c": ["c"], "d": ["d_loop", "d_stick"],
    "e": ["e_loop"], "f": ["f_loop2", "f_loop1"], "g": ["g_loop", "g_hook"],
    "h": ["h_loop", "h_stick"], "i": ["i"], "j": ["j_loop"], "k": ["k_loop", "k_knot"],
    "l": ["l_loop", "l_narrow"], "m": ["m"], "n": ["n"], "o": ["o"], "p": ["p"], "q": ["q"],
    "r": ["r_shoulder", "r_arch"], "s": ["s_point", "s_round"], "t": ["t"], "u": ["u"],
    "v": ["v"], "w": ["w"], "x": ["x"], "y": ["y_loop", "y_hook"], "z": ["z_loop", "z_plain"],
}
# The forms a hand that keeps print letters still most often loops.
COMMON = "elbhkfdg"
# Forms that end under the line on the left: the pen lifts after them.
ENDS_LOW = {"f_loop1", "g_hook", "y_hook"}
# Forms that start at the top right of an oval. A joined hand reaches them over the top, its
# connector running along the oval's top and back; `strokes` returns where that entry ends, so a
# letter that is not joined (or a writer who cuts into the oval) starts at the oval.
OVALS = {"a", "c", "d_loop", "d_stick", "g_loop", "g_hook", "o", "q"}


class Shape:
    """One writer's proportions for the joined forms."""

    def __init__(self, rng, asc, desc):
        u = rng.uniform
        self.A = float(np.clip(asc * u(0.95, 1.3), 1.45, 2.8))     # loop top, x-heights over the baseline
        self.T = float(np.clip(0.55 * (self.A - 1.0) + 1.0, 1.3, 1.9))  # t's top
        self.D = float(np.clip(desc * u(0.95, 1.35), 0.55, 1.5))   # loop bottom under the baseline
        self.lw = u(0.06, 0.22)         # half width of an ascender or descender loop
        self.eh = u(0.55, 1.0)          # the e's height
        self.ew = u(0.22, 0.42)         # the e's eye
        self.bw = u(0.7, 1.15)          # width of humps and bowls
        self.jit = u(0.0, 0.035)        # how far this writer's keypoints wander from the model


def _cr(P, k):
    """A centripetal Catmull-Rom spline through the points P, k samples per span."""
    P = np.asarray(P, dtype=np.float64)
    n = len(P)
    if n < 3:
        if n == 1:
            return P
        t = np.linspace(0.0, 1.0, k + 1)[:, None]
        return P[0] * (1 - t) + P[1] * t
    E = np.concatenate([2 * P[:1] - P[1:2], P, 2 * P[-1:] - P[-2:-1]])
    p0, p1, p2, p3 = E[:-3], E[1:-2], E[2:-1], E[3:]
    d = lambda a, b: np.maximum(np.hypot(*(b - a).T) ** 0.5, 1e-4)[:, None, None]
    t0 = np.zeros((n - 1, 1, 1))
    t1 = t0 + d(p0, p1)
    t2 = t1 + d(p1, p2)
    t3 = t2 + d(p2, p3)
    u = np.linspace(0.0, 1.0, k + 1)[1:][None, :, None]
    t = t1 + (t2 - t1) * u
    p0, p1, p2, p3 = (p[:, None, :] for p in (p0, p1, p2, p3))
    a1 = (t1 - t) / (t1 - t0) * p0 + (t - t0) / (t1 - t0) * p1
    a2 = (t2 - t) / (t2 - t1) * p1 + (t - t1) / (t2 - t1) * p2
    a3 = (t3 - t) / (t3 - t2) * p2 + (t - t2) / (t3 - t2) * p3
    b1 = (t2 - t) / (t2 - t0) * a1 + (t - t0) / (t2 - t0) * a2
    b2 = (t3 - t) / (t3 - t1) * a2 + (t - t1) / (t3 - t1) * a3
    c = (t2 - t) / (t2 - t1) * b1 + (t - t1) / (t2 - t1) * b2
    return np.concatenate([P[:1], c.reshape(-1, 2)])


def _asc(x, p, hi=None):
    """An ascender loop on a stem at x: from the upstroke, a little over the x-height, over the
    top and down the stem to just over the baseline. `hi` replaces the loop's height."""
    A = p.A if hi is None else hi
    w = p.lw
    return [(x + 0.1 + 0.6 * w, -1.05), (x + 1.7 * w + 0.03, -0.45 - 0.55 * A),
            (x + 1.2 * w + 0.02, -A + 0.25 * w), (x + 0.3 * w, -A + 0.05), (x - 0.12 * w, -A + 0.9 * w),
            (x, -0.55 - 0.4 * A), (x, -0.45), (x + 0.02, -0.12)]


def _desc(x, p, right=False):
    """A descender loop from a stem at x: down, round the bottom, back up across the stem to the
    baseline. Left-closing (g, j, y, z) or right-closing (f, q)."""
    w, D = p.lw, p.D
    s = 1.0 if right else -1.0
    return [(x, 0.25), (x - 0.02 * s, 0.75 * D), (x + 0.6 * w * s, D), (x + 1.6 * w * s, 0.8 * D),
            (x + 1.2 * w * s, 0.35 * D), (x + 0.1 * s, 0.05)]


def _bowl(x, p):
    """The oval of a, d, g, q: from its top right, round to the left and back up its right side."""
    b = p.bw
    return [(x + 0.5 * b, -0.88), (x + 0.3 * b, -1.0), (x + 0.07, -0.72), (x + 0.03, -0.3),
            (x + 0.2 * b, -0.02), (x + 0.45 * b, -0.22), (x + 0.58 * b, -0.7), (x + 0.6 * b, -1.0)]


def _hump(x, p, last):
    """One arch of h, m, n: up from the stem's foot, over, and down to the baseline."""
    b = p.bw
    pts = [(x, -0.05), (x + 0.04, -0.55), (x + 0.2 * b, -0.95), (x + 0.38 * b, -0.98),
           (x + 0.5 * b, -0.75), (x + 0.52 * b, -0.3)]
    pts += [(x + 0.55 * b, -0.03), (x + 0.75 * b, -0.1)] if last else [(x + 0.53 * b, -0.04)]
    return pts


def _exit(x, y=-0.1):
    return [(x, -0.02), (x + 0.22, y)]


def form(name, p):
    """(pieces, late, width): the form's strokes as keypoint lists (the pieces join at cusps, in
    order), the strokes a writer may add after the word (dots, bars, crosses), and the x of its
    exit."""
    b, w = p.bw, p.lw
    late = []
    if name == "a":
        bowl = _bowl(0.0, p)
        x = bowl[-1][0]
        pieces = [bowl, [(x, -1.0), (x - 0.02, -0.4), (x + 0.02, -0.04), (x + 0.25, -0.12)]]
    elif name == "b_loop" or name == "b_stick":
        if name == "b_loop":
            stem = _asc(0.08, p)
            pieces = [stem]
        else:
            pieces = [[(0.12, -1.0), (0.18, -p.A)], [(0.18, -p.A), (0.13, -0.5), (0.12, -0.1)]]
        x = pieces[-1][-1][0]
        pieces[-1] = pieces[-1] + [(x + 0.1, 0.0), (x + 0.4 * b, -0.15), (x + 0.5 * b, -0.6),
                                   (x + 0.42 * b, -0.92), (x + 0.3 * b, -0.88), (x + 0.33 * b, -0.78),
                                   (x + 0.55 * b, -0.8), (x + 0.8 * b, -0.88)]
    elif name == "c":
        pieces = [[(0.5 * b, -0.74), (0.56 * b, -0.93), (0.4 * b, -1.0), (0.15, -0.88), (0.03, -0.5),
                   (0.1, -0.08), (0.35 * b, 0.0), (0.62 * b, -0.12)]]
    elif name == "d_loop" or name == "d_stick":
        bowl = _bowl(0.0, p)
        x = bowl[-1][0]
        bowl = bowl[:-1] + [(x, -0.85)]
        if name == "d_loop":
            pieces = [bowl + [(x - 0.4 * w, -0.5 - 0.5 * p.A), (x + 0.1 * w, -p.A), (x + 0.9 * w, -p.A + 0.5 * w),
                              (x + 0.4 * w + 0.05, -1.0), (x + 0.2 * w + 0.03, -0.35),
                              (x + 0.2 * w + 0.06, -0.03), (x + 0.2 * w + 0.3, -0.12)]]
        else:
            pieces = [bowl + [(x + 0.02, -p.A)], [(x + 0.02, -p.A), (x, -0.5), (x + 0.04, -0.04), (x + 0.28, -0.12)]]
    elif name == "e_loop":
        h, e = p.eh, p.ew
        pieces = [[(0.18 + e, -0.6 * h), (0.25 + e, -0.85 * h), (0.12 + e, -h), (0.1 + 0.4 * e, -0.9 * h),
                   (0.06, -0.5 * h), (0.1, -0.12), (0.25 + 0.4 * e, 0.0), (0.4 + e, -0.12)]]
    elif name == "f_loop2" or name == "f_loop1":
        top = _asc(0.12, p)[:-1] + [(0.12, 0.0)]
        if name == "f_loop2":
            pieces = [top + _desc(0.12, p, right=True)[1:] + [(0.35 + 1.2 * w, -0.12)]]
        else:
            pieces = [top + [(0.11, 0.6 * p.D), (0.1, 0.9 * p.D)]]
            late = [[(-0.1, -1.0), (0.45, -1.02)]]
            # A single-loop f ends low under the line; it is not joined from there.
    elif name == "g_loop" or name == "g_hook":
        bowl = _bowl(0.0, p)
        x = bowl[-1][0]
        if name == "g_loop":
            pieces = [bowl, [(x, -1.0)] + _desc(x - 0.02, p) + [(x + 0.3, -0.15)]]
        else:
            pieces = [bowl, [(x, -1.0), (x, 0.4), (x - 0.1, 0.9 * p.D), (x - 0.4, p.D), (x - 0.65, 0.75 * p.D)]]
    elif name == "h_loop" or name == "h_stick":
        if name == "h_loop":
            stem = _asc(0.08, p)
        else:
            stem = [(0.12, -1.0), (0.18, -p.A)]
        x = stem[-1][0] if name == "h_loop" else 0.15
        if name == "h_stick":
            pieces = [stem, [(0.18, -p.A), (0.14, -0.5), (x, -0.02)], _hump(x, p, True)]
        else:
            pieces = [stem + [(x, -0.02)], _hump(x, p, True)]
    elif name == "i":
        pieces = [[(0.1, -0.7), (0.2, -1.0)], [(0.2, -1.0), (0.18, -0.4), (0.25, -0.03), (0.45, -0.12)]]
        late = [[(0.24, -1.55)]]
    elif name == "j_loop":
        pieces = [[(0.1, -0.7), (0.22, -1.0)], [(0.22, -1.0)] + _desc(0.22, p) + [(0.5, -0.15)]]
        late = [[(0.26, -1.55)]]
    elif name == "k_loop" or name == "k_knot":
        stem = _asc(0.08, p)
        x = stem[-1][0]
        if name == "k_knot":
            pieces = [stem + [(x, -0.02)],
                      [(x, -0.02), (x + 0.04, -0.55), (x + 0.3 * b, -0.95), (x + 0.5 * b, -0.8),
                       (x + 0.35 * b, -0.55), (x + 0.12, -0.5)],
                      [(x + 0.12, -0.5), (x + 0.38 * b, -0.42), (x + 0.48 * b, -0.08), (x + 0.7 * b, -0.12)]]
        else:
            pieces = [stem + [(x, -0.02)],
                      [(x, -0.02), (x + 0.05, -0.45), (x + 0.45 * b, -1.0)],
                      [(x + 0.45 * b, -1.0), (x + 0.1, -0.5)],
                      [(x + 0.1, -0.5), (x + 0.45 * b, -0.05), (x + 0.65 * b, -0.12)]]
    elif name == "l_loop" or name == "l_narrow":
        if name == "l_narrow":
            q = Shape.__new__(Shape)
            q.__dict__.update(p.__dict__)
            q.lw = 0.4 * p.lw
            stem = _asc(0.08, q)
        else:
            stem = _asc(0.08, p)
        x = stem[-1][0]
        pieces = [stem + [(x + 0.05, -0.02), (x + 0.3, -0.12)]]
    elif name == "m" or name == "n":
        pieces = [[(0.03, -0.7), (0.15, -0.98), (0.22, -0.85), (0.22, -0.4), (0.2, -0.04)]]
        x = 0.2
        for k in range(1 if name == "m" else 0):
            pieces.append(_hump(x, p, False))
            x = pieces[-1][-1][0]
        pieces.append(_hump(x, p, True))
    elif name == "o":
        o = 0.55 * b
        pieces = [[(o - 0.05, -0.9), (o * 0.55, -1.0), (0.05, -0.72), (0.04, -0.25), (o * 0.5, 0.0),
                   (o, -0.3), (o + 0.02, -0.75), (o - 0.12, -0.98), (o - 0.15, -0.85),
                   (o + 0.05, -0.86), (o + 0.25, -0.9)]]
    elif name == "p":
        x = 0.2
        pieces = [[(0.08, -0.7), (x, -1.0)], [(x, -1.0), (x - 0.02, 0.4), (x - 0.03, p.D)],
                  [(x - 0.03, p.D), (x - 0.01, 0.0), (x + 0.04, -0.6), (x + 0.3 * b, -0.97),
                   (x + 0.55 * b, -0.7), (x + 0.45 * b, -0.08), (x + 0.12, -0.05)],
                  [(x + 0.12, -0.05), (x + 0.4 * b, -0.04), (x + 0.65 * b, -0.12)]]
    elif name == "q":
        bowl = _bowl(0.0, p)
        x = bowl[-1][0]
        pieces = [bowl, [(x, -1.0)] + _desc(x, p, right=True) + [(x + 0.35, -0.15)]]
    elif name == "r_shoulder":
        r = 0.4 * b
        pieces = [[(0.08, -0.7), (0.15, -1.08)],
                  [(0.15, -1.08), (0.15 + 0.5 * r, -0.96), (0.15 + r, -1.0)],
                  [(0.15 + r, -0.98), (0.12 + r, -0.5), (0.15 + r, -0.03), (0.4 + r, -0.12)]]
    elif name == "r_arch":
        pieces = [[(0.08, -0.7), (0.15, -1.0)], [(0.15, -1.0), (0.14, -0.4), (0.13, -0.02)],
                  [(0.13, -0.02), (0.17, -0.6), (0.3 * b + 0.1, -0.97), (0.55 * b + 0.1, -0.88)]]
    elif name == "s_point" or name == "s_round":
        s = 0.42 * b
        if name == "s_point":
            pieces = [[(0.06, -0.6), (0.18, -1.05)],
                      [(0.18, -1.05), (0.25 + 0.4 * s, -0.65), (0.15 + s, -0.32), (0.1 + 0.7 * s, -0.03),
                       (0.06, -0.1)],
                      [(0.08, -0.12), (0.15 + 0.6 * s, -0.03), (0.4 + s, -0.12)]]
        else:
            pieces = [[(0.12 + s, -0.9), (0.08 + 0.6 * s, -1.0), (0.08, -0.82), (0.15 + 0.4 * s, -0.5),
                       (0.12 + s, -0.25), (0.05 + 0.6 * s, -0.0), (0.02, -0.12)]]
    elif name == "t":
        pieces = [[(0.08, -0.65), (0.2, -p.T)], [(0.2, -p.T), (0.18, -0.4), (0.25, -0.03), (0.48, -0.12)]]
        late = [[(-0.02, -0.98), (0.5, -1.02)]]
    elif name == "u" or name == "w":
        u = 0.4 * b
        pieces = [[(0.08, -0.7), (0.18, -1.0)],
                  [(0.18, -1.0), (0.16, -0.35), (0.2 + 0.5 * u, -0.01), (0.2 + u, -0.3), (0.22 + u, -1.0)]]
        x = 0.22 + u
        if name == "u":
            pieces.append([(x, -1.0), (x - 0.01, -0.35), (x + 0.04, -0.03), (x + 0.26, -0.12)])
        else:
            pieces.append([(x, -1.0), (x - 0.01, -0.35), (x + 0.5 * u, -0.01), (x + u, -0.4),
                           (x + u + 0.02, -0.95), (x + u - 0.1, -0.85), (x + u + 0.25, -0.9)])
    elif name == "v":
        v = 0.45 * b
        pieces = [[(0.03, -0.7), (0.12, -0.98), (0.2, -0.75), (0.15 + 0.6 * v, -0.02)],
                  [(0.15 + 0.6 * v, -0.02), (0.15 + v, -0.6), (0.18 + v, -1.0), (0.08 + v, -0.88),
                   (0.3 + v, -0.9), (0.5 + v, -0.92)]]
    elif name == "x":
        v = 0.5 * b
        pieces = [[(0.03, -0.7), (0.12, -0.98), (0.2, -0.85), (0.15 + 0.6 * v, -0.15),
                   (0.25 + v, -0.03), (0.45 + v, -0.12)]]
        late = [[(0.25 + v, -1.0), (0.05, 0.0)]]
    elif name == "y_loop" or name == "y_hook":
        u = 0.4 * b
        pieces = [[(0.03, -0.7), (0.12, -0.98), (0.17, -0.7), (0.16, -0.3), (0.2 + 0.5 * u, -0.01),
                   (0.2 + u, -0.35), (0.22 + u, -1.0)]]
        x = 0.22 + u
        if name == "y_loop":
            pieces.append([(x, -1.0)] + _desc(x - 0.02, p) + [(x + 0.3, -0.15)])
        else:
            pieces.append([(x, -1.0), (x, 0.4), (x - 0.1, 0.9 * p.D), (x - 0.4, p.D), (x - 0.65, 0.75 * p.D)])
    elif name == "z_loop" or name == "z_plain":
        z = 0.45 * b
        if name == "z_loop":
            pieces = [[(0.04, -0.7), (0.18, -0.98), (0.12 + z, -0.95), (0.15 + 0.8 * z, -0.55),
                       (0.12 + 0.3 * z, -0.12), (0.06, -0.06), (0.15 + 0.5 * z, 0.0)] + _desc(0.15 + 0.5 * z, p)[1:]
                      + [(0.3 + z, -0.12)]]
        else:
            pieces = [[(0.04, -0.95), (0.2 + z, -1.0)], [(0.2 + z, -1.0), (0.04, -0.02)],
                      [(0.04, -0.02), (0.3 + z, -0.02), (0.45 + z, -0.1)]]
    else:
        raise KeyError(name)
    if name in OVALS:
        # The joined entry to an oval: up to its top left, along the top, and back.
        x0, y0 = pieces[0][0]
        pieces.insert(0, [(min(0.12 + 0.1 * b, x0 - 0.15), -0.97), (x0, y0)])
    return pieces, late, pieces[-1][-1][0]


def strokes(name, p, rng, k=6):
    """A form drawn once: (main strokes, late strokes, exit x, entry): the writer's keypoints
    wander a little each time. `entry` is the index in the first stroke where an oval's
    over-the-top entry ends (0 for other forms)."""
    pieces, late, width = form(name, p)
    j = p.jit
    out = []
    shift = None
    for piece in pieces:
        P = np.asarray(piece, dtype=np.float64)
        P = P + rng.normal(0.0, j, P.shape)
        if shift is not None:
            P[0] = shift        # the cusp: the piece starts where the last one ended
        c = _cr(P, k)
        out.append(c if not out else c[1:])
        shift = c[-1]
    entry = len(out[0]) - 1 if name in OVALS else 0
    main = [np.concatenate(out)]
    dots = [np.asarray(s, dtype=np.float64) + rng.normal(0.0, j, (len(s), 2)) for s in late]
    dots = [_cr(s, 2) if len(s) > 1 else s for s in dots]
    return main, dots, width, entry


def _dir(s, end, reach=0.15):
    """The unit direction the pen moves in at a stroke's start or end, measured over `reach`."""
    if len(s) < 2:
        return None
    pts = s[::-1] if end else s
    d = np.hypot(*(pts[1:] - pts[:-1]).T)
    c = np.cumsum(d)
    i = int(min(np.searchsorted(c, reach), len(pts) - 2)) + 1
    v = (pts[0] - pts[i]) if end else (pts[i] - pts[0])
    n = np.hypot(*v)
    return v / n if n > 1e-9 else None


def hermite(p0, m0, p1, m1, n):
    """A cubic from p0 to p1 leaving along m0 and arriving along m1, n points after p0."""
    t = np.linspace(0.0, 1.0, n + 1)[1:, None]
    t2, t3 = t * t, t * t * t
    return ((2 * t3 - 3 * t2 + 1) * p0 + (t3 - 2 * t2 + t) * m0 + (-2 * t3 + 3 * t2) * p1
            + (t3 - t2) * m1)


def connect(a, b, pull, curved=True):
    """The connecting stroke from the end of stroke a to the start of stroke b: the points between
    them (b's first point included), a smooth curve that leaves a the way the pen was moving and
    arrives along b's first direction, or a straight line."""
    p0, p1 = a[-1], b[0]
    chord = p1 - p0
    L = float(np.hypot(*chord))
    if not curved or L < 1e-6:
        return b[:1].copy()
    m0, m1 = _dir(a, True), _dir(b, False)
    u = chord / L
    m0 = u if m0 is None else m0 * 0.65 + u * 0.35
    m1 = u if m1 is None else m1 * 0.75 + u * 0.25
    n = max(2, int(L / 0.08))
    return hermite(p0, m0 * pull * L, p1, m1 * 0.8 * pull * L, n)


def lead(s, length, up=0.6):
    """A lead-in: the upstroke that brings the pen to stroke s's first point from below and left."""
    p1 = s[0]
    m1 = _dir(s, False)
    if m1 is None:
        m1 = np.array([0.6, -0.8])
    back = m1 * 0.5 + np.array([0.75, -up]) / np.hypot(0.75, up) * 0.5
    back = back / max(np.hypot(*back), 1e-9)
    p0 = p1 - back * length
    p0[1] = min(p0[1], 0.05)
    n = max(2, int(length / 0.08))
    return np.concatenate([p0[None], hermite(p0, back * length, p1, m1 * length, n)[:-1]])


def tail(s, length, rise=0.7):
    """An exit stroke: the flick past the last letter of a word, up and to the right."""
    m0 = _dir(s, True)
    if m0 is None:
        return s[-1:][:0]
    v = m0 * 0.5 + np.array([1.0, -rise]) / np.hypot(1.0, rise) * 0.5
    v = v / max(np.hypot(*v), 1e-9)
    p1 = s[-1] + v * length
    n = max(2, int(length / 0.08))
    return hermite(s[-1], m0 * length, p1, v * length, n)
