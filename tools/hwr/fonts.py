"""Single-line SVG fonts as pen trajectories (issue #404).

An SVG 1.1 font file holds one open path per glyph. This reads the paths of the printable ASCII
glyphs and returns them as polylines in x-height units, y down, baseline at 0: the frame the ink
synthesizer (synth.py) works in. Only the path commands these fonts use are read: M, L, C and Z,
absolute.
"""

import html
import os
import re

import numpy as np

NUM = re.compile(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?")
TOKEN = re.compile(r"[MLCZ]|" + NUM.pattern)
GLYPH = re.compile(r"<glyph\s+([^>]*?)/?>", re.S)

# Fonts left out of training: blackletter and doubled-line faces, whose strokes are an engraver's
# and not a hand's, and a capitals-only face.
EXCLUDED = {
    "HersheyGothEnglish", "HersheyGothGerman", "HersheyGothItalian",
    "HersheySerifBold", "HersheySerifBoldItalic", "HersheySansMed", "HersheyScriptMed",
    "HersheySerifMed", "HersheySerifMedItalic", "EMSMistyNight", "EMSSpaceRocks",
}

# Faces whose lowercase letters are drawn to be joined.
SCRIPT = {
    "EMSAllure", "EMSBird", "EMSBirdSwashCaps", "EMSBrush", "EMSCapitol", "EMSDecorousScript",
    "EMSFelix", "EMSInvite", "EMSLeague", "EMSLittlePrincess", "EMSNeato", "EMSPepita",
    "EMSQwandry", "EMSSociety", "EMSSwiss", "HersheyScript1",
}

CURVE_STEPS = 8


def _attr(attrs, name):
    m = re.search(r'(?:^|\s)' + name + r'="([^"]*)"', attrs)
    return m.group(1) if m else None


def _path(d):
    """An SVG path (M, L, C, Z) as a list of polylines, each a list of (x, y)."""
    strokes, cur, start = [], [], None
    toks = TOKEN.findall(d)
    i, cmd = 0, None
    def num():
        nonlocal i
        v = float(toks[i])
        i += 1
        return v
    while i < len(toks):
        t = toks[i]
        if t in "MLCZ":
            cmd = t
            i += 1
            if cmd == "Z":
                if cur and start is not None:
                    cur.append(start)
                continue
        if cmd == "M":
            if cur:
                strokes.append(cur)
            p = (num(), num())
            cur, start, cmd = [p], p, "L"
        elif cmd == "L":
            cur.append((num(), num()))
        elif cmd == "C":
            p0 = cur[-1]
            p1, p2, p3 = (num(), num()), (num(), num()), (num(), num())
            for k in range(1, CURVE_STEPS + 1):
                u = k / CURVE_STEPS
                a, b, c, e = (1 - u) ** 3, 3 * u * (1 - u) ** 2, 3 * u * u * (1 - u), u ** 3
                cur.append((a * p0[0] + b * p1[0] + c * p2[0] + e * p3[0],
                            a * p0[1] + b * p1[1] + c * p2[1] + e * p3[1]))
        else:
            raise ValueError("path command not read: %r" % t)
    if cur:
        strokes.append(cur)
    return strokes


class Font:
    """glyphs[ch] = (strokes, advance): strokes a list of (n, 2) float arrays, x-height 1, y down."""

    def __init__(self, path):
        self.name = os.path.splitext(os.path.basename(path))[0]
        self.script = self.name in SCRIPT
        text = open(path, encoding="utf-8").read()
        font = re.search(r"<font\s+([^>]*)>", text, re.S).group(1)
        default_adv = float(_attr(font, "horiz-adv-x") or 0)
        raw = {}
        for m in GLYPH.finditer(text):
            attrs = m.group(1)
            uni = _attr(attrs, "unicode")
            if uni is None:
                continue
            ch = html.unescape(uni)
            if len(ch) != 1 or not 32 <= ord(ch) < 127 or ch in raw:
                continue
            adv = _attr(attrs, "horiz-adv-x")
            d = _attr(attrs, "d")
            raw[ch] = (_path(d) if d else [], float(adv) if adv else default_adv)
        # The declared x-height is a placeholder in these files, so it is measured: the height of
        # the flat-topped lowercase letters above the baseline.
        tops = [max(p[1] for s in raw[c][0] for p in s) for c in "xvwz" if c in raw and raw[c][0]]
        if not tops:
            raise ValueError("%s: no lowercase letters to measure" % self.name)
        xh = float(np.median(tops))
        self.glyphs = {}
        for ch, (strokes, adv) in raw.items():
            out = []
            for s in strokes:
                a = np.asarray(s, dtype=np.float64) / xh
                a[:, 1] = -a[:, 1]
                out.append(a)
            self.glyphs[ch] = (out, adv / xh)

    def has(self, text):
        return all(c in self.glyphs for c in text)


def load_fonts(folder):
    fonts = []
    for name in sorted(os.listdir(folder)):
        if name.endswith(".svg") and name[:-4] not in EXCLUDED:
            fonts.append(Font(os.path.join(folder, name)))
    if not fonts:
        raise SystemExit("no fonts in %s: run fetch_data.py first" % folder)
    return fonts
