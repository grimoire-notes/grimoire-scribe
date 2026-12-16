"""Synthetic ink (issue #404): a line of text set in a single-line font and bent until it looks
written: a writer's slant, width and spacing, wandering baselines, joined letters, dots and bars
added after the word, rounded corners, a digitizer's spacing and noise.

Two hands. Hand 1 is the first one: the font's letters, joined now and then by a straight line.
Hand 2 is a joined hand that keeps hand 1's choices as some writers' choices: per writer, a share
of lowercase letters in looped and cursive forms (cursive.py) in place of the font's, letters
joined more often and by curved connecting strokes, capitals sometimes joined to the next letter,
entry and exit strokes, dots and bars made at once or after the word, and word gaps measured on
the ink that run from wide down to touching words. A writer's choices hold for the whole unit.

The output has the shape of ink read from a page file: a list of strokes, each an (n, 2) array of
x, y in page pixels, y down, in writing order. It goes through features.py as real ink does.
"""

import numpy as np

import cursive

JOIN_REACH = 1.6      # x-heights: the longest gap a join crosses
JOIN_REACH_2 = 2.2    # the same in hand 2, whose connectors also climb to ascender loops
HANDS = (1, 2)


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


def _metrics(font):
    """The font's ascender and descender, in x-heights: the top of its l and the foot of its g."""
    m = getattr(font, "_hand_metrics", None)
    if m is None:
        asc = desc = None
        if font.glyphs.get("l", ([], 0))[0]:
            asc = -min(float(s[:, 1].min()) for s in font.glyphs["l"][0])
        if font.glyphs.get("g", ([], 0))[0]:
            desc = max(float(s[:, 1].max()) for s in font.glyphs["g"][0])
        m = (asc if asc and asc > 1.2 else 1.7, desc if desc and desc > 0.3 else 0.9)
        font._hand_metrics = m
    return m


def _spacing(font):
    """The font's own gap between the letters of a word, in x-heights: the median, over every pair
    of small letters, of capitals and of digits, of the gap its advance leaves between their ink;
    at least 0 (a script face's letters touch)."""
    v = getattr(font, "_hand_spacing", None)
    if v is None:
        gaps = []
        for chars in ("abcdefghijklmnopqrstuvwxyz", "ABCDEFGHIJKLMNOPQRSTUVWXYZ", "0123456789"):
            ext = []
            for c in chars:
                strokes, adv = font.glyphs.get(c, ([], 0.0))
                if strokes:
                    lo, hi = _extent(strokes)
                    ext.append((lo, hi, adv))
            gaps += [a[2] - a[1] + b[0] for a in ext for b in ext]
        v = font._hand_spacing = max(0.0, float(np.median(gaps))) if gaps else 0.3
    return v


class Style:
    """One writer for one unit."""

    def __init__(self, font, rng, hand=1):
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
        self.hand = hand
        if hand >= 2:
            self._joined(font, rng)

    def _joined(self, font, rng):
        """Hand 2's choices. Drawn after hand 1's, so a seed's hand 1 writer is unchanged."""
        u = rng.uniform
        # Adult hands are roughly a third print, a third mixed and a third joined. A print hand
        # keeps the font's letters and hand 1's joins; a mixed one swaps a share of its letters
        # for joined forms and joins more; a joined one swaps most and joins nearly every pair.
        r = rng.random()
        if r < 0.33:
            c = 0.0
        elif r < 0.66:
            c = u(0.15, 0.7)
            self.join = max(self.join, u(0.35, 0.9))
        else:
            c = u(0.7, 1.0)
            self.join = max(self.join, u(0.8, 1.0))
        self.join_caps = u(0.0, 0.7) if rng.random() < 0.5 else 0.0
        self.curved = rng.random() < 0.8
        self.pull = u(0.45, 1.1)
        # Which lowercase letters take a joined form, and which one. Loops of e, l, b, h, k, f,
        # d and g survive longest in a hand that is otherwise print.
        self.forms = {}
        for ch, names in cursive.VARIANTS.items():
            pc = c ** 0.5 if ch in cursive.COMMON else c
            if rng.random() < pc:
                self.forms[ch] = names[int(rng.integers(0, len(names)))]
        self.mix = 0.0 if rng.random() < 0.7 else u(0.0, 0.2)
        asc, desc = _metrics(font)
        self.shape = cursive.Shape(rng, asc, desc)
        self.cgap = u(0.04, 0.3)
        self.over = rng.random() < 0.75   # joins into an oval over its top, not through it
        # Entry and exit strokes, and when the dots and bars are made.
        self.lead = 0.0 if rng.random() < 0.35 else u(0.3, 1.0)
        self.lead_len = u(0.2, 0.6)
        self.tail = 0.0 if rng.random() < 0.3 else u(0.3, 1.0)
        self.tail_len = u(0.1, 0.5)
        self.dot_now = 0.0 if rng.random() < 0.6 else u(0.2, 1.0)
        # Word gaps: hand 1's (by the font's advance) or by the ink, from wide to touching.
        self.ink_gap = rng.random() < 0.7
        self.gap = float(np.exp(u(np.log(0.2), np.log(1.4))))
        self.gap_sd = u(0.1, 0.45)
        self.touch = 0.0 if rng.random() < 0.5 else u(0.0, 0.15)
        self.run_on = 0.0 if rng.random() < 0.8 else u(0.0, 0.1)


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


def _word2(text, st, rng):
    """Hand 2: a word set from x 0. Returns its strokes in writing order, the dots and bars left
    for after it, the pen's advance, and whether its last stroke is a chain that ends the word on
    a lowercase letter (a run-on join can leave from there)."""
    font, shape = st.font, st.shape
    out, after, pending = [], [], []
    chain, prev, prev_form = None, "", None
    resume = False          # the chain is only the point the pen left to make a dot
    started = False
    last_chain = False
    x = 0.0

    def close():
        nonlocal chain, pending, resume, last_chain
        if chain is not None and not resume:
            out.append(chain)
            last_chain = True
        for s in pending:
            if rng.random() < st.delay:
                after.append(s)
            else:
                out.append(s)
                last_chain = False
        chain, pending, resume = None, [], False

    for i, ch in enumerate(text):
        name = st.forms.get(ch)
        if st.mix and rng.random() < st.mix:
            name = None if name else (cursive.VARIANTS[ch][0] if ch in cursive.VARIANTS else None)
        entry = 0
        if name:
            m, late, adv, entry = cursive.strokes(name, shape, rng)
            placed = _place(m + late, x, st, rng)
            main, late = placed[:len(m)], placed[len(m):]
            x += adv + st.cgap + st.track
            if entry and not st.over:
                main[0], entry = main[0][entry:], 0
        else:
            strokes, adv = font.glyphs[ch]
            # A few glyphs carry a stray stroke far past their advance (a ';' in two faces): it is
            # not part of the letter, and it would stretch the word's measured width.
            strokes = [s for s in strokes if s[:, 0].min() < adv + 1.0]
            placed = _place(strokes, x, st, rng)
            x += adv + st.track
            if not placed:
                prev, prev_form = ch, None
                continue
            k = _bar_or_dot(ch, placed)
            main = [s for j, s in enumerate(placed) if j not in k]
            late = [s for j, s in enumerate(placed) if j in k]
        joined = (chain is not None and ch.islower() and prev_form not in cursive.ENDS_LOW
                  and (prev.islower() or (prev.isupper() and rng.random() < st.join_caps))
                  and rng.random() < st.join
                  and np.hypot(*(main[0][0] - chain[-1])) < JOIN_REACH_2)
        if joined:
            if resume:
                # Back from the dot: the pen lands near where it left and goes on.
                chain = chain[-1:] + rng.normal(0.0, 0.03, (1, 2))
            link = cursive.connect(chain, main[0], st.pull, st.curved)
            chain = np.concatenate([chain, link, main[0][1:]])
            resume = False
        else:
            close()
            chain = main[0][entry:]
            if not started and ch.islower():
                need = name == "e_loop"
                if need or rng.random() < (st.lead if name else 0.5 * st.lead):
                    n = max(st.lead_len, 0.3) if need else st.lead_len
                    chain = np.concatenate([cursive.lead(chain, n * rng.uniform(0.7, 1.3)), chain])
        started = True
        for s in main[1:]:
            close()
            chain = s
        if late:
            if i + 1 < len(text) and rng.random() < st.dot_now:
                # The dot or bar now: the pen lifts, makes it and comes back.
                if not resume:
                    out.append(chain)
                out.extend(late)
                chain, resume = chain[-1:].copy(), True
            else:
                pending.extend(late)
        if not ch.isalpha():
            close()
        prev, prev_form = ch, name
    if (chain is not None and not resume and prev.islower() and prev_form not in cursive.ENDS_LOW
            and rng.random() < st.tail):
        chain = np.concatenate([chain, cursive.tail(chain, st.tail_len * rng.uniform(0.6, 1.4))])
    last_chain = False
    close()
    open_end = last_chain and prev.islower() and prev_form not in cursive.ENDS_LOW
    return out, after, x, open_end


def _band(strokes):
    """The left and right edge of a word's ink between its baseline and x-height."""
    pts = np.concatenate(strokes)
    band = pts[(pts[:, 1] > -1.1) & (pts[:, 1] < 0.15)]
    if not len(band):
        band = pts
    return float(band[:, 0].min()), float(band[:, 0].max())


def _extent(strokes):
    """The left and right edge of all of a word's ink."""
    pts = np.concatenate(strokes)
    return float(pts[:, 0].min()), float(pts[:, 0].max())


def _line2(text, st, rng, space):
    """Hand 2: the strokes of a line of words, and each stroke's word number (a run-on stroke
    takes its first word's). A writer with `whole` (ink's gap) measures its gaps on all of the
    ink, not only between baseline and x-height."""
    strokes, held, ids, held_ids = [], [], [], []
    x, right, open_end = 0.0, None, False
    edges = _extent if getattr(st, "whole", False) else _band
    for i, word in enumerate(text.split(" ")):
        w, after, adv, end = _word2(word, st, rng)
        ink_ = w + after
        if not ink_:
            x += adv
            continue
        run_on = (i and open_end and word[0].islower() and rng.random() < st.run_on)
        if st.ink_gap or right is None:
            lo, hi = edges(ink_)
            if right is None:
                dx = -lo
            else:
                g = st.gap * (1.0 + rng.normal(0.0, st.gap_sd))
                if run_on:
                    g = rng.uniform(0.0, 0.3)
                elif rng.random() < st.touch:
                    g = rng.uniform(-0.12, 0.06)
                dx = right + max(g, -0.15) - lo
            right = hi + dx
        else:
            x += max(0.35, space * st.space * (1.0 + rng.normal(0.0, 0.2)))
            dx = x
            right = edges(ink_)[1] + dx
        x = dx + adv
        w = [s + (dx, 0.0) for s in w]
        after = [s + (dx, 0.0) for s in after]
        if run_on:
            # Two words in one stroke: the pen does not lift between them.
            link = cursive.connect(strokes[-1], w[0], st.pull, st.curved)
            strokes[-1] = np.concatenate([strokes[-1], link, w[0][1:]])
            strokes.extend(w[1:])
            ids.extend([i] * (len(w) - 1))
        else:
            strokes.extend(held)
            ids.extend(held_ids)
            held, held_ids = [], []
            strokes.extend(w)
            ids.extend([i] * len(w))
        held.extend(after)
        held_ids.extend([i] * len(after))
        open_end = end
    return strokes + held, ids + held_ids


def ink(text, font, rng, words=None, hand=1, gap=None):
    """The strokes of `text` written once. The font must have every character of it. `hand` is
    1 or 2 (the module's notes). A list passed as `words` is filled with each stroke's word
    number; it changes nothing else, the random draws included.

    `gap` (low, high), in x-heights: the writer is hand 2's, with gaps between words of its own
    for the unit, measured on all of the ink: the font's own gap between the letters of a word
    (_spacing) and more, drawn between low and high (evenly on a log scale), varying a little from
    gap to gap, never touching and never run on. For characters written apart on a line ("a b c")
    and numbers ("3:45 pm"), where the gap is all that tells "a b" from "ab", at a tight writer's
    gaps. Without it (None) no draw is added."""
    st = Style(font, rng, 2 if gap else hand)
    if gap:
        st.ink_gap, st.whole, st.touch, st.run_on = True, True, 0.0, 0.0
        st.gap = _spacing(font) + float(np.exp(rng.uniform(np.log(gap[0]), np.log(gap[1]))))
        st.gap_sd = rng.uniform(0.05, 0.2)
    strokes, x, ids = [], 0.0, []
    space = font.glyphs[" "][1] if " " in font.glyphs else 1.0
    if st.hand >= 2:
        strokes, ids = _line2(text, st, rng, space)
    else:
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
