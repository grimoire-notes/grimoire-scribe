"""Training and test batches (issue #404).

The data folder (--data) is outside the repository and holds fonts/, text/ and uji/
(fetch_data.py). Three fonts, two books and the UJI set's test and validation writers are never
trained on: the test and validation sets are written with them.

Training sources (SOURCES), mixed in the shares train.py's --mix gives:

    fonts    synthetic ink: training text in a training font (synth.py), a share in its joined hand
    uji      words in the separately written characters of the UJI set's 34 training writers
    unipen   the UNIPEN lane's hook: tools/hwr/unipen.py, when present (below)

A source is an object with `sample(rng, limit)`: one unit as (strokes, text, words) or None to be
asked again. strokes are (n, 2) arrays of x, y in page pixels, y down, in writing order; text is in
text.ALPHABET with at most `limit` characters when the source can choose its length (a real line
cannot, and may be longer); words is each stroke's word number, or None when the source does not
know it.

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
checkpoint with the lowest error on it. The test writers are not read here.
"""

import os

import numpy as np
import torch

import augment
import features
import fonts
import synth
import text

HELD_FONTS = {"EMSTech", "EMSNeato", "EMSQwandry"}
HELD_BOOKS = {"pg64317.txt", "pg219.txt"}
MAX_T = 1200          # training leaves out the few units longer than this many points


def load(data, held_fonts, held_text):
    fs = [f for f in fonts.load_fonts(os.path.join(data, "fonts")) if (f.name in HELD_FONTS) == held_fonts]
    folder = os.path.join(data, "text")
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


SOURCES = {"fonts": Fonts, "uji": Uji, "unipen": _unipen}


def source(name, data, unipen_cats=None, joined=0.0):
    """The training source `name`, with the settings that apply to it."""
    if name == "unipen":
        return _unipen(data, unipen_cats)
    if name == "fonts":
        return Fonts(data, joined)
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


class Stream(torch.utils.data.IterableDataset):
    """An endless stream of training batches. Each worker writes its own units from its own seed; a
    worker makes a pool of units, sorts it by length and cuts it into batches, so a batch pads little.

    mix: {source: share}. aug: augment.py's strengths, and `aug_p` the share of each listed
    source's units (`aug_sources`) that are bent. start: the step a resumed run starts at, so that
    it does not see the units it saw before. unipen_cats: the UNIPEN categories trained on (None:
    all). joined: the share of the fonts source's units in synth.py's hand 2."""

    def __init__(self, data, batch, seed, mix, pool=8, warm=0, aug=None, aug_p=0.0, aug_sources=(), start=0,
                 unipen_cats=None, joined=0.0):
        self.data, self.batch, self.seed, self.pool = data, batch, seed, pool
        self.mix, self.warm, self.start, self.unipen_cats = mix, warm, start, unipen_cats
        self.joined = joined
        self.aug, self.aug_p, self.aug_sources = aug or {}, aug_p, set(aug_sources)

    def unit(self, sources, names, cum, rng, limit):
        while True:
            name = names[min(int(np.searchsorted(cum, rng.random(), side="right")), len(names) - 1)]
            got = sources[name].sample(rng, limit)
            if got is None:
                continue
            strokes, t, words = got
            if name in self.aug_sources and rng.random() < self.aug_p:
                strokes = augment.apply(strokes, rng, words, **self.aug)
            x = features.features(strokes)
            if 0 < len(x) <= MAX_T and t and all(c in text.INDEX for c in t):
                return x, t

    def __iter__(self):
        info = torch.utils.data.get_worker_info()
        rng = np.random.default_rng([self.seed, info.id if info else 0, self.start])
        names = sorted(self.mix)
        sources = {k: source(k, self.data, self.unipen_cats, self.joined) for k in names}
        cum = np.cumsum([self.mix[k] for k in names])
        made, workers = 0, info.num_workers if info else 1
        while True:
            # Short units first: CTC finds its alignments on single words long before it does on
            # lines. The longest unit grows from 6 characters to the full length over `warm` steps.
            step = self.start + made * workers
            limit = text.MAX_CHARS
            if step < self.warm:
                limit = 6 + int((text.MAX_CHARS - 6) * step / self.warm)
            made += self.pool
            items = [self.unit(sources, names, cum, rng, limit) for _ in range(self.batch * self.pool)]
            items.sort(key=lambda it: len(it[0]))
            batches = [items[i:i + self.batch] for i in range(0, len(items) - self.batch + 1, self.batch)]
            for i in rng.permutation(len(batches)):
                yield collate(batches[i])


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
