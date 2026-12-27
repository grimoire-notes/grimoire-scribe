"""Tests of the handwriting sheets and what reads them (issue #404): prompts.py's two sets, collect.py,
the donated source (data.py, and train.py's check of it) and the guard that keeps the sheets' lines
out of every language model, word list and training text.

    cd tools/hwr && $PY -m unittest -v test_sheets
    HWR_DATA=DATA $PY -m unittest -v test_sheets       and the checks on the private data
    HWR_DATA=DATA HWR_W01=1 $PY -m unittest -v test_sheets   and collect.py on w01's notebook

No test trains, builds or reads a model (the one that calls train.py's main stubs the network out,
in case its check lets the run through). Without HWR_DATA every test runs on files it makes in a
temporary folder; with it, the books are read, and nothing in DATA is written. w01's notebook and
DATA/real/w01.jsonl, the test writer's ink, are opened only with HWR_W01 set as well: that test
compares collect.py's output with the file byte for byte, and no model reads the ink, but it is
run only when collect.py or the sheets change, never as a routine check.
"""

import difflib
import hashlib
import io
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import numpy as np

import data as D
import decode
import lm
import prompts
import text

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.environ.get("HWR_DATA")

# Set 1 as w01 wrote it. Its rows, as "sheet<TAB>row<TAB>kind<TAB>text" lines, and its PDF, the file
# w01's notebook records (source.ini). Neither may ever change.
SET1_ROWS = "3fa64c3fd0e3cc9fb0cfc2626b534ebde1fa71415266726dff7946b52b5f37a3"
SET1_PDF = "b3a2c1a6ddeaf466c265712d0c1b75e650aafd42e002d2bd98968097b8d9cdb0"
# Set 2, pinned when its PDF went to a device to be written on. collect.py --set 2 refuses a notebook
# whose source.ini names another PDF; when set 2's PDF changes, the one before goes into
# collect.RETIRED, so a notebook made from it is refused with the reason.
SET2_ROWS = "54edb0acfcfc914b448328417ed66849b1e1f6b7755a1f1679e2370f2faf0cf7"
SET2_PDF = "0d93e2ffd3832b7310a54408bb00f52c08ff4e460abfdfacb7eacdbc727d8982"
# Set 3, pinned when its PDF went to the Kindle to be written on (2026-12-18).
SET3_ROWS = "8a2e1b131e9b14b4b0e12d49612df6d6a5cd3a7aabbc4584618c3c011ed92284"
SET3_PDF = "770a7dc9a13bd8aae50be394deb80cf90204defe1e9f4596099f031aa0deaedd"
SET4_ROWS = "4020886fdacc459ece13741d6294868afc9a420743dbed4c8138e4d63f5a942e"
SET4_PDF = "a3f677b6e794c99722277752ba2b469637724a66dbde21b27a888cdf9259c859"


def rows_digest(rows):
    return hashlib.sha256("".join("%d\t%d\t%s\t%s\n" % r for r in rows).encode()).hexdigest()


def words_apart(a, b):
    """Edit distance between two lists of words."""
    prev = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        cur = [i]
        for j, y in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + (x != y)))
        prev = cur
    return prev[-1]


def near(a, b):
    """Why two lines are the same line or nearly, or None. Lines are compared in normal form (case,
    marks and spaces ignored; a line of marks alone as it is, spaces left out): equal; apart by a
    word or two (at most 2 words, and at most a third of the longer line's words); the same words of
    two letters or more in another order (at least 3 each, 60% of them shared); or alike letter
    for letter (difflib's ratio 0.8 or more, spaces left out)."""
    ka, kb = prompts.normal(a) or a.replace(" ", ""), prompts.normal(b) or b.replace(" ", "")
    if ka == kb:
        return "equal in normal form"
    ta, tb = ka.split(), kb.split()
    d = words_apart(ta, tb)
    if d <= 2 and d <= max(len(ta), len(tb)) // 3:
        return "%d word(s) apart" % d
    wa, wb = {w for w in ta if len(w) >= 2}, {w for w in tb if len(w) >= 2}
    if min(len(wa), len(wb)) >= 3 and len(wa & wb) >= 0.6 * len(wa | wb):
        return "the same words"
    r = difflib.SequenceMatcher(None, ka.replace(" ", ""), kb.replace(" ", "")).ratio()
    if r >= 0.8:
        return "alike letter for letter (%.2f)" % r
    return None


# ---------------------------------------------------------------------------------------------
# A notebook as the device keeps it, made here: page files of format version 1 (pages.py reads them)

PAGE_W_PX, PAGE_H_PX = 1920, 2560


def stroke_record(tool, points):
    """One stroke of a page file: a 64-byte record (tool, tip variant 0, the point count at 60) and
    its points (x, y as f32, pressure u16, tilt, t_ms u32)."""
    head = bytearray(64)
    head[0] = tool
    struct.pack_into("<I", head, 60, len(points))
    body = b"".join(struct.pack("<ffHhhI", x, y, 40000, 0, 0, 10 * i) for i, (x, y) in enumerate(points))
    return bytes(head) + body


def row_ink(row, wiggle=1.0):
    """A written line's worth of ink in a row: a wave across the page, by the row's middle."""
    yc = (prompts.TOP + prompts.BAND + (row + 0.5) * prompts.PITCH) / prompts.PAGE_H * PAGE_H_PX
    xs = np.linspace(150.0, 900.0, 160)
    return [(float(x), float(yc + 22.0 * wiggle * np.sin(x / 14.0))) for x in xs]


def write_notebook(folder, set_no, empty=(), erased=(), waves=None):
    """A notebook made from a set's PDF, every row written but the (sheet, row) pairs in `empty`; an
    erase stroke across those in `erased`. A row is one wave across the page (about 200 points), or
    as many as `waves` {(sheet, row): n} gives it. Returns the folder."""
    os.makedirs(folder)
    sheets = len(prompts.rows(set_no)) // prompts.ROWS
    with open(os.path.join(folder, "notebook.ini"), "w") as f:
        f.write("# Grimoire notebook\nname=Handwriting sheets %d\npages=%s\n"
                % (set_no, ",".join(str(i + 1) for i in range(sheets))))
    blob = prompts.pdf_bytes(set_no)
    with open(os.path.join(folder, "source.ini"), "w") as f:
        f.write("kind=paged\nfile=sha256:%s:%d:%s\n" % (hashlib.sha256(blob).hexdigest(), len(blob), "0" * 32))
    for s in range(sheets):
        strokes = [stroke_record(2, row_ink(r, 1.0 + 0.05 * s)) for r in range(prompts.ROWS) if (s, r) not in empty
                   for _ in range((waves or {}).get((s, r), 1))]
        strokes += [stroke_record(3, row_ink(r, 0.3)) for r in range(prompts.ROWS) if (s, r) in erased]
        page = b"QPG1" + struct.pack("<HHII", 1, 0, PAGE_W_PX, PAGE_H_PX) + struct.pack("<I", len(strokes))
        with open(os.path.join(folder, "p%d.qpg" % (s + 1)), "wb") as f:
            f.write(page + b"".join(strokes))
    return folder


def name_pdf(folder, digest, size):
    """Rewrites a notebook's record of the PDF it was made from (source.ini's file line)."""
    with open(os.path.join(folder, "source.ini"), "w") as f:
        f.write("kind=paged\nfile=sha256:%s:%d:%s\n" % (digest, size, "0" * 32))


def read_jsonl(path):
    with open(path) as f:
        return [json.loads(line) for line in f]


def read_bytes(path):
    with open(path, "rb") as f:
        return f.read()


def batch_texts(batch):
    """The texts of a batch Stream gives, in its order."""
    _, _, y, yn = batch
    ids, texts, at = y.tolist(), [], 0
    for k in yn.tolist():
        texts.append(text.decode(ids[at:at + k]))
        at += k
    return texts


def collect(notebook, writer, out, set_no=None):
    args = [sys.executable, os.path.join(HERE, "collect.py"), "--notebook", notebook, "--writer", writer, "--out", out]
    if set_no is not None:
        args += ["--set", str(set_no)]
    return subprocess.run(args, cwd=HERE, capture_output=True, text=True)


# ---------------------------------------------------------------------------------------------

class Sets(unittest.TestCase):
    def test_set1_rows_never_change(self):
        self.assertEqual(rows_digest(prompts.rows(1)), SET1_ROWS)
        self.assertEqual(prompts.rows(), prompts.rows(1))

    def test_set1_pdf_never_changes(self):
        self.assertEqual(hashlib.sha256(prompts.pdf_bytes(1)).hexdigest(), SET1_PDF)
        self.assertEqual(prompts.pdf_bytes(), prompts.pdf_bytes(1))
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "s.pdf")
            self.assertEqual(prompts.pdf(path), 12)
            self.assertEqual(read_bytes(path), prompts.pdf_bytes(1))

    def test_set2_pinned(self):
        self.assertEqual(rows_digest(prompts.rows(2)), SET2_ROWS)
        self.assertEqual(hashlib.sha256(prompts.pdf_bytes(2)).hexdigest(), SET2_PDF)

    def test_set3_pinned(self):
        self.assertEqual(rows_digest(prompts.rows(3)), SET3_ROWS)
        self.assertEqual(hashlib.sha256(prompts.pdf_bytes(3)).hexdigest(), SET3_PDF)

    def test_set3_kinds_and_lines(self):
        # What the owner's notes hold: diary sentences, rows of numbers as notes write them, the
        # capitals set 2 left out, and the marks of notes. It shares no line with sets 1 and 2.
        counts = {kind: len(lines) for kind, lines in prompts.SETS[3]}
        self.assertEqual(counts, {"sentence": 40, "words": 20, "numbers": 40, "chars": 20})
        self.assertTrue(all(line[0].isupper() for line in prompts.SENTENCES_3))
        chars = {c for line in prompts.CHARS_3 for c in line.split() if len(c) == 1}
        self.assertEqual({c for c in "AFJKPXY" if c not in chars}, set())
        for mark in ("*", "->", "[", "]", "TODO", "DONE"):
            self.assertTrue(any(mark in line.split() for line in prompts.CHARS_3), mark)
        self.assertGreaterEqual(sum(any(c.isdigit() for c in line) for line in prompts.NUMBERS_3), 38)
        found = [(a, b, why) for a in prompts.lines([3]) for b in prompts.lines([1, 2]) for why in [near(a, b)] if why]
        self.assertEqual(found, [])
        lines = prompts.lines([3])
        found = [(a, b, why) for i, a in enumerate(lines) for b in lines[i + 1:] for why in [near(a, b)] if why]
        self.assertEqual(found, [])

    def test_set4_pinned(self):
        self.assertEqual(rows_digest(prompts.rows(4)), SET4_ROWS)
        self.assertEqual(hashlib.sha256(prompts.pdf_bytes(4)).hexdigest(), SET4_PDF)

    def test_set4_is_printed_and_shares_no_line(self):
        # The owner's print: its header asks for it, every letter both ways is on its rows of
        # characters, and the pairs print confuses stand side by side. It shares no line with sets
        # 1 to 3, nor two of its lines one another.
        counts = {kind: len(lines) for kind, lines in prompts.SETS[4]}
        self.assertEqual(counts, {"sentence": 40, "words": 30, "numbers": 30, "chars": 20})
        self.assertEqual(prompts.PRINT_SETS, {4})
        for s in range(12):
            self.assertIn("PRINT each line", prompts.header(s, 12, 4))
            self.assertNotIn("PRINT", prompts.header(s, 12, 3))
        chars = {c for line in prompts.CHARS_4 for c in line.split() if len(c) == 1}
        letters = "abcdefghijklmnopqrstuvwxyz"
        self.assertEqual({c for c in letters + letters.upper() + "0123456789" if c not in chars}, set())
        for pair in ("rn m", "cl d", "u v", "n h", "O 0"):
            self.assertTrue(any(pair in line for line in prompts.CHARS_4), pair)
        found = [(a, b, why) for a in prompts.lines([4]) for b in prompts.lines([1, 2, 3]) for why in [near(a, b)] if why]
        self.assertEqual(found, [])
        lines = prompts.lines([4])
        found = [(a, b, why) for i, a in enumerate(lines) for b in lines[i + 1:] for why in [near(a, b)] if why]
        self.assertEqual(found, [])

    def test_set3_prints_its_characters_in_courier(self):
        blob = prompts.pdf_bytes(3)
        self.assertEqual(blob.count(b"/BaseFont /Courier "), 1)
        self.assertEqual(blob.count(b"/F2 10 Tf"), len(prompts.CHARS_3))
        for s in range(12):
            self.assertIn(("(Handwriting sheet %d of 12, set 3. " % (s + 1)).encode(), blob)

    def test_retired_pdfs_are_made_no_longer(self):
        # collect.py refuses a notebook made from a retired PDF whatever --set says, so none may be a
        # PDF prompts.py makes now. Set 2's first build (3 sheets of each kind) is one.
        import collect as C
        made = {hashlib.sha256(prompts.pdf_bytes(s)).hexdigest() for s in prompts.SETS}
        self.assertEqual(made, {SET1_PDF, SET2_PDF, SET3_PDF, SET4_PDF})
        self.assertEqual(set(C.RETIRED) & made, set())
        self.assertTrue(all(re.fullmatch("[0-9a-f]{64}", d) for d in C.RETIRED), list(C.RETIRED))
        self.assertIn("f8d39db3d329f236b12cc48822bc803e37d454a129a180f7044e43760f75a94c", C.RETIRED)

    def test_the_page_and_rows_are_the_first_sheets(self):
        # A change here would move the rows under the ink of the notebooks already written.
        self.assertEqual((prompts.ROWS, prompts.PAGE_W, prompts.PAGE_H, prompts.TOP, prompts.BOTTOM, prompts.RULE,
                          prompts.BAND, prompts.MAX_CHARS), (10, 446.4, 595.2, 30.0, 12.0, 46.0, 10.0, 32))
        self.assertAlmostEqual(prompts.PITCH, 55.32)
        for r in range(prompts.ROWS):
            for f in (0.01, 0.5, 0.99):
                y = prompts.TOP + prompts.BAND + (r + f) * prompts.PITCH
                self.assertEqual(prompts.row_at(y / prompts.PAGE_H), r)
        self.assertIsNone(prompts.row_at((prompts.TOP + prompts.BAND - 1) / prompts.PAGE_H))

    def test_every_set_has_12_sheets_of_whole_kinds(self):
        for s in prompts.SETS:
            rows = prompts.rows(s)
            self.assertEqual(len(rows), 120)
            self.assertEqual([(sh, r) for sh, r, _, _ in rows], [(i // 10, i % 10) for i in range(120)])
            kinds = [k for k, _ in prompts.SETS[s]]
            self.assertEqual(kinds, ["sentence", "words", "numbers", "chars"])
            for kind, lines in prompts.SETS[s]:
                self.assertEqual(len(lines) % prompts.ROWS, 0)
                for line in lines:
                    self.assertLessEqual(len(line), prompts.MAX_CHARS, line)
                    self.assertTrue(all(32 <= ord(c) < 127 for c in line), line)
                    self.assertEqual(line, " ".join(line.split()), line)

    def test_set2_kinds(self):
        counts = {kind: len(lines) for kind, lines in prompts.SETS[2]}
        self.assertEqual(counts, {"sentence": 40, "words": 30, "numbers": 30, "chars": 20})

    def test_joined_writing_in_each_set(self):
        # README.md, "Real handwriting": set 2's sentence and word rows, the joined writing, hold
        # fewer characters and gaps between words than set 1's, a larger share of gaps, and more of
        # the letters read worst (e, l, t, i, c). (characters, gaps, e l t i c), all rows and then
        # outside the held-out slice.
        def joined(s, train=False):
            got = [t for sh, r, kind, t in prompts.rows(s)
                   if kind in ("sentence", "words") and not (train and D.held_out(sh, r))]
            return (sum(map(len, got)), sum(t.count(" ") for t in got),
                    tuple(sum(t.count(c) for t in got) for c in "eltic"))
        self.assertEqual(joined(1), (2266, 329, (234, 72, 133, 96, 43)))
        self.assertEqual(joined(1, True), (1915, 278, (195, 62, 114, 82, 37)))
        self.assertEqual(joined(2), (1912, 288, (280, 160, 206, 134, 100)))
        self.assertEqual(joined(2, True), (1623, 245, (230, 139, 171, 113, 91)))
        # The fourth sheet's sentences are of short words: 6 or 7 gaps a line.
        self.assertEqual([t.count(" ") for t in prompts.SENTENCES_2[30:]], [7, 7, 7, 7, 6, 6, 6, 6, 6, 6])

    def test_headers_name_the_set(self):
        self.assertEqual(prompts.header(0, 12, 1), "Handwriting sheet 1 of 12. Write each line once, on the rule "
                         "under it, at your usual size and speed.")
        self.assertEqual(prompts.header(2, 12, 2), "Handwriting sheet 3 of 12, set 2. Write each line once, on the "
                         "rule under it, at your usual size and speed.")
        blob = prompts.pdf_bytes(2)
        for s in range(12):
            self.assertIn(("(Handwriting sheet %d of 12, set 2. " % (s + 1)).encode(), blob)
        self.assertEqual(blob.count(b"/Type /Page "), 12)
        self.assertIn(b"/Count 12 ", blob)
        self.assertEqual(blob.count(b"/MediaBox [0 0 446.4 595.2]"), 12)

    def test_set2_prints_its_characters_in_courier(self):
        # In Helvetica l and I are one glyph; set 1 stays as it was written.
        self.assertNotIn(b"Courier", prompts.pdf_bytes(1))
        blob = prompts.pdf_bytes(2)
        self.assertEqual(blob.count(b"/BaseFont /Courier "), 1)
        for _, _, kind, line in prompts.rows(2):
            font = b"/F2 10 Tf" if kind == "chars" else b"/F1 9 Tf"
            self.assertRegex(blob, re.escape(font) + rb" 20 [0-9.]+ Td \(" + re.escape(prompts._esc(line).encode()) + rb"\) Tj")
        self.assertEqual(blob.count(b"/F2 10 Tf"), len(prompts.CHARS_2))

    def test_set2_shares_no_line_with_set1(self):
        found = [(a, b, why) for a in prompts.lines([2]) for b in prompts.lines([1]) for why in [near(a, b)] if why]
        self.assertEqual(found, [])

    def test_set2_lines_are_not_near_each_other(self):
        lines = prompts.lines([2])
        found = [(a, b, why) for i, a in enumerate(lines) for b in lines[i + 1:] for why in [near(a, b)] if why]
        self.assertEqual(found, [])

    def test_near_finds_what_it_should(self):
        self.assertTrue(near("Call the bank before noon.", "call the bank, before noon"))
        self.assertTrue(near("Call the bank before noon.", "Call the shop before noon."))
        self.assertTrue(near("from form farm firm", "firm farm form from"))
        self.assertTrue(near("Fix the squeaky hinge on door 2.", "Fix the squeaky hinges on door 2."))
        self.assertIsNone(near("Let the kettle cool a little.", "Call the bank before noon."))

    def test_set2_aims(self):
        # The rows of characters set the confusable shapes apart; b, d, g, k, p, x and the capitals
        # A, F, J, K, P, X and Y are not written alone in set 2.
        chars = [c for line in prompts.CHARS_2 for c in line.split() if len(c) == 1 and c.isalnum()]
        for c in "eicltI1aounmhrv0O5S2Z":
            self.assertGreaterEqual(chars.count(c), 3, c)
        for c in "0123456789":
            self.assertGreaterEqual(chars.count(c), 2, c)
        self.assertEqual("".join(c for c in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ" if c not in chars),
                         "bdgkpxAFJKPXY")
        # The counts above are over all 20 rows. In the 16 outside the held-out slice, the rows a
        # model trains on, v is written alone twice, the digits 3 and 4 once each (one of the two rows
        # of digits alone is held out) and y not at all (its one row is held out). README.md says so.
        train = [c for sh, r, kind, line in prompts.rows(2) if kind == "chars" and not D.held_out(sh, r)
                 for c in line.split() if len(c) == 1 and c.isalnum()]
        self.assertEqual(sum(kind == "chars" and not D.held_out(sh, r) for sh, r, kind, _ in prompts.rows(2)), 16)
        self.assertEqual({c: train.count(c) for c in "0123456789"},
                         {"0": 5, "1": 7, "2": 4, "3": 1, "4": 1, "5": 5, "6": 2, "7": 2, "8": 2, "9": 2})
        self.assertEqual({c: train.count(c) for c in "eicltI1aounmhrv0O5S2Z" if train.count(c) < 3}, {"v": 2})
        self.assertEqual((chars.count("y"), train.count("y")), (1, 0))
        for pair in ("e i", "l t", "0 O", "5 S", "2 Z", "1 l"):
            self.assertTrue(any(pair in line for line in prompts.CHARS_2), pair)
        digits = sum(any(c.isdigit() for c in line) for line in prompts.NUMBERS_2)
        self.assertGreaterEqual(digits, 26)
        self.assertTrue(all(line[0].isupper() for line in prompts.SENTENCES_2))


class HeldOut(unittest.TestCase):
    def test_every_sixth_row(self):
        held = [(sh, r) for sh, r, _, _ in prompts.rows(2) if D.held_out(sh, r)]
        self.assertEqual(held, [(i // 10, i % 10) for i in range(5, 120, 6)])

    def test_set2_held_out_by_kind_on_odd_rows(self):
        # 40, 30, 30 and 20 rows of the four kinds: 6 sentences, 5 rows of words, 5 of numbers and
        # 4 of characters, each on an odd-numbered row of its page.
        by = {}
        for sh, r, kind, _ in prompts.rows(2):
            if D.held_out(sh, r):
                by.setdefault(kind, []).append(r)
        self.assertEqual({k: sorted(v) for k, v in by.items()},
                         {"sentence": [1, 3, 5, 5, 7, 9], "words": [1, 3, 5, 7, 9], "numbers": [1, 3, 5, 7, 9],
                          "chars": [1, 3, 7, 9]})


class Guard(unittest.TestCase):
    def test_every_set2_line_is_looked_for(self):
        guarded = set(prompts.guarded())
        for line in prompts.lines([2]):
            self.assertIn(prompts.normal(line), guarded, line)

    def test_every_set3_line_of_three_words_is_looked_for(self):
        guarded = set(prompts.guarded())
        for line in prompts.lines([3]):
            if len(prompts.normal(line).split()) >= 3:
                self.assertIn(prompts.normal(line), guarded, line)

    def test_cut_lines(self):
        a, b = prompts.SENTENCES_2[0], prompts.SENTENCES[0]
        s = "It was late. %s Then rain fell; %s, and so on." % (a.upper(), b.replace(" ", "  "))
        got, found = prompts.cut_lines(s)
        self.assertEqual(sorted(found), sorted([prompts.normal(a), prompts.normal(b)]))
        self.assertEqual(got, "It was late. Then rain fell; and so on.")
        plain = "Nothing here is a line of the sheets."
        self.assertIs(prompts.cut_lines(plain)[0], plain)
        self.assertEqual(prompts.find_lines("recall the kettle cool a littler"), [])

    def test_drop_units(self):
        units = ["a unit", "so %s it said" % prompts.WORDS_2[3], prompts.NUMBERS_2[0], "an other unit"]
        self.assertEqual(prompts.drop_units(units), (["a unit", "an other unit"], 2))
        self.assertEqual(prompts.drop_units(units[:1]), (units[:1], 0))

    def test_no_line_in_the_decode_fixture(self):
        for line in decode.FIXTURE_LINES:
            self.assertEqual(prompts.find_lines(line), [], line)

    def fake_data(self, tmp):
        """DATA/text with two books, the first holding a line of set 2 and one of set 1, 40 times each
        between bits of other text. 'kettle' and 'okafor' are in the books only inside those lines."""
        folder = os.path.join(tmp, "text")
        os.makedirs(folder)
        bits = ["we went home", "the cat sat by the door", "and then", "it was late, so"]
        with open(os.path.join(folder, "a.txt"), "w") as f:
            for i in range(40):
                f.write("%s %s %s %s\n" % (bits[i % 4], prompts.SENTENCES_2[0], bits[(i + 1) % 4], prompts.SENTENCES[12]))
        with open(os.path.join(folder, "b.txt"), "w") as f:
            f.write(" ".join(bits * 50) + "\n")
        return tmp

    def leaks(self, data):
        """Where a set-2 or set-1 line, or a word only those lines bring, is found: the language
        model's units, the books' corpus (the training text and the exported word list) and units
        of text.py's sampler."""
        out = []
        _, units = lm.lm_units(data, generated=3000)
        joined = " " + prompts.normal(" \n ".join(units)) + " "
        line2, line1 = prompts.normal(prompts.SENTENCES_2[0]), prompts.normal(prompts.SENTENCES[12])
        out += ["lm units: %s" % n for n in (line2, line1) if " %s " % n in joined]
        out += ["lm unit word: kettle" for u in units if "kettle" in u.lower()][:1]
        corpus = text.corpus_from(os.path.join(data, "text"))
        flat = " " + prompts.normal(" ".join(corpus.tokens)) + " "
        out += ["corpus: %s" % n for n in (line2, line1) if " %s " % n in flat]
        out += ["word list: %s" % w for w in ("kettle", "okafor") if w in corpus.words]
        rng = np.random.default_rng(5)
        out += ["sampler: %s" % t for t in (text.sample(corpus, rng) for _ in range(20000)) if prompts.find_lines(t)][:1]
        return out

    def test_a_set2_line_never_reaches_a_language_model_or_word_list(self):
        with tempfile.TemporaryDirectory() as tmp:
            data = self.fake_data(tmp)
            with mock.patch("sys.stderr"):
                self.assertEqual(self.leaks(data), [])

    def test_without_the_guard_it_would(self):
        # The same check with the guard turned off finds the lines: the test above can fail.
        with tempfile.TemporaryDirectory() as tmp:
            data = self.fake_data(tmp)
            with mock.patch.object(prompts, "cut_lines", lambda s: (s, [])), \
                    mock.patch.object(prompts, "drop_units", lambda u: (u, 0)):
                got = self.leaks(data)
        for what in ("lm units", "corpus", "word list: kettle", "word list: okafor", "sampler"):
            self.assertTrue(any(g.startswith(what) for g in got), (what, got))


class Donated(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.data = self.tmp.name
        os.makedirs(os.path.join(self.data, "real"))

    def collected(self, writer="w02", set_no=2, **kw):
        nb = write_notebook(os.path.join(self.data, "nb-%s-%d" % (writer, set_no)), set_no, **kw)
        out = os.path.join(self.data, "real", writer + ".jsonl")
        got = collect(nb, writer, out, set_no)
        self.assertEqual(got.returncode, 0, got.stderr)
        return out

    def test_collect_set2(self):
        path = self.collected(empty={(0, 2)}, erased={(1, 1)})
        rows = read_jsonl(path)
        self.assertEqual([(u["sheet"], u["row"], u["kind"], u["text"]) for u in rows], prompts.rows(2))
        self.assertTrue(all(u["set"] == 2 and list(u)[:2] == ["writer", "set"] for u in rows))
        self.assertEqual(rows[2]["flags"], ["empty"])
        self.assertEqual(rows[11]["flags"], ["erased"])

    def test_collect_refuses_another_sets_notebook(self):
        nb = write_notebook(os.path.join(self.data, "nb"), 2)
        got = collect(nb, "w02", os.path.join(self.data, "x.jsonl"))         # --set 1, the default
        self.assertNotEqual(got.returncode, 0)
        self.assertIn("give --set 2", got.stderr)
        self.assertFalse(os.path.exists(os.path.join(self.data, "x.jsonl")))

    def test_collect_refuses_a_retired_pdfs_notebook(self):
        # Set 2 as first built, 3 sheets of each kind: its sheets 4 to 12 printed other lines than
        # set 2's rows now (87 of 120 rows), so its rows would be labeled with lines it never showed.
        nb = write_notebook(os.path.join(self.data, "nb"), 2)
        name_pdf(nb, "f8d39db3d329f236b12cc48822bc803e37d454a129a180f7044e43760f75a94c", 18084)
        for set_no in (2, 1, None):
            out = os.path.join(self.data, "real", "x.jsonl")
            got = collect(nb, "w02", out, set_no)
            self.assertNotEqual(got.returncode, 0, set_no)
            self.assertIn("retired PDF of the sheets: set 2 as first built", got.stderr)
            self.assertFalse(os.path.exists(out))
        # A file a collection wrote before stays as it was.
        path = self.collected()
        before = read_bytes(path)
        got = collect(nb, "w02", path, 2)
        self.assertNotEqual(got.returncode, 0)
        self.assertEqual(read_bytes(path), before)

    def test_collect_refuses_a_pdf_prompts_does_not_make(self):
        nb = write_notebook(os.path.join(self.data, "nb"), 2)
        other = hashlib.sha256(b"a PDF of other lines").hexdigest()
        name_pdf(nb, other, 18147)
        for set_no in (2, 1, None):
            out = os.path.join(self.data, "real", "x.jsonl")
            got = collect(nb, "w02", out, set_no)
            self.assertNotEqual(got.returncode, 0, set_no)
            self.assertIn("does not make (sha256 %s; set %d's is " % (other, set_no or 1), got.stderr)
            self.assertFalse(os.path.exists(out))

    def test_collect_warns_about_a_notebook_with_no_record_of_its_pdf(self):
        nb = write_notebook(os.path.join(self.data, "nb"), 2)
        os.remove(os.path.join(nb, "source.ini"))
        out = os.path.join(self.data, "real", "w02.jsonl")
        got = collect(nb, "w02", out, 2)
        self.assertEqual(got.returncode, 0, got.stderr)
        self.assertIn("no record of the PDF it was made from", got.stderr)
        self.assertEqual([(u["sheet"], u["row"], u["kind"], u["text"]) for u in read_jsonl(out)], prompts.rows(2))

    def test_split(self):
        self.collected(empty={(0, 2)}, erased={(4, 7)})
        train = D.donated_units(self.data, "w02", "train")
        val = D.donated_units(self.data, "w02", "val")
        self.assertEqual(len(train), 100 - 1)                     # (0, 2) is empty
        self.assertEqual(len(val), 20 - 1)                        # (4, 7), the 48th row, is held out and erased
        held = {t for sh, r, _, t in prompts.rows(2) if D.held_out(sh, r)}
        self.assertTrue(all(t in held for _, t, _ in val))
        self.assertFalse(any(t in held for _, t, _ in train))
        self.assertEqual(sorted({kind for _, _, kind in val}), ["chars", "numbers", "sentence", "words"])
        same = lambda a, b: len(a) == len(b) and all(
            u[1:] == v[1:] and len(u[0]) == len(v[0]) and all(np.array_equal(s, t) for s, t in zip(u[0], v[0]))
            for u, v in zip(a, b))
        self.assertTrue(same(D.donated_validation(self.data, ("w02",)), [u[:2] for u in val]))
        self.assertTrue(same(D.donated_units(self.data, "w02", "val"), val))     # the same every time

    def test_a_row_written_otherwise_keeps_the_sheets_line_beside_it(self):
        # "asked" is held to prompts.py, "text" is what is trained on; without "asked" the row is refused.
        path = self.collected()
        rows = read_jsonl(path)
        asked, wrote = rows[0]["text"], "something else"
        def put(**more):
            with open(path, "w") as f:
                for u in [dict(rows[0], text=wrote, **more)] + rows[1:]:
                    f.write(json.dumps(u) + "\n")
        put(asked=asked)
        texts = [t for part in ("train", "val", "test") for _, t, _ in D.donated_units(self.data, "w02", part)]
        self.assertIn(wrote, texts)
        self.assertNotIn(asked, texts)
        for more in ({}, {"asked": "a line of no sheet"}):
            put(**more)
            with self.assertRaises(SystemExit) as e:
                D.donated_units(self.data, "w02", "train")
            self.assertIn("not that row of set 2's sheets", str(e.exception))

    def test_a_test_writer_is_refused(self):
        # None is named since 2026-12-18 (w01 trains from round 7); the guard stays for one that is.
        self.assertEqual(D.TEST_WRITERS, ())
        self.collected()
        saved = D.TEST_WRITERS
        D.TEST_WRITERS = ("w02",)
        try:
            for call in (lambda: D.donated_units(self.data, "w02", "train"),
                         lambda: D.donated_units(self.data, "w02", "test"),
                         lambda: D.Donated(self.data, ("w02",)),
                         lambda: D.source("donated", self.data, donated=("w02",))):
                with self.assertRaises(SystemExit) as e:
                    call()
                self.assertIn("w02", str(e.exception))
        finally:
            D.TEST_WRITERS = saved

    def test_rows_under_another_name_are_refused(self):
        path = self.collected()
        rows = read_jsonl(path)
        with open(path, "w") as f:
            for u in rows:
                f.write(json.dumps(dict(u, writer="w09")) + "\n")
        with self.assertRaises(SystemExit):
            D.Donated(self.data, ("w02",))

    def test_set1_rows_train_and_have_no_test_slice(self):
        # Set 1 was the test's text until round 7; its rows now train, its held-out slice validates.
        nb = write_notebook(os.path.join(self.data, "nb1"), 1)
        got = collect(nb, "w01", os.path.join(self.data, "real", "w01.jsonl"), 1)
        self.assertEqual(got.returncode, 0, got.stderr)
        train = D.donated_units(self.data, "w01", "train")
        val = D.donated_units(self.data, "w01", "val")
        self.assertEqual(len(train) + len(val), len(prompts.rows(1)))
        self.assertEqual(len(val), len(prompts.rows(1)) // D.HELD_OUT)
        self.assertEqual(D.donated_units(self.data, "w01", "test"), [])

    def test_set3_test_slice_is_never_trained_or_validated_on(self):
        path = self.collected("w03", 3)
        rows = prompts.rows(3)
        test = D.donated_units(self.data, "w03", "test")
        train = D.donated_units(self.data, "w03", "train")
        val = D.donated_units(self.data, "w03", "val")
        self.assertEqual(len(test) + len(train) + len(val), len(rows))
        want = [(sh, r) for sh, r, _, _ in rows if (sh * prompts.ROWS + r) % 3 == 1]
        self.assertEqual(len(test), len(want))
        self.assertEqual(len(test), 40)
        self.assertEqual(len(val), 20)
        self.assertFalse(any(D.held_out(sh, r) for sh, r in want))
        # every kind is in the test, about as the set holds it
        self.assertEqual(sorted({kind for _, _, kind in test}), ["chars", "numbers", "sentence", "words"])
        texts = {t for _, t, _ in test}
        self.assertFalse(any(t in texts for _, t, _ in train + val))
        trained = D.Donated(self.data, ("w03",))
        self.assertFalse(any(t in texts for _, t in trained.units))
        self.assertFalse(any(t in texts for _, t in D.donated_validation(self.data, ("w03",))))
        import evaluate
        self.assertEqual(sorted(t for _, _, t in evaluate.ink_set(path, "test")), sorted(texts))
        self.assertEqual(len(evaluate.ink_set(path)), len(rows))

    def test_notes_rows_are_the_readers_lines_with_their_labels(self):
        import notes, pages, pagereader as PR
        nb = write_notebook(os.path.join(self.data, "notes", "20261201-000000-aaaa"), 2)
        _, _, ink = PR.ink_of(pages.notebook_pages(nb)[0])
        found = PR.segment(ink)
        self.assertGreater(len(found), 3)
        labels = ["line %d, as written" % r for r in range(len(found))]
        labels[1] = None                                           # left out
        page = {"id": "t1", "notebook": "20261201-000000-aaaa", "page": 1, "labels": labels, "unsure": [2]}
        rows = notes.rows([page], "x1", [self.data])
        kept = [r for r in range(len(found)) if r not in (1, 2)]
        self.assertEqual([u["row"] for u in rows], kept)
        self.assertEqual([u["text"] for u in rows], [labels[r] for r in kept])
        self.assertTrue(all(u["set"] == "notes" and u["writer"] == "x1" and u["sheet"] == 0 for u in rows))
        self.assertEqual([len(u["strokes"]) for u in rows], [len(found[r]) for r in kept])
        os.makedirs(os.path.join(self.data, "real"), exist_ok=True)
        with open(os.path.join(self.data, "real", "x1.jsonl"), "w") as f:
            f.write("".join(json.dumps(u) + "\n" for u in rows))
        train, val = D.donated_units(self.data, "x1", "train"), D.donated_units(self.data, "x1", "val")
        self.assertEqual(sorted(t for _, t, _ in train + val), sorted(labels[r] for r in kept))   # no sheet to hold them to
        self.assertEqual([t for _, t, _ in val], [labels[r] for r in kept if D.held_out(0, r)])
        with self.assertRaises(SystemExit) as e:                   # the reader finds another count of lines
            notes.rows([dict(page, labels=labels[:-1])], "x1", [self.data])
        self.assertIn("labels for the %d lines" % len(found), str(e.exception))
        with self.assertRaises(SystemExit) as e:                   # a page of the test
            notes.rows([page], "x1", [self.data], test={("20261201-000000-aaaa", 1)})
        self.assertIn("a page of the test", str(e.exception))
        with self.assertRaises(SystemExit):
            notes.rows([dict(page, notebook="20261201-000000-bbbb")], "x1", [self.data])
        # labels made against the finder as it is (2) read alike here (no long straight stroke); an unknown one is refused
        self.assertEqual(notes.rows([dict(page, finder=2)], "x1", [self.data]), rows)
        with self.assertRaises(SystemExit) as e:
            notes.rows([dict(page, finder=9)], "x1", [self.data])
        self.assertIn("no line finder 9", str(e.exception))

    def test_rows_that_are_not_their_sets_rows_are_refused(self):
        path = self.collected()
        rows = read_jsonl(path)
        rows[7]["text"] = prompts.rows(2)[8][3]
        with open(path, "w") as f:
            f.write("".join(json.dumps(u) + "\n" for u in rows))
        with self.assertRaises(SystemExit):
            D.donated_units(self.data, "w02", "train")

    def test_the_source_trains_on_training_rows_only(self):
        self.collected()
        held = {t for sh, r, _, t in prompts.rows(2) if D.held_out(sh, r)}
        src = D.source("donated", self.data)                              # w02 by default
        rng = np.random.default_rng(1)
        seen = set()
        for _ in range(400):
            got = src.sample(rng, text.MAX_CHARS)
            self.assertIsNotNone(got)
            seen.add(got[1])
        self.assertFalse(seen & held)
        self.assertGreater(len(seen), 80)
        stream = D.Stream(self.data, 8, 1, {"donated": 1.0}, pool=1)
        texts = batch_texts(next(iter(stream)))
        self.assertEqual(len(texts), 8)
        self.assertTrue(all(t in {t for _, _, _, t in prompts.rows(2)} and t not in held for t in texts), texts)

    def test_limit_at(self):
        self.assertEqual([D.limit_at(s, 1000) for s in (0, 500, 999, 1000, 5000)], [6, 27, 47, 48, 48])
        self.assertEqual(D.limit_at(0, 0), text.MAX_CHARS)

    def test_warm_with_donated_alone_is_refused_not_waited_on(self):
        # A row cannot be cut, and none of set 2 is as short as the 6 characters --warm starts at:
        # the stream would ask the source for a unit forever.
        self.collected()
        self.assertEqual(D.Donated(self.data).shortest,
                         min(len(t) for sh, r, _, t in prompts.rows(2) if not D.held_out(sh, r)))
        asked = []
        sample = D.Donated.sample

        def counted(src, rng, limit):
            asked.append(limit)
            if len(asked) > 10000:
                raise AssertionError("still asking for a unit of %d characters" % limit)
            return sample(src, rng, limit)

        with mock.patch.object(D.Donated, "sample", counted):
            with self.assertRaises(ValueError) as e:
                next(iter(D.Stream(self.data, 8, 1, {"donated": 1.0}, pool=1, warm=1000)))
            self.assertIn("none shorter than 15", str(e.exception))
            self.assertEqual(asked, [])
            # Where the limit has passed the shortest row (a resumed run), the stream runs, in the limit.
            texts = batch_texts(next(iter(D.Stream(self.data, 8, 1, {"donated": 1.0}, pool=1, warm=1000,
                                                   start=500))))
        self.assertEqual(len(texts), 8)
        self.assertTrue(all(len(t) <= D.limit_at(500, 1000) for t in texts), texts)

    def test_train_refuses_warm_with_donated_alone(self):
        # Before anything is made: no run folder, no network (the stub stops main if it gets that far).
        import train
        self.collected()
        argv = ["train.py", "--data", self.data, "--run", "r", "--device", "cpu", "--mix", "donated=1", "--warm", "100"]
        with mock.patch.object(sys, "argv", argv), \
                mock.patch.object(train.M, "Recognizer", side_effect=AssertionError("got as far as the network")):
            with self.assertRaises(SystemExit) as e:
                train.main()
        self.assertIn("--warm starts at units of 6 characters", str(e.exception))
        self.assertIn("the shortest is 15", str(e.exception))
        self.assertFalse(os.path.exists(os.path.join(self.data, "runs")))
        # Without --warm, with a source that writes text of any length, or resumed, the check passes.
        for args in (["--mix", "donated=1"], ["--mix", "donated=1,fonts=1", "--warm", "100"],
                     ["--mix", "donated=1", "--warm", "100", "--resume"]):
            a = train.options().parse_args(["--data", self.data, "--run", "r"] + args)
            with mock.patch("sys.stdout", new_callable=io.StringIO) as out:
                src = train.check_donated(a, D.parse_mix(a.mix))
            self.assertEqual(len(src.units), 100)
            self.assertRegex(out.getvalue(), r"^donated: 100 rows of w02 to train on, \d+ to \d+ points\n$")

    def test_a_row_of_more_points_than_max_t_is_trained_on(self):
        # A sheet's line is at most 32 characters, which a joined hand can write in more points than
        # MAX_T. Such a row is trained on; only a row over the source's own bound is left out.
        written = {(0, 0), (0, 1), (0, 2)}
        self.collected(empty={(s, r) for s in range(12) for r in range(10)} - written, waves={(0, 1): 6, (0, 2): 12})
        rows = prompts.rows(2)
        src = D.Donated(self.data)
        points = dict(zip([t for _, t in src.units], src.points))
        self.assertEqual(sorted(points), sorted([rows[0][3], rows[1][3]]))
        self.assertLess(points[rows[0][3]], D.MAX_T)
        self.assertGreater(points[rows[1][3]], D.MAX_T)
        self.assertLessEqual(points[rows[1][3]], D.Donated.max_t)
        self.assertEqual(src.too_long, 1)                           # (0, 2): 12 waves
        texts = batch_texts(next(iter(D.Stream(self.data, 32, 1, {"donated": 1.0}, pool=1))))
        self.assertEqual(sorted(set(texts)), sorted([rows[0][3], rows[1][3]]))
        # A row over the bound alone is no row to train on.
        self.collected("w03", empty={(s, r) for s in range(12) for r in range(10)} - {(0, 2)}, waves={(0, 2): 12})
        with self.assertRaises(SystemExit) as e:
            D.Donated(self.data, ("w03",))
        self.assertIn("(w03): 1 over 2400 points", str(e.exception))


def word(x0, y, h=20.0, w=60.0):
    """A written word: a wave h tall and w wide, its middle at height y."""
    xs = np.linspace(x0, x0 + w, 40)
    return np.stack([xs, y + 0.5 * h * np.sin(xs / 3.0)], axis=1)


def straight(x0, y0, x1, y1, n=12):
    return np.stack([np.linspace(x0, x1, n), np.linspace(y0, y1, n)], axis=1)


class LineFinder(unittest.TestCase):
    """pagereader.segment's rule (2026-12-18): a long straight stroke (a strike, an X, a rule, an underline) is not
    writing, and segscore.score, which measured it."""

    def page(self):
        # one written line of six words (a letter is 20 tall), written left to right, then struck and underlined
        strokes = [word(100 + 80 * k, 300) for k in range(6)]
        strokes += [straight(180, 300, 240, 300)]                       # a strike through the second word: 3 H
        strokes += [straight(260, 285, 320, 315), straight(260, 315, 320, 285)]   # an X over the third
        strokes += [straight(90, 325, 590, 325)]                        # an underline: 25 H
        strokes += [straight(350, 292, 350, 308)]                       # a short straight stroke (an l): writing
        return strokes

    def test_a_long_straight_stroke_is_not_writing(self):
        import pagereader as PR
        strokes = self.page()
        self.assertGreater(PR.straightness(strokes[6]), 0.99)
        self.assertLess(PR.straightness(strokes[0]), 0.9)
        lines = PR.segment(strokes)
        self.assertEqual(len(lines), 1)
        self.assertEqual(sorted(lines[0]), [0, 1, 2, 3, 4, 5, 10], "the words and the short stroke, no rule")
        old = PR.segment(strokes, rule=0)     # the finder before: the underline a line, the l written after it another
        self.assertEqual(sorted(sorted(L) for L in old), [[0, 1, 2, 3, 4, 5, 6, 7, 8], [9], [10]])
        self.assertEqual(PR.segment([straight(0, 0, 500, 0), straight(0, 50, 500, 60)]), [], "nothing but rules")

    def test_segscore_counts_exact_split_merged_lost_and_textless(self):
        import segscore
        ink = [word(100 + 80 * k, 300) for k in range(4)] + [word(100 + 80 * k, 400) for k in range(4)]
        ink += [word(900, 900, h=60.0, w=200.0)]                       # a drawing, in no box
        boxes = [[90, 280, 420, 320], [90, 380, 420, 420]]
        r = segscore.score(ink, boxes, [[0, 1, 2, 3], [4, 5, 6, 7], [8]])
        self.assertEqual({k: r[k] for k in ("exact", "split", "frags", "merged", "lost", "textless")},
                         dict(exact=2, split=0, frags=0, merged=0, lost=0, textless=1))
        r = segscore.score(ink, boxes, [[0, 1, 2], [3], [4, 5, 6, 7]])  # the first line split
        self.assertEqual((r["exact"], r["split"], r["frags"]), (1, 1, 1))
        r = segscore.score(ink, boxes, [[0, 1, 2, 3, 4, 5, 6, 7]])     # both in one: merged, the second lost
        self.assertEqual((r["exact"], r["merged"], r["lost"]), (0, 1, 1))


@unittest.skipUnless(DATA, "HWR_DATA is not set")
class PrivateData(unittest.TestCase):
    @unittest.skipUnless(os.environ.get("HWR_W01"), "HWR_W01 is not set: the test writer's ink is opened only when asked")
    def test_w01_collects_as_it_did(self):
        # w01's notebook: the one notebook under DATA/donated made from set 1's PDF (its source.ini).
        import collect as C
        found = [root for root, _, files in os.walk(os.path.join(DATA, "donated"))
                 if "notebook.ini" in files and C.made_from(root) == SET1_PDF]
        self.assertEqual(len(found), 1, found)
        nb = found[0]
        want = read_bytes(os.path.join(DATA, "real", "w01.jsonl"))
        with tempfile.TemporaryDirectory() as tmp:
            for set_no in (1, None):
                out = os.path.join(tmp, "w01.jsonl")
                got = collect(nb, "w01", out, set_no)
                self.assertEqual(got.returncode, 0, got.stderr)
                self.assertEqual(read_bytes(out), want)
            got = collect(nb, "w01", os.path.join(tmp, "two.jsonl"), 2)
            self.assertNotEqual(got.returncode, 0)

    def test_no_book_holds_a_line(self):
        folder = os.path.join(DATA, "text")
        with mock.patch.object(prompts, "cut_lines", lambda s: (s, [])):
            for f in sorted(os.listdir(folder)):
                if f.endswith(".txt"):
                    self.assertEqual(prompts.find_lines(text.read_book(os.path.join(folder, f))), [], f)

    def test_the_language_models_text_holds_no_line(self):
        # As lm.py builds it (400,000 generated units), and without the guard: it takes nothing out.
        drop_units = prompts.drop_units
        with mock.patch.object(prompts, "cut_lines", lambda s: (s, [])), \
                mock.patch.object(prompts, "drop_units", lambda u: (u, 0)):
            _, units = lm.lm_units(DATA, generated=400000)
        self.assertEqual(drop_units(units)[1], 0)


if __name__ == "__main__":
    unittest.main()
