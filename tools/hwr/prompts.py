"""The handwriting sheets (issue #404): what a writer is asked to copy, as a PDF to write on.

    prompts.py --out hwr-sheets.pdf

Each page has ten rows: a line of small print and a rule under it to write that line on. The PDF's
pages are 3:4, the shape of the devices' pages, so a row lies at the same share of the page's height
wherever it is opened, and collect.py can tell which row a stroke belongs to from its height alone.

The lines below were written for this file and are dedicated to the public domain (CC0 1.0), so a
set of handwriting copied from them can be given away with its labels.
"""

import argparse

ROWS = 10
PAGE_W, PAGE_H = 446.4, 595.2       # points: 6.2 x 8.2667 in, 3:4
TOP, BOTTOM = 30.0, 12.0
PITCH = (PAGE_H - TOP - BOTTOM) / ROWS
RULE = 46.0                          # the rule, below the row's top
BAND = 10.0                          # a row's ink lies between its top + BAND and the next row's
MAX_CHARS = 32

SENTENCES = """Call the bank before noon.
Pick up milk, eggs and bread.
Meeting moved to Thursday at 3.
Why does the fan keep rattling?
Fix the squeaky hinge on door 2.
Jazz quartet plays every Friday.
Back up the laptop this weekend.
Ask Maya about the venue budget.
The quick brown fox jumps over
a lazy dog, twice, just for fun.
Draft due Monday; review by Wed.
Rent is $1,450 on the 1st.
Email Dr. Okafor re: X-ray.
Book flights: Zurich, June 14.
Idea: zoom lens for night sky?
Water the ferns every 5 days.
Don't forget Jake's birthday!
Chapter 7 covers wave equations.
Velocity = distance / time.
Buy 2 kg of flour and yeast.
"Keep it simple," she said.
Quiz on vocabulary next Tuesday.
Renew passport by August 30.
Park on level B, row 12.
Try the new ramen place nearby.
Oxygen, hydrogen, zinc, quartz.
Password hint: first pet + year.
Send invoice #2087 to Liz.
Gym at 6:30 am, then breakfast.
Recheck figures in table 4.
We agreed to split the cost.
Unexpected: the pump just quit.
Mix equal parts sand and gravel.
Bring a jacket; it gets windy.
Q3 revenue was up 12% overall.
Phone: 555-0142 (after 5 pm).
Vet appointment for Kiwi at 9.
Watch for black ice on bridges.
Next steps: outline, then draft.
Hazel prefers the window seat.
Fold the map along the crease.
Six oak boards, each 8 ft long.
Paint the fence before it rains.
Is the garage key in the drawer?
Yes - but only until Saturday.
Zoe plays cello; Max plays oboe.
Topic: how glaciers shape land.
Empty the dryer lint filter.
Leftovers go in the blue box.
Jot down every expense for May.
Useful trick: freeze the ginger.
Twelve wizards boxed quickly.
Organize photos by year & place.
Charge the drill overnight.
Verify the address with Nguyen.
Low tide is at 4:48 tomorrow.
Plant garlic in late October.
Kayak rental closes at dusk.
Start small, then keep going.
That's everything for today.""".split("\n")

WORDS = """because through might always
question quickly quiet square
example exactly expect extra
jungle major object enjoy
zero size prize frozen
know knife knee knock
which where when while
Monday Tuesday Wednesday
January February March
people little middle apple
rhythm system symbol style
view every even seven
from form farm firm
minimum aluminium million
ugly hungry guess figure
physics graph phrase
awkward jewel wave vow
Brazil Kenya Japan Quebec
their there they're these
you're it's don't can't""".split("\n")

NUMBERS = """0 1 2 3 4 5 6 7 8 9
12/11/2026 3:45 pm
$18.50 + $4.25 = $22.75
(a + b) * c - d / 2
75% of 240 is 180
x < y, y > z, x != z
info@example.com
https://example.org/a_b
#1 [done] {maybe} |x|
50 ^ 2 = 2500 ~ approx
A-1 B-2 C-3; yes/no?
"quote" 'single' `code`
1st 2nd 3rd 4th 21st
Room 204, Floor 3
9:00-10:30, 14:15-15:00
1,000,000 or 1e6
3.14159 and 2.71828
No. 7, pp. 12-19
50 km/h = 31 mph
Total: 1,234.56 USD""".split("\n")


def _triples(chars, per_row=5):
    rows = []
    for i in range(0, len(chars), per_row):
        rows.append(" ".join(" ".join(c * 1 for _ in range(3)) for c in chars[i:i + per_row]))
    return rows


CHARS = (_triples("abcdefghijklmnopqrstuvwxyz") + _triples("ABCDEFGHIJKLMNOPQRSTUVWXYZ")
         + _triples("0123456789") + _triples(".,;:!?'\"-()/&@#$%+=*")
         + ["th he in er an re on at", "ing tion ough ight ould"])


def rows():
    """Every row in order: (sheet, row, kind, text). Sheets and rows count from 0."""
    out = []
    for kind, lines in (("sentence", SENTENCES), ("words", WORDS), ("numbers", NUMBERS), ("chars", CHARS)):
        assert len(lines) % ROWS == 0, (kind, len(lines))
        for line in lines:
            assert len(line) <= MAX_CHARS and all(32 <= ord(c) < 127 for c in line), line
            out.append((len(out) // ROWS, len(out) % ROWS, kind, line))
    return out


def row_at(y_share):
    """The row of ink at this share of the page's height (0 = top), or None above the first."""
    r = int((y_share * PAGE_H - TOP - BAND) // PITCH)
    return r if 0 <= r < ROWS else None


def _esc(s):
    return s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def pdf(path):
    """A PDF by hand: one content stream per page, the standard Helvetica, no dependency."""
    all_rows = rows()
    sheets = len(all_rows) // ROWS
    objs = ["<< /Type /Catalog /Pages 2 0 R >>", None,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"]
    kids = []
    for s in range(sheets):
        c = ["0.45 g BT /F1 7 Tf 20 %.2f Td (%s) Tj ET" % (PAGE_H - 16, _esc(
            "Handwriting sheet %d of %d. Write each line once, on the rule under it, at your usual size and speed."
            % (s + 1, sheets)))]
        for r in range(ROWS):
            top = PAGE_H - TOP - r * PITCH
            c.append("0.4 g BT /F1 9 Tf 20 %.2f Td (%s) Tj ET" % (top - 11, _esc(all_rows[s * ROWS + r][3])))
            c.append("0.75 G 0.5 w 20 %.2f m %.2f %.2f l S" % (top - RULE, PAGE_W - 20, top - RULE))
        stream = "\n".join(c)
        objs.append("<< /Length %d >>\nstream\n%s\nendstream" % (len(stream), stream))
        objs.append("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.1f %.1f] /Contents %d 0 R "
                    "/Resources << /Font << /F1 3 0 R >> >> >>" % (PAGE_W, PAGE_H, len(objs)))
        kids.append(len(objs))
    objs[1] = "<< /Type /Pages /Count %d /Kids [%s] >>" % (sheets, " ".join("%d 0 R" % k for k in kids))
    out, offsets = b"%PDF-1.4\n", []
    for i, o in enumerate(objs, 1):
        offsets.append(len(out))
        out += ("%d 0 obj\n%s\nendobj\n" % (i, o)).encode("latin-1")
    xref = len(out)
    out += ("xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1)).encode()
    out += "".join("%010d 00000 n \n" % o for o in offsets).encode()
    out += ("trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)).encode()
    with open(path, "wb") as f:
        f.write(out)
    return sheets


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    print("%d sheets, %d rows" % (pdf(a.out), len(rows())))


if __name__ == "__main__":
    main()
