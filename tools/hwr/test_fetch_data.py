"""Tests of fetch_data.py's pinned books (issue #404): a book is kept only when it is its pin.

    cd tools/hwr && python -m unittest test_fetch_data

No network: the tests hand fetch_books a fetch of their own. With HWR_DATA set to a data folder,
the books in HWR_DATA/text are also checked against the pins.
"""

import hashlib
import os
import re
import tempfile
import unittest
from unittest import mock

import fetch_data as F
import text

HEAD = b"The Project Gutenberg eBook of A Test\r\n\r\nMost recently updated: May 1, 2026\r\n\r\n" \
    b"*** START OF THE PROJECT GUTENBERG EBOOK A TEST ***\r\n"
TEXT = b"\r\nIt was a dark night. The rain fell on the road.\r\n\r\n"
TAIL = b"*** END OF THE PROJECT GUTENBERG EBOOK A TEST ***\r\n\r\nThe license.\r\n"


def read(path):
    with open(path, "rb") as f:
        return f.read()


def pin_of(num, body, title="A Test"):
    return (num, title, len(body), hashlib.sha256(body).hexdigest(),
            hashlib.sha256(F.book_text(body)).hexdigest())


class PinnedBooks(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = os.path.join(tmp.name, "text")
        self.bodies = {1: HEAD + TEXT + TAIL, 2: HEAD + TEXT.replace(b"dark", b"cold") + TAIL}
        patch = mock.patch.object(F, "BOOKS", [pin_of(1, self.bodies[1], "Book One"),
                                               pin_of(2, self.bodies[2], "Book Two")])
        patch.start()
        self.addCleanup(patch.stop)
        self.served = dict(self.bodies)
        self.asked = []

    def fetch(self, url):
        num = int(re.search(r"/pg(\d+)\.txt$", url).group(1))
        self.asked.append(num)
        return self.served[num]

    def run_fetch(self):
        F.fetch_books(self.folder, fetch=self.fetch, pause=0)

    def stops(self):
        with self.assertRaises(SystemExit) as e:
            self.run_fetch()
        return str(e.exception.code)

    def test_pinned_books_are_written(self):
        self.run_fetch()
        for num, body in self.bodies.items():
            self.assertEqual(read(os.path.join(self.folder, "pg%d.txt" % num)), body)
        self.assertEqual(sorted(os.listdir(self.folder)), ["pg1.txt", "pg2.txt"])
        self.run_fetch()                                    # a second run fetches nothing and passes
        self.assertEqual(self.asked, [1, 2])

    def test_changed_text_is_refused(self):
        self.served[1] = HEAD + TEXT.replace(b"rain", b"snow") + TAIL
        said = self.stops()
        self.assertFalse(os.path.exists(os.path.join(self.folder, "pg1.txt")))
        self.assertEqual(os.listdir(self.folder), ["pg2.txt"])  # the others are still fetched; no .part left
        self.assertIn("pg1.txt refused, not written", said)
        self.assertIn("Book One", said)
        self.assertIn("Its own text (between the start and end lines) differs.", said)
        self.assertIn("pinned: %d bytes, SHA-256 %s" % (len(self.bodies[1]), F.BOOKS[0][3]), said)
        self.assertIn("SHA-256 %s" % hashlib.sha256(self.served[1]).hexdigest(), said)
        self.assertIn("most recently updated May 1, 2026", said)
        self.assertIn("1 of the books are not as pinned", said)
        self.assertNotIn("pg2.txt", said)

    def test_changed_header_is_refused_and_said_so(self):
        self.served[2] = self.bodies[2].replace(b"May 1, 2026", b"June 9, 2026")
        said = self.stops()
        self.assertFalse(os.path.exists(os.path.join(self.folder, "pg2.txt")))
        self.assertIn("pg2.txt refused, not written", said)
        self.assertIn("is the pinned text: only the header or license around it differs", said)
        self.assertIn("most recently updated June 9, 2026", said)

    def test_a_changed_copy_on_disk_is_refused(self):
        os.makedirs(self.folder)
        with open(os.path.join(self.folder, "pg1.txt"), "wb") as f:
            f.write(self.bodies[1] + b"\r\n")
        said = self.stops()
        self.assertIn("pg1.txt is not the pinned book; remove it and run fetch_data.py again", said)
        self.assertEqual(self.asked, [2])                   # a book on disk is checked, not fetched again

    def test_a_book_that_is_not_pinned_is_refused(self):
        os.makedirs(self.folder)
        with open(os.path.join(self.folder, "pg9.txt"), "wb") as f:
            f.write(self.bodies[1])
        said = self.stops()
        self.assertIn("pg9.txt is not a pinned book", said)

    def test_check_books(self):
        os.makedirs(self.folder)
        with open(os.path.join(self.folder, "pg2.txt"), "wb") as f:
            f.write(self.bodies[2])
        wrong = F.check_books(self.folder)
        self.assertEqual(list(wrong), ["pg1.txt"])
        self.assertIn("missing", wrong["pg1.txt"])

    def test_training_and_test_sets_refuse_a_book_that_is_not_its_pin(self):
        # data.py reads DATA/text for the training sources and the test sets, after a fetch too:
        # a book swapped for another edition, or one dropped in, stops it before a font is read.
        import data as D
        os.makedirs(self.folder)
        for num, body in self.bodies.items():
            with open(os.path.join(self.folder, "pg%d.txt" % num), "wb") as f:
                f.write(body)
        D.pinned_books(self.folder)                         # every book its pin: no word
        data = os.path.dirname(self.folder)
        with open(os.path.join(self.folder, "pg9.txt"), "wb") as f:
            f.write(self.bodies[1])
        with self.assertRaises(SystemExit) as e:
            D.load(data, False, False)
        self.assertIn("pg9.txt is not a pinned book", str(e.exception.code))
        os.remove(os.path.join(self.folder, "pg9.txt"))
        with open(os.path.join(self.folder, "pg2.txt"), "wb") as f:
            f.write(self.bodies[1])
        for call in (lambda: D.load(data, False, True), lambda: D.pinned_books(self.folder)):
            with self.assertRaises(SystemExit) as e:
                call()
            self.assertIn("pg2.txt is not the pinned book", str(e.exception.code))


class BookText(unittest.TestCase):
    def test_book_text_is_what_text_py_reads(self):
        body = HEAD + TEXT + TAIL
        self.assertEqual(F.book_text(body), b"\n" + TEXT)    # from the start line's own line end
        with tempfile.NamedTemporaryFile(suffix=".txt") as f:
            f.write(body)
            f.flush()
            self.assertEqual(text.read_book(f.name), text.clean(F.book_text(body).decode()))

    def test_without_the_lines_the_whole_file(self):
        self.assertEqual(F.book_text(TEXT), TEXT)


class ThePins(unittest.TestCase):
    def test_every_book_is_pinned_once(self):
        import data
        import lm
        nums = [b[0] for b in F.BOOKS]
        self.assertEqual(len(nums), 21)
        self.assertEqual(len(set(nums)), len(nums))
        for num, title, size, sha, own in F.BOOKS:
            self.assertTrue(title and size > 0)
            self.assertRegex(sha, "^[0-9a-f]{64}$")
            self.assertRegex(own, "^[0-9a-f]{64}$")
        names = {"pg%d.txt" % n for n in nums}
        self.assertLessEqual(data.HELD_BOOKS | lm.VAL_BOOKS, names)

    @unittest.skipUnless(os.environ.get("HWR_DATA"), "HWR_DATA is not set")
    def test_the_data_folder_holds_the_pinned_books(self):
        self.assertEqual(F.check_books(os.path.join(os.environ["HWR_DATA"], "text")), {})


if __name__ == "__main__":
    unittest.main()
