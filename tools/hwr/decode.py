"""Reading the network's output (issue #404): CTC's best path, and a prefix beam search that
weighs a character language model and a word list (lm.py) against the network.

This file is the reference for the on-device runtime and is written for that: plain loops over
plain numbers, no library call that does anything a few lines of Rust would not. README.md
("Reading") gives the algorithm and its constants in words.

A reading is never limited to the word list or to what the language model has seen: every
character the network gives enough probability to can be read, and a word the list does not hold
costs a fixed penalty, once.

A character written alone, or a line of characters written apart ("a b c", "3 7 1"), is not
language: weighed by the model and the list it is pulled toward the letters running text holds
most, a capital toward its small letter and a mark toward a letter. Such a unit is read as
characters (Reader.as_chars): with the constants CHARS gives, by default with no language model.
"""

import heapq
import math

import text

NEG = -1e30                     # log of zero

# Reading as characters (Reader), tuned on UNIPEN's validation writers (README.md, "Reading").
# Written into a language model file's header with lm.DECODE; a file made before them has none,
# and a reader then takes these. chars_frames counts frames of a network at stride 3.
CHARS = dict(chars_frames=14, chars_spaced=1, chars_alpha=0.0, chars_beta=-2.0, chars_spaced_beta=-2.0)
ALONE, APART = 1, 2             # Reader.as_chars: a character alone, characters written apart


# A line whose characters the network names with less than DRAWING_FLOOR confidence (`confidence`) is a drawing, a
# sketch or a scribble, not writing, and a page's reading leaves it out (notescore.py). Measured 2026-12-18 on d01,
# the owner's development set (never the test): drawings read as lines 17 of 213 found lines; at 0.6, 12 of them
# left out and 2 text lines (a lone dot or 0); the reading 12.16% -> 10.88% CER (a perfect filter: 10.67%; at 0.75
# real lines go: 11.81%). Checked once on n01: 6.81% -> 6.73%.
DRAWING_FLOOR = 0.6


def confidence(logp):
    """How sure the network is of the characters it names: the mean probability of the likeliest output over the
    frames where that output is not the blank; 0 when it is the blank in every frame."""
    named = [math.exp(max(row)) for row in logp if max(range(len(row)), key=lambda v: row[v]) != 0]
    return sum(named) / len(named) if named else 0.0


def best_path(logp):
    """The most likely output per frame, repeats merged, blanks dropped."""
    out, prev = [], 0
    for v in logp.argmax(axis=1):
        if v != prev and v != 0:
            out.append(text.ALPHABET[v - 1])
        prev = v
    return "".join(out)


def _add(a, b):
    """log(exp(a) + exp(b))."""
    if a < b:
        a, b = b, a
    if b <= NEG:
        return a
    return a + math.log1p(math.exp(b - a))


class Reader:
    """The constants of a reading and what it weighs:

    beam    prefixes kept after each frame
    prune   a character is tried at a frame only if the network gives it at least this
            probability there; below 1/96, so a frame's most likely output is always tried
    alpha   weight of the language model's log-probability of each character, and of the end
    beta    added for each character read (the language model's cost per character, given back)
    oov     taken once for each word of two letters or more that the word list does not hold

    Without a language model alpha, beta and oov are 0: the search finds the text the network
    alone finds most likely, over all its paths.

    Reading as characters (as_chars), with a language model:

    chars_frames  a unit of at most this many frames is read as a character alone; 0: never
                  by length
    chars_spaced  1: a unit whose best path is one character is read as a character alone, and
                  one whose best path is two or more characters each alone between single
                  spaces as characters apart
    chars_alpha   alpha for a unit read as characters (0: the language model is not weighed)
    chars_beta    beta for a character alone
    chars_spaced_beta   beta for characters apart

    and no word-list penalty: a unit read as characters is weighed against the network by
    chars_alpha and its beta alone.
    """

    def __init__(self, lm=None, beam=64, prune=0.0001, alpha=0.7, beta=2.5, oov=3.0, chars_frames=None,
                 chars_spaced=None, chars_alpha=None, chars_beta=None, chars_spaced_beta=None):
        self.lm, self.beam, self.prune = lm, int(beam), prune
        self.alpha, self.beta, self.oov = (alpha, beta, oov) if lm else (0.0, 0.0, 0.0)
        self.order = lm.order if lm else 1
        c = dict(CHARS)
        c.update({k: v for k, v in dict(chars_frames=chars_frames, chars_spaced=chars_spaced,
                                         chars_alpha=chars_alpha, chars_beta=chars_beta,
                                         chars_spaced_beta=chars_spaced_beta).items() if v is not None})
        self.chars_frames, self.chars_spaced = int(c["chars_frames"]), bool(c["chars_spaced"])
        none = (0.0, 0.0, 0.0)
        self.chars_weights = {ALONE: (c["chars_alpha"], c["chars_beta"], 0.0) if lm else none,
                              APART: (c["chars_alpha"], c["chars_spaced_beta"], 0.0) if lm else none}

    # -- the word list --------------------------------------------------------------------------
    # A word is a run of ASCII letters, compared in lowercase. Its state while it is being read:
    # 0 its letters so far begin some word in the list; 1 they do not, and the penalty has been
    # taken; 2 it began right after a digit (1st, 3pm, 5kg), and the list does not judge it.

    def _letter(self, prefix, run, state, ch, oov):
        """The cost of reading the letter ch after prefix, and the word's new run and state."""
        if not run:
            state = 2 if prefix and prefix[-1].isdigit() else 0
        run += ch.lower()
        if state == 0 and self.lm is not None and oov and run not in self.lm.prefixes:
            return -oov, run, 1
        return 0.0, run, state

    def _close(self, run, state, oov):
        """The cost of ending a word: the penalty, if its letters began a listed word but are not one."""
        if state == 0 and len(run) >= 2 and self.lm is not None and oov and run not in self.lm.known:
            return -oov
        return 0.0

    def _lm(self, prefix, c, alpha):
        """alpha times the language model's log-probability of symbol c (0: the end) after prefix."""
        if self.lm is None or not alpha:
            return 0.0
        ctx = ("\n" + prefix)[-(self.order - 1):]             # "\n": the unit's start
        return alpha * self.lm.vector(ctx)[c]

    # -- the search ------------------------------------------------------------------------------

    def read(self, logp):
        """logp: (frames, 96) natural-log probabilities, output 0 the blank. Returns the text."""
        if self.beam <= 1 and self.lm is None:
            return best_path(logp)
        return self.search(logp, self.as_chars(logp))[0]

    def as_chars(self, logp):
        """How a unit is read: APART (characters apart) when chars_spaced is on and its best path
        is two or more characters each alone between single spaces; ALONE (a character alone)
        when it has at most chars_frames frames, or chars_spaced is on and its best path is one
        character; else 0, as words. Only with a language model; without one the readings are
        the same."""
        if self.lm is None:
            return 0
        b = best_path(logp) if self.chars_spaced else ""
        if b and all(len(w) == 1 for w in b.split(" ")):
            return APART if len(b) > 1 else ALONE
        if self.chars_frames and len(logp) <= self.chars_frames:
            return ALONE
        return 0

    def search(self, logp, chars=0):
        """The beam search: (the reading, its score). chars: 0 as words; ALONE or APART as
        characters, with chars_alpha, chars_beta or chars_spaced_beta, and no word-list penalty."""
        alpha, beta, oov = self.chars_weights[chars] if chars else (self.alpha, self.beta, self.oov)
        floor = math.log(self.prune)
        # Each prefix (the text read so far): [blank, char, prior, run, state]. blank and char are
        # the log-probabilities of the network's paths that give the prefix and end in a blank or
        # in its last character; prior is everything else the prefix has earned (language model,
        # beta, penalties), which depends on the text alone.
        beams = {"": [0.0, NEG, 0.0, "", 0]}
        for row in logp:
            y = row.tolist()
            tried = [c for c in (row >= floor).nonzero()[0].tolist() if c != 0]
            nxt = {}
            for p, (pb, pc, prior, run, state) in beams.items():
                total = _add(pb, pc)
                e = nxt.get(p)
                if e is None:
                    e = nxt[p] = [NEG, NEG, prior, run, state]
                e[0] = _add(e[0], total + y[0])                        # a blank: the same text
                if p:
                    last = text.INDEX[p[-1]]
                    e[1] = _add(e[1], pc + y[last])                    # its last character, held
                for c in tried:
                    ch = text.ALPHABET[c - 1]
                    q = p + ch
                    f = nxt.get(q)
                    if f is None:
                        if ch.isascii() and ch.isalpha():
                            cost, run2, state2 = self._letter(p, run, state, ch, oov)
                        else:
                            cost, run2, state2 = self._close(run, state, oov), "", 0
                        f = nxt[q] = [NEG, NEG, prior + self._lm(p, c, alpha) + beta + cost, run2, state2]
                    # The same character twice needs a blank between: only blank-ending paths.
                    f[1] = _add(f[1], (pb if p and p[-1] == ch else total) + y[c])
            beams = dict(heapq.nlargest(self.beam, nxt.items(), key=lambda kv: _add(kv[1][0], kv[1][1]) + kv[1][2]))
        best, out = NEG, ""
        for p, (pb, pc, prior, run, state) in beams.items():
            score = _add(pb, pc) + prior + self._close(run, state, oov) + self._lm(p, 0, alpha)
            if score > best:
                best, out = score, p
        return out, best


def reader_for(lm_path=None, **override):
    """A Reader with the constants written in the language model file, any given here winning."""
    lm = None
    k = {}
    if lm_path:
        import lm as L
        lm = L.LM(lm_path)
        k.update(lm.decode)
    k.update({a: v for a, v in override.items() if v is not None})
    return Reader(lm, **k)


# ---------------------------------------------------------------------------------------------
# The runtime's test: a tiny language model, network outputs made by hand and what they read as

FIXTURE_LINES = """the rain fell on the old road
a small boat left the bay at dawn
we read the map and found the road
the road ran down to the bay
she left a note on the boat at 4 pm
six zebras walked 12 km by 9 am
jack quietly fixed the very big wax box""".split("\n")
FIXTURE_WORDS = ["and", "at", "bay", "boat", "dawn", "down", "fell", "found", "left", "map", "meet",
                 "noon", "note", "old", "on", "rain", "ran", "read", "road", "she", "small", "the",
                 "to", "we", "will"]
# What the network offers for each written character: its probabilities at one frame (the blank
# takes the rest, less 0.001 shared by every other output), then a frame of blank at 0.98. A
# string is that character at 0.97.
FIXTURE_UNITS = [
    ["t", "h", "e", " ", "r", {"o": 0.5, "a": 0.4}, "i", "n"],           # the model and the list: rain
    ["w", "e", " ", "r", "e", "a", "d", " ", {"n": 0.5, "m": 0.45}, "a", "p"],
    ["a", " ", "s", "m", "a", "l", "l", " ", "b", "o", "a", "t"],         # a doubled letter
    ["z", "o", "r", "k", " ", "l", "e", "f", "t"],                       # a word no list holds
    ["a", "t", " ", "3", "p", "m"],                                       # letters after a digit
    ["t", "h", {"e": 0.45, "c": 0.5}, " ", "b", "a", {"y": 0.6, " ": 0.3}],
    [{"A": 0.5, "a": 0.45}],                                             # alone: as characters, A
    ["t", " ", {"B": 0.5, "b": 0.45}, " ", "a"],                         # apart: as characters, t B a
]
FIXTURE_CONTEXTS = ["\n", "\nth", "the r", "bay a", "zzzz", "3"]
# The fixture's own constants, the first ones lm.py wrote; they do not follow lm.DECODE.
FIXTURE_DECODE = dict(beam=64, alpha=0.7, beta=2.5, oov=3.0, prune=0.0001)
# The fixture's units have 2 frames a character where the network gives about 8: its file reads a
# unit of at most 3 frames (one character) as characters by length, in place of CHARS's 14.
FIXTURE_CHARS_FRAMES = 3


def _frames(unit):
    """A unit's frames: [(rest, [(output, log-probability), ...])], every other output at rest."""
    out = []
    for slot in unit:
        offer = {slot: 0.97} if isinstance(slot, str) else slot
        top = [(text.INDEX[ch], p) for ch, p in offer.items()]
        out.append((0.001, [(0, 1.0 - 0.001 - sum(p for _, p in top))] + top))
        out.append((0.02, [(0, 0.98)]))
    rows = []
    for spare, top in out:
        rest = math.log(spare / (96 - len(top)))
        rows.append((round(rest, 4), [(k, round(math.log(p), 4)) for k, p in top]))
    return rows


def fixture(folder):
    """fixtures/decode/: lm.bin (a language model file of order 3 from FIXTURE_LINES, with the word
    list FIXTURE_WORDS and the constants FIXTURE_DECODE and CHARS, chars_frames
    FIXTURE_CHARS_FRAMES), and expected.json: the model's 96 values after a few contexts, and for
    each unit its frames (every output at `rest` but those listed), its best path, how it is read
    (as_chars: 0 as words, 1 a character alone, 2 characters apart), its beam reading and score, and
    its confidence (`confidence`); and DRAWING_FLOOR, under which a unit is no writing."""
    import os
    import json
    import numpy as np
    import lm as L
    os.makedirs(folder, exist_ok=True)
    path = os.path.join(folder, "lm.bin")
    L.write(path, L.build(FIXTURE_LINES, 3, [1, 1]), sorted(FIXTURE_WORDS), "fixture",
            {**FIXTURE_DECODE, **CHARS, "chars_frames": FIXTURE_CHARS_FRAMES})
    model = L.LM(path)
    rd = Reader(model, **model.decode)
    units = []
    for unit in FIXTURE_UNITS:
        rows = _frames(unit)
        logp = np.zeros((len(rows), 96))
        for i, (rest, top) in enumerate(rows):
            logp[i] = rest
            for k, v in top:
                logp[i, k] = v
        chars = rd.as_chars(logp)
        got, score = rd.search(logp, chars)
        units.append({"frames": [[rest, [[k, v] for k, v in top]] for rest, top in rows],
                      "best_path": best_path(logp), "chars": chars, "beam": got, "score": round(score, 4),
                      "confidence": round(confidence(logp), 6)})
    contexts = [{"context": c, "logp": [round(float(v), 4) for v in model.vector(c)]} for c in FIXTURE_CONTEXTS]
    with open(os.path.join(folder, "expected.json"), "w") as f:
        json.dump({"constants": model.decode, "floor": DRAWING_FLOOR, "contexts": contexts, "units": units}, f,
                  separators=(",", ":"))
        f.write("\n")
    for u in units:
        print("best path %r, beam %r (%.3f)%s" % (u["best_path"], u["beam"], u["score"],
                                                  ["", ", alone", ", apart"][u["chars"]]))
    print("fixture: %d bytes of language model, %d units" % (os.path.getsize(path), len(units)))


if __name__ == "__main__":
    import argparse
    ap = argparse.ArgumentParser()
    ap.add_argument("--fixture", required=True)
    fixture(ap.parse_args().fixture)
