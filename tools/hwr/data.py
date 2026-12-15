"""Training and test batches of synthetic and real ink (issue #404).

The data folder (--data) is outside the repository and holds fonts/ and text/ (fetch_data.py), and
optionally uji/ and unipen/. Three fonts and two books are never trained on: the test sets are
written with them. Of UJI and UNIPEN only the training writers are trained on.
"""

import os

import numpy as np
import torch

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


def one(fs, corpus, rng, limit=text.MAX_CHARS, writers=None, real=0.0, unipen=None, unipen_share=0.0):
    """One unit: (feature rows, text). With `unipen` (unipen.load's training units), a share
    `unipen_share` of the units is real handwriting from UNIPEN; with `writers` (uji.py's), a share
    `real` is set in a writer's own separately written characters; the rest is set in a font."""
    while True:
        if unipen and rng.random() < unipen_share:
            strokes, t = unipen[rng.integers(0, len(unipen))][:2]
            if len(t) > limit:
                continue
            import unipen as U
            return features.features(U.bend(strokes, rng)), t
        t = text.sample(corpus, rng, limit)
        # Of the units that are not UNIPEN's, real / (1 - unipen_share), so that `real` is a share of all.
        if writers and rng.random() < real / max(1.0 - (unipen_share if unipen else 0.0), 1e-9):
            import uji
            strokes = uji.compose(t, writers[rng.integers(0, len(writers))], rng, bend=True)
            if strokes is None:
                continue
        else:
            f = synth.pick_font(t, fs, rng)
            if f is None:
                continue
            strokes = synth.ink(t, f, rng)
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
    """An endless stream of training batches. Each worker writes its own ink from its own seed; a
    worker makes a pool of units, sorts it by length and cuts it into batches, so a batch pads little."""

    def __init__(self, data, batch, seed, pool=8, warm=0, real=0.0, unipen=0.0, unipen_cats=None):
        self.data, self.batch, self.seed, self.pool = data, batch, seed, pool
        self.warm, self.real, self.unipen, self.unipen_cats = warm, real, unipen, unipen_cats

    def __iter__(self):
        info = torch.utils.data.get_worker_info()
        rng = np.random.default_rng([self.seed, info.id if info else 0])
        fs, corpus = load(self.data, False, False)
        writers = None
        if self.real > 0.0:
            import uji
            every = uji.load(os.path.join(self.data, "uji", "ujipenchars2.txt"))
            writers = [every[w] for w in sorted(every) if not w.startswith(uji.TEST_WRITERS)]
        upen = None
        if self.unipen > 0.0:
            import unipen
            upen = unipen.load(self.data, ("train",), self.unipen_cats or unipen.CATS)
        made, workers = 0, info.num_workers if info else 1
        while True:
            # Short units first: CTC finds its alignments on single words long before it does on
            # lines. The longest unit grows from 6 characters to the full length over `warm` steps.
            step = made * workers
            limit = text.MAX_CHARS
            if step < self.warm:
                limit = 6 + int((text.MAX_CHARS - 6) * step / self.warm)
            made += self.pool
            items = [one(fs, corpus, rng, limit, writers, self.real, upen, self.unipen)
                     for _ in range(self.batch * self.pool)]
            items = [it for it in items if len(it[0]) <= MAX_T]
            items.sort(key=lambda it: len(it[0]))
            batches = [items[i:i + self.batch] for i in range(0, len(items) - self.batch + 1, self.batch)]
            for i in rng.permutation(len(batches)):
                yield collate(batches[i])


def test_set(data, held_fonts, n, seed):
    """n units of text from the held-out books, in the held-out fonts or in the training fonts."""
    fs, corpus = load(data, held_fonts, True)
    rng = np.random.default_rng(seed)
    return [one(fs, corpus, rng) for _ in range(n)]


def edit_distance(a, b):
    prev = list(range(len(b) + 1))
    for i, ca in enumerate(a, 1):
        cur = [i]
        for j, cb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (ca != cb)))
        prev = cur
    return prev[-1]
