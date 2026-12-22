"""Tests of the recognizer's tools (issue #404), with the standard library's unittest:

    cd tools/hwr && $PY -m unittest test_hwr -v

Tests that read the private data folder (fonts, books, the UJI set, UNIPEN's built units, the runs
r3-2a, r3-2b and r3-2ab) take it from HWR_DATA (default ~/KindleLab/hwr) and are skipped when it is
not there. None reads UNIPEN's retired test writers or a donated test writer's ink.

The DIGESTS pin what the samplers draw for a seed: text.sample, synth.ink in hands 1 and 2, the
held-out fonts' test set and uji.compose, as the code before the chars source drew them (commit
dac9d8bd). The test and validation sets are made by these draws, so a change that moves them
would quietly change every measure; a deliberate change updates the digests and says why.
"""

import collections
import hashlib
import json
import math
import os
import re
import unittest

import numpy as np

import decode
import text

DATA = os.environ.get("HWR_DATA", os.path.expanduser("~/KindleLab/hwr"))
HAS_FONTS = os.path.isdir(os.path.join(DATA, "fonts")) and os.path.isdir(os.path.join(DATA, "text"))
HAS_UJI = os.path.exists(os.path.join(DATA, "uji", "ujipenchars2.txt"))
HAS_UNIPEN = os.path.exists(os.path.join(DATA, "unipen", "units", "meta.json"))
HERE = os.path.dirname(os.path.abspath(__file__))

DIGESTS = {
    "text.sample": "9714cf8a65ce8380f15e053bb32f48087e2ab84fa00cc315ceb84c003563c521",
    "synth.ink hand 1": "34b4825b54046f3d220b2cf1981ce4e74105384f8309be0a74c3a4fc84c08f89",
    "synth.ink hand 2": "a922ccde2e3a78b7d4d01958987868e8c64b789b547627282d28c6f740a34353",
    "data.test_set held": "037c2cf56d7e4425400a5404832411b1544451559ad7134f25f81a11a0cb97d9",
    "uji.compose": "5758fb5bf26a9772dbfa28f6bbff17a80b6756debdd6c3d7a06842c03b2162e8",
}


def _h(parts):
    h = hashlib.sha256()
    for p in parts:
        h.update(p if isinstance(p, bytes) else str(p).encode())
        h.update(b"|")
    return h.hexdigest()


def digests(data):
    """What the samplers draw for fixed seeds, as SHA-256 digests (the DIGESTS above). Uses only
    what the code before the chars source had, so it can be run against that code too."""
    import data as D
    import synth
    out = {}
    fs, corpus = D.load(data, False, False)
    rng = np.random.default_rng(1)
    out["text.sample"] = _h(text.sample(corpus, rng) for _ in range(300))
    for hand in (1, 2):
        rng = np.random.default_rng(7 + hand)
        parts = []
        for _ in range(40):
            t = text.sample(corpus, rng)
            f = synth.pick_font(t, fs, rng)
            if f is None:
                parts.append("none")
                continue
            words = []
            strokes = synth.ink(t, f, rng, words, hand=hand)
            parts += [t, f.name, words] + [np.asarray(s, dtype=np.float64).round(9).tobytes() for s in strokes]
        out["synth.ink hand %d" % hand] = _h(parts)
    out["data.test_set held"] = _h(np.asarray(x, dtype=np.float32).tobytes() + t.encode()
                                   for x, t in D.test_set(data, True, 60, 1002))
    if os.path.exists(os.path.join(data, "uji", "ujipenchars2.txt")):
        import uji
        ws = uji.writers(data, "train")
        names = sorted(ws)
        rng = np.random.default_rng(11)
        parts = []
        for _ in range(40):
            t = text.sample(corpus, rng)
            words = []
            s = uji.compose(t, ws[names[rng.integers(0, len(names))]], rng, bend=True, words=words)
            parts += ["none"] if s is None else [t, words] + [np.asarray(q).round(9).tobytes() for q in s]
        out["uji.compose"] = _h(parts)
    return out


# ---------------------------------------------------------------------------------------------
# text.py: the chars sampler

class TestCharsText(unittest.TestCase):
    def test_kinds_alphabet_and_limits(self):
        rng = np.random.default_rng(1)
        seen = set()
        for limit in (6, 12, 48):
            for _ in range(3000):
                t, kind = text.chars_sample(rng, limit=limit)
                seen.add(kind)
                self.assertTrue(1 <= len(t) <= limit, (t, limit))
                self.assertTrue(all(c in text.INDEX for c in t), t)
                self.assertEqual(t, " ".join(t.split()), t)
                if kind == "lone":
                    self.assertEqual(len(t), 1)
                elif kind == "spaced":
                    words = t.split(" ")
                    self.assertGreaterEqual(len(words), 2)
                    self.assertTrue(all(len(w) == 1 for w in words), t)
                else:
                    self.assertTrue(any(c.isdigit() for c in t), t)
        self.assertEqual(seen, {"lone", "spaced", "digits"})

    def test_shares(self):
        rng = np.random.default_rng(2)
        kinds = text.parse_shares("lone=1,digits=3", text.CHARS_KINDS, "--chars-kinds")
        self.assertEqual(kinds, {"lone": 0.25, "digits": 0.75})
        got = [text.chars_sample(rng, kinds)[1] for _ in range(4000)]
        self.assertNotIn("spaced", got)
        self.assertAlmostEqual(got.count("digits") / len(got), 0.75, delta=0.03)
        with self.assertRaises(SystemExit):
            text.parse_shares("lone=1,words=1", text.CHARS_KINDS, "--chars-kinds")
        with self.assertRaises(SystemExit):
            text.parse_shares("lone=0", text.CHARS_KINDS, "--chars-kinds")

    def test_classes(self):
        rng = np.random.default_rng(3)
        chars = "".join(text.lone(rng) for _ in range(6000))
        for cls, share in text.CHAR_SHARES.items():
            got = sum(c in text.CHAR_CLASSES[cls] for c in chars) / len(chars)
            self.assertAlmostEqual(got, share, delta=0.025, msg=cls)

    def test_numbers(self):
        rng = np.random.default_rng(4)
        units = [text.numbers(rng) for _ in range(3000)]
        self.assertTrue(all(any(c.isdigit() for c in t) for t in units))
        self.assertTrue(any("/" in t for t in units) and any(":" in t for t in units))
        self.assertTrue(any("$" in t for t in units) and any("." in t for t in units))
        sums = 0
        for t in units:
            for m in re.finditer(r"(\d+) ([-+*/]) (\d+) = (-?\d+)", t):
                a, op, b, v = int(m.group(1)), m.group(2), int(m.group(3)), int(m.group(4))
                sums += 1
                if op == "/":
                    self.assertEqual(a, v * b, t)
                else:
                    self.assertEqual(v, {"+": a + b, "-": a - b, "*": a * b}[op], t)
        self.assertGreater(sums, 20)

    def test_never_a_sheet_line(self):
        """The sheets' lines (prompts.py, every set) are a test writer's text or a writer's own
        training and validation rows: the sampler never writes one."""
        import prompts
        lines = set(prompts.lines())
        self.assertEqual(len(lines), 120 * len(prompts.SETS))
        rng = np.random.default_rng(5)
        for _ in range(20000):
            self.assertNotIn(text.chars_sample(rng)[0], lines)

    def test_sample_untouched(self):
        """chars_sample draws from its own calls: sample() for a seed is what it was."""
        if not HAS_FONTS:
            self.skipTest("no DATA")
        import data as D
        _, corpus = D.load(DATA, False, False)
        rng = np.random.default_rng(1)
        self.assertEqual(_h(text.sample(corpus, rng) for _ in range(300)), DIGESTS["text.sample"])


# ---------------------------------------------------------------------------------------------
# synth.py, uji.py, data.py: the samplers and sources

@unittest.skipUnless(HAS_FONTS, "no DATA (fonts, books)")
class TestSamplers(unittest.TestCase):
    def test_draws_unchanged(self):
        got = digests(DATA)
        for k, v in DIGESTS.items():
            if k in got and v:
                self.assertEqual(got[k], v, k)

    def test_gap_writer(self):
        import data as D
        import synth
        fs = D.load_fonts(DATA, False)
        lo, hi = 0.15, 0.8
        for seed in range(40):
            f = fs[seed % len(fs)]
            rng = np.random.default_rng(seed)
            words = []
            strokes = synth.ink("a b C 7 ? x", f, rng, words, gap=(lo, hi))
            self.assertEqual(len(words), len(strokes))
            self.assertEqual(sorted(set(words)), list(range(6)))
            # The writer: hand 2, gaps on all of the ink, the font's spacing and more, no touching.
            rng = np.random.default_rng(seed)
            st = synth.Style(f, rng, 2)
            spacing = synth._spacing(f)
            self.assertGreaterEqual(spacing, 0.0)
            st.ink_gap, st.whole, st.touch, st.run_on = True, True, 0.0, 0.0
            st.gap = spacing + lo
            st.gap_sd = 0.0
            s2, ids = synth._line2("a b C 7 ? x", st, rng, 1.0)
            ext = {}
            for s, w in zip(s2, ids):
                a, b = float(s[:, 0].min()), float(s[:, 0].max())
                ext[w] = (min(ext.get(w, (a, b))[0], a), max(ext.get(w, (a, b))[1], b))
            for w in range(5):
                self.assertAlmostEqual(ext[w + 1][0] - ext[w][1], spacing + lo, places=6)

    def test_gap_none_draws_nothing(self):
        """ink(..., gap=None) is ink(...) as it was, the same strokes for the same seed."""
        import data as D
        import synth
        fs = D.load_fonts(DATA, False)
        for hand in (1, 2):
            a = synth.ink("the 3 bags", fs[3], np.random.default_rng(9), hand=hand)
            b = synth.ink("the 3 bags", fs[3], np.random.default_rng(9), hand=hand, gap=None)
            self.assertEqual(len(a), len(b))
            self.assertTrue(all(np.array_equal(x, y) for x, y in zip(a, b)))

    def test_chars_source(self):
        import data as D
        src = D.Chars(DATA, uji=0.3 if HAS_UJI else 0.0)
        rng = np.random.default_rng(3)
        n = 0
        for _ in range(300):
            got = src.sample(rng, 24)
            if got is None:
                continue
            strokes, t, words = got
            n += 1
            self.assertTrue(strokes and 1 <= len(t) <= 24)
            self.assertEqual(len(words), len(strokes))
            self.assertEqual(max(words), t.count(" "))
        self.assertGreater(n, 250)

    def test_chars_set(self):
        import data as D
        items, kinds = D.chars_set(DATA, 30, 1004)
        self.assertEqual(len(items), 30)
        self.assertEqual(len(kinds), 30)
        self.assertTrue(all(len(x) and t for x, t in items))

    @unittest.skipUnless(HAS_UJI, "no UJI set")
    def test_uji_space(self):
        import uji
        ws = uji.writers(DATA, "train")
        g = ws[sorted(ws)[0]]
        wide = uji.compose("a b", g, np.random.default_rng(1), px=40.0, space=(2.0, 2.0))
        tight = uji.compose("a b", g, np.random.default_rng(1), px=40.0, space=(0.2, 0.2))
        gap = lambda s: float(s[-1][:, 0].min() - max(q[:, 0].max() for q in s[:-1]))
        self.assertAlmostEqual(gap(wide) - gap(tight), 1.8 * 40.0, delta=1e-6)

    def test_stream_mixes_new_sources(self):
        import augment
        import data as D
        mix = D.parse_mix("fonts=1,chars=1" + (",unipen_chars=1" if HAS_UNIPEN else ""))
        st = D.Stream(DATA, 16, 1, mix, pool=2, aug=dict(augment.DEFAULTS), aug_p=1.0,
                      aug_sources=sorted(mix), chars=dict(gap=(0.15, 0.8), uji=0.3 if HAS_UJI else 0.0))
        x, n, y, yn = next(iter(st))
        self.assertEqual(x.shape[0], 16)
        self.assertEqual(int(yn.sum()), len(y))
        self.assertEqual(st.aug_dots["drop"], 0.0)


# ---------------------------------------------------------------------------------------------
# unipen.py and the unipen_chars source

class TestUnipen(unittest.TestCase):
    def test_kinds_cover_every_category_once(self):
        import unipen
        cats = [c for v in unipen.KINDS.values() for c in v]
        self.assertEqual(sorted(cats), sorted(unipen.CATS))
        self.assertEqual(set(unipen.ISOLATED), set(unipen.KINDS["characters"]) | set(unipen.KINDS["digits"]))

    def test_retired_split_refused(self):
        import unipen
        with self.assertRaises(SystemExit):
            unipen.load(DATA, ("test",))
        with self.assertRaises(SystemExit):
            unipen.load(DATA, ("train", "test"))
        with self.assertRaises(SystemExit):
            unipen.sample(DATA, "test")

    def test_ink_key(self):
        import unipen
        a = [np.array([[0, 0], [1, 2]], dtype=np.float32), np.array([[3, 3]], dtype=np.float32)]
        b = [np.array([[0, 0], [1, 2]], dtype=np.float64), np.array([[3, 3]], dtype=np.float64)]
        c = [np.array([[0, 0], [1, 2], [3, 3]], dtype=np.float32)]
        self.assertEqual(unipen.ink_key(a), unipen.ink_key(b))
        self.assertNotEqual(unipen.ink_key(a), unipen.ink_key(c))

    @unittest.skipUnless(HAS_UNIPEN, "no UNIPEN units built")
    def test_unipen_chars_source(self):
        import data as D
        import unipen
        src = D.UnipenChars(DATA)
        with open(os.path.join(DATA, "unipen", "split.json")) as f:
            split = json.load(f)["writers"]
        with open(os.path.join(DATA, "unipen", "units", "meta.json")) as f:
            meta = json.load(f)
        # Only training people's characters written alone, none with a validation unit's ink.
        train = {unipen.writer_key(m["writer"]) for m in meta if m["cat"] in unipen.ISOLATED
                 and split[unipen.writer_key(m["writer"])] == "train"}
        self.assertTrue(train)
        val = {unipen.ink_key(s) for s, _, _, _ in unipen.load(DATA, ("val",), unipen.ISOLATED)}
        self.assertFalse(any(unipen.ink_key(s) in val for s, _ in src.units))
        self.assertTrue(all(len(t) == 1 for _, t in src.units))
        n_train = len(unipen.load(DATA, ("train",), unipen.ISOLATED))
        self.assertEqual(len(src.units) + src.dropped, n_train)
        people = {unipen.person_key(w) for w, sp in split.items() if sp == "train"}
        others = {unipen.person_key(w) for w, sp in split.items() if sp != "train"}
        self.assertFalse(people & others)
        rng = np.random.default_rng(1)
        strokes, t, words = src.sample(rng, 48)
        self.assertIsNone(words)
        self.assertEqual(len(t), 1)
        self.assertEqual(sum(src.counts.values()), len(src.units))
        # Drawn as the release holds them, or each category as often as the others (a label's
        # category told from the label: a few labels do not match their category).
        kind = lambda t: ("digits" if t.isdigit() else "upper" if t.isupper() else "lower" if t.islower()
                          else "symbols")
        for even, want in ((False, {c: v / len(src.units) for c, v in src.counts.items()}),
                           (True, {c: 0.25 for c in src.counts})):
            src.even = even
            rng = np.random.default_rng(2)
            got = collections.Counter(kind(src.sample(rng, 48)[1]) for _ in range(6000))
            for c in want:
                self.assertAlmostEqual(got[c] / 6000, want[c], delta=0.03, msg=(even, c))
        with self.assertRaises(SystemExit):
            D.UnipenChars(DATA, ["cursive"])

    @unittest.skipUnless(HAS_UNIPEN, "no UNIPEN units built")
    def test_validation_kinds(self):
        import data as D
        got = D.unipen_kinds(DATA, 300, 2006)
        self.assertEqual(sorted(got), ["unipen_val_chars", "unipen_val_digits"])
        self.assertEqual(len(got["unipen_val_chars"]), 300)
        self.assertTrue(all(t.isdigit() and len(t) == 1 for _, t in got["unipen_val_digits"]))
        self.assertTrue(all(len(t) == 1 and not t.isdigit() for _, t in got["unipen_val_chars"]))


# ---------------------------------------------------------------------------------------------
# evaluate.py: the kinds a unit is counted in

class TestKinds(unittest.TestCase):
    def test_groups(self):
        import evaluate
        import unipen
        g = evaluate.unipen_groups(unipen)
        self.assertEqual(evaluate.groups("cursive", g), ("cursive", "all", "joined", "kind:words"))
        self.assertEqual(evaluate.groups("text", g), ("text", "all", "joined", "kind:lines"))
        self.assertEqual(evaluate.groups("words", g), ("words", "all", "kind:words"))
        self.assertEqual(evaluate.groups("digits", g), ("digits", "all", "kind:digits"))
        for c in ("upper", "lower", "symbols"):
            self.assertEqual(evaluate.groups(c, g), (c, "all", "kind:characters"))
        self.assertEqual(evaluate.groups("x", {"x": "joined"}), ("x", "all", "joined"))

    def test_report_counts_each_group_once(self):
        import contextlib
        import io
        import evaluate
        import unipen
        rows = [("digits", "7", "1", None), ("upper", "A", "A", None), ("cursive", "cat", "cot", None)]
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            evaluate.report(rows, 0, evaluate.unipen_groups(unipen))
        lines = {ln.split()[0]: ln for ln in out.getvalue().splitlines()}
        self.assertIn("units     1  chars      1  CER 100.00%", lines["kind:digits"])
        self.assertIn("units     1  chars      1  CER   0.00%", lines["kind:characters"])
        self.assertIn("units     3  chars      5  CER  40.00%", lines["all"])


# ---------------------------------------------------------------------------------------------
# decode.py: reading as characters

def _logp(slots):
    """Network output made by hand, as decode.py's fixture makes it."""
    rows = decode._frames(slots)
    out = np.zeros((len(rows), 96))
    for i, (rest, top) in enumerate(rows):
        out[i] = rest
        for k, v in top:
            out[i, k] = v
    return out


class TestReadingAsChars(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import lm as L
        cls.lm = L.LM(os.path.join(HERE, "fixtures", "decode", "lm.bin"))

    def reader(self, **k):
        c = dict(self.lm.decode)
        c.update(k)
        return decode.Reader(self.lm, **c)

    def test_which_units(self):
        rd = self.reader(chars_frames=0, chars_spaced=1)
        self.assertEqual(rd.as_chars(_logp(["C"])), decode.ALONE)
        self.assertEqual(rd.as_chars(_logp(["a", " ", "B", " ", "c"])), decode.APART)
        self.assertEqual(rd.as_chars(_logp(["o", "n"])), 0)
        self.assertEqual(rd.as_chars(_logp(["a", " ", "b", "c"])), 0)
        self.assertEqual(rd.as_chars(_logp(["a", " ", " ", "b"])), 0)               # two spaces
        self.assertEqual(rd.as_chars(np.log(np.tile([1.0] + [1e-9] * 95, (6, 1)))), 0)   # blanks only
        self.assertEqual(self.reader(chars_frames=0, chars_spaced=0).as_chars(_logp(["C"])), 0)
        by_length = self.reader(chars_frames=4, chars_spaced=0)
        self.assertEqual(by_length.as_chars(_logp(["o", "n"])), decode.ALONE)       # 4 frames
        self.assertEqual(by_length.as_chars(_logp(["o", "n", "e"])), 0)             # 6
        self.assertEqual(self.reader(chars_frames=4, chars_spaced=1).as_chars(_logp(["a", " ", "b"])),
                         decode.APART)                                              # 6 frames, apart
        self.assertEqual(decode.Reader(None, chars_frames=99).as_chars(_logp(["C"])), 0)

    def test_lone_capital_not_pulled(self):
        """A capital the network reads a little better than its small letter: the model, whose
        lines hold no capitals, reads the small letter; read as characters, the capital stays."""
        unit = _logp([{"A": 0.5, "a": 0.45}])
        self.assertEqual(self.reader(chars_frames=0, chars_spaced=0).read(unit), "a")
        self.assertEqual(self.reader(chars_frames=0, chars_spaced=1, chars_alpha=0.0).read(unit), "A")

    def test_spaced_letters_not_pulled(self):
        unit = _logp(["t", " ", {"B": 0.5, "b": 0.45}, " ", "a"])
        self.assertEqual(self.reader(chars_frames=0, chars_spaced=0).read(unit), "t b a")
        self.assertEqual(self.reader(chars_frames=0, chars_spaced=1).read(unit), "t B a")

    def test_words_read_as_before(self):
        rd = self.reader()
        unit = _logp(["t", "h", {"e": 0.45, "c": 0.5}, " ", "b", "a", "y"])
        self.assertFalse(rd.as_chars(unit))
        self.assertEqual(rd.read(unit), "the bay")

    def test_chars_beta(self):
        """chars_beta weighs each character of a character alone, chars_spaced_beta each of
        characters apart, as beta does."""
        unit = _logp([{"x": 0.9, ".": 0.05}])
        read0, s0 = self.reader(chars_alpha=0.0, chars_beta=0.0).search(unit, decode.ALONE)
        read1, s1 = self.reader(chars_alpha=0.0, chars_beta=-1.0).search(unit, decode.ALONE)
        self.assertEqual((read0, read1), ("x", "x"))
        self.assertAlmostEqual(s0 - s1, 1.0, places=9)
        apart = _logp(["x", " ", "y"])
        k = dict(chars_alpha=0.0, chars_beta=5.0)
        read2, s2 = self.reader(chars_spaced_beta=0.0, **k).search(apart, decode.APART)
        read3, s3 = self.reader(chars_spaced_beta=-1.0, **k).search(apart, decode.APART)
        self.assertEqual((read2, read3), ("x y", "x y"))
        self.assertAlmostEqual(s2 - s3, 3.0, places=9)
        # At chars_alpha 0 and chars_beta 0 the score is the network's alone: every path of the
        # two frames that gives "x" (x then blank, x held, blank then x), and no word-list penalty.
        self.assertEqual(self.reader(chars_alpha=0.0, chars_beta=0.0).chars_weights[decode.ALONE], (0.0, 0.0, 0.0))
        p, x = np.exp(unit), text.INDEX["x"]
        self.assertAlmostEqual(s0, float(np.log(p[0, x] * p[1, 0] + p[0, x] * p[1, x] + p[0, 0] * p[1, x])), places=6)

    def test_fixture(self):
        """fixtures/decode/expected.json: this code reads every unit as written there."""
        with open(os.path.join(HERE, "fixtures", "decode", "expected.json")) as f:
            d = json.load(f)
        self.assertEqual(d["constants"], self.lm.decode)
        rd = decode.Reader(self.lm, **self.lm.decode)
        for u in d["units"]:
            logp = np.zeros((len(u["frames"]), 96))
            for i, (rest, top) in enumerate(u["frames"]):
                logp[i] = rest
                for k, v in top:
                    logp[i, k] = v
            self.assertEqual(decode.best_path(logp), u["best_path"])
            self.assertEqual(rd.as_chars(logp), u.get("chars", False))
            got, score = rd.search(logp, rd.as_chars(logp))
            self.assertEqual(got, u["beam"])
            self.assertAlmostEqual(score, u["score"], places=3)
            self.assertEqual(rd.read(logp), u["beam"])
            self.assertAlmostEqual(decode.confidence(logp), u["confidence"], places=6)
        self.assertEqual(d["floor"], decode.DRAWING_FLOOR)
        self.assertEqual([u["confidence"] < d["floor"] for u in d["units"]], [False] * 6 + [True, False],
                         "the lone character at a half is under the floor, the rest over it")


# ---------------------------------------------------------------------------------------------
# train.py and export.py: the flags and the sources a package names

class TestConfidence(unittest.TestCase):
    """decode.confidence: how sure the network is of the characters it names; under DRAWING_FLOOR a line is a
    drawing (2026-12-18)."""

    def logp(self, frames):
        """Log-probabilities over 97 outputs (0 the blank), a frame for each (output, its probability), the rest
        shared evenly."""
        out = []
        for v, p in frames:
            row = [math.log((1 - p) / 96)] * 97
            row[v] = math.log(p)
            out.append(row)
        return out

    def test_the_named_frames_alone_count(self):
        sure = self.logp([(0, 0.99), (34, 0.97), (0, 0.99), (35, 0.95), (0, 0.6)])
        self.assertAlmostEqual(decode.confidence(sure), 0.96, places=6)       # the blanks' 0.6 does not count
        self.assertGreaterEqual(decode.confidence(sure), decode.DRAWING_FLOOR)
        unsure = self.logp([(0, 0.99), (17, 0.4), (0, 0.99), (50, 0.5)])
        self.assertAlmostEqual(decode.confidence(unsure), 0.45, places=6)
        self.assertLess(decode.confidence(unsure), decode.DRAWING_FLOOR)
        self.assertEqual(decode.confidence(self.logp([(0, 0.9)] * 5)), 0.0, "nothing named")
        self.assertEqual(decode.confidence([]), 0.0)

    def test_the_tiny_models_units(self):
        """fixtures/tiny/expected.json holds the confidence the runtime's test (hwr.rs) gives its units."""
        import export
        import features
        with open(os.path.join(HERE, "fixtures", "tiny", "expected.json")) as f:
            d = json.load(f)
        cfg, _, tensors, _ = export.read_model(os.path.join(HERE, "fixtures", "tiny", "model.bin"))
        for u in d["units"]:
            logp = export.run(cfg, tensors, features.features([np.array(s) for s in u["strokes"]]))
            self.assertAlmostEqual(decode.confidence(logp), u["confidence"], places=5)


class TestFlags(unittest.TestCase):
    def test_defaults(self):
        import data as D
        import train
        a = train.options().parse_args(["--data", "x", "--run", "y"])
        self.assertEqual(text.parse_shares(a.chars_kinds, text.CHARS_KINDS, "k"), text.CHARS_KINDS)
        self.assertEqual(tuple(float(v) for v in a.chars_gap.split(",")), D.CHARS_GAP)
        self.assertIn("chars", a.aug_sources.split(","))
        self.assertIn("unipen_chars", a.aug_sources.split(","))
        self.assertEqual((a.unipen_chars_cats, a.unipen_chars_even, a.kinds), ("", 0, 1))
        self.assertEqual(a.mix, "fonts=0.7,uji=0.3")
        self.assertEqual(D.parse_mix("fonts=0.5,chars=0.25,unipen_chars=0.25"),
                         {"fonts": 0.5, "chars": 0.25, "unipen_chars": 0.25})

    def test_trained_on(self):
        import tempfile
        import export
        with tempfile.TemporaryDirectory() as d:
            for run, mix, chars_uji, init in (("a", "fonts=0.5,chars=0.2,unipen_chars=0.3", 0.0, None),
                                              ("b", "fonts=1,chars=0.1", 0.3, None),
                                              ("c", "unipen_chars=1", 0.0, "a")):
                os.makedirs(os.path.join(d, "runs", run))
                with open(os.path.join(d, "runs", run, "args.json"), "w") as f:
                    json.dump(dict(mix={}, args=dict(mix=mix, chars_uji=chars_uji, init=init)), f)
            self.assertEqual(export.trained_on(d, "a")[0], ["synthetic ink", "UNIPEN Train-R01/V07"])
            self.assertEqual(export.trained_on(d, "b")[0], ["synthetic ink", "UJI Pen Characters (v2)"])
            self.assertEqual(export.trained_on(d, "c")[0], ["synthetic ink", "UNIPEN Train-R01/V07"])
            # A weight average names its parts' sources, and its parts' starts.
            os.makedirs(os.path.join(d, "runs", "ab"))
            with open(os.path.join(d, "runs", "ab", "args.json"), "w") as f:
                json.dump(dict(mix={}, args=dict(mix="unipen_chars=1", chars_uji=0.0, init="a"),
                               average=[dict(run="c", weight=1, step=1), dict(run="b", weight=1, step=1)]), f)
            self.assertEqual(export.trained_on(d, "ab")[0],
                             ["synthetic ink", "UJI Pen Characters (v2)", "UNIPEN Train-R01/V07"])


class TestAverage(unittest.TestCase):
    def test_average(self):
        import tempfile
        import torch
        import average
        import model as M
        cfg = dict(n_features=4, conv=4, kernel=3, stride=3, hidden=4, layers=1, n_out=96, dropout=0.1)
        with tempfile.TemporaryDirectory() as d:
            states = []
            for i, (run, c) in enumerate((("p", cfg), ("q", dict(cfg, dropout=0.3)), ("r", dict(cfg, hidden=8)))):
                torch.manual_seed(i)
                state = M.Recognizer(**c).state_dict()
                states.append(state)
                os.makedirs(os.path.join(d, "runs", run))
                torch.save(dict(cfg=c, state=state, step=10 * (i + 1), row={"x": 1}, params=1),
                           os.path.join(d, "runs", run, "best.pt"))
                with open(os.path.join(d, "runs", run, "args.json"), "w") as f:
                    json.dump(dict(mix={}, args=dict(mix="fonts=1"), run=run), f)
            self.assertEqual(average.average(d, "pq", [("p", 1.0), ("q", 3.0)]), [10, 20])
            ck = torch.load(os.path.join(d, "runs", "pq", "best.pt"), map_location="cpu")
            for k, v in ck["state"].items():
                self.assertTrue(torch.allclose(v, 0.25 * states[0][k] + 0.75 * states[1][k], atol=1e-6))
            self.assertEqual((ck["cfg"], ck["step"], ck["row"]), (cfg, 20, {}))
            with open(os.path.join(d, "runs", "pq", "args.json")) as f:
                args = json.load(f)
            self.assertEqual((args["run"], [p["run"] for p in args["average"]]), ("p", ["p", "q"]))
            with self.assertRaises(SystemExit):            # the name exists
                average.average(d, "pq", [("p", 1.0), ("q", 1.0)])
            with self.assertRaises(SystemExit):            # another size
                average.average(d, "pr", [("p", 1.0), ("r", 1.0)])
            self.assertEqual(average.parse_part("r3-2a"), ("r3-2a", 1.0))
            self.assertEqual(average.parse_part("r3-2b:0.5"), ("r3-2b", 0.5))

    @unittest.skipUnless(os.path.exists(os.path.join(DATA, "runs", "r3-2ab", "best.pt")), "no run r3-2ab")
    def test_r3_2ab_is_what_average_py_writes(self):
        # The recommended run is average.py's output from its parts, weights and args.json, so
        # export.py follows both parts ("average") to the sources it names.
        import tempfile
        import torch
        import average
        runs = os.path.join(DATA, "runs")
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "runs"))
            for run in ("r3-2a", "r3-2b"):
                os.symlink(os.path.join(runs, run), os.path.join(d, "runs", run))
            average.average(d, "ab", [("r3-2a", 1.0), ("r3-2b", 1.0)])
            with open(os.path.join(d, "runs", "ab", "args.json")) as a, \
                    open(os.path.join(runs, "r3-2ab", "args.json")) as b:
                self.assertEqual(a.read(), b.read())
            got = torch.load(os.path.join(d, "runs", "ab", "best.pt"), map_location="cpu")
        want = torch.load(os.path.join(runs, "r3-2ab", "best.pt"), map_location="cpu")
        self.assertEqual(list(got["state"]), list(want["state"]))
        for k, v in want["state"].items():
            self.assertTrue(torch.equal(got["state"][k], v), k)


class TestDonatedBound(unittest.TestCase):
    def test_the_bound_is_per_character_of_the_longest_line(self):
        import data as D
        import prompts
        self.assertEqual(D.Donated.max_t, D.DONATED_POINTS_PER_CHAR * prompts.MAX_CHARS)
        self.assertEqual(D.Donated.max_t, 2400)

    @unittest.skipUnless(HAS_UNIPEN, "no UNIPEN units built")
    def test_no_training_line_comes_near_the_bound(self):
        # The bound's premise, on training writers only: no UNIPEN training line of text of 15
        # characters or more takes as many points a character (46.2 at the most).
        import data as D
        import features
        import unipen
        rates = [len(features.features(s)) / len(t) for s, t, _, _ in unipen.load(DATA, ("train",), ("text",))
                 if len(t) >= 15]
        self.assertEqual(len(rates), 5514)
        self.assertLess(max(rates), 0.7 * D.DONATED_POINTS_PER_CHAR)


class TestPageFixture(unittest.TestCase):
    def test_the_page_fixture_is_what_the_reader_finds_now(self):
        """fixtures/pages/expected.json (the runtime's test of hwrpage.rs) is made again byte for byte: a change to
        segment, words_in_order or the synthetic pages shows here before the runtime disagrees."""
        import tempfile
        import pagereader
        with tempfile.TemporaryDirectory() as tmp:
            cases = pagereader.fixture(tmp)
            with open(os.path.join(tmp, "expected.json"), "rb") as f:
                made = f.read()
        with open(os.path.join(HERE, "fixtures", "pages", "expected.json"), "rb") as f:
            self.assertEqual(made, f.read())
        lines = {c["name"]: len(c["lines"]) for c in cases}
        self.assertEqual((lines["tight"], lines["tighter"], lines["a word added later"], lines["two columns"]),
                         (16, 18, 8, 16))
        # Long straight strokes are in no line, and split none: each page has the lines it was written with.
        out = {c["name"]: len(c["strokes"]) - sum(map(len, c["lines"])) for c in cases}
        self.assertEqual({n: (lines[n], out[n]) for n in list(lines)[10:]}, {
            "words struck through": (6, 2), "words crossed out": (6, 4), "underlines": (6, 4), "rules only": (0, 10),
            "dashes between rules": (1, 3), "short straight letters": (5, 0), "either side of the rule": (7, 2),
            "a drawing": (124, 0)})


if __name__ == "__main__":
    unittest.main()
