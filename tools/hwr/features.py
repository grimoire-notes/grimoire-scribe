"""Feature spec v1: ink to the recognizer's input (issue #404). README.md has the reasons.

This file is the reference for the on-device runtime, which must give the same numbers. It is
written step by step in plain arithmetic for that reason: no library call here does anything a few
lines of Rust would not.

Input: a unit of ink, the strokes of one written line or of a part of one (a word, a few words), in
reading order by word and in writing order inside a word. A stroke is an (n, 2) array of x, y in
page pixels, y down. Pressure, tilt and time are not used.

Output: an (T, 4) float32 array, one row per resampled point:
    0  dx   inside a stroke: the step from the previous point, in resampling steps (a unit vector,
            shorter for a stroke's last point). At a stroke's first point: the jump from the
            previous stroke's last point, in units of the scale s, each component held to -4..4.
            0 at the unit's first point.
    1  dy   the same, for y
    2  up   1 at a stroke's first point (the pen came here in the air), else 0
    3  yr   the point's height over the unit's middle line, in units of s, held to -3..3
"""

import numpy as np

SPEC_VERSION = 1
N_FEATURES = 4
STEP = 0.125          # the resampling step, in units of s
JUMP_MAX = 4.0
YR_MAX = 3.0
SKEW_FROM = 3.0       # a unit this many times wider than tall starts to have its slope removed
SKEW_FULL = 8.0       # and this wide, all of it
SKEW_MAX = 0.3


def _segments(strokes):
    """Midpoints and lengths of every pen-down segment."""
    mx, my, ln = [], [], []
    for s in strokes:
        if len(s) < 2:
            continue
        d = s[1:] - s[:-1]
        seg = np.sqrt(d[:, 0] ** 2 + d[:, 1] ** 2)
        mid = (s[1:] + s[:-1]) * 0.5
        mx.append(mid[:, 0]); my.append(mid[:, 1]); ln.append(seg)
    if not ln:
        return np.zeros(0), np.zeros(0), np.zeros(0)
    return np.concatenate(mx), np.concatenate(my), np.concatenate(ln)


def _wquantile(v, w, q):
    """The value below which a fraction q of the weight lies (v sorted by the caller)."""
    c = np.cumsum(w)
    i = int(np.searchsorted(c, q * c[-1], side="left"))
    return v[min(i, len(v) - 1)]


def frame(strokes):
    """The unit's frame: (a, b, s). A point's height is y - (a + b * x), in units of s."""
    pts = np.concatenate(strokes)
    x0, y0 = pts[:, 0].min(), pts[:, 1].min()
    w, h = pts[:, 0].max() - x0, pts[:, 1].max() - y0
    mx, my, ln = _segments(strokes)
    total = ln.sum() if len(ln) else 0.0
    if total <= 0.0:
        # Dots only: no length to measure. The middle is the mean, the scale the larger side.
        return float(pts[:, 1].mean()), 0.0, float(max(w, h, 1.0))
    # The slope of the line of writing: a least-squares line through the ink, by length. A short
    # unit says little about the slope ("fly" leans by its letters, not by its line), so the
    # slope counts only as the unit gets wide.
    b = 0.0
    if h > 0.0 and w > SKEW_FROM * h:
        cx, cy = (mx * ln).sum() / total, (my * ln).sum() / total
        var = (ln * (mx - cx) ** 2).sum()
        if var > 0.0:
            b = (ln * (mx - cx) * (my - cy)).sum() / var
            b = max(-SKEW_MAX, min(SKEW_MAX, b))
            b *= min(1.0, (w / h - SKEW_FROM) / (SKEW_FULL - SKEW_FROM))
    r = my - b * mx
    order = np.argsort(r, kind="stable")
    r, lw = r[order], ln[order]
    a = _wquantile(r, lw, 0.5)
    # The scale: the spread of the ink's height between its 10th and 90th percentile by length.
    # For a line of mixed letters this is a little over the x-height.
    s = _wquantile(r, lw, 0.9) - _wquantile(r, lw, 0.1)
    s = max(s, 0.25 * h, 1.0)
    return float(a), float(b), float(s)


def _resample(s, step):
    """Points along a polyline at 0, step, 2 * step, ... of its length, and its last point when
    more than half a step is left over. A stroke shorter than half a step is one point."""
    if len(s) < 2:
        return s[:1]
    d = s[1:] - s[:-1]
    c = np.concatenate(([0.0], np.cumsum(np.sqrt(d[:, 0] ** 2 + d[:, 1] ** 2))))
    total = c[-1]
    k = int(total / step)
    at = np.arange(k + 1) * step
    out = np.stack([np.interp(at, c, s[:, 0]), np.interp(at, c, s[:, 1])], axis=1)
    if total - k * step > 0.5 * step:
        out = np.concatenate([out, s[-1:]])
    return out


def features(strokes, scale=None):
    """The feature rows of a unit of ink. `scale` replaces the unit's own s when the caller knows
    the line's (a word cut out of a line it has measured)."""
    strokes = [np.asarray(s, dtype=np.float64).reshape(-1, 2) for s in strokes if len(s)]
    if not strokes:
        return np.zeros((0, N_FEATURES), dtype=np.float32)
    a, b, s = frame(strokes)
    if scale is not None:
        s = float(scale)
    step = STEP * s
    rows = []
    prev = None
    for st in strokes:
        st = st.copy()
        st[:, 1] -= a + b * st[:, 0]
        pts = _resample(st, step)
        n = len(pts)
        f = np.zeros((n, N_FEATURES))
        if prev is not None:
            f[0, 0] = max(-JUMP_MAX, min(JUMP_MAX, (pts[0, 0] - prev[0]) / s))
            f[0, 1] = max(-JUMP_MAX, min(JUMP_MAX, (pts[0, 1] - prev[1]) / s))
        f[0, 2] = 1.0
        if n > 1:
            f[1:, 0:2] = (pts[1:] - pts[:-1]) / step
        f[:, 3] = np.clip(pts[:, 1] / s, -YR_MAX, YR_MAX)
        rows.append(f)
        prev = pts[-1]
    return np.concatenate(rows).astype(np.float32)
