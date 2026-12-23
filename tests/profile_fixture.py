#!/usr/bin/env python3
"""A made-up owner's library and profile page (docs/DESIGN.md, The profile page; issue #659), for the page's scenario and
its pictures (tests/profile_pictures.py).

Plants, in the data root given:
- 37 notebooks from March 2025 on with 1,212 pages of ink and 128,400 strokes, and typed notes beside them, so that the
  count the page starts comes to the very numbers its profile holds: 61 pages in a hundred are writing, 22 drawings, 9
  pixel art and 8 typed;
- the profile of one Wren Halloway: a picture of 32 by 32 cells, a line and a note by hand, three works, four covers, six
  marks and four stickers, all drawn here.

Everything is drawn from the numbers in this file, so that anyone can make the pictures again: nobody's own notebook is in
it. Deterministic. Usage: profile_fixture.py [options] ROOT
  --layout two|board|column   the page's layout, and the blocks that suit it (default two)
  --theme ID                  the page's own theme (default: none chosen, the one in use)
  --paper ID                  the page's paper (default dots)
  --library                   the notebooks alone, no profile: what the page is the first time it is opened
  --profile                   the profile alone, no notebooks (its numbers go at the first count)
  --broken                    the profile with parts that do not read: its picture and its note cut short, a work's file gone
  --newer                     the profile as a later version of Grimoire might write it: it is shown, and nothing changes it
  --every                     a profile of the page's own words, for the language runs (tests/l10n/profile.qs): every block and
                              nothing chosen for any, every mark there is, the pen with the longest name
"""
import math
import os
import struct
import sys

W, H = 1860, 2480
MM = 300.0 / 25.4
FINELINER, PENCIL, MECH_PENCIL, BALLPOINT = 6, 0, 1, 2
seed = 0x5EED


def rnd():
    global seed
    seed = (seed * 1664525 + 1013904223) & 0xFFFFFFFF
    return seed >> 8


def frand(lo, hi):
    return lo + (hi - lo) * (rnd() % 10001) / 10000.0


# ---- strokes and files (docs/FORMAT.md) ----

def stroke(tool, pts, size, tip=0, gray=1.0):
    """A stroke of points (x, y) or (x, y, pressure), `size` its width in mm at no pressure and at all of it."""
    params = [size[0], size[1], gray, gray, 0.0, 1.0, 1.0, 0.0, 90.0, 0.0, 0.0, 0.0, 1.0]
    body = b''.join(struct.pack('<ffHhhI', p[0], p[1], int((p[2] if len(p) > 2 else 0.6) * 65535), 0, 0, i * 6)
                    for i, p in enumerate(pts))
    return struct.pack('<B3BI13fI', tool, 0, 0, tip, rnd() & 0xFFFFFF, *params, len(pts)) + body


def page(w, h, paper, strokes):
    return struct.pack('<4sHHIII', b'QPG1', 1, paper, w, h, len(strokes)) + b''.join(strokes)


def ink(w, h, strokes):
    """A drawing as the profile keeps one: a sticker's file, its box from 0, 0."""
    clip = struct.pack('<BBIiiii', 1, 0, 0, 0, 0, w, h) + struct.pack('<I', 0)
    return page(w, h, 4, strokes) + b'CLIP' + struct.pack('<I', len(clip)) + clip


def pixels(rows):
    """A piece of pixel art: '.' nothing, 1 to 9 and a to f the grays, w white."""
    return ('grimoire pixel draft 1\n%d %d\n%s\n' % (len(rows[0]), len(rows), '\n'.join(rows))).encode()


# ---- curves ----

def smooth(pts, n=10, closed=False):
    """A curve through the points."""
    p = [pts[-1]] + pts + [pts[0], pts[1]] if closed else [pts[0]] + pts + [pts[-1]]
    out = []
    for i in range(1, len(p) - 2):
        a, b, c, d = p[i - 1:i + 3]
        for k in range(n):
            t = k / n
            out.append(tuple(0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t * t
                                    + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t ** 3) for j in (0, 1)))
    return out + [p[-2]]


def straight(pts, step=12.0):
    """The points of the lines from one to the next, a hand's small trembling in them."""
    out = []
    for a, b in zip(pts, pts[1:]):
        n = max(1, int(math.dist(a, b) / step))
        out += [(a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n) for k in range(n)]
    return out + [pts[-1]]


def ring(cx, cy, rx, ry=None, n=9):
    ry = rx if ry is None else ry
    return [(cx + rx * math.cos(2 * math.pi * k / n - 1.4), cy + ry * math.sin(2 * math.pi * k / n - 1.4)) for k in range(n)]


def drawing(w, h, parts, mm, turn=0.0, tool=FINELINER):
    """Strokes of `mm` width from parts in a box of 1 by 1: (points, how), how of 'c' closed, 'l' straight lines."""
    a, out = math.radians(turn), []
    for pts, how in parts:
        at = [((x - 0.5) * w, (y - 0.5) * h) for x, y in pts]
        at = [(w / 2 + x * math.cos(a) - y * math.sin(a), h / 2 + x * math.sin(a) + y * math.cos(a)) for x, y in at]
        if 'l' in how:
            at = straight(at + at[:1] if 'c' in how else at)
        else:
            at = smooth(at, closed='c' in how)
        # (a pen that is moved by hand: a pixel or so off the line, and heavier in the middle of a stroke)
        n = len(at)
        at = [(x + frand(-0.7, 0.7), y + frand(-0.7, 0.7), 0.55 + 0.35 * math.sin(math.pi * k / max(1, n - 1))) for k, (x, y) in enumerate(at)]
        out.append(stroke(tool, at, (mm * 0.8, mm * 1.1)))
    return out


# A hand: each letter's width, then its strokes, in heights of a small letter from the baseline up.
HAND = {
    'a': (1.02, [(0.80, 0.86), (0.50, 1.00), (0.15, 0.75), (0.08, 0.35), (0.30, 0.02), (0.60, 0.20), (0.80, 0.70), (0.82, 0.94), (0.82, 0.45), (0.96, 0.03)]),
    'b': (0.95, [(0.14, 1.95), (0.11, 1.00), (0.12, 0.12), (0.20, 0.60), (0.50, 0.95), (0.82, 0.65), (0.75, 0.20), (0.42, 0.00), (0.13, 0.15)]),
    'd': (1.08, [(0.80, 0.80), (0.50, 0.98), (0.14, 0.70), (0.10, 0.30), (0.32, 0.02), (0.62, 0.20), (0.80, 0.70), (0.88, 1.90), (0.84, 0.80), (0.86, 0.25), (1.00, 0.02)]),
    'e': (0.90, [(0.10, 0.48), (0.50, 0.56), (0.75, 0.75), (0.55, 0.98), (0.20, 0.80), (0.10, 0.40), (0.35, 0.02), (0.80, 0.20)]),
    'g': (1.00, [(0.80, 0.86), (0.50, 1.00), (0.15, 0.75), (0.10, 0.35), (0.32, 0.05), (0.62, 0.25), (0.80, 0.75), (0.80, 0.10), (0.70, -0.55), (0.40, -0.80), (0.10, -0.60)]),
    'h': (0.92, [(0.16, 1.95), (0.12, 1.00), (0.10, 0.03)], [(0.12, 0.50), (0.38, 0.94), (0.66, 0.85), (0.70, 0.40), (0.78, 0.02)]),
    'i': (0.42, [(0.15, 0.95), (0.13, 0.40), (0.20, 0.02)], [(0.19, 1.36), (0.21, 1.46)]),
    'l': (0.42, [(0.18, 1.95), (0.13, 1.00), (0.14, 0.15), (0.28, 0.02)]),
    'n': (0.92, [(0.13, 0.96), (0.12, 0.50), (0.10, 0.02)], [(0.12, 0.50), (0.38, 0.94), (0.66, 0.85), (0.70, 0.40), (0.78, 0.02)]),
    'o': (0.96, [(0.52, 0.98), (0.16, 0.76), (0.10, 0.35), (0.38, 0.01), (0.75, 0.25), (0.80, 0.70), (0.48, 0.99)]),
    'r': (0.66, [(0.14, 0.96), (0.13, 0.50), (0.12, 0.02)], [(0.13, 0.50), (0.32, 0.88), (0.60, 0.94)]),
    's': (0.78, [(0.65, 0.86), (0.40, 0.99), (0.14, 0.80), (0.36, 0.53), (0.62, 0.30), (0.45, 0.02), (0.08, 0.12)]),
    't': (0.70, [(0.30, 1.60), (0.27, 0.80), (0.28, 0.15), (0.44, 0.01), (0.60, 0.10)], [(0.02, 1.02), (0.55, 1.07)]),
    'w': (1.12, [(0.08, 0.95), (0.22, 0.06), (0.50, 0.75), (0.72, 0.05), (0.98, 0.98)]),
    'D': (1.28, [(0.15, 1.82), (0.13, 0.04)], [(0.02, 1.80), (0.70, 1.66), (1.10, 1.00), (0.80, 0.26), (0.04, 0.03)]),
    'L': (0.98, [(0.16, 1.88), (0.12, 0.90), (0.11, 0.05), (0.14, 0.04), (0.50, 0.03), (0.92, 0.10)]),
    ',': (0.35, [(0.16, 0.10), (0.15, -0.06), (0.04, -0.26)]),
    '.': (0.35, [(0.12, 0.02), (0.15, 0.10)]),
    ' ': (0.62,),
}


def handwriting(x, base, text, xh, mm):
    """A line written by hand: no two letters quite alike, and the line not quite straight."""
    out = []
    for ch in text:
        wide, *parts = HAND[ch]
        k, up = xh * frand(0.96, 1.05), base + frand(-0.05, 0.05) * xh
        for pts in parts:
            at = smooth([(x + (px + 0.14 * py + frand(-0.015, 0.015)) * k, up - (py + frand(-0.015, 0.015)) * k) for px, py in pts], 6)
            n = len(at)
            out.append(stroke(BALLPOINT, [(px, py, 0.5 + 0.35 * math.sin(math.pi * (i + 1) / (n + 1))) for i, (px, py) in enumerate(at)], (mm * 0.75, mm * 1.2)))
        x += wide * xh + 0.10 * xh
    return out


# ---- the profile's pictures ----

HALF_MOTH = [
    '................', '................', '................', '......ff........', '........f.......', '.........f......', '..........f.....',
    'f..........f....', 'fff.........f...', '.ffff........fff', '.ffffff.......ff', '..ffffffff..ffff', '..fffffffffff.ff',
    '..ff888ffffff.ff', '...f8w8ffffff.ff', '...f888ffffff.ff', '...ffffffffff.ff', '.....ffffffff.ff', '..............ff',
    '......fffffff.ff', '.....ffcccfff.ff', '....ffcccccff.ff', '....ffccccff..ff', '.....ffffff...ff', '.......fff....ff',
    '..............ff', '...............f', '................', '................', '................',
]


def picture():
    rows = ['.' * 32] + [r + r[::-1] for r in HALF_MOTH] + ['.' * 32]
    return pixels(rows)


def harbour():
    g = [['.'] * 32 for _ in range(32)]

    def put(x, y, v='f'):
        if 0 <= x < 32 and 0 <= y < 32:
            g[y][x] = v
    for y in range(32):
        for x in range(32):
            if math.hypot(x - 25, y - 6) < 4:
                put(x, y, '3')
            if 3.3 <= math.hypot(x - 25, y - 6) <= 4.3:
                put(x, y)
    for y in range(4, 22):
        put(13, y)
    for y in range(6, 21):
        for x in range(14, 15 + (y - 6) * 5 // 8):
            put(x, y)
    for y in range(8, 21):
        for x in range(12 - (y - 8) // 2, 13):
            put(x, y, '9')
        put(12 - (y - 8) // 2, y)
    for k in range(3):
        for x in range(5 + 2 * k, 26 - 2 * k):
            put(x, 22 + k)
    for x in range(32):
        put(x, 26 if x % 8 < 3 else 27)
        for y in range(28, 32):
            put(x, y, '6' if (x + y) % 2 == 0 else '2')
    return pixels([''.join(r) for r in g])


def mirrored(parts):
    return parts + [([(1 - x, y) for x, y in pts], how) for pts, how in parts]


MOTH = mirrored([
    ([(0.535, 0.36), (0.62, 0.26), (0.76, 0.17), (0.90, 0.16), (0.95, 0.23), (0.90, 0.36), (0.78, 0.46), (0.64, 0.50), (0.54, 0.48)], ''),
    ([(0.54, 0.52), (0.66, 0.53), (0.78, 0.60), (0.80, 0.71), (0.72, 0.80), (0.60, 0.78), (0.53, 0.66)], ''),
    ([(0.51, 0.25), (0.55, 0.16), (0.63, 0.10)], ''),
    (ring(0.77, 0.30, 0.045), 'c'),
    (ring(0.77, 0.30, 0.016), 'c'),
    (ring(0.69, 0.66, 0.028), 'c'),
    ([(0.56, 0.41), (0.66, 0.36), (0.72, 0.33)], ''),
    ([(0.57, 0.45), (0.70, 0.42), (0.84, 0.36)], ''),
    ([(0.56, 0.56), (0.62, 0.60), (0.65, 0.63)], ''),
]) + [
    ([(0.5, 0.30), (0.53, 0.36), (0.535, 0.50), (0.525, 0.64), (0.50, 0.77), (0.475, 0.64), (0.465, 0.50), (0.47, 0.36)], 'c'),
    (ring(0.5, 0.265, 0.032), 'c'),
    ([(0.472, 0.48), (0.528, 0.48)], 'l'), ([(0.472, 0.56), (0.528, 0.56)], 'l'), ([(0.48, 0.64), (0.52, 0.64)], 'l'),
]


def dashes(pts, on, off):
    """The pieces of a path drawn in dashes."""
    out, piece, left, down = [], [pts[0]], on, True
    for a, b in zip(pts, pts[1:]):
        left -= math.dist(a, b)
        if down:
            piece.append(b)
        if left <= 0:
            if down and len(piece) > 1:
                out.append((piece, 'l'))
            down, left = not down, off if down else on
            piece = [b]
    return out


def garden():
    parts = [
        # the pond and its two ripples, the beds, the shed, the four trees
        ([(0.56, 0.50), (0.66, 0.42), (0.80, 0.45), (0.86, 0.58), (0.77, 0.70), (0.61, 0.68)], 'c'),
        ([(0.65, 0.55), (0.69, 0.53), (0.73, 0.55)], ''), ([(0.69, 0.61), (0.73, 0.59), (0.77, 0.61)], ''),
        ([(0.42, 0.10), (0.62, 0.10), (0.62, 0.36), (0.42, 0.36)], 'cl'),
        ([(0.45, 0.17), (0.59, 0.17)], 'l'), ([(0.45, 0.23), (0.59, 0.23)], 'l'), ([(0.45, 0.29), (0.59, 0.29)], 'l'),
        ([(0.10, 0.12), (0.27, 0.12), (0.27, 0.32), (0.10, 0.32)], 'cl'), ([(0.10, 0.22), (0.27, 0.22)], 'l'),
    ]
    for x, y in ((0.71, 0.14), (0.79, 0.27), (0.08, 0.55), (0.15, 0.67)):
        parts += [(ring(x, y, 0.036, 0.048), 'c'), (ring(x, y, 0.010, 0.013, 5), 'c')]
    for path in ([(0.03, 0.88), (0.20, 0.80), (0.38, 0.78), (0.50, 0.86), (0.70, 0.88), (0.97, 0.80)],
                 [(0.38, 0.78), (0.33, 0.60), (0.27, 0.44), (0.21, 0.34)], [(0.50, 0.86), (0.56, 0.78), (0.62, 0.71)]):
        parts += dashes(smooth(path, 24), 0.035, 0.028)
    return parts


def line_by_hand():
    """A few words on their line, 8 px over the rule, which is 84 px down, and under it the room for a tail."""
    return ink(612, 104, handwriting(4, 76, 'Drawn in all weathers.', 30, 0.38))


def note():
    out = []
    for i, text in enumerate(('Low tide at nine.', 'Draw the wall again,', 'then the boats.')):
        out += handwriting(8, 66 + i * 84, text, 32, 0.38)
    return ink(620, 268, out)


STICKERS = {
    'moon': ([([(0.5 + 0.44 * math.cos(math.radians(a)), 0.5 + 0.44 * math.sin(math.radians(a))) for a in range(40, 321, 10)]
              + [(0.70 + 0.315 * math.cos(math.radians(a)), 0.5 + 0.315 * math.sin(math.radians(a))) for a in range(296, 63, -12)], 'c')], -14),
    'star': ([([(0.5 + (0.46 if k % 2 == 0 else 0.20) * math.sin(math.radians(36 * k)),
                 0.52 - (0.46 if k % 2 == 0 else 0.20) * math.cos(math.radians(36 * k))) for k in range(10)], 'cl')], 10),
    'cup': ([([(0.20, 0.42), (0.24, 0.66), (0.38, 0.78), (0.62, 0.78), (0.76, 0.66), (0.80, 0.42)], ''),
             ([(0.18, 0.42), (0.50, 0.45), (0.82, 0.42)], ''),
             ([(0.78, 0.48), (0.92, 0.49), (0.90, 0.61), (0.74, 0.64)], ''),
             ([(0.10, 0.84), (0.30, 0.90), (0.70, 0.90), (0.90, 0.84)], ''),
             ([(0.40, 0.34), (0.36, 0.25), (0.42, 0.17), (0.38, 0.07)], ''),
             ([(0.56, 0.34), (0.52, 0.26), (0.58, 0.18), (0.54, 0.10)], '')], 0),
    'leaf': ([([(0.18, 0.84), (0.24, 0.58), (0.42, 0.34), (0.66, 0.20), (0.86, 0.14), (0.82, 0.36), (0.68, 0.58), (0.46, 0.76)], 'c'),
              ([(0.08, 0.95), (0.18, 0.84), (0.40, 0.60), (0.62, 0.38), (0.84, 0.16)], ''),
              ([(0.32, 0.70), (0.27, 0.60)], 'l'), ([(0.32, 0.70), (0.42, 0.74)], 'l'), ([(0.47, 0.54), (0.42, 0.43)], 'l'),
              ([(0.47, 0.54), (0.58, 0.57)], 'l'), ([(0.62, 0.38), (0.58, 0.29)], 'l'), ([(0.62, 0.38), (0.72, 0.40)], 'l')], 0),
}


def sticker(name, side):
    parts, turn = STICKERS[name]
    return ink(side, side, drawing(side, side, parts, 0.40, turn))


# The page's blocks in an order that suits each layout, and where the stickers were put on it.
PAGES = {
    'two': ('ledger stamps featured shelf note', ['masthead tl 15 20 100', 'featured tr -10 210 100', 'note tr -230 330 100', 'sheet br -170 -190 100']),
    'board': ('ledger stamps featured shelf note', ['masthead tl 15 20 100', 'masthead tr -190 110 100', 'note tr -420 330 100', 'sheet br -170 -190 100']),
    'column': ('ledger stamps featured shelf', ['masthead tl 15 20 100', 'masthead tr -190 110 100', 'shelf br -480 -270 100', 'featured br -230 -330 100']),
}
KINDS = (803, 290, 0, 119, 105)
STROKES, BOOKS = 128_400, 37


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'wb') as f:
        f.write(data)


def profile(root, layout, theme, paper):
    blocks, places = PAGES[layout]
    lines = ['v=1', 'name=Wren Halloway', 'line=Notes, maps and small machines.']
    lines += [f'theme={theme}'] if theme else []
    lines += [f'layout={layout}', f'paper={paper}'] + [f'block={b}' for b in blocks.split()]
    lines += ['work-1=Moth study', 'work-2=Harbour', 'work-3=The garden, mapped']
    lines += ['cover-1=Field notes', 'cover-2=Sketchbook', 'cover-3=Journal 2026', 'cover-4=Maps']
    lines += [f'sticker-{i + 1}={p}' for i, p in enumerate(places)]
    lines += ['stamp=first-notebook 2025-03', 'stamp=drawings 2025-04', 'stamp=pages-100 2025-06', 'stamp=pixel-art 2025-08', 'stamp=typed-note 2026-01',
              'stamp=pages-1000 2026-09', 'since=2025-03']
    lines += [f'strokes={STROKES}', f'pages={sum(KINDS[:4])}', f'notebooks={BOOKS}', f'pen={FINELINER}', 'kinds=' + ' '.join(map(str, KINDS))]
    at = os.path.join(root, 'profile')
    write(f'{at}/profile.ini', ('\n'.join(lines) + '\n').encode())
    write(f'{at}/local.ini', ('v=1\n' + ''.join(f'cover-{i + 1}={book_id(i)}\n' for i in range(4))).encode())
    write(f'{at}/picture.txt', picture())
    write(f'{at}/line.qpg', line_by_hand())
    write(f'{at}/note.qpg', note())
    # (the works as large as a selection on a page is, their lines a pen's)
    write(f'{at}/work-1.qpg', ink(900, 900, drawing(900, 900, MOTH, 0.62)))
    write(f'{at}/work-2.txt', harbour())
    write(f'{at}/work-3.qpg', ink(1300, 960, drawing(1300, 960, garden(), 0.80)))
    for i, (name, side) in enumerate((('moon', 104), ('star', 104), ('cup', 150), ('leaf', 130))):
        write(f'{at}/sticker-{i + 1}.qpg', sticker(name, side))


def every(root, layout):
    marks = 'first-notebook drawings pages-100 pixel-art typed-note pages-1000 marked-up kilometer every-pen'.split()
    lines = ['v=1', f'layout={layout}'] + [f'block={b}' for b in PAGES[layout][0].split()] + [f'stamp={m} 2025-09' for m in marks]
    lines += ['since=2025-09', 'strokes=1128400', 'pages=11212', 'notebooks=1137', f'pen={MECH_PENCIL}', 'kinds=4100 1100 3300 2712 0']
    write(f'{root}/profile/profile.ini', ('\n'.join(lines) + '\n').encode())


# ---- the library ----

NAMES = ['Field notes', 'Sketchbook', 'Journal 2026', 'Maps', 'Small pictures', 'Machines', 'Birds', 'Letters', 'Tide tables', 'Harbours',
         'Seeds', 'Weather', 'Paths', 'Bookbinding', 'Clocks', 'Moths', 'Recipes', 'Reading', 'Workshop', 'Coastlines']


def book_id(i):
    return f'20250312-{90000 + i:06d}-{0xa3f1 + 7 * i:04x}'


def line_page(strokes, long):
    """A page of `strokes` strokes: letters' small ones, or a drawing's long ones."""
    out = []
    for k in range(strokes):
        x, y = 160 + k % 12 * 125 + frand(0, 20), 260 + k // 12 * 180 + frand(0, 20)
        dx, dy = (frand(20, 90), 170) if long else (frand(24, 50), frand(-36, 36))
        out.append(stroke(PENCIL if long else FINELINER, [(x, y), (x + dx, y + dy)], (0.25, 0.4)))
    return page(W, H, 0 if not long else 4, out)


def library(root):
    text = sum(KINDS[:2])
    # (so many strokes a page that they come to STROKES exactly)
    each, more = divmod(STROKES, text)
    made = {(long, n): line_page(n, long) for long in (False, True) for n in (each, each + 1)}
    cells = [stroke(BALLPOINT, [(400 + 24 * k, 500 + 24 * j) for k in (0, 40)], (2.032, 2.032), tip=1) for j in range(0, 40, 2)]
    art = page(W, H, 4, cells)
    kinds = ['n'] * KINDS[0] + ['d'] * KINDS[1] + ['x'] * KINDS[3]
    # each notebook's share of the pages, all of one kind but where two meet
    n, per = len(kinds), len(kinds) / BOOKS
    drawn = 0
    for b in range(BOOKS):
        pages = kinds[round(b * per):round((b + 1) * per)]
        for pid, kind in enumerate(pages, 1):
            if kind == 'x':
                data = art
            else:
                data = made[(kind == 'd', each + (drawn < more))]
                drawn += 1
            write(f'{root}/notebooks/{book_id(b)}/p{pid}.qpg', data)
        name = NAMES[b] if b < len(NAMES) else f'Notes {b - len(NAMES) + 1}'
        # (from the 12th of March 2025, one every seventeen days)
        created = 1741770000 + b * 17 * 86400
        ini = (f'# Grimoire notebook\nname={name}\nfolder=\npaper={4 if pages[0] != "n" else 0}\ncreated={created}\nmodified={created + 86400}\nlast_page=0\n'
               f'next_page_id={len(pages) + 1}\npage_w={W}\npage_h={H}\npages={",".join(str(k + 1) for k in range(len(pages)))}\n')
        write(f'{root}/notebooks/{book_id(b)}/notebook.ini', ini.encode())
    assert n == sum(KINDS[:4]) and drawn == text
    # typed notes: 1200 bytes to a page
    line = b'The tide was out by nine, and the path along the wall was dry.\n'
    for i in range(3):
        write(f'{root}/notes/note-{i + 1}.txt', (line * 700)[:KINDS[4] * 400])


def main():
    args, opts = sys.argv[1:], {}
    while args and args[0].startswith('--'):
        o = args.pop(0)[2:]
        opts[o] = args.pop(0) if o in ('layout', 'theme', 'paper') else True
    root, = args
    if 'every' in opts:
        return every(root, opts.get('layout', 'two'))
    if 'profile' not in opts:
        library(root)
    if 'library' not in opts:
        profile(root, opts.get('layout', 'two'), opts.get('theme'), opts.get('paper', 'dots'))
    at = f'{root}/profile'
    if 'broken' in opts:
        for name in ('picture.txt', 'note.qpg'):
            with open(f'{at}/{name}', 'rb') as f:
                half = f.read()
            write(f'{at}/{name}', half[:len(half) // 2])
        os.remove(f'{at}/work-2.txt' if os.path.exists(f'{at}/work-2.txt') else f'{at}/work-2.qpg')
    if 'newer' in opts:
        with open(f'{at}/profile.ini', 'rb') as f:
            text = f.read()
        write(f'{at}/profile.ini', text.replace(b'v=1\n', b'v=2\n', 1) + b'garden=roses 5\n')


if __name__ == '__main__':
    main()
