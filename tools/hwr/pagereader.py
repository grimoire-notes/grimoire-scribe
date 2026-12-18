"""The page reader (issue #595, phase 1 of #404): a page's ink to lines, each line's strokes in reading order
(words left to right, writing order inside a word), each line then read. The reference for the runtime's.

    pagereader.py --notebook DIR --set N --model model.bin --lm FILE [--show]

reads a notebook of handwriting sheets (prompts.py) as free pages and scores the reading against the rows the
sheets asked for, beside the same model reading the rows as collect.py cuts them (by each stroke's mean height):
the difference is what finding the lines costs.

How lines are found (`segment`): a stroke's height on the page is the median of its points' heights, which stays
on the line for a cursive word whatever its ascenders and descenders, and for a capital written first. The
strokes taller or wider than 0.4 H (H: the 75th percentile of the page's stroke heights) sorted by that height
fall into lines wherever two in a row are more than 0.9 H apart; the smaller marks (dots, crossbars, commas,
quotes) then join the line whose band holds them, horizontally inside its ink. In a line, a gap over 0.5 H
starts a word and one over 5 H another line (a second column).

On the owner's second sheets (w02, 12 pages of cursive, 2026-12-17) it finds the 120 rows as 120 lines; the
0.4.0 model reads them at 14.62% CER with the shipped language model, against 14.53% for the rows as cut.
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
    """A page's writing strokes in writing order: (w, h, [(n, 2) arrays])."""
    w, h, strokes = pages.read_page(path)
    out = []
    for tool, ext, pts in strokes:
        if len(pts) == 0 or pts[:, 0].max() < -1000:
            continue
        if tool == pages.ERASER or not pages.is_writing(tool, ext):
            continue
        out.append(pts[:, :2].astype(np.float64))
    return w, h, out


def scale_of(strokes):
    """A letter's height on this page: the 75th percentile of the strokes' heights."""
    hs = [s[:, 1].max() - s[:, 1].min() for s in strokes]
    hs = [v for v in hs if v > 0]
    return float(np.percentile(hs, 75)) if hs else 1.0


def segment(strokes, small_share=0.4, gap=0.9, word_gap=0.5, column_gap=5.0):
    """Lines (top to bottom), each a list of stroke indices in reading order: words left to right, writing order
    inside a word. A stroke's height is the median of its points' heights (it stays on the line for a cursive word
    whatever its ascenders and descenders); the strokes sorted by it fall into lines where two in a row are more
    than `gap` H apart. Small marks (dots, crossbars, commas, quotes) then join the line whose band holds them."""
    if not strokes:
        return []
    H = scale_of(strokes)
    box = [(s[:, 0].min(), s[:, 1].min(), s[:, 0].max(), s[:, 1].max()) for s in strokes]
    center = [float(np.median(s[:, 1])) for s in strokes]
    big = [i for i, b in enumerate(box) if max(b[2] - b[0], b[3] - b[1]) >= small_share * H]
    small = [i for i, b in enumerate(box) if max(b[2] - b[0], b[3] - b[1]) < small_share * H]
    if not big:
        big, small = small, []
    lines = []
    for i in sorted(big, key=lambda j: center[j]):
        if lines and center[i] - center[lines[-1][-1]] <= gap * H:
            lines[-1].append(i)
        else:
            lines.append([i])
    for i in small:
        b, c = box[i], center[i]
        best, bd = None, None
        for L in lines:
            lo, hi = min(box[j][1] for j in L), max(box[j][3] for j in L)
            d = 0.0 if lo - 0.3 * H <= c <= hi + 0.3 * H else min(abs(c - lo), abs(c - hi))
            x0, x1 = min(box[j][0] for j in L) - H, max(box[j][2] for j in L) + H
            if x0 <= b[0] <= x1 and (bd is None or d < bd):
                best, bd = L, d
        if best is not None and bd < 1.5 * H:
            best.append(i)
    out = []
    for L in sorted(lines, key=lambda L: float(np.median([center[j] for j in L]))):
        idx = sorted(L, key=lambda j: box[j][0])
        words, wx1 = [[idx[0]]], box[idx[0]][2]
        parts = [words]
        for j in idx[1:]:
            g = box[j][0] - wx1
            if g > column_gap * H:
                words = [[j]]
                parts.append(words)
                wx1 = box[j][2]
                continue
            if g > word_gap * H:
                words.append([j])
            else:
                words[-1].append(j)
            wx1 = max(wx1, box[j][2])
        for words in parts:
            out.append([j for w in words for j in sorted(w)])
    return out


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
