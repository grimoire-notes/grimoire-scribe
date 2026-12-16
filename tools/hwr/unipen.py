"""Real handwriting from UNIPEN train_r01_v07 (issue #404).

UNIPEN is a set of online handwriting from many writers and many tablets, collected in the 1990s:
isolated characters, isolated words (printed, cursive and mixed) and lines of free text, as pen
paths labeled with what was written. fetch_data.py --unipen fetches the release into DATA/unipen/;
nothing of it enters the repository. Its conditions of use (DATA/unipen/TERMS.txt) allow training
a recognizer that is then sold, ask for the UNIPEN logo in that product's documentation, and forbid
selling or passing on the data itself.

    unipen.py --data DIR --build      parse the release once (about a minute): DIR/unipen/units/,
                                      counts.json, and the writer split, split.json, kept once made
    unipen.py --data DIR --build --resplit   the same, replacing a split.json an older rule made

train.py --unipen SHARE trains on a share of units from the training writers, evaluate.py --unipen
val measures a model on the validation writers, preview.py --unipen CATEGORY draws units.

The format, as this file reads it (its definition, unipen.def, ships with the data):

- A line starting with a dot in the first column starts a keyword; the lines up to the next one are
  its arguments. .INCLUDE names another file, read in its place. .COORD names the columns of a
  point (X and Y among them), .X_POINTS_PER_INCH and the like give the tablet's resolution,
  .WRITER_ID the writer of the components that follow.
- .PEN_DOWN and .PEN_UP start a component, followed by its points. Components are numbered from 0
  in the order they come, again at the start of each file of ink and after each .START_SET; a
  component with no points is not counted.
- .SEGMENT LEVEL DELINEATION QUALITY "LABEL" labels a part of the ink. The delineation lists
  components and ranges of them, a component optionally cut at a point (A:M-B:N, 0-based, both
  ends included). Quality is BAD (illegible), OK, GOOD or ? (unknown).
- The release's data/<category>/ folders hold the .SEGMENT lines of each category and include the
  pen data from include/. One stretch of ink can be a segment of several categories (a line of
  text and each of its characters; a word in category 6 and again in 7).

A unit is one segment of level CHARACTER, WORD or TEXT: its pen-down strokes (pen-up components
are the pen in the air, not ink) and its label. Strokes are in units of 0.1 mm where the tablet's
resolution is given, y growing downward, words in reading order and each word's strokes in the
order they were written (a line's late i dots and t bars move back to the ink they lie on,
reading_order). Categories, each unit in one:

    digits, upper, lower, symbols   a character segment, by the class of its label
    cursive                         a word of category 6 (cursive or mixed, letters only)
    words                           a word of category 7 that category 6 does not hold (printed,
                                    or with digits or symbols)
    text                            a segment of category 8: two words or more of free text

Left out, and counted in counts.json: units marked BAD; labels with a character outside the
alphabet, or with none; a delineation that names no ink; text written on more than one line (a
unit is at most one line; most such units are lists whose words are also word segments); words
and text of a source whose words are mostly not English, measured as the share of its words of 3
letters or more that occur in the training books, below ENGLISH_SHARE (the sources below it hold
German sentences, German words, German place names and random letter strings, at 0.00 to 0.25;
the lowest kept are lists of English words and names, at 0.44 to 0.47). Their characters stay. A
label's \\@ marks a ligature (one source's convention, declared in its documentation): it is
removed from words, and a segment that is only a ligature is left out.

Orientation: every source of this release stores y growing upward (the format measures guide lines
from the bottom of the box), and build() turns them over. --build prints two checks per source,
both positive when y grows downward: the ink of labels that reach only up from the x-height band
(ascenders, capitals, digits) lies lower in its box than that of labels that reach only down
(descenders), and pen strokes mostly travel down the page. The first is positive for every source
it can be measured on; the second is not a test for one-stroke cursive words or isolated cursive
letters. CHECK marks a source whose first check is not positive, or that has none and fails the
second.

Writers: a .WRITER_ID (compared without case) names a recording session, and some people have more
than one: one source gives each of a writer's sessions its own id, the session and then the writer
(rNN-WW), and re-releases a session's characters under another session's id; others put a name or
initials before a session or registration number (<name>_1 and <name>_2). person_key takes such
an id to its person: rNN-WW to r*-WW, and an id ending in an underscore and a number to what comes
before. Different writers can share such a prefix (two such groups in this release hold three and
five different hands, and a few more, all on the training side, may join different people); they
are kept together too, which costs only the evenness of the split.

The split (version 2, by person): each id is first given train, val or test by the SHA-256 of the
id, 80/10/10, and then every id of one person goes to the first of train, val and test that one of
its ids was given. So all of a person's units are in one split, and no id leaves training: the runs
trained on version 1, which split by id alone, trained only on people who are still training
writers. split.json records the assignment and is never made again once it exists; --resplit
replaces one an older rule made, keeping it beside as split-v1.json. UNIPEN's own test sets are not
part of this release. The test split here was read to report models in round 2, at several model
states, and was retired by the owner on 2026-12-15: load() refuses it, and its people stay out of
training and validation, so the split stays as it is.

train.py --mix ...,unipen_chars=SHARE trains on the training people's characters written alone
(ISOLATED: digits, capitals, small letters, marks; data.py leaves out a unit whose ink is also a
validation unit's, ink_key), and evaluate.py --unipen val reports the validation writers by kind
(KINDS) as well as by category.
"""

import argparse
import collections
import hashlib
import json
import os
import re
import sys

import numpy as np

import text

RELEASE = os.path.join("unipen", "CDROM", "train_r01_v07")     # inside DATA/unipen/
CATS = ("digits", "upper", "lower", "symbols", "cursive", "words", "text")
JOINED = ("cursive", "text")    # joined real writing, the primary measure on the validation writers
ISOLATED = ("digits", "upper", "lower", "symbols")      # a character written alone
# The kinds the validation writers are reported by: characters written alone (capitals, small
# letters, marks), digits written alone, words (cursive and other), lines of free text.
KINDS = {"characters": ("upper", "lower", "symbols"), "digits": ("digits",), "words": ("cursive", "words"),
         "lines": ("text",)}
SPLITS = ("train", "val", "test")
# The test writers were read at several model states in round 2 and retired by the owner on
# 2026-12-15: load() refuses them. They stay in split.json, so that no later rule moves a person.
RETIRED = ("test",)
SPLIT_VERSION = 2       # 1: by writer id; 2: by person (person_key), every id of a person together
LEVELS = {"CHARACTER", "WORD", "TEXT"}
ENGLISH_SHARE = 0.35
LEFT_OUT = ("marked BAD", "no label", "only a ligature", "a character outside the alphabet",
            "a character segment of more than one character", "no ink at the delineation",
            "words of a source that is mostly not English", "text on more than one line")
UNIT_MM = 0.1           # the stored unit, where the tablet's resolution is known
LIGATURE = "\x00"       # what \@ becomes while a label is read


# ---------------------------------------------------------------------------------------------
# Reading the format

def _records(path):
    """The keyword records of one file, in order: (keyword, argument lines)."""
    out = []
    kw, args = None, []
    with open(path, encoding="latin-1") as f:
        for line in f:
            if line.startswith(".") and len(line) > 1 and line[1].isalpha():
                if kw is not None:
                    out.append((kw, args))
                head = line.split(None, 1)
                kw, args = head[0], [head[1]] if len(head) > 1 else []
            elif kw is not None:
                args.append(line)
    if kw is not None:
        out.append((kw, args))
    return out


def _label(args):
    """The [L] argument at the end of a .SEGMENT: between the first and the last double quote, with
    the format's escapes (\\" \\\\ \\t \\n) and runs of white space made one space."""
    s = " ".join(a.rstrip("\n") for a in args)
    i, j = s.find('"'), s.rfind('"')
    if i < 0 or j <= i:
        return None
    s, out, k = s[i + 1:j], [], 0
    while k < len(s):
        c = s[k]
        if c == "\\" and k + 1 < len(s):
            n = s[k + 1]
            out.append({"t": " ", "n": " ", "@": LIGATURE}.get(n, n))
            k += 2
            continue
        out.append(c)
        k += 1
    return " ".join("".join(out).split())


def _delineation(d):
    """[(component, first point, last point or None for its end)] of an A[:M]-B[:N],C expression,
    or None when it is not one."""
    out = []
    for item in d.split(","):
        a, _, b = item.partition("-")
        try:
            ac, _, am = a.partition(":")
            ac, am = int(ac), int(am) if am else 0
            if b:
                bc, _, bn = b.partition(":")
                bc, bn = int(bc), int(bn) if bn else None
            else:
                bc, bn = ac, None
        except ValueError:
            return None
        if bc < ac:
            return None
        for c in range(ac, bc + 1):
            out.append((c, am if c == ac else 0, bn if c == bc else None))
    return out


class _Reader:
    """Reads one data file with its includes in place: the components of the current set and the
    segments, each with the components it can refer to."""

    def __init__(self, include_root, cache):
        self.root, self.cache = include_root, cache
        self.coord, self.res, self.writer = ["X", "Y"], [None, None], None
        self.comps, self.origin, self.sets = [], None, 0   # components: (pen down?, (n, 2) points, writer, res)
        self.segments = []       # (level, delineation, quality, label, components, origin)
        self.odd_points = 0

    def _resolve(self, name, here):
        for base in (here, self.root):
            p = os.path.normpath(os.path.join(base, name.strip()))
            if os.path.isfile(p):
                return p
        return None

    def read(self, path, depth=0):
        recs = self.cache.get(path)
        if recs is None:
            recs = self.cache[path] = _records(path)
        here = os.path.dirname(path)
        if any(kw in (".PEN_DOWN", ".PEN_UP") for kw, _ in recs):
            self._new_set(path)              # a file of ink starts its own count
        for kw, args in recs:
            first = args[0].split() if args else []
            if kw == ".INCLUDE" and first and depth < 4:
                p = self._resolve(first[0], here)
                if p:
                    self.read(p, depth + 1)
            elif kw == ".COORD":
                self.coord = " ".join(args).split() or ["X", "Y"]
            elif kw in (".X_POINTS_PER_INCH", ".Y_POINTS_PER_INCH", ".X_POINTS_PER_MM", ".Y_POINTS_PER_MM") and first:
                try:
                    v = float(first[0])
                except ValueError:
                    continue
                if v > 0:
                    self.res[kw[1] == "Y"] = v / 25.4 if kw.endswith("INCH") else v
            elif kw == ".WRITER_ID" and first:
                self.writer = " ".join(first)
            elif kw == ".START_SET":
                self._new_set(path)
            elif kw in (".PEN_DOWN", ".PEN_UP"):
                pts = self._points(args)
                if len(pts):
                    self.comps.append((kw == ".PEN_DOWN", pts, self.writer, tuple(self.res)))
            elif kw == ".SEGMENT" and len(first) >= 2:
                label = _label(args) if len(first) >= 4 else None
                quality = first[2] if len(first) >= 3 else "?"
                self.segments.append((first[0], first[1], quality, label, self.comps, self.origin))

    def _new_set(self, path):
        self.sets += 1
        self.comps, self.origin = [], (os.path.relpath(path, self.root), self.sets)

    def _points(self, args):
        if "X" not in self.coord or "Y" not in self.coord:
            return np.zeros((0, 2))
        nc, ix, iy = len(self.coord), self.coord.index("X"), self.coord.index("Y")
        try:
            v = np.array(" ".join(args).split(), dtype=np.float64)
        except ValueError:
            v = None
        if v is None or len(v) % nc:
            # Not whole points: read a point per line, its first columns.
            self.odd_points += 1
            rows = []
            for a in args:
                t = a.split()
                if len(t) > max(ix, iy):
                    try:
                        rows.append((float(t[ix]), float(t[iy])))
                    except ValueError:
                        pass
            return np.array(rows, dtype=np.float64).reshape(-1, 2)
        v = v.reshape(-1, nc)
        return np.stack([v[:, ix], v[:, iy]], axis=1)


def _ink(comps, parts):
    """The pen-down strokes a delineation names, in writing order, and the first component's
    writer and resolution; None when it names a component that is not there."""
    strokes, writer, res = [], None, None
    for c, m, n in sorted(parts):
        if c >= len(comps):
            return None
        down, pts, w, r = comps[c]
        if writer is None:
            writer, res = w, r
        if not down:
            continue
        pts = pts[m:None if n is None else n + 1]
        if len(pts):
            strokes.append(pts)
    return strokes, writer, res


def char_class(c):
    if c.isdigit():
        return "digits"
    if "A" <= c <= "Z":
        return "upper"
    if "a" <= c <= "z":
        return "lower"
    return "symbols"


def _scan_source(args):
    """Every segment of one source folder (the three letters under data/<category>/), all
    categories: a list of raw units and the counts of what was left out while reading."""
    root, source = args
    include_root = os.path.join(root, "include")
    cache, left = {}, collections.Counter()
    found = {}            # (file, delineation, label) -> unit
    for cat_dir in sorted(os.listdir(os.path.join(root, "data"))):
        top = os.path.join(root, "data", cat_dir, source)
        if not os.path.isdir(top):
            continue
        for d, _, files in sorted(os.walk(top)):
            for f in sorted(files):
                if not f.endswith(".dat"):
                    continue
                r = _Reader(include_root, cache)
                r.read(os.path.join(d, f))
                left["points read line by line"] += r.odd_points
                for level, delin, quality, label, comps, origin in r.segments:
                    if level not in LEVELS:
                        continue
                    parts = _delineation(delin)
                    got = _ink(comps, parts) if parts else None
                    if got is None or not got[0]:
                        left["no ink at the delineation"] += 1
                        continue
                    strokes, writer, res = got
                    key = (origin, delin, label)
                    u = found.get(key)
                    if u is None:
                        u = found[key] = dict(source=source, file="%s#%d" % origin, delineation=delin, level=level,
                                              quality=quality, raw_label=label, writer=writer or source + ":" + f,
                                              res=res, strokes=strokes, bench=set())
                    u["bench"].add(cat_dir)
                    if quality == "BAD":
                        u["quality"] = "BAD"
        cache.clear()
    return source, list(found.values()), left


# ---------------------------------------------------------------------------------------------
# From raw segments to units

def _physical(strokes, res):
    """Strokes in UNIT_MM where both resolutions are known (y made to x's scale otherwise)."""
    rx, ry = res
    if rx and ry:
        k = np.array([1.0 / (rx * UNIT_MM), 1.0 / (ry * UNIT_MM)])
    elif rx or ry:
        k = np.array([1.0, 1.0]) / ((rx or ry) * UNIT_MM)
    else:
        k = np.array([1.0, 1.0])
    return [s * k for s in strokes]


def _down_share(strokes):
    """The share of the ink's length below the middle of its box (y as stored)."""
    pts = np.concatenate(strokes)
    mid = 0.5 * (pts[:, 1].min() + pts[:, 1].max())
    below = total = 0.0
    for s in strokes:
        if len(s) < 2:
            continue
        d = np.sqrt(((s[1:] - s[:-1]) ** 2).sum(1))
        m = 0.5 * (s[1:, 1] + s[:-1, 1])
        below += d[m > mid].sum()
        total += d.sum()
    return below / total if total > 0 else 0.5


def _height(strokes):
    """A local measure of the writing's size: the median height of its strokes."""
    h = [float(np.ptp(st[:, 1])) for st in strokes if len(st) > 1]
    return max(float(np.median(h)) if h else 0.0, 1e-6)


def _lines(strokes):
    """How many lines of writing a unit holds (y down). A stroke starts a new line when it begins
    more than 4 stroke heights left of the line's right end and lies a stroke height or more below
    the line's middle (a stroke written back over the line, an i's dot or a t's bar, lies on it or
    above it)."""
    h = _height(strokes)
    lines, right, ys = 1, strokes[0][:, 0].max(), [float(np.median(strokes[0][:, 1]))]
    for st in strokes[1:]:
        y = float(np.median(st[:, 1]))
        if st[0, 0] < right - 4 * h and y > np.median(ys) + h:
            lines, right, ys = lines + 1, st[:, 0].max(), [y]
        else:
            right = max(right, st[:, 0].max())
            ys.append(y)
    return lines


def reading_order(strokes):
    """A line's strokes with its late strokes moved back to the ink they belong to, as the device's
    segmenter gives a line: words in reading order, a word's strokes in the order written. A stroke
    that lies more than 3 stroke heights left of the farthest point reached before it (an i's dot or
    a t's bar added after later words) moves to just after the last earlier stroke it lies over (the
    end of a cursive word, the letter under it in a printed one), or the nearest one."""
    h = _height(strokes)
    main, late, right = [], [], -np.inf
    for st in strokes:
        if float(st[:, 0].max()) < right - 3 * h:
            late.append(st)
        else:
            main.append([st])
            right = max(right, float(st[:, 0].max()))
    for st in late:
        c = float(st[:, 0].mean())
        span = [(float(g[0][:, 0].min()), float(g[0][:, 0].max())) for g in main]
        over = [i for i, (x0, x1) in enumerate(span) if x0 <= c <= x1]
        i = over[-1] if over else min(range(len(span)), key=lambda i: max(span[i][0] - c, c - span[i][1]))
        main[i].append(st)
    return [st for g in main for st in g]


_UP = set("bdhklt") | set("ABCDEFGHIJKLMNOPQRSTUVWXYZ") | set("0123456789")
_DOWN = set("gpqy")
_PLAIN = set("acemnorsuvwxzi .'-")


def _reach(label, level):
    """1 when a label's letters reach only up from the x-height band (ascenders, capitals, digits),
    -1 when only down (descenders), else 0. Of single characters only b d h k and g p q y count."""
    if level == "CHARACTER" and label not in ("b", "d", "h", "k", "g", "p", "q", "y"):
        return 0
    if any(c not in _UP | _DOWN | _PLAIN for c in label):
        return 0
    up, down = any(c in _UP for c in label), any(c in _DOWN for c in label)
    return 1 if up and not down else -1 if down and not up else 0


def checks(units):
    """Per source, two tests that y grows downward in the units: the ink of labels that reach only
    up lies lower in its box than that of labels that reach only down (contrast > 0), and pen
    strokes mostly travel down the page (travel > 0)."""
    acc = collections.defaultdict(lambda: dict(up=[], down=[], num=0.0, den=0.0))
    for u in units:
        a = acc[u["source"]]
        r = _reach(u["label"], "CHARACTER" if u["cat"] in ("digits", "upper", "lower", "symbols") else "WORD")
        if r:
            a["up" if r > 0 else "down"].append(_down_share(u["strokes"]))
        for st in u["strokes"]:
            if len(st) >= 3:
                a["num"] += float(st[-1, 1] - st[0, 1])
                a["den"] += float(abs(st[-1, 1] - st[0, 1]))
    out = {}
    for src, a in sorted(acc.items()):
        c = float(np.mean(a["up"]) - np.mean(a["down"])) if len(a["up"]) >= 3 and len(a["down"]) >= 3 else None
        t = a["num"] / a["den"] if a["den"] else None
        out[src] = dict(contrast=c, n_up=len(a["up"]), n_down=len(a["down"]), travel=t)
    return out


def build(data, workers=6):
    import multiprocessing
    root = os.path.join(data, "unipen", RELEASE)
    if not os.path.isdir(root):
        sys.exit("no %s: run fetch_data.py --unipen first" % root)
    sources = sorted({s for c in os.listdir(os.path.join(root, "data"))
                      for s in os.listdir(os.path.join(root, "data", c))})
    left = collections.Counter()
    raw = []
    with multiprocessing.Pool(workers) as pool:
        for source, units, l in pool.imap_unordered(_scan_source, [(root, s) for s in sources]):
            raw.extend(units)
            left.update(l)
            print("  %s: %d segments" % (source, len(units)), flush=True)
    raw.sort(key=lambda u: (u["source"], u["file"], u["delineation"], u["raw_label"] or ""))

    # Labels, and the share of English words per source.
    import data as D
    _, corpus = D.load(data, False, False)
    english = corpus.counts
    words = collections.defaultdict(lambda: [0, 0])
    for u in raw:
        lab = u["raw_label"]
        u["label"] = None if lab is None else " ".join(lab.replace(LIGATURE, "").split())
        if u["level"] != "CHARACTER" and u["label"]:
            for w in re.findall(r"[a-z]+", u["label"].lower()):
                if len(w) >= 3:
                    words[u["source"]][0] += w in english
                    words[u["source"]][1] += 1
    share = {s: (k / n if n else 1.0) for s, (k, n) in words.items()}

    units = []
    seen = set()
    for u in raw:
        lab, src = u["label"], u["source"]
        if u["quality"] == "BAD":
            left["marked BAD"] += 1
            continue
        if lab is None or lab == "":
            left["no label" if lab is None or u["raw_label"] == "" else "only a ligature"] += 1
            continue
        if any(c not in text.INDEX for c in lab):
            left["a character outside the alphabet"] += 1
            continue
        if u["level"] == "CHARACTER" and len(lab) != 1:
            left["a character segment of more than one character"] += 1
            continue
        if u["level"] != "CHARACTER" and share.get(src, 1.0) < ENGLISH_SHARE:
            left["words of a source that is mostly not English"] += 1
            continue
        strokes = [s * [1.0, -1.0] for s in _physical(u["strokes"], u["res"])]
        if u["level"] == "TEXT":
            if _lines(strokes) > 1:
                left["text on more than one line"] += 1
                continue
            strokes = reading_order(strokes)
        bench = u["bench"]
        if u["level"] == "CHARACTER":
            cat = char_class(lab)
        elif "8" in bench and u["level"] == "TEXT":
            cat = "text"
        elif "6" in bench:
            cat = "cursive"
        else:
            cat = "words"
        key = (u["file"], u["delineation"], lab)
        if key in seen:
            left["the same ink and label again"] += 1
            continue
        seen.add(key)
        units.append(dict(label=lab, cat=cat, writer=u["writer"], source=src, file=u["file"],
                          delineation=u["delineation"], quality=u["quality"], bench=sorted(bench),
                          mm=bool(u["res"][0] or u["res"][1]), strokes=[s.astype(np.float32) for s in strokes]))
    every = sorted({writer_key(u["writer"]) for u in raw})
    return units, every, left, share, checks(units)


# ---------------------------------------------------------------------------------------------
# The writer split

def writer_key(w):
    return w.strip().lower()


def person_key(w):
    """The person a writer id names, as far as the ids tell (the docstring above): rNN-WW is r*-WW,
    an id ending in an underscore and a number is what comes before them, any other id itself."""
    w = writer_key(w)
    m = re.fullmatch(r"r\d+-(\d+)", w)
    if m:
        return "r*-" + m.group(1)
    m = re.fullmatch(r"(.*[a-z].*)_\d+", w)
    return m.group(1) if m else w


def assign(writer):
    """train, val or test for a writer id: by the SHA-256 of the id, 80/10/10 (version 1's rule)."""
    h = int(hashlib.sha256(writer_key(writer).encode("utf-8")).hexdigest()[:8], 16) % 100
    return "train" if h < 80 else "val" if h < 90 else "test"


def split_of(ids, first=None):
    """{id: split} by person: each id as `first` has it (by default assign()), then every id of one
    person in the first of train, val and test that one of its ids is in."""
    first = first or {w: assign(w) for w in ids}
    people = collections.defaultdict(list)
    for w in ids:
        people[person_key(w)].append(w)
    out = {}
    for ws in people.values():
        sp = min((first[w] for w in ws), key=SPLITS.index)
        out.update((w, sp) for w in ws)
    return out


def save(data, units, every, left, share, check, resplit=False):
    """DATA/unipen/units/ (the ink: points.npy, stroke_end.npy, unit_end.npy; meta.json), split.json
    when there is none (with resplit, also when an older rule made the one there), counts.json."""
    folder = os.path.join(data, "unipen")
    out = os.path.join(folder, "units")
    os.makedirs(out, exist_ok=True)
    strokes = [st for u in units for st in u["strokes"]]
    np.save(os.path.join(out, "points.npy"), np.concatenate(strokes).astype(np.float32))
    np.save(os.path.join(out, "stroke_end.npy"), np.cumsum([len(st) for st in strokes]).astype(np.int64))
    np.save(os.path.join(out, "unit_end.npy"), np.cumsum([len(u["strokes"]) for u in units]).astype(np.int64))
    with open(os.path.join(out, "meta.json"), "w") as f:
        json.dump([{k: v for k, v in u.items() if k != "strokes"} for u in units], f)
    # Every writer of the release is in the split, units or not, so that no later rule moves one.
    split_path = os.path.join(folder, "split.json")
    split, first, rule, old = None, None, "", None
    if os.path.exists(split_path):
        split = json.load(open(split_path))
        missing = [w for w in every if w not in split["writers"]]
        if missing:
            sys.exit("%d writers are not in %s; it is kept as it is" % (len(missing), split_path))
        old = split.get("version", 1)
        if old == SPLIT_VERSION:
            old = None
        elif not resplit:
            sys.exit("%s is split by an older rule (version %d: %s); the split is now by person (version %d). "
                     "--resplit replaces it and keeps it as split-v%d.json" % (split_path, old, split["rule"],
                                                                              SPLIT_VERSION, old))
        else:
            # The old file's assignment, not the rule's, so that no id it trained on leaves training.
            # Where the two agree (a file this code made), the new file is what a fresh build makes.
            first, split = split["writers"], None
            if any(first[w] != assign(w) for w in every):
                rule = "; the first assignment is version %d's (split-v%d.json)" % (old, old)
    if split is None:
        people = collections.defaultdict(list)
        for w in every:
            people[person_key(w)].append(w)
        split = dict(release="UNIPEN train_r01_v07", version=SPLIT_VERSION, writers=split_of(every, first),
                     rule="by person (unipen.person_key): each lowercased .WRITER_ID by sha256(id) % 100, 0-79 train, "
                          "80-89 val, 90-99 test, then every id of a person in the first of train, val, test that "
                          "one of its ids has" + rule,
                     people={p: sorted(ws) for p, ws in people.items() if len(ws) > 1})
        with open(split_path + ".new", "w") as f:
            json.dump(split, f, indent=0, sort_keys=True)
        if old is not None:
            os.replace(split_path, os.path.join(folder, "split-v%d.json" % old))
        os.replace(split_path + ".new", split_path)
    person = {}
    for w in every:
        person.setdefault(person_key(w), set()).add(split["writers"][w])
    if any(len(v) > 1 for v in person.values()):
        sys.exit("%s puts one person in two splits; person_key changed since it was made: raise SPLIT_VERSION"
                 % split_path)
    counts = {sp: {c: 0 for c in CATS + ("all",)} for sp in SPLITS}
    for u in units:
        sp = split["writers"][writer_key(u["writer"])]
        counts[sp][u["cat"]] += 1
        counts[sp]["all"] += 1

    def per_split(us, key):
        """How many distinct key(writer) the units have in each split."""
        where = {key(u["writer"]): split["writers"][writer_key(u["writer"])] for u in us}
        return {sp: sum(1 for v in where.values() if v == sp) for sp in SPLITS}
    report = dict(units=counts, writers=per_split(units, person_key),
                  joined_writers=per_split([u for u in units if u["cat"] in JOINED], person_key),
                  writer_ids=per_split(units, writer_key),
                  left_out={k: left.get(k, 0) for k in LEFT_OUT},
                  notes={k: v for k, v in left.items() if k not in LEFT_OUT},
                  english_share=share, orientation_checks=check)
    with open(os.path.join(folder, "counts.json"), "w") as f:
        json.dump(report, f, indent=1)
    return report


# ---------------------------------------------------------------------------------------------
# Reading the built units

def load(data, splits=("train", "val"), cats=CATS):
    """[(strokes, label, category, writer)] of the given splits and categories, in a fixed order.
    Strokes are float32 (n, 2) arrays of x, y (y down), views of one memory-mapped file, so the
    workers of a training run share it. A retired split (RETIRED) is refused."""
    gone = [sp for sp in splits if sp in RETIRED]
    if gone:
        sys.exit("UNIPEN %s: retired by the owner on 2026-12-15 after round 2 read it at several model states; "
                 "it is not read again (README, UNIPEN)" % ", ".join(gone))
    folder = os.path.join(data, "unipen", "units")
    if not os.path.exists(os.path.join(folder, "meta.json")):
        sys.exit("no %s: run unipen.py --data DATA --build first" % folder)
    pts = np.load(os.path.join(folder, "points.npy"), mmap_mode="r")
    se = np.load(os.path.join(folder, "stroke_end.npy"))
    ue = np.load(os.path.join(folder, "unit_end.npy"))
    split = json.load(open(os.path.join(data, "unipen", "split.json")))["writers"]
    out = []
    for i, m in enumerate(json.load(open(os.path.join(folder, "meta.json")))):
        if split[writer_key(m["writer"])] not in splits or m["cat"] not in cats:
            continue
        k0 = ue[i - 1] if i else 0
        out.append(([pts[(se[k - 1] if k else 0):se[k]] for k in range(k0, ue[i])], m["label"], m["cat"], m["writer"]))
    return out


def sample(data, split, cats=CATS, n_per_cat=0, seed=3001):
    """(strokes, label, category) of a split's units of the given categories; with n_per_cat, at
    most that many of each category, chosen at random once (the same every time)."""
    rows = load(data, (split,), cats)
    if n_per_cat:
        rng = np.random.default_rng(seed)
        by = collections.defaultdict(list)
        for r in rows:
            by[r[2]].append(r)
        rows = []
        for c in cats:
            v = by.get(c, [])
            rows.extend(v[i] for i in sorted(rng.permutation(len(v))[:n_per_cat]))
    return [(s, t, c) for s, t, c, _ in rows]


def ink_key(strokes):
    """The same ink gives the same key: a digest of the points, stroke by stroke."""
    h = hashlib.sha256()
    for st in strokes:
        h.update(np.ascontiguousarray(st, dtype=np.float32).tobytes())
        h.update(b"|")
    return h.digest()


def bend(strokes, rng):
    """For training: a real unit a little slanted, wider or narrower, and turned, as synth.py and
    uji.py vary their ink."""
    pts = np.concatenate(strokes)
    cx, cy = float(pts[:, 0].mean()), float(pts[:, 1].mean())
    slant, wide, slope = rng.normal(0.0, 0.1), rng.uniform(0.88, 1.12), rng.normal(0.0, 0.02)
    out = []
    for st in strokes:
        x, y = st[:, 0] - cx, st[:, 1] - cy
        x = (x - slant * y) * wide
        out.append(np.stack([x, y + slope * x], axis=1))
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--build", action="store_true", required=True)
    ap.add_argument("--resplit", action="store_true",
                    help="replace a split.json an older rule made (kept as split-v1.json); a deliberate step")
    ap.add_argument("--workers", type=int, default=6)
    a = ap.parse_args()
    r = save(a.data, *build(a.data, a.workers), resplit=a.resplit)
    print("source  English share  contrast (n up, n down)  travel   (both > 0 when y grows downward)")
    for src, c in r["orientation_checks"].items():
        bad = c["contrast"] <= 0 if c["contrast"] is not None else not c["travel"] or c["travel"] <= 0
        print("%s  %5.2f  %s (%d, %d)  %s%s" % (src, r["english_share"].get(src, 1.0),
              "%+.3f" % c["contrast"] if c["contrast"] is not None else "   -  ", c["n_up"], c["n_down"],
              "%+.2f" % c["travel"] if c["travel"] is not None else "  - ", "  CHECK" if bad else ""))
    print(json.dumps({k: r[k] for k in ("units", "writers", "joined_writers", "writer_ids", "left_out", "notes")},
                     indent=1))


if __name__ == "__main__":
    main()
