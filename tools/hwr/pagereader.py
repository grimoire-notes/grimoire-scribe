"""The page reader (issue #595, phase 1 of #404): a page's ink to lines, each line's strokes in reading order
(words left to right, writing order inside a word), each line then read. The reference for the runtime's.

    pagereader.py --notebook DIR --set N --model model.bin --lm FILE [--show]
    pagereader.py --fixture FOLDER        synthetic pages and their lines: the runtime's test (fixtures/pages)
    pagereader.py --expect OUT NOTEBOOK...  every page's lines, for the runtime's test on private pages

reads a notebook of handwriting sheets (prompts.py) as free pages and scores the reading against the rows the
sheets asked for, beside the same model reading the rows as collect.py cuts them (by each stroke's mean height):
the difference is what finding the lines costs.

How lines are found (`segment`): by the order the hand wrote in. A stroke whose height on the page (the median
of its points' heights) is near the stroke before it continues that stroke's line; one well above or below it,
or lower after the pen came back to the left (the return to the margin), starts one. Small and flat marks (dots,
crossbars, commas, dashes) then join the line of the stroke written before them, or the nearest band. Lines a
gap apart on a page, which the sheets have, are not needed: the owner's everyday cursive stands about one letter
height apart, where a first version that cut lines at gaps between strokes' heights joined up to six lines.

On the owner's second sheets (w02, 12 pages, 2026-12-17) it finds the 120 rows as 120 lines, and the 0.4.0
model reads them at 14.53% CER with the shipped language model, as it reads the rows cut by the sheet's
layout. On everyday pages of the owner's notebooks it finds every line of the pages looked at.
"""
import json
import os

import numpy as np

import data as D
import decode
import export
import features
import pages
import prompts


def ink_of(path):
    """A page's writing strokes in writing order (by each stroke's first point's time): (w, h, [(n, 2) arrays])."""
    w, h, strokes = pages.read_page(path)
    out = []
    for tool, ext, pts in strokes:
        if len(pts) == 0 or pts[:, 0].max() < -1000:
            continue
        if tool == pages.ERASER or not pages.is_writing(tool, ext):
            continue
        out.append((float(pts[0, 3]), len(out), pts[:, :2].astype(np.float64)))
    out.sort(key=lambda v: (v[0], v[1]))
    return w, h, [v[2] for v in out]


def scale_of(strokes):
    """A letter's height on this page: the 75th percentile of the strokes' heights."""
    hs = [s[:, 1].max() - s[:, 1].min() for s in strokes]
    hs = [v for v in hs if v > 0]
    return float(np.percentile(hs, 75)) if hs else 1.0


# A stroke at least RULE letter heights from end to end whose path is at least STRAIGHT as straight as a line is not
# writing: a strike through words, a stroke of an X over them, a rule, an underline, an arrow's shaft. No letter is
# that long and that straight. Measured 2026-12-18 on twelve of the owner's pages transcribed for it (d01, never the
# test): exact lines 158 of 191 -> 167, a line's extra fragments 24 -> 11, whole-page CER 13.17% -> 12.16%.
RULE = 2.0
STRAIGHT = 0.9


def straightness(s):
    """How straight a stroke is: the distance between its ends over its path's length (1 for a straight line)."""
    d = float(np.hypot(np.diff(s[:, 0]), np.diff(s[:, 1])).sum())
    return 0.0 if d == 0 else float(np.hypot(s[-1, 0] - s[0, 0], s[-1, 1] - s[0, 1])) / d


def segment(strokes, small_share=0.4, band=0.6, far=1.5, back=2.0, merge=0.5, column_gap=5.0, rule=RULE,
            straight=STRAIGHT):
    """Lines (top to bottom), each a list of stroke indices in reading order. `strokes` are in writing order.

    First, a stroke at least `rule` H from end to end and at least `straight` straight (straightness) is not writing
    and is left out of every line (rule 0: none is; the finder before 2026-12-18, notes.py's labels' FINDERS 1).

    A line is what the hand wrote without leaving it. A stroke's height on the page is the median of its points'
    heights, which stays on the line for a cursive word whatever its ascenders and descenders. Each stroke taller or
    wider than `small_share` H starts a line when it is more than `far` H above or below the stroke written before
    it, or more than `band` H when the pen came down more than `back` H left of where it left that stroke (the
    return to the margin) or more than `column_gap` H right of it; else it continues that stroke's line. A flat stroke (under 0.2 H
    tall and 2 H wide: a crossbar, a dash) is a mark like a small one. Lines written apart on one band (a word
    added to a line later) are then joined when they do not overlap and are less than `column_gap` H apart. A small
    mark (a dot, a crossbar, a comma, a quote) joins the line of the stroke written before it when it lies over
    that line's ink, else the line whose band is nearest. Inside a line the words go left to right (a word added
    later where it belongs), each word's strokes in writing order."""
    if not strokes:
        return []
    H = scale_of(strokes)
    box = [(s[:, 0].min(), s[:, 1].min(), s[:, 0].max(), s[:, 1].max()) for s in strokes]
    center = [float(np.median(s[:, 1])) for s in strokes]
    gone = set()
    if rule:
        gone = {i for i, s in enumerate(strokes)
                if len(s) > 1 and float(np.hypot(s[-1, 0] - s[0, 0], s[-1, 1] - s[0, 1])) >= rule * H
                and straightness(s) >= straight}
    is_big = [max(b[2] - b[0], b[3] - b[1]) >= small_share * H and not (b[3] - b[1] < 0.2 * H and b[2] - b[0] < 2 * H)
              and i not in gone for i, b in enumerate(box)]
    if not any(is_big):
        is_big = [i not in gone for i in range(len(strokes))]
        if not any(is_big):
            return []
    parts, line_of, prev = [], {}, None
    for i in range(len(strokes)):
        if not is_big[i]:
            continue
        dy = abs(center[i] - center[prev]) if prev is not None else 0.0
        turn = prev is not None and (strokes[i][0, 0] < strokes[prev][-1, 0] - back * H or strokes[i][0, 0] > strokes[prev][-1, 0] + column_gap * H)
        if prev is None or dy > far * H or (dy > band * H and turn):
            parts.append([])
        parts[-1].append(i)
        line_of[i] = len(parts) - 1
        prev = i

    def extent(P):
        return (min(box[j][0] for j in P), max(box[j][2] for j in P), float(np.median([center[j] for j in P])))

    # Parts on one band, side by side: one line.
    groups = [[k] for k in range(len(parts))]
    changed = True
    while changed:
        changed = False
        for g1 in range(len(groups)):
            for g2 in range(g1 + 1, len(groups)):
                A = [j for k in groups[g1] for j in parts[k]]
                B = [j for k in groups[g2] for j in parts[k]]
                (a0, a1, ay), (b0, b1, by) = extent(A), extent(B)
                overlap = min(a1, b1) - max(a0, b0)
                gap = -overlap
                if abs(ay - by) < merge * H and overlap < 0.2 * min(a1 - a0, b1 - b0) and gap < column_gap * H:
                    groups[g1] += groups[g2]
                    del groups[g2]
                    changed = True
                    break
            if changed:
                break
    lines = [[j for k in g for j in parts[k]] for g in groups]
    which = {j: n for n, L in enumerate(lines) for j in L}
    # Small marks.
    last_big = None
    extra = [[] for _ in lines]
    for i in range(len(strokes)):
        if is_big[i]:
            last_big = i
            continue
        if i in gone:
            continue
        b, c = box[i], center[i]
        target = None
        if last_big is not None:
            n = which[last_big]
            x0, x1, y = extent(lines[n])
            if x0 - H <= b[0] <= x1 + H and -1.5 * H <= c - y <= 1.0 * H:
                target = n
        if target is None:
            best = None
            for n, L in enumerate(lines):
                x0, x1, y = extent(L)
                if not (x0 - H <= b[0] <= x1 + H):
                    continue
                d = abs(c - (y - 0.25 * H))
                if best is None or d < best:
                    best, target = d, n
            if best is not None and best > 1.5 * H:
                target = None
        if target is not None:
            extra[target].append(i)
    out = []
    for n, L in enumerate(lines):
        out.append(words_in_order(L + extra[n], box, H))
    order = sorted(range(len(out)), key=lambda n: extent(lines[n])[2])
    return [out[n] for n in order]


def words_in_order(strokes_of_line, box, H, word_gap=0.5):
    """A line's strokes in reading order: its words left to right (a word: strokes whose spans overlap or stand
    less than `word_gap` H apart), each word's strokes in writing order."""
    idx = sorted(strokes_of_line, key=lambda j: box[j][0])
    words, x1 = [], None
    for j in idx:
        if x1 is None or box[j][0] - x1 > word_gap * H:
            words.append([j])
            x1 = box[j][2]
        else:
            words[-1].append(j)
            x1 = max(x1, box[j][2])
    return [j for w in words for j in sorted(w)]


def _word(rng, x, y, u, letters):
    """A joined word of synthetic ink (no font): one stroke waving through the letters' height from x along the
    baseline y, with an ascender or a descender now and then. Returns the stroke and where the word ends."""
    n = 12 * letters
    t = np.linspace(0.0, 1.0, n)
    w = 1.1 * u * letters
    xs = x + w * t + 0.1 * u * np.sin(t * letters * 2 * np.pi)
    ys = y - 0.5 * u - 0.45 * u * np.cos(t * letters * 2 * np.pi)
    for k in rng.choice(letters, size=min(2, letters), replace=False):
        a = slice(12 * k + 3, 12 * k + 9)
        ys[a] += (-1.1 if rng.random() < 0.6 else 0.9) * u * np.sin(np.linspace(0, np.pi, 6))
    return np.round(np.stack([xs, ys], 1), 2), x + w


def _mark(x, y, u, kind):
    """A dot (over a letter), a crossbar (through one's top) or a comma (under the baseline) at x on baseline y."""
    if kind == "dot":
        pts = [(x, y - 1.35 * u), (x + 0.04 * u, y - 1.33 * u)]
    elif kind == "bar":
        pts = [(x - 0.3 * u, y - 0.85 * u), (x, y - 0.86 * u), (x + 0.3 * u, y - 0.87 * u)]
    else:
        pts = [(x, y - 0.1 * u), (x - 0.05 * u, y + 0.15 * u), (x - 0.12 * u, y + 0.3 * u)]
    return np.round(np.array(pts, dtype=np.float64), 2)


def _page(rng, lines, u, late=(), marks_after_line=False):
    """Strokes in writing order for lines [(x0, baseline, [letters a word, ...]), ...]. A word's marks follow it,
    or with marks_after_line the line's marks follow the whole line. late: (line, gap, letters) words written after
    every line, each `gap` x-heights after the end of its line."""
    out, ends = [], []
    for x0, y, words in lines:
        x, marks = x0, []
        for n in words:
            s, end = _word(rng, x, y + rng.uniform(-0.1, 0.1) * u, u, n)
            out.append(s)
            m = [_mark(x + rng.uniform(0.2, 0.8) * (end - x), y, u, rng.choice(["dot", "bar", "comma"]))
                 for _ in range(int(rng.integers(0, 3)))]
            (marks.extend if marks_after_line else out.extend)(m)
            x = end + rng.uniform(1.2, 2.0) * u
        ends.append(end)
        out.extend(marks)
    for k, gap, n in late:
        out.append(_word(rng, ends[k] + gap * u, lines[k][1], u, n)[0])
    return out


def _stroke(rng, x0, y0, x1, y1, n=24, bend=0.0):
    """A straight stroke as a hand draws one, a fifth of a pixel of tremor on it; `bend`: an arc this share of its
    length high at the middle (a bend b is about 1 / (1 + 8/3 b^2) straight)."""
    t = np.linspace(0.0, 1.0, n)
    d = 4.0 * bend * t * (1.0 - t)
    return np.round(np.stack([x0 + (x1 - x0) * t - (y1 - y0) * d, y0 + (y1 - y0) * t + (x1 - x0) * d], 1)
                    + rng.uniform(-0.2, 0.2, (n, 2)), 2)


def _words(strokes):
    """The indices of a _page's words: the strokes longer than a mark's three points."""
    return [i for i, s in enumerate(strokes) if len(s) > 3]


def _over(strokes, first, last):
    """The box around the words `first` to `last` of a _page (counted over the page): x0, y0, x1, y1."""
    of = [strokes[i] for i in _words(strokes)[first:last + 1]]
    return (min(s[:, 0].min() for s in of), min(s[:, 1].min() for s in of),
            max(s[:, 0].max() for s in of), max(s[:, 1].max() for s in of))


def _drawn(strokes, after):
    """The strokes with others drawn into them: after = {a word's number: [the strokes drawn right after it]}."""
    at = {w: n for n, w in enumerate(_words(strokes))}
    out = []
    for i, s in enumerate(strokes):
        out.append(s)
        out.extend(after.get(at.get(i), ()))
    return out


def _rule_pages(rng, u, H):
    """The pages of `fixture` whose long straight strokes are not writing (RULE, STRAIGHT)."""
    def page(n, words=(5, 4, 6), pitch=1.3):
        return _page(rng, [(100, 200 + i * pitch * H, list(words)) for i in range(n)], u)
    # Words are counted over the page, three a line: 7 is the third line's second.
    struck = page(6)
    a, b = _over(struck, 7, 7), _over(struck, 12, 14)
    struck = _drawn(struck, {7: [_stroke(rng, a[0] - 8, a[1] + 40, a[2] + 8, a[1] + 34)],
                             17: [_stroke(rng, b[0] - 20, b[1] + 30, b[2] + 20, b[1] + 42, 60)]})
    crossed = page(6)
    a, b = _over(crossed, 4, 4), _over(crossed, 9, 11)
    crossed = _drawn(crossed, {
        4: [_stroke(rng, a[0], a[1] - 15, a[2], a[3] + 15), _stroke(rng, a[2], a[1] - 15, a[0], a[3] + 15)],
        17: [_stroke(rng, b[0], b[1] - 20, b[2], b[3] + 20, 80), _stroke(rng, b[2], b[1] - 20, b[0], b[3] + 20, 80)]})
    under = page(6)
    a, b, c = _over(under, 0, 2), _over(under, 10, 10), _over(under, 15, 17)
    under = _drawn(under, {2: [_stroke(rng, a[0] - 10, a[3] + 6, a[2] + 30, a[3] + 9, 70)],
                           10: [_stroke(rng, b[0], b[3] + 4, b[2], b[3] + 4), _stroke(rng, b[2], b[3] + 10, b[0], b[3] + 10)],
                           17: [_stroke(rng, c[0] - 10, c[3] + 8, c[2] + 200, c[3] + 2, 200)]})
    rules = [_stroke(rng, 80, 200 + 90 * i, 1300, 206 + 90 * i, 150) for i in range(8)]
    rules += [_stroke(rng, 80, 1100, 700, 1130), _stroke(rng, 1300, 1190, 760, 1160)]
    # Nothing on it is a word's stroke: the dashes are the writing, the rules above and below them are not.
    dashes = [_stroke(rng, 100, 300, 900, 330, 90)]
    dashes += [_stroke(rng, 100 + 40 * i, 420 + 0.3 * (i % 2), 118 + 40 * i, 420, 4) for i in range(6)]
    dashes += [_stroke(rng, 900, 500, 100, 530, 90), _stroke(rng, 100, 700, 900, 730, 90)]
    # Straight letters (a tall l, a 1, a slash): inside a line, at its start and alone on one.
    letters = page(4)
    y = [200 + i * 1.3 * H for i in range(6)]
    letters = _drawn(letters, {4: [_stroke(rng, 900, y[1] - 3 * u, 896, y[1], 9)],
                               8: [_stroke(rng, 104, y[3] - 1.6 * u, 100, y[3], 9)],
                               11: [_stroke(rng, 100, y[4] - 1.5 * u, 98, y[4], 9),
                                    _stroke(rng, 150, y[4], 175, y[4] - 1.5 * u, 9)]})
    # Either side of both limits: a little under and over RULE H long, a little over and under STRAIGHT. The strokes
    # count in the page's H, so they are drawn until it stands still.
    text = page(6, (3, 5))
    h = scale_of(text)
    for _ in range(4):
        limits = _drawn(text, {1: [_stroke(rng, 700, y[0], 700 + 1.95 * h, y[0] - 10)],
                               3: [_stroke(rng, 700, y[1], 700 + 2.05 * h, y[1] - 10)],
                               5: [_stroke(rng, 700, y[2], 700 + 3 * h, y[2], 60, 0.18)],
                               7: [_stroke(rng, 700, y[3], 700 + 3 * h, y[3], 60, 0.23)]})
        h = scale_of(limits)
    return {"words struck through": struck, "words crossed out": crossed, "underlines": under, "rules only": rules,
            "dashes between rules": dashes, "short straight letters": letters, "either side of the rule": limits}


def _drawing(rng, n):
    """Short bent strokes all over a page, as a drawing is hatched or stippled: hundreds of parts on bands that run
    into each other, joined pair after pair, where the order of the joining decides what the lines are."""
    out = []
    for _ in range(n):
        x, y = rng.uniform(100, 1300), rng.uniform(150, 1000)
        a, w = rng.uniform(0, 2 * np.pi), rng.uniform(15, 45)
        out.append(_stroke(rng, x, y, x + w * np.cos(a), y + w * np.sin(a), 5, 0.45))
    return out


def fixture(folder):
    """Synthetic pages (no font, no one's ink) and the lines `segment` finds on each: the runtime's test. Each page
    is a case the reader is built for: lines a gap apart, tight lines one letter height apart (only the return to
    the margin tells them apart), indents and a date over a paragraph, marks written after the line, a word added
    to a line later, two columns, a page of marks only, one stroke, no ink; then, since 2026-12-21, words struck
    through and crossed out, underlines, rules and nothing else, dashes between rules, straight letters too short to
    be rules, strokes either side of RULE and STRAIGHT, and a drawing."""
    rng = np.random.default_rng(595)
    # x-height 30 px. A word's stroke is about 0.9 x-heights tall, 2 with an ascender or a descender and 3 with
    # both, so the page's H (scale_of) comes to about 2 x-heights: the line pitches below are in that H, as the
    # owner's everyday lines stand 1.0 to 1.3 H apart.
    u = 30.0
    H = 2 * u
    def para(x0, y0, pitch, n, first_indent=0.0):
        return [(x0 + (first_indent if i == 0 else 0.0), y0 + i * pitch, [int(v) for v in rng.integers(2, 7, size=int(rng.integers(2, 5)))])
                for i in range(n)]
    cases = {
        "gaps": _page(rng, para(100, 200, 2.2 * H, 10), u),
        "tight": _page(rng, para(100, 200, 1.2 * H, 16), u),
        "tighter": _page(rng, para(100, 200, 1.0 * H, 18), u),
        "paragraphs": _page(rng, [(100, 150, [8, 1, 4])] + para(100, 150 + 1.6 * H, 1.15 * H, 6, 2 * H)
                            + para(100, 150 + 10 * H, 1.15 * H, 5, 2 * H), u),
        "marks after the line": _page(rng, para(100, 200, 1.2 * H, 10), u, marks_after_line=True),
        "a word added later": _page(rng, para(100, 200, 1.3 * H, 8), u, late=[(2, 1.6, 3), (5, 2.5, 2), (0, 4.0, 2)]),
        "two columns": _page(rng, [(80, y, w[:2]) for _, y, w in para(80, 200, 1.3 * H, 8)]
                             + [(1100, y, w[:2]) for _, y, w in para(1100, 200, 1.3 * H, 8)], u),
        "marks only": [_mark(200 + 40 * i, 300 + 90 * (i % 3), u, "dot") for i in range(9)],
        "one stroke": [_word(rng, 300, 400, u, 5)[0]],
        "no ink": [],
        **_rule_pages(rng, u, H),       # (last, so the pages before keep the draws they had)
        "a drawing": _drawing(rng, 240),
    }
    os.makedirs(folder, exist_ok=True)
    out = []
    for name, strokes in cases.items():
        out.append({"name": name, "strokes": [s.tolist() for s in strokes], "lines": segment(strokes),
                    "scale": round(scale_of(strokes), 6) if strokes else None})
    with open(os.path.join(folder, "expected.json"), "w") as f:
        json.dump(out, f, separators=(",", ":"))
        f.write("\n")
    return out


def main():
    import argparse
    import sys
    if "--expect" in sys.argv:
        # The lines of every page of the notebooks named, for the runtime's ignored test on private pages
        # (hwrpage.rs real_pages_split_as_the_reference_splits_them): "path TAB lines" a page, lines split by ";"
        # and a line's strokes by ",".
        at = sys.argv.index("--expect")
        with open(sys.argv[at + 1], "w") as f:
            for nb in sys.argv[at + 2:]:
                for path in pages.notebook_pages(nb):
                    if os.path.exists(path):
                        lines = segment(ink_of(path)[2])
                        f.write("%s\t%s\n" % (path, ";".join(",".join(map(str, L)) for L in lines)))
        return
    if "--fixture" in sys.argv:
        for c in fixture(sys.argv[sys.argv.index("--fixture") + 1]):
            print("%-24s %3d strokes, %2d lines, %2d strokes in none" % (
                c["name"], len(c["strokes"]), len(c["lines"]), len(c["strokes"]) - sum(map(len, c["lines"]))))
        return
    ap = argparse.ArgumentParser()
    ap.add_argument("--notebook", required=True)
    ap.add_argument("--set", type=int, default=1, choices=sorted(prompts.SETS))
    ap.add_argument("--model", required=True)
    ap.add_argument("--lm")
    ap.add_argument("--show", action="store_true")
    a = ap.parse_args()
    notebook, set_, model, lm, show = a.notebook, a.set, a.model, a.lm, a.show
    cfg, alphabet, tensors, _ = export.read_model(model)
    rd = decode.reader_for(lm)
    rows = prompts.rows(int(set_))

    def read(strokes):
        if not strokes:
            return ""
        fe = features.features(strokes)
        return rd.read(export.run(cfg, tensors, fe))

    files = pages.notebook_pages(notebook)
    e_rows = e_page = n_chars = 0
    lines_found = rows_with_ink = split = merged = 0
    for sheet, path in enumerate(files):
        if not os.path.exists(path) or sheet * prompts.ROWS >= len(rows):
            continue
        w, h, ink = ink_of(path)
        # The rows as collect.py cuts them (by each stroke's mean height), read one by one.
        cut = [[] for _ in range(prompts.ROWS)]
        for s in ink:
            r = prompts.row_at(s[:, 1].mean() / h)
            if r is not None:
                cut[r].append(s)
        # The page read as a free page: its lines, each given to the row its middle lies in.
        lines = segment(ink)
        lines_found += len(lines)
        got = [[] for _ in range(prompts.ROWS)]
        for L in lines:
            ys = np.concatenate([ink[j][:, 1] for j in L])
            r = prompts.row_at(float(np.median(ys)) / h)
            if r is not None:
                got[r].append((min(ink[j][:, 0].min() for j in L), read([ink[j] for j in L])))
        for r in range(prompts.ROWS):
            _, _, kind, text = rows[sheet * prompts.ROWS + r]
            if not cut[r]:
                continue
            rows_with_ink += 1
            split += len(got[r]) > 1
            merged += len(got[r]) == 0
            a = read(cut[r])
            b = " ".join(t for _, t in sorted(got[r]))
            e_rows += D.edit_distance(a, text)
            e_page += D.edit_distance(b, text)
            n_chars += len(text)
            if show and a != b:
                print("  row %d.%d %r\n    as cut  %r\n    as page %r" % (sheet, r, text, a, b))
    print("%d rows with ink, %d lines found; rows split %d, rows with no line of their own %d" % (
        rows_with_ink, lines_found, split, merged))
    print("CER, rows as cut: %.2f%%; the page read as a free page: %.2f%%" % (
        100.0 * e_rows / n_chars, 100.0 * e_page / n_chars))


if __name__ == "__main__":
    main()
