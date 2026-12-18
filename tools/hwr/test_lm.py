"""Tests of lm.py's training text, its book check and the constants a file carries (issue #404).

    cd tools/hwr && python -m unittest test_lm

The models here are built from the few lines below; no data folder is needed.
"""

import contextlib
import io
import os
import tempfile
import unittest
from unittest import mock

import numpy as np

import decode
import lm
import text

RUNNING = ('Mr. Hyde came to the door. "Who is there?" she asked. Nobody said a word, and the rain '
           'went on. J. R. Smith wrote back! It was late. (The lamp was out.) Dr. Lanyon slept.')
FIXTURE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures", "decode")


def cut_before_starts(s, rng, most=8):
    """units_of as it was before `starts` existed."""
    words, out, i = s.split(), [], 0
    while i < len(words):
        n = int(rng.integers(1, most + 1))
        out.append(" ".join(words[i:i + n]))
        i += n
    return out


def unit_starts(units):
    """The word index at which each unit begins."""
    out, i = [], 0
    for u in units:
        out.append(i)
        i += len(u.split())
    return out


def model_of(units, folder, decode_constants=None):
    path = os.path.join(folder, "m.lm")
    lm.write(path, lm.build(units, 3, [1, 1]), ["the", "rain"], "test", decode_constants)
    return lm.LM(path)


class SentenceStarts(unittest.TestCase):
    def test_where_sentences_begin(self):
        words = RUNNING.split()
        got = [words[j] for j in lm.sentence_starts(words)]
        # Not after a title (Mr., Dr.) or an initial (J., R.); after ! and ?; after closing marks.
        self.assertEqual(got, ["Mr.", '"Who', "Nobody", "J.", "It", "(The", "Dr."])
        self.assertEqual(lm.sentence_starts([]), [])


class Cutting(unittest.TestCase):
    text = " ".join([RUNNING] * 300)

    def cut(self, starts, seed=7):
        return lm.units_of(self.text, np.random.default_rng(seed), starts=starts)

    def test_at_0_the_cut_is_the_one_before(self):
        for seed in (1, 7, 11):
            self.assertEqual(self.cut(0.0, seed), cut_before_starts(self.text, np.random.default_rng(seed)))

    def test_every_word_is_kept_in_order(self):
        for starts in (0.0, 0.5, 1.0):
            units = self.cut(starts)
            self.assertEqual(" ".join(units).split(), self.text.split())
            self.assertTrue(all(1 <= len(u.split()) <= 8 for u in units))

    def test_at_1_every_sentence_begins_a_unit(self):
        begins = set(unit_starts(self.cut(1.0)))
        self.assertLessEqual(set(lm.sentence_starts(self.text.split())), begins)

    def test_the_chance_sets_how_many(self):
        sentences = set(lm.sentence_starts(self.text.split()))
        share = [len(sentences & set(unit_starts(self.cut(s)))) / len(sentences) for s in (0.0, 0.5, 1.0)]
        self.assertLess(share[0], share[1])
        self.assertLess(share[1], share[2])
        self.assertEqual(share[2], 1.0)


class FirstCapital(unittest.TestCase):
    def test_a_model_cut_at_sentence_starts_expects_a_capital_first(self):
        running = " ".join([RUNNING] * 300)
        capitals = [text.INDEX[c] for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ"]
        firsts = []
        with tempfile.TemporaryDirectory() as tmp:
            for starts in (0.0, 1.0):
                m = model_of(lm.units_of(running, np.random.default_rng(7), starts=starts), tmp)
                firsts.append(float(np.exp(m.vector(lm.EDGE)[capitals]).sum()))
                at_starts = lm.units_of(running, np.random.default_rng(8), starts=1.0)
                firsts.append(m.bits(at_starts, first=True))
        p0, bits0, p1, bits1 = firsts
        self.assertGreater(p1, p0)
        self.assertLess(bits1, bits0)


class Constants(unittest.TestCase):
    def test_a_file_carries_the_constants_and_a_reader_takes_them(self):
        with tempfile.TemporaryDirectory() as tmp:
            m = model_of(["the rain fell", "the rain"], tmp)
            self.assertEqual(m.decode, {k: float(v) for k, v in lm.DECODE.items()})
            r = decode.reader_for(os.path.join(tmp, "m.lm"))
            self.assertEqual((r.beam, r.prune, r.alpha, r.beta, r.oov),
                             (lm.DECODE["beam"], lm.DECODE["prune"], lm.DECODE["alpha"], lm.DECODE["beta"],
                              lm.DECODE["oov"]))
            self.assertEqual(decode.reader_for(os.path.join(tmp, "m.lm"), alpha=0.1).alpha, 0.1)

    def test_constants_over_the_defaults(self):
        self.assertEqual(lm.constants(""), lm.DECODE)
        got = lm.constants("beta=0.5,oov=5,chars_frames=12")
        self.assertEqual((got["beta"], got["oov"], got["chars_frames"], got["alpha"]),
                         (0.5, 5.0, 12, lm.DECODE["alpha"]))
        self.assertIsInstance(got["chars_frames"], int)
        with self.assertRaises(SystemExit):
            lm.constants("gamma=1")
        with tempfile.TemporaryDirectory() as tmp:
            m = model_of(["the rain fell", "the rain"], tmp, got)
            self.assertEqual(m.decode, {k: float(v) for k, v in got.items()})
            r = decode.reader_for(os.path.join(tmp, "m.lm"))
            self.assertEqual((r.beta, r.oov), (0.5, 5.0))

    def test_the_decode_fixture_keeps_its_own_constants(self):
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
            decode.fixture(tmp)
            for name in ("lm.bin", "expected.json"):
                with open(os.path.join(tmp, name), "rb") as a, open(os.path.join(FIXTURE, name), "rb") as b:
                    self.assertEqual(a.read(), b.read(), name)


class PinnedBooks(unittest.TestCase):
    def test_a_book_that_is_not_pinned_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            os.makedirs(os.path.join(tmp, "text"))
            with open(os.path.join(tmp, "text", "pg11.txt"), "w") as f:
                f.write(RUNNING)
            out = os.path.join(tmp, "m.lm")
            for argv in (["--out", out], ["--lm", out, "--check"]):
                with mock.patch("sys.argv", ["lm.py", "--data", tmp] + argv), \
                        self.assertRaises(SystemExit) as e:
                    lm.main()
                said = str(e.exception.code)
                self.assertIn("pg11.txt is not the pinned book", said)
                self.assertIn("pg35.txt: missing", said)
                self.assertFalse(os.path.exists(out))


@unittest.skipUnless(os.environ.get("HWR_DATA"), "HWR_DATA is not set")
class TheDataModel(unittest.TestCase):
    def test_en_lm_is_what_lm_py_builds_with_the_tuned_constants(self):
        data = os.environ["HWR_DATA"]
        path = os.path.join(data, "lm", "en.lm")
        with tempfile.TemporaryDirectory() as tmp, contextlib.redirect_stdout(io.StringIO()):
            out = os.path.join(tmp, "en.lm")
            with mock.patch("sys.argv", ["lm.py", "--data", data, "--out", out]):
                lm.main()
            with open(out, "rb") as a, open(path, "rb") as b:
                self.assertEqual(a.read(), b.read())
        m = lm.LM(path)
        self.assertEqual(m.decode, {k: float(v) for k, v in lm.DECODE.items()})
        self.assertIn(";starts:%g;" % lm.STARTS, m.head["sources"])


if __name__ == "__main__":
    unittest.main()
