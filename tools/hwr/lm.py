"""The reading's language model (issue #404): a character n-gram model and a word list.

    lm.py --data DIR --out FILE [--order 5] [--keep 2,3,5,10] [--words 50] [--generated 400000]
                                [--starts S] [--constants beta=0.5,oov=5]
    lm.py --data DIR --lm FILE --check          bits per symbol on the validation books

decode.py reads with it: the model scores each next character, the word list marks a word it does
not hold with a penalty, and neither forbids anything. README.md describes the file and the
reading; `LM` below is that description as code, in plain array arithmetic, for the runtime.

Sources, and only these (README.md records their licenses):
- the running text of the training books in DATA/text: never the held-out books (data.HELD_BOOKS),
  never the validation books (VAL_BOOKS, kept out so the reading's weights are tuned on text this
  language model has not seen; the network has, evaluate.py says how), never a line of the
  handwriting sheets, of either set (prompts.py: text.read_book takes them out of a book, and
  lm_units leaves out a unit that holds one), nor any test set's labels. The books must be the
  pinned files (fetch_data.BOOKS), so that every rebuild gives the same model: lm.py refuses to
  build or check from any others. The text is cut into units of 1 to 8 words, each read from edge
  to edge like a line of notes, and a unit ends where a sentence begins at the chance --starts
  (units_of), so that a line's first capital is expected;
- --generated N units of text.py's sampler over those same books (numbers, dates, list marks, the
  shapes of a notebook line), 400,000 by default, about a third of the text;
- the word list: SCOWL 2020.12.07 (DATA/words, fetch_data.py), sizes up to --words, the English,
  American, British and Canadian lists of words, capitalized words, names, contractions and
  abbreviations.

The model: interpolated Kneser-Ney with one discount per order over 96 symbols (0 is the edge of a
unit, 1 to 95 the alphabet), n-grams kept from a count up, stored in backoff form (an ARPA file's
arithmetic) as a trie of sorted arrays.
"""

import argparse
import math
import os
import re
import struct
import sys

import numpy as np

import decode as _decode
import prompts
import text

MAGIC = b"GRMHLM\x00\x01"
V = len(text.ALPHABET) + 1          # 96 symbols: 0 is the edge of a unit, i the character ALPHABET[i - 1]
EDGE = "\n"                         # the edge, in the strings this file reads and writes
SCALE = 1024.0                      # stored log-probabilities are natural logs times SCALE, as int16
VAL_BOOKS = {"pg35.txt", "pg43.txt"}
SCOWL = "scowl-2020.12.07"
SCOWL_SIZES = (10, 20, 35, 40, 50, 55, 60, 70)
SCOWL_KINDS = ("words", "upper", "proper-names", "contractions", "abbreviations")
SCOWL_SPELLINGS = ("english", "american", "british", "canadian")

# The reading's constants (README.md, "Reading"), written into the file's header; a reader takes
# them from there. alpha, beta and oov were tuned on UNIPEN's validation writers' joined writing
# read by r3c, round 2's recommended network; beam and prune on the first runs' validation sets;
# those of reading a unit as characters (decode.CHARS) on the same writers' characters written
# alone. The first files carried alpha 0.7, beta 2.5 and oov 3, tuned on synthetic ink for the
# first runs. The file shipped beside a package carries the constants tuned for its network
# (--constants).
DECODE = dict(beam=64, alpha=0.3, beta=1.0, oov=6.0, prune=0.0001, **_decode.CHARS)

# The chance that a unit of running text ends where a sentence begins inside it (units_of): always.
STARTS = 1.0
# Words a sentence does not end at although a period follows them: titles, and Monsieur (M.).
# One capital letter other than I is an initial, and does not end one either.
NOT_ENDS = {"Mr", "Mrs", "Messrs", "Ms", "Dr", "St", "Mt", "Jr", "Sr", "Mme", "Mlle", "M"}
_CLOSE = re.compile(r"[.!?][\"')\]]*$")
_OPEN = re.compile(r"^[\"'(\[]*")


def symbol(ch):
    return 0 if ch == EDGE else text.INDEX[ch]


# ---------------------------------------------------------------------------------------------
# Building (on a computer)

def pinned_books(folder):
    """Refuses (SystemExit) a book folder that is not exactly the pinned books (fetch_data.BOOKS):
    a book missing, changed or not pinned would change the model without a word."""
    import fetch_data
    wrong = fetch_data.check_books(folder)
    if wrong:
        raise SystemExit("\n".join(wrong.values()) + "\nnot the pinned books: run fetch_data.py first")


def lm_books(data):
    """The books the model may learn from, by file name."""
    import data as D
    folder = os.path.join(data, "text")
    names = sorted(f for f in os.listdir(folder) if f.endswith(".txt"))
    return [f for f in names if f not in D.HELD_BOOKS and f not in VAL_BOOKS]


def sentence_starts(words):
    """Where sentences begin in running text split at spaces: the first word, and a word whose
    first letter (after any opening quotes or brackets) is a capital, after a word that ends with
    . ! or ? (closing quotes or brackets after it allowed) and is not a title or an initial."""
    out = [0] if words else []
    for j in range(1, len(words)):
        m = _CLOSE.search(words[j - 1])
        if not m:
            continue
        core = _OPEN.sub("", words[j - 1][:m.start()])
        if core in NOT_ENDS or (len(core) == 1 and core.isupper() and core != "I"):
            continue
        if _OPEN.sub("", words[j])[:1].isupper():
            out.append(j)
    return out


def units_of(s, rng, most=8, starts=0.0):
    """Running text cut into units of 1 to `most` words, the way a line of notes cuts a sentence.
    A unit that would run on past the first word of a sentence ends before it at the chance
    `starts`, so that the next unit begins with the sentence and its capital, as a line of notes
    often does. At 0 the units are those cut before `starts` existed, draw for draw."""
    words, out, i = s.split(), [], 0
    begins, k = (sentence_starts(words) if starts else []), 0
    while i < len(words):
        n = int(rng.integers(1, most + 1))
        while k < len(begins) and begins[k] <= i:
            k += 1
        if k < len(begins) and begins[k] < i + n and rng.random() < starts:
            n = begins[k] - i
        out.append(" ".join(words[i:i + n]))
        i += n
    return out


def lm_units(data, generated=0, seed=7, starts=STARTS):
    """The training text: (book names, units). Each book's running text is cut into units
    (units_of, at the chance `starts`); with `generated`, that many units of text.py's sampler
    over the same books are added. A unit that holds a line of the handwriting sheets (prompts.py,
    every set) is left out."""
    folder = os.path.join(data, "text")
    names = lm_books(data)
    rng = np.random.default_rng(seed)
    units = []
    for f in names:
        units += units_of(text.read_book(os.path.join(folder, f)), rng, starts=starts)
    if generated:
        corpus = text.Corpus([os.path.join(folder, f) for f in names])
        units += [text.sample(corpus, rng) for _ in range(generated)]
    units, dropped = prompts.drop_units(units)
    if dropped:
        print("%d unit(s) holding a line of the handwriting sheets left out" % dropped, file=sys.stderr)
    return names, units


def _ngrams(ids, n):
    """Every n-gram of `ids` as one integer: base V + 1, each symbol plus 1, the oldest first, so
    an edge at the start is not a leading zero. An n-gram holding an edge other than at its two
    ends spans two units and is left out."""
    m = len(ids) - n + 1
    key = np.zeros(m, dtype=np.int64)
    for j in range(n):
        key = key * (V + 1) + ids[j:m + j] + 1
    if n >= 3:
        edge = np.concatenate([[0], np.cumsum(ids == 0)])
        inner = edge[n - 1:m + n - 1] - edge[1:m + 1]       # edges at positions 1 .. n - 2
        key = key[inner == 0]
    return key


def _discount(counts):
    n1, n2 = int((counts == 1).sum()), int((counts == 2).sum())
    return min(max(n1 / max(n1 + 2 * n2, 1), 0.05), 0.95)


def build(units, order, keep, kneser_ney=True):
    """Kneser-Ney probabilities for every n-gram of the units, then the backoff trie of those kept.
    Without kneser_ney, every order counts occurrences (interpolated absolute discounting).

    keep[n - 2] is the smallest count an n-gram of order n needs to be stored (n = 2..order),
    never smaller than the order below's, so every stored n-gram's context and suffix are stored too.
    Returns the levels, level 1 first: (keys, symbols, log-probabilities, backoff weights or None)."""
    assert len(keep) == order - 1 and all(a <= b for a, b in zip(keep, keep[1:]))
    s = EDGE + EDGE.join(units) + EDGE
    raw_bytes = np.frombuffer(s.encode("ascii"), np.uint8)
    ids = raw_bytes.astype(np.int64) - 31                      # ' ' -> 1 ... '~' -> 95
    ids[raw_bytes == ord(EDGE)] = 0
    assert ids.min() >= 0 and ids.max() <= V - 1
    W = V + 1
    keys, raw = [], []
    for n in range(1, order + 1):
        k, c = np.unique(_ngrams(ids, n), return_counts=True)
        keys.append(k)
        raw.append(c)
    first = lambda k, n: k // W ** (n - 1) - 1                 # an n-gram key's oldest symbol
    # Kneser-Ney: the top order counts occurrences; a lower order counts the distinct symbols
    # before it, except an n-gram that starts at an edge, which has none and keeps its own count.
    cnt = []
    for n in range(1, order + 1):
        if n == order or not kneser_ney:
            cnt.append(raw[n - 1].astype(np.float64))
            continue
        suffix, c = np.unique(keys[n] % W ** n, return_counts=True)
        a = np.zeros(len(keys[n - 1]))
        a[np.searchsorted(keys[n - 1], suffix)] = c
        at_edge = first(keys[n - 1], n) == 0
        a[at_edge] = raw[n - 1][at_edge]
        cnt.append(np.maximum(a, 1.0))
    # Order 1, over all 96 symbols, interpolated with the uniform distribution.
    d = _discount(cnt[0])
    p1 = np.full(V, d * len(cnt[0]) / cnt[0].sum() / V)
    p1[keys[0] - 1] += np.maximum(cnt[0] - d, 0.0) / cnt[0].sum()
    prob = [p1[keys[0] - 1]]
    for n in range(2, order + 1):
        k, a = keys[n - 1], cnt[n - 1]
        d = _discount(a)
        ctx, inv = np.unique(k // W, return_inverse=True)
        total = np.bincount(inv, weights=a)
        types = np.bincount(inv).astype(np.float64)
        if n == 2:
            lower = p1[k % W - 1]
        else:
            lower = prob[n - 2][np.searchsorted(keys[n - 2], k % W ** (n - 1))]
        prob.append(np.maximum(a - d, 0.0) / total[inv] + d * types[inv] / total[inv] * lower)
    # Keep all 96 symbols at order 1, and n-grams counted at least keep[n - 2] times above.
    kept_keys, kept_p = [np.arange(1, V + 1, dtype=np.int64)], [p1]
    for n in range(2, order + 1):
        m = raw[n - 1] >= keep[n - 2]
        kept_keys.append(keys[n - 1][m])
        kept_p.append(prob[n - 1][m])
    levels = []
    for n in range(1, order + 1):
        k, p = kept_keys[n - 1], kept_p[n - 1]
        bow = None
        if n < order:
            # A context's weight: what its stored children leave, over what the order below gives
            # those same children.
            ck, cp = kept_keys[n], kept_p[n]
            parent = np.searchsorted(k, ck // W)
            assert np.all(k[parent] == ck // W), "a stored n-gram's context is not stored"
            j = np.searchsorted(kept_keys[n - 1], ck % W ** n)
            assert np.all(kept_keys[n - 1][j] == ck % W ** n), "a stored n-gram's suffix is not stored"
            low = kept_p[n - 1][j]
            num = 1.0 - np.bincount(parent, weights=cp, minlength=len(k))
            den = 1.0 - np.bincount(parent, weights=low, minlength=len(k))
            bow = np.log(np.maximum(num, 1e-12) / np.maximum(den, 1e-12))
        levels.append((k, k % W - 1, np.log(p), bow))
    return levels


def scowl_words(data, size):
    """The word list: every run of letters in SCOWL's lists up to `size`, lowercase, two letters
    or more, sorted. The lists must be the pinned ones (fetch_data.SCOWL_FILES): a list missing
    from a partial folder would otherwise only shorten the word list."""
    import fetch_data
    top = os.path.join(data, "words", SCOWL)
    if not os.path.isdir(top):
        raise SystemExit("no SCOWL lists: run fetch_data.py first")
    if fetch_data.scowl_digest(top) != fetch_data.SCOWL_FILES:
        raise SystemExit("%s: not the pinned SCOWL lists; remove it and run fetch_data.py" % top)
    folder = os.path.join(top, "final")
    out = set()
    for sp in SCOWL_SPELLINGS:
        for kind in SCOWL_KINDS:
            for lv in SCOWL_SIZES:
                path = os.path.join(folder, "%s-%s.%d" % (sp, kind, lv))
                if lv > size or not os.path.exists(path):
                    continue
                for line in open(path, encoding="latin-1"):
                    out.update(words_in(text.clean(line.strip())))
    return sorted(w for w in out if len(w) >= 2)


def words_in(s):
    """The runs of ASCII letters in s, lowercase: what the word list is matched against."""
    out, run = [], []
    for ch in s:
        if ch.isascii() and ch.isalpha():
            run.append(ch.lower())
        elif run:
            out.append("".join(run))
            run = []
    if run:
        out.append("".join(run))
    return out


def constants(text):
    """DECODE with the `key=value,...` of `text` over it (`--constants`), each value of its key's
    type in DECODE; an unknown key is refused."""
    out = dict(DECODE)
    for kv in filter(None, text.split(",")):
        k, _, v = kv.partition("=")
        if k not in DECODE:
            raise SystemExit("%s is not one of the constants: %s" % (k, ", ".join(DECODE)))
        out[k] = type(DECODE[k])(v)
    return out


def write(path, levels, words, sources, decode=None):
    order = len(levels)
    lex = "".join(w + "\n" for w in words).encode("ascii")
    head = {"format": 1, "order": order, "counts": ",".join(str(len(lv[0])) for lv in levels),
            "scale": int(SCALE), "alphabet": " ".join("%x" % ord(c) for c in text.ALPHABET),
            "words": len(lex)}
    head.update(decode or DECODE)
    head["sources"] = sources
    header = "".join("%s=%s\n" % kv for kv in head.items()).encode()
    header += b"\n" * (-(len(MAGIC) + 4 + len(header)) % 4)
    q = lambda v: np.clip(np.round(v * SCALE), -32768, 32767).astype("<i2")
    with open(path, "wb") as f:
        f.write(MAGIC + struct.pack("<I", len(header)) + header)
        for n, (k, sym, logp, bow) in enumerate(levels, 1):
            assert logp.min() * SCALE > -32768 and (bow is None or np.abs(bow).max() * SCALE < 32767)
            arrays = [sym.astype(np.uint8), q(logp)]
            if n < order:
                child = np.searchsorted(levels[n][0] // (V + 1), k)
                arrays += [q(bow), np.append(child, len(levels[n][0])).astype("<u4")]
            for arr in arrays:
                b = arr.tobytes()
                f.write(b + b"\0" * (-len(b) % 4))
        f.write(lex)


# ---------------------------------------------------------------------------------------------
# Reading (what the runtime does)

class LM:
    """A language model file. `vector(context)` gives the log-probability of each next symbol."""

    def __init__(self, path):
        blob = open(path, "rb").read()
        if blob[:8] != MAGIC:
            raise ValueError("not a language model")
        n = struct.unpack("<I", blob[8:12])[0]
        head = dict(line.split("=", 1) for line in blob[12:12 + n].decode().split("\n") if line)
        if head["format"] != "1":
            raise ValueError("a format this reader does not know")
        if [chr(int(v, 16)) for v in head["alphabet"].split(" ")] != text.ALPHABET:
            raise ValueError("an alphabet this reader does not know")
        self.head = head
        self.order = int(head["order"])
        scale = float(head["scale"])
        counts = [int(v) for v in head["counts"].split(",")]
        if counts[0] != V:
            raise ValueError("level 1 must hold every symbol")
        at, self.levels = 12 + n, []

        def take(dtype, size, k):
            nonlocal at
            arr = np.frombuffer(blob, dtype, k, at)
            at += -(-k * size // 4) * 4
            return arr

        for lv, count in enumerate(counts, 1):
            sym = take(np.uint8, 1, count)
            logp = take("<i2", 2, count) / scale
            bow = child = None
            if lv < self.order:
                bow = take("<i2", 2, count) / scale
                child = take("<u4", 4, count + 1)
            self.levels.append((sym, logp, bow, child))
        size = int(head["words"])
        if at + size != len(blob):
            raise ValueError("size differs from the header's")
        self.words = blob[at:].decode("ascii").split("\n")[:-1]
        self.known = set(self.words)
        self.prefixes = {w[:i] for w in self.words for i in range(1, len(w) + 1)}
        self.decode = {k: float(head[k]) for k in DECODE if k in head}
        self.cache = {}

    def node(self, ctx):
        """The index of the stored n-gram `ctx` (a string; EDGE is the edge) at level len(ctx), or
        None. Level 1 holds all 96 symbols in order; a node's children are a sorted run below it."""
        i = symbol(ctx[0])
        for lv in range(1, len(ctx)):
            child = self.levels[lv - 1][3]
            a, b = int(child[i]), int(child[i + 1])
            below, c = self.levels[lv][0][a:b], symbol(ctx[lv])
            j = int(np.searchsorted(below, c))
            if j == len(below) or below[j] != c:
                return None
            i = a + j
        return i

    def vector(self, ctx):
        """Log-probabilities of the 96 symbols after `ctx`; index 0 is the unit's end. Only the
        last order - 1 symbols of ctx count. A stored n-gram gives its own value; any other symbol
        gets the context's backoff weight plus its value after the context's suffix."""
        if len(ctx) >= self.order:
            ctx = ctx[len(ctx) - self.order + 1:]
        v = self.cache.get(ctx)
        if v is not None:
            return v
        if not ctx:
            v = self.levels[0][1].copy()
        else:
            v = self.vector(ctx[1:]).copy()
            i = self.node(ctx)
            if i is not None:
                _, _, bow, child = self.levels[len(ctx) - 1]
                v += bow[i]
                a, b = int(child[i]), int(child[i + 1])
                sym, logp = self.levels[len(ctx)][0], self.levels[len(ctx)][1]
                v[sym[a:b]] = logp[a:b]
        if len(self.cache) > 300000:
            self.cache.clear()
        self.cache[ctx] = v
        return v

    def bits(self, units, first=False):
        """Bits per symbol of the units, each read from an edge to an edge, as the reading does;
        with `first`, of each unit's first character only."""
        total, count = 0.0, 0
        for u in units:
            s = EDGE + u + EDGE
            last = 2 if first else len(s)
            for i in range(1, last):
                total -= self.vector(s[max(0, i - self.order + 1):i])[symbol(s[i])]
            count += last - 1
        return total / math.log(2.0) / max(count, 1)


def val_units(data, n=4000, seed=11, starts=0.0):
    """Units of the validation books' running text, cut as the training text is: at any word (0, as
    every check before `starts` measured) or, with `starts`, where sentences begin."""
    folder = os.path.join(data, "text")
    rng = np.random.default_rng(seed)
    out = []
    for f in sorted(VAL_BOOKS):
        out += units_of(text.read_book(os.path.join(folder, f)), rng, starts=starts)[:n // len(VAL_BOOKS)]
    return out


def check(m, data):
    """The model's bits per symbol on the validation books, cut at any word and where sentences
    begin, and on a unit's first character alone."""
    anywhere, starts = val_units(data), val_units(data, starts=1.0)
    print("validation books, bits per symbol: %.3f cut at any word, %.3f cut where sentences begin; "
          "a unit's first character: %.3f and %.3f" % (m.bits(anywhere), m.bits(starts),
                                                       m.bits(anywhere, True), m.bits(starts, True)))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--out")
    ap.add_argument("--order", type=int, default=5)
    ap.add_argument("--keep", default="2,3,5,10", help="smallest count kept, orders 2 and up")
    ap.add_argument("--words", type=int, default=50, help="SCOWL size, 0 for no word list")
    ap.add_argument("--generated", type=int, default=400000, help="units of text.py's sampler added")
    ap.add_argument("--counts", default="kn", choices=["kn", "raw"],
                    help="lower orders: Kneser-Ney's continuation counts, or occurrences")
    ap.add_argument("--starts", type=float, default=STARTS,
                    help="the chance that a unit of running text ends where a sentence begins (0: at any word)")
    ap.add_argument("--constants", default="",
                    help="key=value,... written into the header over DECODE: the reading's constants "
                         "tuned for a network (alpha, beta, oov, ...)")
    ap.add_argument("--lm")
    ap.add_argument("--check", action="store_true")
    a = ap.parse_args()
    pinned_books(os.path.join(a.data, "text"))
    if a.check:
        check(LM(a.lm), a.data)
        return
    names, units = lm_units(a.data, a.generated, starts=a.starts)
    levels = build(units, a.order, [int(v) for v in a.keep.split(",")], a.counts == "kn")
    words = scowl_words(a.data, a.words) if a.words else []
    sources = "books:%s;starts:%g;generated:%d;counts:%s;keep:%s;scowl:%s" % (
        "+".join(f[:-4] for f in names), a.starts, a.generated, a.counts, a.keep,
        "%s/%d" % (SCOWL, a.words) if a.words else "none")
    write(a.out, levels, words, sources, constants(a.constants))
    m = LM(a.out)
    print("%s: %d bytes (n-grams by order %s; %d words in %d bytes), %d units, %d characters of text"
          % (a.out, os.path.getsize(a.out), m.head["counts"], len(m.words), int(m.head["words"]),
             len(units), sum(len(u) + 1 for u in units)))
    check(m, a.data)


if __name__ == "__main__":
    main()
