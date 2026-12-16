"""The text the synthetic ink says (issue #404): the alphabet, a corpus of running English text and
a sampler of what a notebook line might hold: words in sentences, single words, numbers, dates and
strings with no meaning (so the network reads letters and does not only guess words).
"""

import collections
import os
import re
import sys
import unicodedata

import prompts

# Output 0 is CTC's blank; output i + 1 is ALPHABET[i]. Printable ASCII, the space included.
ALPHABET = [chr(c) for c in range(32, 127)]
INDEX = {c: i + 1 for i, c in enumerate(ALPHABET)}
MAX_CHARS = 48

_MAP = {
    "\u2018": "'", "\u2019": "'", "\u201a": ",", "\u201c": '"', "\u201d": '"', "\u2013": "-",
    "\u2014": "-", "\u2026": "...", "\u00a0": " ", "_": "",
}
_START = re.compile(r"^\*\*\* ?START OF.*$", re.M)
_END = re.compile(r"^\*\*\* ?END OF.*$", re.M)
_WORD = re.compile(r"[a-z]+(?:'[a-z]+)?")


def encode(text):
    return [INDEX[c] for c in text]


def decode(ids):
    return "".join(ALPHABET[i - 1] for i in ids)


def clean(text):
    for k, v in _MAP.items():
        text = text.replace(k, v)
    text = unicodedata.normalize("NFKD", text)
    return "".join(c for c in text if 32 <= ord(c) < 127 or c in "\n\t")


def read_book(path):
    """A book's own text: what lies between the publisher's start and end markers, if it has them,
    less any line of the handwriting sheets (prompts.py, every set) it holds. Every book's text the
    training sources, the language model and model.bin's word list read comes through here (en.lm's
    word list is SCOWL alone, read by lm.scowl_words)."""
    text = open(path, encoding="utf-8", errors="replace").read()
    a, b = _START.search(text), _END.search(text)
    if a and b:
        text = text[a.end():b.start()]
    text, cut = prompts.cut_lines(clean(text))
    if cut:
        print("%s: %d line(s) of the handwriting sheets taken out" % (os.path.basename(path), len(cut)),
              file=sys.stderr)
    return text


class Corpus:
    def __init__(self, paths):
        self.tokens = []
        for p in paths:
            self.tokens.extend(read_book(p).split())
        if not self.tokens:
            raise SystemExit("no text: run fetch_data.py first")
        counts = collections.Counter()
        for t in self.tokens:
            for w in _WORD.findall(t.lower()):
                counts[w] += 1
        self.counts = counts
        self.words = [w for w, n in counts.most_common() if n >= 2]
        # Flattened: a word's weight is the square root of its count, so the rare ones are seen.
        w = [counts[x] ** 0.5 for x in self.words]
        total = sum(w)
        acc, self.cum = 0.0, []
        for v in w:
            acc += v / total
            self.cum.append(acc)

    def word(self, rng):
        import bisect
        return self.words[min(bisect.bisect_left(self.cum, rng.random()), len(self.words) - 1)]


def corpus_from(folder, names=None):
    files = sorted(f for f in os.listdir(folder) if f.endswith(".txt"))
    if names is not None:
        files = [f for f in files if f in names]
    return Corpus([os.path.join(folder, f) for f in files])


_MONTHS = "Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec".split()
_DAYS = "Mon Tue Wed Thu Fri Sat Sun".split()
_SYMBOLS = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~"


def _case(w, rng):
    r = rng.random()
    if r < 0.70:
        return w
    if r < 0.90:
        return w.capitalize()
    return w.upper()


def _number(rng):
    r = rng.random()
    n = rng.integers
    if r < 0.20:
        return str(n(0, 10 ** n(1, 6)))
    if r < 0.32:
        return "%d/%d/%d" % (n(1, 13), n(1, 29), n(1990, 2040) if rng.random() < 0.6 else n(0, 100))
    if r < 0.42:
        return "%s %d" % (_MONTHS[n(0, 12)], n(1, 29))
    if r < 0.52:
        return "%d:%02d%s" % (n(1, 13), n(0, 60), ["", " am", " pm", "am", "pm"][n(0, 5)])
    if r < 0.62:
        return "$%d.%02d" % (n(0, 2000), n(0, 100))
    if r < 0.70:
        return "%d%%" % n(0, 101)
    if r < 0.78:
        return "%d.%d" % (n(0, 100), n(0, 100))
    if r < 0.84:
        return "#%d" % n(1, 500)
    if r < 0.90:
        return "%d-%d" % (n(0, 100), n(0, 1000))
    if r < 0.95:
        return "%s, %s %d" % (_DAYS[n(0, 7)], _MONTHS[n(0, 12)], n(1, 29))
    return "%d %s %d = %d" % (n(0, 100), "+-*/"[n(0, 4)], n(0, 100), n(0, 1000))


def _note(corpus, rng):
    w = lambda: corpus.word(rng)
    forms = [
        lambda: "- " + w() + " " + w(),
        lambda: "%d. %s" % (rng.integers(1, 20), w().capitalize()),
        lambda: "%d) %s" % (rng.integers(1, 20), w()),
        lambda: w().upper() + ":",
        lambda: w().capitalize() + ": " + w(),
        lambda: "(" + w() + " " + w() + ")",
        lambda: w() + "/" + w(),
        lambda: w() + " & " + w(),
        lambda: w() + " -> " + w(),
        lambda: w() + "@" + w() + ".com",
        lambda: "p. %d" % rng.integers(1, 400),
        lambda: '"' + w() + '"',
        lambda: w() + "?",
        lambda: w() + "!",
        lambda: "* " + w(),
        lambda: w() + " = " + w(),
        lambda: "[" + w() + "]",
        lambda: w() + "_" + w(),
        lambda: "e.g. " + w(),
        lambda: w().capitalize() + " " + w().capitalize(),
    ]
    return forms[rng.integers(0, len(forms))]()


def _random_string(rng):
    n = int(rng.integers(1, 9))
    out = []
    for _ in range(n):
        r = rng.random()
        if r < 0.45:
            out.append(chr(int(rng.integers(97, 123))))
        elif r < 0.65:
            out.append(chr(int(rng.integers(65, 91))))
        elif r < 0.82:
            out.append(chr(int(rng.integers(48, 58))))
        else:
            out.append(_SYMBOLS[rng.integers(0, len(_SYMBOLS))])
    return "".join(out)


def sample(corpus, rng, limit=MAX_CHARS):
    """One unit's text: 1 to `limit` characters of the alphabet, single spaces, none at the ends."""
    for _ in range(100):
        r = rng.random()
        if r < 0.45:
            n = int(rng.integers(1, 8))
            i = int(rng.integers(0, len(corpus.tokens) - n))
            t = " ".join(corpus.tokens[i:i + n])
        elif r < 0.68:
            t = _case(corpus.word(rng), rng)
            if rng.random() < 0.15:
                t += ".,;:!?"[rng.integers(0, 6)]
        elif r < 0.80:
            t = _number(rng)
        elif r < 0.90:
            t = _random_string(rng)
        else:
            t = _note(corpus, rng)
        t = " ".join(t.split())
        if len(t) > limit and " " in t:
            t = t[:t.rindex(" ", 0, limit + 1)] if " " in t[:limit + 1] else t
        if 1 <= len(t) <= limit and all(c in INDEX for c in t):
            return t
    return "a"
