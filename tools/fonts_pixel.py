#!/usr/bin/env python3
"""The pixel fonts of Settings > Font: makes assets/Cozette-Regular.ttf and assets/creep2-Regular.ttf
from the two projects' own bitmap files, with each project's MIT license text beside it (#628).

For the maintainer, through `make fonts-subset` (assets/README.md), which runs it after the Classic
fonts. It needs fontTools 4.68.0 (python3 -m pip install fonttools==4.68.0, best in a venv outside
the repo: the committed fonts are what that version writes, and another may write other bytes); the
gate never runs it.

  1. Downloads, once, into the cache folder: each font's BDF file and its LICENSE, at a release's tag
     or a commit, and checks each file against its SHA-256.
  2. Reads the BDF: each character's bitmap, placed in the font's cell. The cell (its width, the rows
     above and below the baseline) must be the one written below.
  3. Traces each bitmap into outlines, 100 font units a design pixel: every region of ink that hangs
     together by its sides has its boundary traced once, clockwise, and the holes in it the other way,
     with a point at each corner and none in the middle of a straight run. So no two outlines share a
     side, and a browser, which draws the share pages with these fonts smoothed, shows no seam between
     two pixels. Two pixels that touch at a corner alone are two outlines that meet in a point.
  4. Writes a font of them: the em and the line are the cell's rows (Cozette 1300, creep2 1100), every
     advance the cell's width. It has the text Grimoire's screens draw, as much of it as the source has,
     the same subset as the Classic fonts': Basic Latin, Latin-1, Latin Extended-A, General
     Punctuation, the euro, the minus sign, the arrows and the replacement character. A letter the source
     has at the wrong code point is left out (`skip` below). No kerning, no hinting, no glyph names; the
     dates in it are fixed (STAMP), so the same bytes come out every time.
  5. Checks the result: every character every family must have is there, but for the ones named in `lacks`
     (Terminess draws them); each glyph's outlines, filled again on the grid, are its bitmap, no side of
     a pixel is in them twice, and no point is in the middle of a straight run.

With --verify it writes nothing: it makes both fonts in memory and fails unless each file already in the
output folder matches byte for byte (the same fontTools version makes the same bytes).
"""
import argparse
import hashlib
import io
import os
import shutil
import subprocess
import sys
import tempfile
import urllib.request

# Each font: the files' stem here, the bitmap file and the license with their SHA-256, the cell (its width,
# the rows above and below the baseline, in design pixels), its small letters' and capitals' heights
# (`x_cap`), the version the source names, the license's copyright line and the project's address; the
# characters every family must have that it lacks, and those of its own that are left out.
FONTS = [
    {
        "stem": "Cozette",
        "family": "Cozette",
        "at": "v.1.30.0",  # the release's tag
        "bdf": "https://github.com/the-moonwitch/Cozette/releases/download/v.1.30.0/cozette.bdf",
        "bdf_sha256": "8d740166af3a14053773ac7a8846bf288c8818a44f73ab28d4725d91b03a5639",
        "license": "https://raw.githubusercontent.com/the-moonwitch/Cozette/v.1.30.0/LICENSE",
        "license_sha256": "5d7f0dad37ceef2dc1e9c23e85fbf18629c4eaffe9a919fa4f5b618b46766d23",
        "cell": (6, 10, 3),
        "x_cap": (6, 8),
        "version": "1.300",
        "copyright": "Copyright (c) 2020, Ines <ines@moonwit.ch>",
        "home": "https://github.com/the-moonwitch/Cozette",
        "lacks": [],
        "skip": [],
    },
    {
        "stem": "creep2",
        "family": "creep2",
        "at": "69dc0de03d89f31b8074981cec0be45d4aceb245",
        "bdf": "https://raw.githubusercontent.com/raymond-w-ko/creep2/69dc0de03d89f31b8074981cec0be45d4aceb245/creep2-11.bdf",
        "bdf_sha256": "0afba9619f9a425c259fe26041c9ccdae46dc7f68f6df3e41a87e1ad84feae93",
        "license": "https://raw.githubusercontent.com/raymond-w-ko/creep2/69dc0de03d89f31b8074981cec0be45d4aceb245/LICENSE",
        "license_sha256": "70d46ec83de739e634fa9629891320ff87390ef92a27b78008233a43d7d906e0",
        "cell": (5, 9, 2),
        "x_cap": (5, 7),
        "version": "1.0.0",
        "copyright": "Copyright (c) 2014 Romeo Van Snick",
        "home": "https://github.com/raymond-w-ko/creep2",
        "lacks": [0x153],
        # (R and r with a cedilla: the source draws them with a caron, which is another letter)
        "skip": [0x156, 0x157],
    },
]
# Font units a design pixel (rust/src/font.rs's K_UNIT).
UNIT = 100
# The dates in the fonts: 2026-01-01 00:00 UTC, in seconds since 1904, fixed so the bytes never change.
STAMP = 3850070400
# The subset, as tools/fonts_classic.py's UNICODES: Basic Latin, Latin-1, Latin Extended-A, General
# Punctuation; the euro, the arrows, the minus sign, the replacement character.
UNICODES = (list(range(0x20, 0x7F)) + list(range(0xA0, 0x180)) + list(range(0x2000, 0x2070))
            + [0x20AC, 0x2190, 0x2191, 0x2192, 0x2193, 0x2212, 0xFFFD])
# What every family must have, as tools/fonts_classic.py's REQUIRED (a family's `lacks` aside).
REQUIRED = (list(range(0x20, 0x7F)) + [ord(c) for c in
            "\u00a1\u00a3\u00ab\u00b0\u00b7\u00bb\u00bf\u00c1\u00c9\u00cd\u00d1\u00d3\u00d7\u00da\u00dc"
            "\u00df\u00e0\u00e1\u00e2\u00e3\u00e4\u00e5\u00e6\u00e7\u00e8\u00e9\u00ea\u00eb\u00ec\u00ed"
            "\u00ee\u00ef\u00f1\u00f2\u00f3\u00f4\u00f5\u00f6\u00f8\u00f9\u00fa\u00fb\u00fc\u0153"
            "\u2019\u2026\u2039\u203a\u20ac\u2212"])
# The fontTools that made the committed fonts: --verify matches them byte for byte with it.
FONTTOOLS = "4.68.0"


def fail(msg):
    sys.exit("fonts-pixel: " + msg)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def fetch(cache, fam, url, want):
    """A file of the font's project: downloaded into the cache once, checked by SHA-256."""
    os.makedirs(cache, exist_ok=True)
    path = os.path.join(cache, "%s-%s-%s" % (fam["stem"], fam["at"][:12], url.rsplit("/", 1)[1]))
    if not os.path.exists(path):
        part = path + ".part"
        print("fonts-pixel: downloading %s" % url)
        if shutil.which("curl"):
            subprocess.run(["curl", "-fsSL", "--retry", "3", "-o", part, url], check=True)
        else:
            with urllib.request.urlopen(url) as r, open(part, "wb") as out:
                shutil.copyfileobj(r, out)
        os.replace(part, path)
    with open(path, "rb") as f:
        data = f.read()
    if sha256(data) != want:
        fail("%s is not the expected download (SHA-256 %s, expected %s); delete it to fetch it again"
             % (path, sha256(data), want))
    return data


def read_bdf(data, fam):
    """The BDF's characters: code point to (its advance in pixels, the set of its inked pixels), a pixel
    being (x, y) with y counted up from the baseline (0: the row that stands on it)."""
    glyphs = {}
    props = {}
    enc = adv = box = rows = None
    for line in data.decode("latin-1").splitlines():
        t = line.split()
        if not t:
            continue
        if rows is not None and t[0] != "ENDCHAR":
            rows.append(t[0])
        elif t[0] in ("FONT_ASCENT", "FONT_DESCENT"):
            props[t[0]] = int(t[1])
        elif t[0] == "FONT_VERSION":
            props[t[0]] = t[1].strip('"')
        elif t[0] == "STARTCHAR":
            enc = adv = box = None
        elif t[0] == "ENCODING":
            enc = int(t[1])
        elif t[0] == "DWIDTH":
            adv = int(t[1])
        elif t[0] == "BBX":
            box = [int(v) for v in t[1:5]]
        elif t[0] == "BITMAP":
            rows = []
        elif t[0] == "ENDCHAR":
            w, h, x0, y0 = box
            if len(rows) != h:
                fail("%s: U+%04X has %d rows, not %d" % (fam["stem"], enc, len(rows), h))
            ink = set()
            for r, digits in enumerate(rows):
                bits, n = int(digits, 16), 4 * len(digits)
                ink |= {(x0 + x, y0 + h - 1 - r) for x in range(w) if bits >> (n - 1 - x) & 1}
            if enc >= 0:
                if enc in glyphs:
                    fail("%s: U+%04X is there twice" % (fam["stem"], enc))
                glyphs[enc] = (adv, ink)
            rows = None
    if (props.get("FONT_ASCENT"), props.get("FONT_DESCENT")) != fam["cell"][1:]:
        fail("%s: the line is %s, not %s" % (fam["stem"], props, fam["cell"][1:]))
    if props.get("FONT_VERSION") != fam["version"]:
        fail("%s: version %s, not %s" % (fam["stem"], props.get("FONT_VERSION"), fam["version"]))
    return glyphs


def trace(ink):
    """The outlines of a set of pixels: closed loops of corner points, in design pixels, ink on the right
    of each side (an outer boundary clockwise, a hole's the other way)."""
    # Each side of a pixel that has no ink beyond it, as the step from its start to its end.
    steps = {}
    for x, y in sorted(ink):
        for a, b, beyond in (((x, y), (x, y + 1), (x - 1, y)), ((x, y + 1), (x + 1, y + 1), (x, y + 1)),
                             ((x + 1, y + 1), (x + 1, y), (x + 1, y)), ((x + 1, y), (x, y), (x, y - 1))):
            if beyond not in ink:
                steps.setdefault(a, []).append(b)
    loops = []
    while steps:
        start = min(steps)
        at, came, loop = start, None, []
        while True:
            ways = steps[at]
            if came is None:
                nxt = ways[0]
            else:
                # (where two pixels meet at a corner there are two ways on: the right turn stays at the same
                # pixel, so regions that touch at a corner alone keep an outline each)
                right = (at[0] + came[1], at[1] - came[0])
                nxt = right if right in ways else ways[0]
            ways.remove(nxt)
            if not ways:
                del steps[at]
            way = (nxt[0] - at[0], nxt[1] - at[1])
            if way != came:
                loop.append(at)
            at, came = nxt, way
            # (the start is the lowest of the leftmost points left: a corner, and of this loop alone)
            if at == start:
                break
        loops.append(loop)
    return loops


def fill(loops):
    """The pixels inside the loops (their winding number is not 0), and every unit side the loops run along."""
    sides = []
    for loop in loops:
        for (x0, y0), (x1, y1) in zip(loop, loop[1:] + loop[:1]):
            if (x0 == x1) == (y0 == y1):
                fail("a side that is not along the grid")
            if x0 == x1:
                sides += [("v", x0, y, 1 if y1 > y0 else -1) for y in range(min(y0, y1), max(y0, y1))]
            else:
                sides += [("h", x, y0, 1 if x1 > x0 else -1) for x in range(min(x0, x1), max(x0, x1))]
    ink = set()
    if sides:
        ups = {}
        for kind, x, y, way in sides:
            if kind == "v":
                ups.setdefault(y, []).append((x, way))
        for y, row in ups.items():
            for x in range(min(r[0] for r in row), max(r[0] for r in row)):
                if sum(way for at, way in row if at <= x) != 0:
                    ink.add((x, y))
    return ink, sides


def glyph_of(loops):
    """The loops as a TrueType glyph, UNIT font units a pixel."""
    from fontTools.pens.ttGlyphPen import TTGlyphPen
    pen = TTGlyphPen(None)
    for loop in loops:
        pts = [(x * UNIT, y * UNIT) for x, y in loop]
        pen.moveTo(pts[0])
        for p in pts[1:]:
            pen.lineTo(p)
        pen.closePath()
    return pen.glyph()


def make(bdf, fam):
    """The font of the BDF's characters in the subset: its bytes."""
    from fontTools.fontBuilder import FontBuilder
    width, above, below = fam["cell"]
    glyphs = {}
    for cp in UNICODES:
        if cp in bdf and cp not in fam["skip"]:
            adv, ink = bdf[cp]
            if adv != width:
                fail("%s: U+%04X is %d pixels wide, not %d" % (fam["stem"], cp, adv, width))
            if any(not -below <= y < above for _, y in ink):
                fail("%s: U+%04X reaches past its line" % (fam["stem"], cp))
            glyphs[cp] = trace(ink)
    # (the glyph for a character the font lacks: a hollow box as tall as a capital. Grimoire never draws it.)
    x, cap = fam["x_cap"]
    box = {(c, r) for c in range(width - 1) for r in range(cap) if c in (0, width - 2) or r in (0, cap - 1)}
    order = [".notdef"] + ["u%04X" % cp for cp in sorted(glyphs)]
    shapes = {".notdef": glyph_of(trace(box))}
    shapes.update({"u%04X" % cp: glyph_of(loops) for cp, loops in glyphs.items()})
    fb = FontBuilder(unitsPerEm=(above + below) * UNIT, isTTF=True)
    fb.font.recalcTimestamp = False
    fb.setupHead(unitsPerEm=(above + below) * UNIT, created=STAMP, modified=STAMP, lowestRecPPEM=above + below,
                 fontRevision=1.0)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap({cp: "u%04X" % cp for cp in glyphs})
    fb.setupGlyf(shapes)
    glyf = fb.font["glyf"]
    fb.setupHorizontalMetrics({n: (width * UNIT, getattr(glyf[n], "xMin", 0)) for n in order})
    fb.setupHorizontalHeader(ascent=above * UNIT, descent=-below * UNIT, lineGap=0)
    name = fam["family"]
    fb.setupNameTable({
        "copyright": fam["copyright"], "familyName": name, "styleName": "Regular",
        "uniqueFontIdentifier": "%s;%s-Regular" % (fam["version"], name), "fullName": "%s Regular" % name,
        "version": "Version %s" % fam["version"], "psName": "%s-Regular" % name,
        "licenseDescription": "MIT License", "licenseInfoURL": fam["home"]}, mac=False)
    fb.setupOS2(version=4, usWeightClass=400, fsSelection=1 << 6, xAvgCharWidth=width * UNIT,
                sTypoAscender=above * UNIT, sTypoDescender=-below * UNIT, sTypoLineGap=0,
                usWinAscent=above * UNIT, usWinDescent=below * UNIT, sxHeight=x * UNIT, sCapHeight=cap * UNIT,
                achVendID="    ")
    fb.setupPost(keepGlyphNames=False, isFixedPitch=1, underlinePosition=-UNIT, underlineThickness=UNIT)
    out = io.BytesIO()
    fb.save(out)
    return out.getvalue()


def check_result(data, bdf, fam, label):
    from fontTools.ttLib import TTFont
    got = TTFont(io.BytesIO(data))
    cmap, glyf, hmtx = got.getBestCmap(), got["glyf"], got["hmtx"]
    width, above, below = fam["cell"]
    if (got["head"].unitsPerEm, got["hhea"].ascent, got["hhea"].descent) != ((above + below) * UNIT, above * UNIT, -below * UNIT):
        fail("%s: the em or the line is not the cell's rows" % label)
    lacks = [cp for cp in REQUIRED if cp not in cmap]
    if lacks != fam["lacks"]:
        fail("%s: lacks %s" % (label, ["U+%04X" % c for c in lacks]))
    missing = [cp for cp in UNICODES if cp not in cmap and not 0x2000 <= cp < 0x2070]
    if missing:
        print("fonts-pixel: %s: the source has no %s (Terminess draws them)"
              % (label, " ".join("U+%04X" % c for c in missing)))
    for cp, name in cmap.items():
        g = glyf[name]
        loops, first = [], 0
        for last in (g.endPtsOfContours if g.numberOfContours > 0 else []):
            pts = [tuple(p) for p in g.coordinates[first:last + 1]]
            first = last + 1
            if any(v % UNIT for p in pts for v in p):
                fail("%s: U+%04X has a point off the grid" % (label, cp))
            for a, b, c in zip(pts, pts[1:] + pts[:1], pts[2:] + pts[:2]):
                if a[0] == b[0] == c[0] or a[1] == b[1] == c[1]:
                    fail("%s: U+%04X has a point in the middle of a straight run" % (label, cp))
            loops.append([(x // UNIT, y // UNIT) for x, y in pts])
        if g.numberOfContours > 0 and not all(f & 1 for f in g.flags):
            fail("%s: U+%04X has a curve" % (label, cp))
        ink, sides = fill(loops)
        if ink != bdf[cp][1]:
            fail("%s: U+%04X is not its bitmap" % (label, cp))
        if len({s[:3] for s in sides}) != len(sides):
            fail("%s: U+%04X has two outlines along one side" % (label, cp))
        if hmtx[name][0] != width * UNIT:
            fail("%s: U+%04X is not a cell wide" % (label, cp))
    if got["name"].getDebugName(1) != fam["family"] or got["name"].getDebugName(5) != "Version " + fam["version"]:
        fail("%s: its names are %r, %r" % (label, got["name"].getDebugName(1), got["name"].getDebugName(5)))
    print("fonts-pixel: %s: %d characters, each its bitmap" % (label, len(cmap)))


def write(out_dir, name, data):
    path = os.path.join(out_dir, name)
    fd, tmp = tempfile.mkstemp(dir=out_dir, prefix="." + name, suffix=".tmp")
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    os.chmod(tmp, 0o644)
    os.replace(tmp, path)
    print("fonts-pixel: wrote %s (%d bytes, SHA-256 %s)" % (path, len(data), sha256(data)))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--cache", required=True, help="download folder, outside the repo")
    ap.add_argument("--out", required=True, help="where the fonts and their licenses go (assets)")
    ap.add_argument("--verify", action="store_true", help="write nothing; compare with the files in --out")
    args = ap.parse_args()
    try:
        import fontTools
    except ImportError:
        fail("needs fontTools: python3 -m pip install fonttools==%s (in a venv), then "
             "make fonts-subset FONTS_PYTHON=<that venv>/bin/python" % FONTTOOLS)
    print("fonts-pixel: fontTools %s" % fontTools.version)
    if fontTools.version != FONTTOOLS:
        print("fonts-pixel: warning: the committed fonts were made with fontTools %s; this one may "
              "write other bytes (python3 -m pip install fonttools==%s)" % (FONTTOOLS, FONTTOOLS))
    made = {}
    for fam in FONTS:
        bdf = read_bdf(fetch(args.cache, fam, fam["bdf"], fam["bdf_sha256"]), fam)
        text = fetch(args.cache, fam, fam["license"], fam["license_sha256"])
        if fam["copyright"].encode() not in text or b"Permission is hereby granted, free of charge" not in text:
            fail("%s's LICENSE is not the MIT license with its copyright line" % fam["family"])
        name = "%s-Regular.ttf" % fam["stem"]
        data = make(bdf, fam)
        check_result(data, bdf, fam, name)
        made[name] = data
        made["%s-MIT.txt" % fam["stem"]] = text
    if args.verify:
        for name, data in made.items():
            path = os.path.join(args.out, name)
            with open(path, "rb") as f:
                if f.read() != data:
                    fail("%s is not what the recipe makes" % path)
            print("fonts-pixel: %s matches (%d bytes, SHA-256 %s)" % (path, len(data), sha256(data)))
        return
    for name, data in made.items():
        write(args.out, name, data)


if __name__ == "__main__":
    main()
