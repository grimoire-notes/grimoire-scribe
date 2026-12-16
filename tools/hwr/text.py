"""The text the synthetic ink says (issue #404): the alphabet, a corpus of running English text and
a sampler of what a notebook line might hold: words in sentences, single words, numbers, dates and
strings with no meaning (so the network reads letters and does not only guess words).

chars_sample() is a second sampler, for the "chars" source (data.py): a character written alone,
characters written apart on a line ("a b c", "3 7 1"), and numbers as notes write them (dates,
times, prices, decimals). It draws from its own calls only, so sample(), whose draws make the test
and validation sets and the language model's generated text, is unchanged.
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


# ---------------------------------------------------------------------------------------------
# Separately written characters and numbers (chars_sample)

LOWER = "abcdefghijklmnopqrstuvwxyz"
UPPER = LOWER.upper()
DIGITS = "0123456789"
CHAR_CLASSES = {"lower": LOWER, "upper": UPPER, "digit": DIGITS, "mark": _SYMBOLS}
# A character's class, in a unit of characters written apart. Capitals as often as small letters:
# alone, many capitals have their small letter's shape, and the network is to learn both.
CHAR_SHARES = {"lower": 0.3, "upper": 0.3, "digit": 0.25, "mark": 0.15}
# The kinds of unit chars_sample makes, and their shares (train.py --chars-kinds).
CHARS_KINDS = {"lone": 0.25, "spaced": 0.4, "digits": 0.35}
_UNITS = "kg g mg km m cm mm l ml lb oz ft in mi yd h min s ms Hz kB MB GB V W A".split()
_AMPM = ["am", "pm", " am", " pm", "AM", "PM", " AM", " PM", " a.m.", " p.m."]


def parse_shares(spec, names, flag):
    """"lone=0.25,spaced=0.4" to {name: share}, scaled to add up to 1; every name must be known."""
    out = {}
    for part in spec.split(","):
        if part.strip():
            k, _, v = part.partition("=")
            if k.strip() not in names:
                raise SystemExit("%s: no kind %r (there are %s)" % (flag, k.strip(), ", ".join(names)))
            out[k.strip()] = float(v) if v else 1.0
    out = {k: v for k, v in out.items() if v > 0}
    total = sum(out.values())
    if total <= 0:
        raise SystemExit("%s: no kind with a share above 0" % flag)
    return {k: v / total for k, v in out.items()}


def _pick(rng, shares):
    """A key of `shares` ({key: share}, adding up to 1), drawn by its share."""
    r, acc = rng.random(), 0.0
    for k in sorted(shares):
        acc += shares[k]
        if r < acc:
            return k
    return sorted(shares)[-1]


def _char(rng, cls):
    s = CHAR_CLASSES[cls]
    return s[int(rng.integers(0, len(s)))]


def lone(rng):
    """One character, as it is written alone: a list mark, an initial, a digit, a sign."""
    return _char(rng, _pick(rng, CHAR_SHARES))


def spaced(rng, most=16):
    """Two to `most` characters, each alone between single spaces: "a b c", "3 7 1", "A F K".
    Half the units hold one class of character (small letters, capitals, digits or marks), the
    others draw each character's class on its own."""
    n = int(rng.integers(2, most + 1))
    cls = _pick(rng, CHAR_SHARES) if rng.random() < 0.5 else None
    return " ".join(_char(rng, cls or _pick(rng, CHAR_SHARES)) for _ in range(n))


def _i(rng, lo, hi):
    """An integer from lo to hi, both included."""
    return int(rng.integers(lo, hi + 1))


def _decimal(rng):
    k = _i(rng, 1, 4)
    whole = _i(rng, 0, 10 ** _i(rng, 1, 4) - 1)
    return "%d.%0*d" % (whole, k, _i(rng, 0, 10 ** k - 1))


def _price(rng):
    r = rng.random()
    d = _i(rng, 0, 10 ** _i(rng, 1, 5) - 1)
    cents = "%02d" % _i(rng, 0, 99)
    if r < 0.4:
        return "$%d.%s" % (d, cents)
    if r < 0.6:
        return "$%d" % d
    if r < 0.8:
        return "$%s.%s" % ("{:,}".format(d), cents)
    return "%d.%s" % (d, cents)


def _date(rng):
    m, d, y = _i(rng, 1, 12), _i(rng, 1, 31), _i(rng, 1950, 2049)
    forms = [
        lambda: "%d/%d/%d" % (m, d, y),
        lambda: "%d/%d/%02d" % (m, d, y % 100),
        lambda: "%02d/%02d/%d" % (d, m, y),
        lambda: "%d-%02d-%02d" % (y, m, d),
        lambda: "%d.%d.%d" % (d, m, y),
        lambda: "%d/%d" % (m, d),
        lambda: "%s %d" % (_MONTHS[m - 1], d),
        lambda: "%d %s %d" % (d, _MONTHS[m - 1], y),
        lambda: "%s %d, %d" % (_MONTHS[m - 1], d, y),
        lambda: "'%02d" % (y % 100),
        lambda: "%d" % y,
    ]
    return forms[int(rng.integers(0, len(forms)))]()


def _time(rng):
    h, h24, mi = _i(rng, 1, 12), _i(rng, 0, 23), _i(rng, 0, 59)
    forms = [
        lambda: "%d:%02d" % (h, mi),
        lambda: "%d:%02d%s" % (h, mi, _AMPM[int(rng.integers(0, len(_AMPM)))]),
        lambda: "%d%s" % (h, _AMPM[int(rng.integers(0, len(_AMPM)))]),
        lambda: "%02d:%02d" % (h24, mi),
        lambda: "%d:%02d:%02d" % (h24, mi, _i(rng, 0, 59)),
        lambda: "%d:%02d-%d:%02d" % (h, mi, _i(rng, 1, 12), 15 * _i(rng, 0, 3)),
        lambda: "%dh%02d" % (h24, mi),
    ]
    return forms[int(rng.integers(0, len(forms)))]()


def _count(rng):
    n = _i(rng, 0, 10 ** _i(rng, 1, 7) - 1)
    suffix = {1: "st", 2: "nd", 3: "rd"}
    forms = [
        lambda: "%d" % n,
        lambda: "{:,}".format(n),
        lambda: "%0*d" % (_i(rng, 2, 4), _i(rng, 0, 99)),
        lambda: "#%d" % _i(rng, 1, 9999),
        lambda: "%d%s" % (n % 100, "th" if 10 <= n % 100 <= 20 else suffix.get(n % 10, "th")),
        lambda: "%d%%" % _i(rng, 0, 100),
        lambda: "%s%%" % _decimal(rng),
        lambda: "%d/%d" % (_i(rng, 1, 99), _i(rng, 2, 100)),
        lambda: "%d:%d" % (_i(rng, 1, 20), _i(rng, 1, 20)),
        lambda: "%d-%d" % (_i(rng, 0, 999), _i(rng, 0, 999)),
        lambda: "%d.%d.%d" % (_i(rng, 0, 20), _i(rng, 0, 30), _i(rng, 0, 99)),
        lambda: "%s%s" % ("-+"[int(rng.integers(0, 2))], _decimal(rng)),
        lambda: "%de%d" % (_i(rng, 1, 9), _i(rng, 2, 12)),
        lambda: "%03d-%04d" % (_i(rng, 100, 999), _i(rng, 0, 9999)),
        lambda: "(%03d) %03d-%04d" % (_i(rng, 100, 999), _i(rng, 100, 999), _i(rng, 0, 9999)),
    ]
    return forms[int(rng.integers(0, len(forms)))]()


def _measure(rng):
    u = _UNITS[int(rng.integers(0, len(_UNITS)))]
    v = _decimal(rng) if rng.random() < 0.4 else "%d" % _i(rng, 0, 9999)
    r = rng.random()
    if r < 0.5:
        return "%s %s" % (v, u)
    if r < 0.8:
        return v + u
    return "%d x %d" % (_i(rng, 1, 999), _i(rng, 1, 999)) if r < 0.9 else "%dx%d" % (_i(rng, 1, 99), _i(rng, 1, 99))


def _sum(rng):
    a, b = _i(rng, 0, 999), _i(rng, 0, 999)
    op = "+-*/"[int(rng.integers(0, 4))]
    if op == "/":                                   # a whole quotient: 84 / 12 = 7
        b = max(b % 100, 1)
        a = b * (a % 100)
    val = {"+": a + b, "-": a - b, "*": a * b, "/": a // b if b else 0}[op]
    return "%d %s %d = %d" % (a, op, b, val)


_NUMBER_FORMS = [(_date, 0.22), (_time, 0.18), (_price, 0.16), (_decimal, 0.12), (_count, 0.2), (_measure, 0.08),
                 (_sum, 0.04)]


def number(rng):
    """One number as notes write one: a date, a time, a price, a decimal, a count or an id, a
    measure, a sum."""
    r, acc = rng.random(), 0.0
    for f, p in _NUMBER_FORMS:
        acc += p
        if r < acc:
            return f(rng)
    return _NUMBER_FORMS[-1][0](rng)


def numbers(rng, limit=MAX_CHARS):
    """One to three numbers on a line, apart or in a short list ("12/3/2026 4:15 pm", "3, 7, 12")."""
    k = 1 if rng.random() < 0.55 else _i(rng, 2, 3)
    sep = " " if rng.random() < 0.7 else [", ", " - ", "; ", " / "][int(rng.integers(0, 4))]
    out = number(rng)
    for _ in range(k - 1):
        t = out + sep + number(rng)
        if len(t) > limit:
            break
        out = t
    return out


def chars_sample(rng, kinds=None, limit=MAX_CHARS):
    """One unit's text for the "chars" source: a character alone ("lone"), characters each alone
    between single spaces ("spaced"), or numbers ("digits"), by the shares in `kinds`
    (CHARS_KINDS by default). Never more than `limit` characters, single spaces, none at the
    ends. Returns (text, kind)."""
    kinds = kinds or CHARS_KINDS
    for _ in range(100):
        kind = _pick(rng, kinds)
        if kind == "lone":
            t = lone(rng)
        elif kind == "spaced":
            t = spaced(rng, max(2, min(16, (limit + 1) // 2)))
        else:
            t = numbers(rng, limit)
        t = " ".join(t.split())
        if 1 <= len(t) <= limit and all(c in INDEX for c in t):
            return t, kind
    return "a", "lone"
