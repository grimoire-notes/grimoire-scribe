"""The page reader (issue #595, phase 1 of #404): a page's ink to lines, each line's strokes in reading order
(words left to right, writing order inside a word), each line then read. The reference for the runtime's.

    pagereader.py --notebook DIR --set N --model model.bin --lm FILE [--show]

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


def main():
    import argparse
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
