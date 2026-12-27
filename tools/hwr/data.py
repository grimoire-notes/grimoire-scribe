"""Training and test batches (issue #404).

The data folder (--data) is outside the repository and holds fonts/, text/ and uji/
(fetch_data.py). Three fonts, two books and the UJI set's test and validation writers are never
trained on: the test and validation sets are written with them.

Training sources (SOURCES), mixed in the shares train.py's --mix gives:

    fonts         synthetic ink: training text in a training font (synth.py), a share in its joined hand
    uji           words in the separately written characters of the UJI set's 34 training writers
    unipen        the UNIPEN lane's hook: tools/hwr/unipen.py, when present (below)
    chars         characters written alone or apart and numbers (text.chars_sample) at a tight
                  writer's gaps: in a training font (synth.ink's gap), a share in UJI training
                  writers' characters
    unipen_chars  UNIPEN's characters written alone (unipen.ISOLATED) of its training people
    donated       rows of donated sheets (collect.py's output, DATA/real/WRITER.jsonl) but the
                  held-out slice; writers by train.py --donated (DONATED_WRITERS by default)

A source is an object with `sample(rng, limit)`: one unit as (strokes, text, words) or None to be
asked again. strokes are (n, 2) arrays of x, y in page pixels, y down, in writing order; text is in
text.ALPHABET with at most `limit` characters when the source can choose its length (a real line
cannot, and may be longer); words is each stroke's word number, or None when the source does not
know it. A source may also have `shortest`, the fewest characters of any unit it gives (1 when it
has none: it writes text of any length), and `max_t`, the most points a unit of it may have once
features.py has read it (MAX_T when it has none).

The UNIPEN hook. unipen.py provides either

    train_source(data, cats)  a source as above, on the training writers of the split file in DATA
    validation(data, n, seed) up to n units of the validation writers: [(strokes, text), ...]

or the reader the UNIPEN lane wrote, which this file adapts:

    load(data, splits, cats)  [(strokes, text, category, writer), ...] of those splits
    sample(data, split, cats) [(strokes, text, category), ...]
    bend(strokes, rng)        its own small slant, width and slope for training (used when there)
    JOINED, CATS              the cursive and free-text categories, and all of them

train.py evaluates the validation writers every report as "unipen_val" (with the second reader:
every validation unit of JOINED, the round's primary measure) and, when it is there, keeps the
checkpoint with the lowest error on it; and reports their characters and digits written alone
(unipen_kinds), never chosen on. The test writers are not read here (unipen.RETIRED).

Donated sheets. A writer copies the sheets of prompts.py and collect.py turns the notebook into
DATA/real/WRITER.jsonl, one row of a sheet a line. Every 6th row of a writer's sheets, counted from
the first sheet's first row (held_out), is held out: personal validation, never trained on. In set 2
that is 20 rows (6 of sentences, 5 of words, 5 of numbers and 4 of characters), each on an
odd-numbered row of a page (rows 1, 3, 5, 7 or 9, counting from 0).

The test slice. From set 3 on, a third of every set's rows is a test that is never trained or
validated on (test_row: every TEST_EVERY-th row, counted from the first sheet's second row): about
40 of a set's 120, spread over its kinds as the held-out slice is, and never the same row as it (a
held-out row is the 6th, 12th, ...; a test row the 2nd, 5th, 8th, ...). The pool of test rows grows
with each set the owner writes, so no round leans on one set read over and over. Set 1 (w01) was the
whole test until 2026-12-18: rounds 3 to 6 each read it once at their end and round 6 chose between
models on it, so it no longer measures cleanly, and from round 7 it is training rows like set 2's
(its held-out slice validating). TEST_WRITERS still refuses a writer outright; it names none now.
"""

import json
import os

import numpy as np
import torch

import augment
import features
import fonts
import prompts
import synth
import text

HELD_FONTS = {"EMSTech", "EMSNeato", "EMSQwandry"}
HELD_BOOKS = {"pg64317.txt", "pg219.txt"}
MAX_T = 1200          # training leaves out the few units longer than this many points
TEST_WRITERS = ()             # writers whose sheets are all test: none since 2026-12-18 (w01 trains)
DONATED_WRITERS = ("w02",)    # the donated source's writers when train.py --donated names none
HELD_OUT = 6                  # every 6th row of a writer's sheets is held out (held_out)
TEST_EVERY = 3                # from set TEST_FROM_SET on, every 3rd row is the set's test (test_row)
TEST_FROM_SET = 3
# A donated row's bound, per character of the sheets' longest line (Donated.max_t): three times
# cost.py's 25 rows a character. UNIPEN's training writers' lines of text of 15 characters or more
# (5,514) take 19.2 a character on average and 46.2 at the most. Set from those and not from a
# test writer's rows.
DONATED_POINTS_PER_CHAR = 75
CHARS_GAP = (0.15, 0.8)   # x-heights beyond a writer's gap between letters: the chars source's spaces
KEEP_DOTS = {"chars", "unipen_chars"}   # their dots are never dropped (augment.py): a lone i is not a word


def load_fonts(data, held_fonts):
    return [f for f in fonts.load_fonts(os.path.join(data, "fonts")) if (f.name in HELD_FONTS) == held_fonts]


def pinned_books(folder):
    """Refuses (SystemExit) a book folder that is not exactly the pinned books (fetch_data.BOOKS):
    a book missing, changed or not pinned would change what a run trains and is measured on
    without a word. lm.py refuses such a folder the same way."""
    import fetch_data
    wrong = fetch_data.check_books(folder)
    if wrong:
        raise SystemExit("\n".join(wrong.values()) + "\nnot the pinned books: run fetch_data.py first")


def load(data, held_fonts, held_text):
    folder = os.path.join(data, "text")
    pinned_books(folder)
    fs = load_fonts(data, held_fonts)
    names = {f for f in os.listdir(folder) if f.endswith(".txt") and (f in HELD_BOOKS) == held_text}
    return fs, text.corpus_from(folder, names)


class Fonts:
    """Training text in a training font. A share `joined` of the units is written in synth.py's
    joined hand (hand 2), the rest in hand 1; at 0 and 1 no extra random draw is made."""

    def __init__(self, data, joined=0.0):
        self.fs, self.corpus = load(data, False, False)
        self.joined = joined

    def sample(self, rng, limit):
        t = text.sample(self.corpus, rng, limit)
        f = synth.pick_font(t, self.fs, rng)
        if f is None:
            return None
        j = self.joined
        hand = 2 if j >= 1.0 or (j > 0.0 and rng.random() < j) else 1
        words = []
        return synth.ink(t, f, rng, words, hand=hand), t, words


class Uji:
    """Training text in one training writer's separately written characters."""

    def __init__(self, data):
        import uji
        self.uji = uji
        _, self.corpus = load(data, False, False)
        ws = uji.writers(data, "train")
        self.writers = [ws[w] for w in sorted(ws)]

    def sample(self, rng, limit):
        t = text.sample(self.corpus, rng, limit)
        words = []
        strokes = self.uji.compose(t, self.writers[rng.integers(0, len(self.writers))], rng, bend=True, words=words)
        return None if strokes is None else (strokes, t, words)


class UnipenUnits:
    """The UNIPEN training writers' units, through unipen.load. A real unit cannot be cut, so a
    unit longer than the limit is passed over."""

    def __init__(self, unipen, data, cats):
        self.unipen = unipen
        self.units = unipen.load(data, ("train",), tuple(cats or unipen.CATS))
        if not self.units:
            raise SystemExit("no UNIPEN training units of %s" % (cats or "any category"))

    def sample(self, rng, limit):
        strokes, t = self.units[rng.integers(0, len(self.units))][:2]
        if len(t) > limit:
            return None
        if hasattr(self.unipen, "bend"):
            strokes = self.unipen.bend(strokes, rng)
        return strokes, t, None


def held_out(sheet, row):
    """Whether a row of a writer's sheets is in the held-out slice: every HELD_OUT-th row, counted
    from the first sheet's first row (the 6th, the 12th, ...)."""
    return (sheet * prompts.ROWS + row) % HELD_OUT == HELD_OUT - 1


def test_row(set_no, sheet, row):
    """Whether a row of a set's sheets is in its test slice, never trained or validated on: from set
    TEST_FROM_SET on, every TEST_EVERY-th row counted from the first sheet's second row (the 2nd, the
    5th, ...), so never a held-out row. Sets 1 and 2 and the "notes" rows have none."""
    return (isinstance(set_no, int) and set_no >= TEST_FROM_SET
            and (sheet * prompts.ROWS + row) % TEST_EVERY == 1)


def _writers(writers):
    """The writers, or SystemExit when one is a test writer."""
    bad = [w for w in writers if w in TEST_WRITERS]
    if bad:
        raise SystemExit("%s: a test writer; its sheets are never trained or validated on" % ", ".join(bad))
    return list(writers)


def donated_units(data, writer, part):
    """[(strokes, text, kind)] of a writer's donated sheets, DATA/real/WRITER.jsonl: part "train" is
    every row but the held-out slice and the test slice, "val" the held-out slice, "test" the test
    slice (test_row; evaluate.py --ink-part test reads it, nothing here trains on it). A row with no
    ink or an erase stroke across it is left out, as evaluate.py --ink leaves it out. Refused: a test
    writer, a row written by one, and a row whose text is not its set's row in prompts.py (sheets
    collected with the wrong --set, or lines changed after they were written). Where a person wrote
    something else than the sheet asks for, a row holds what was written in "text" and the sheet's own
    line in "asked", which is then the one held to prompts.py. A row of set "notes"
    (notes.py: a line of everyday notes and a person's transcription of it) has no sheet to hold its
    text to, and is taken as it is."""
    if part not in ("train", "val", "test"):
        raise ValueError("part: train, val or test, not %r" % part)
    _writers([writer])
    path = os.path.join(data, "real", writer + ".jsonl")
    if not os.path.exists(path):
        raise SystemExit("%s: no such file (collect.py writes it)" % path)
    with open(path) as f:
        rows = [json.loads(line) for line in f]
    out, sets = [], {}
    for u in rows:
        where = "%s: sheet %d, row %d" % (path, u["sheet"] + 1, u["row"] + 1)
        if u["writer"] in TEST_WRITERS or u["writer"] != writer:
            raise SystemExit("%s: written by %s, not %s" % (where, u["writer"], writer))
        s = u.get("set", 1)
        if s != "notes":
            if s in prompts.SETS and s not in sets:
                sets[s] = {(sh, r): (kind, t) for sh, r, kind, t in prompts.rows(s)}
            if sets.get(s, {}).get((u["sheet"], u["row"])) != (u["kind"], u.get("asked", u["text"])):
                raise SystemExit("%s: not that row of set %s's sheets in prompts.py" % (where, s))
        if test_row(s, u["sheet"], u["row"]):
            if part != "test":
                continue
        elif part == "test" or held_out(u["sheet"], u["row"]) != (part == "val"):
            continue
        if not u["strokes"] or "erased" in u["flags"]:
            continue
        strokes = [np.asarray(st, dtype=np.float64)[:, :2] for st in u["strokes"]]
        out.append((strokes, u["text"], u["kind"]))
    return out


def donated_validation(data, writers=DONATED_WRITERS):
    """[(strokes, text)] of the writers' held-out slices: personal validation."""
    return [u[:2] for w in _writers(writers) for u in donated_units(data, w, "val")]


class Donated:
    """The rows of donated sheets that are not held out, by writers who are not test writers.

    A real line cannot be cut: a row longer than the limit is passed over, and `shortest` is the
    fewest characters of any row, so a stream of this source alone cannot give --warm's first, short
    units (Stream refuses it). Nor is a row held to MAX_T, as the other sources' units are: a
    sheet's line is at most 32 characters (prompts.MAX_CHARS), a joined hand can take more than
    MAX_T points to write one, and a source of about 100 rows cannot spare its longest ones. Its own
    bound, max_t, is DONATED_POINTS_PER_CHAR points a character for the longest line: 2,400. A row
    over it is left out here, and `too_long` counts those. `points` is each row's length in points,
    without bending."""

    max_t = DONATED_POINTS_PER_CHAR * prompts.MAX_CHARS

    def __init__(self, data, writers=DONATED_WRITERS):
        rows = [u[:2] for w in _writers(writers) for u in donated_units(data, w, "train")]
        points = [len(features.features(strokes)) for strokes, _ in rows]
        self.units = [u for u, n in zip(rows, points) if n <= self.max_t]
        self.points = [n for n in points if n <= self.max_t]
        self.too_long = len(rows) - len(self.units)
        if not self.units:
            raise SystemExit("no donated rows to train on (%s)%s" % (
                ", ".join(writers), ": %d over %d points" % (self.too_long, self.max_t) if self.too_long else ""))
        self.shortest = min(len(t) for _, t in self.units)

    def sample(self, rng, limit):
        strokes, t = self.units[rng.integers(0, len(self.units))]
        if len(t) > limit:
            return None
        return strokes, t, None


class Chars:
    """Characters written alone or apart, and numbers (text.chars_sample, by the shares `kinds`),
    at a tight writer's gaps: in a training font by a writer whose gaps are its own, drawn from
    `gap` (synth.ink), or, a share `uji` of the units, in the separately written characters of one
    of the UJI set's 34 training writers with spaces as wide as `gap` (uji.compose)."""

    def __init__(self, data, kinds=None, gap=CHARS_GAP, uji=0.0):
        self.fs = load_fonts(data, False)
        self.kinds, self.gap, self.uji = kinds or text.CHARS_KINDS, tuple(gap), uji
        self.writers = []
        if uji > 0:
            import uji as U
            self.compose = U.compose
            ws = U.writers(data, "train")
            self.writers = [ws[w] for w in sorted(ws)]

    def sample(self, rng, limit):
        t, _ = text.chars_sample(rng, self.kinds, limit)
        words = []
        if self.writers and rng.random() < self.uji:
            g = self.writers[rng.integers(0, len(self.writers))]
            strokes = self.compose(t, g, rng, bend=True, words=words, space=self.gap)
            return None if strokes is None else (strokes, t, words)
        f = synth.pick_font(t, self.fs, rng)
        if f is None:
            return None
        return synth.ink(t, f, rng, words, gap=self.gap), t, words


class UnipenChars:
    """UNIPEN's characters written alone (unipen.ISOLATED: digits, capitals, small letters, marks,
    or the categories `cats`) of its training people, one to a unit, bent as the other UNIPEN
    units are. A unit whose ink is also a validation unit's (the same points: a dot or a comma
    written alike by two people, or a character a source released under two writer ids) is left
    out, so the validation writers' characters stay unseen. Units are drawn as the release holds
    them (half of them small letters), or with `even` each category as often as the others."""

    def __init__(self, data, cats=None, even=False):
        unipen = _unipen_module()
        cats = tuple(cats or unipen.ISOLATED)
        bad = sorted(set(cats) - set(unipen.ISOLATED))
        if bad:
            raise SystemExit("unipen_chars: not categories of characters written alone: %s" % ",".join(bad))
        self.unipen, self.even = unipen, bool(even)
        seen = {unipen.ink_key(s) for s, _, _, _ in unipen.load(data, ("val",), cats)}
        rows = unipen.load(data, ("train",), cats)
        train = [u for u in rows if unipen.ink_key(u[0]) not in seen]
        self.units = [(s, t) for s, t, _, _ in train]
        self.dropped = len(rows) - len(train)
        groups = {}
        for i, u in enumerate(train):
            groups.setdefault(u[2], []).append(i)
        self.counts = {c: len(v) for c, v in sorted(groups.items())}
        self.groups = [groups[c] for c in sorted(groups)]
        if not self.units:
            raise SystemExit("no UNIPEN training units of %s" % ",".join(cats))

    def sample(self, rng, limit):
        if self.even:
            group = self.groups[rng.integers(0, len(self.groups))]
            strokes, t = self.units[group[rng.integers(0, len(group))]]
        else:
            strokes, t = self.units[rng.integers(0, len(self.units))]
        if len(t) > limit:
            return None
        return self.unipen.bend(strokes, rng), t, None


def _unipen_module():
    try:
        import unipen
    except ImportError:
        raise SystemExit("--mix names unipen, and tools/hwr/unipen.py (the UNIPEN lane) is not here")
    return unipen


def _unipen(data, cats=None):
    unipen = _unipen_module()
    if hasattr(unipen, "train_source"):
        return unipen.train_source(data, cats)
    return UnipenUnits(unipen, data, cats)


def unipen_validation(data, n, seed):
    """[(strokes, text)] of the UNIPEN validation writers, or [] when DATA has none built."""
    unipen = _unipen_module()
    if hasattr(unipen, "validation"):
        return unipen.validation(data, n, seed)
    if not os.path.exists(os.path.join(data, "unipen", "units", "meta.json")):
        return []
    return [(s, t) for s, t, _ in unipen.sample(data, "val", getattr(unipen, "JOINED", unipen.CATS))]


def unipen_kinds(data, n, seed):
    """{name: [(strokes, text)]}: the UNIPEN validation writers' characters written alone
    ("unipen_val_chars": capitals, small letters and marks, at most n // 3 of each) and digits
    ("unipen_val_digits", at most n), chosen once at random; {} when DATA has none built."""
    if not os.path.exists(os.path.join(data, "unipen", "units", "meta.json")):
        return {}
    unipen = _unipen_module()
    out = {}
    for name, cats, k in (("unipen_val_chars", unipen.KINDS["characters"], n // 3),
                          ("unipen_val_digits", unipen.KINDS["digits"], n)):
        got = [(s, t) for s, t, _ in unipen.sample(data, "val", cats, n_per_cat=k, seed=seed)]
        if got:
            out[name] = got
    return out


SOURCES = {"fonts": Fonts, "uji": Uji, "unipen": _unipen, "chars": Chars, "unipen_chars": UnipenChars,
           "donated": Donated}


def source(name, data, unipen_cats=None, joined=0.0, donated=None, chars=None, unipen_chars=None):
    """The training source `name`, with the settings that apply to it. donated: the donated
    source's writers (None: DONATED_WRITERS); chars: the chars source's settings ({kinds, gap,
    uji}); unipen_chars: the unipen_chars source's ({cats, even})."""
    if name == "unipen":
        return _unipen(data, unipen_cats)
    if name == "fonts":
        return Fonts(data, joined)
    if name == "donated":
        return Donated(data, donated or DONATED_WRITERS)
    if name == "chars":
        return Chars(data, **(chars or {}))
    if name == "unipen_chars":
        return UnipenChars(data, **(unipen_chars or {}))
    return SOURCES[name](data)


def parse_mix(spec):
    """"fonts=0.7,uji=0.3" to {name: share}, the shares scaled to add up to 1."""
    mix = {}
    for part in spec.split(","):
        if not part.strip():
            continue
        name, _, v = part.partition("=")
        name = name.strip()
        if name not in SOURCES:
            raise SystemExit("--mix: no source %r (there are %s)" % (name, ", ".join(SOURCES)))
        mix[name] = float(v) if v else 1.0
    mix = {k: v for k, v in mix.items() if v > 0}
    total = sum(mix.values())
    if total <= 0:
        raise SystemExit("--mix: no source with a share above 0")
    return {k: v / total for k, v in mix.items()}


def one(fs, corpus, rng, limit=text.MAX_CHARS, writers=None, real=0.0, joined=0.0):
    """One unit: (feature rows, text). With `writers` (uji.py's), a share `real` of the units is
    set in a writer's own separately written characters and the rest in a font, a share `joined`
    of those in synth.py's joined hand (hand 2) and the rest in hand 1. At 0 and 1 no extra
    random draw is made, so a seed's units are those of hand 1 alone or hand 2 alone. The test
    sets' units; training goes through Stream."""
    while True:
        t = text.sample(corpus, rng, limit)
        if writers and rng.random() < real:
            import uji
            strokes = uji.compose(t, writers[rng.integers(0, len(writers))], rng, bend=True)
            if strokes is None:
                continue
        else:
            f = synth.pick_font(t, fs, rng)
            if f is None:
                continue
            hand = 2 if joined >= 1.0 or (joined > 0.0 and rng.random() < joined) else 1
            strokes = synth.ink(t, f, rng, hand=hand)
        return features.features(strokes), t


def collate(items):
    """(x, lengths, targets, target lengths): x zero-padded to the longest row."""
    n = max(len(x) for x, _ in items)
    xs = np.zeros((len(items), n, features.N_FEATURES), dtype=np.float32)
    for i, (x, _) in enumerate(items):
        xs[i, :len(x)] = x
    ids = [text.encode(t) for _, t in items]
    return (torch.from_numpy(xs), torch.tensor([len(x) for x, _ in items]),
            torch.tensor([v for row in ids for v in row]), torch.tensor([len(row) for row in ids]))


def limit_at(step, warm):
    """The most characters a training unit may have at a step: 6 at step 0, growing to
    text.MAX_CHARS over the first `warm` steps (train.py --warm), and text.MAX_CHARS without it."""
    if step < warm:
        return 6 + int((text.MAX_CHARS - 6) * step / warm)
    return text.MAX_CHARS


class Stream(torch.utils.data.IterableDataset):
    """An endless stream of training batches. Each worker writes its own units from its own seed; a
    worker makes a pool of units, sorts it by length and cuts it into batches, so a batch pads little.

    mix: {source: share}. aug: augment.py's strengths, and `aug_p` the share of each listed
    source's units (`aug_sources`) that are bent; the dots of KEEP_DOTS's sources are never
    dropped. start: the step a resumed run starts at, so that it does not see the units it saw
    before. unipen_cats: the UNIPEN categories trained on (None: all). joined: the share of the
    fonts source's units in synth.py's hand 2. donated: the donated source's writers (None:
    DONATED_WRITERS). chars, unipen_chars: the chars and unipen_chars sources' settings
    (source())."""

    def __init__(self, data, batch, seed, mix, pool=8, warm=0, aug=None, aug_p=0.0, aug_sources=(), start=0,
                 unipen_cats=None, joined=0.0, donated=None, chars=None, unipen_chars=None):
        self.data, self.batch, self.seed, self.pool = data, batch, seed, pool
        self.mix, self.warm, self.start, self.unipen_cats = mix, warm, start, unipen_cats
        self.joined, self.donated, self.chars, self.unipen_chars = joined, donated, chars, unipen_chars
        self.aug, self.aug_p, self.aug_sources = aug or {}, aug_p, set(aug_sources)
        self.aug_dots = dict(self.aug, drop=0.0)

    def unit(self, sources, names, cum, rng, limit):
        while True:
            name = names[min(int(np.searchsorted(cum, rng.random(), side="right")), len(names) - 1)]
            got = sources[name].sample(rng, limit)
            if got is None:
                continue
            strokes, t, words = got
            if name in self.aug_sources and rng.random() < self.aug_p:
                strokes = augment.apply(strokes, rng, words, **(self.aug_dots if name in KEEP_DOTS else self.aug))
            x = features.features(strokes)
            if 0 < len(x) <= getattr(sources[name], "max_t", MAX_T) and t and all(c in text.INDEX for c in t):
                return x, t

    def __iter__(self):
        info = torch.utils.data.get_worker_info()
        rng = np.random.default_rng([self.seed, info.id if info else 0, self.start])
        names = sorted(self.mix)
        sources = {k: source(k, self.data, self.unipen_cats, self.joined, donated=self.donated, chars=self.chars,
                             unipen_chars=self.unipen_chars)
                   for k in names}
        shortest = min(getattr(sources[k], "shortest", 1) for k in names)
        cum = np.cumsum([self.mix[k] for k in names])
        made, workers = 0, info.num_workers if info else 1
        while True:
            # Short units first: CTC finds its alignments on single words long before it does on
            # lines. The longest unit grows from 6 characters to the full length over `warm` steps.
            # A mix whose every source has only longer units would wait for one forever.
            step = self.start + made * workers
            limit = limit_at(step, self.warm)
            if limit < shortest:
                raise ValueError("step %d: --warm allows units of up to %d characters, and the mix (%s) has none "
                                 "shorter than %d: a real line cannot be cut. Leave out --warm, or mix in fonts or uji."
                                 % (step, limit, ", ".join(names), shortest))
            made += self.pool
            items = [self.unit(sources, names, cum, rng, limit) for _ in range(self.batch * self.pool)]
            items.sort(key=lambda it: len(it[0]))
            batches = [items[i:i + self.batch] for i in range(0, len(items) - self.batch + 1, self.batch)]
            for i in rng.permutation(len(batches)):
                yield collate(batches[i])


def chars_set(data, n, seed, gap=CHARS_GAP):
    """n units of text.chars_sample (characters alone, characters apart, numbers) in the held-out
    fonts at a tight writer's gaps (synth.ink's gap): [(features, text)] and each unit's kind
    (lone, spaced, digits)."""
    fs = load_fonts(data, True)
    rng = np.random.default_rng(seed)
    items, kinds = [], []
    while len(items) < n:
        t, kind = text.chars_sample(rng)
        f = synth.pick_font(t, fs, rng)
        if f is None:
            continue
        items.append((features.features(synth.ink(t, f, rng, gap=gap)), t))
        kinds.append(kind)
    return items, kinds


def test_set(data, held_fonts, n, seed, hand=1):
    """n units of text from the held-out books, in the held-out fonts or in the training fonts.
    Training reports measure hand 1, so the numbers stay comparable across runs."""
    fs, corpus = load(data, held_fonts, True)
    rng = np.random.default_rng(seed)
    return [one(fs, corpus, rng, joined=1.0 if hand == 2 else 0.0) for _ in range(n)]


def edit_distance(a, b):
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]
