"""The handwriting sheets (issue #404): what a writer is asked to copy, as a PDF to write on.

    prompts.py --out hwr-sheets.pdf                 set 1
    prompts.py --set 2 --out hwr-sheets-2.pdf       set 2
    prompts.py --set 3 --out hwr-sheets-3.pdf       set 3
    prompts.py --set 4 --out hwr-sheets-4.pdf       set 4 (printed: PRINT_SETS)

Each page has ten rows: a line of small print and a rule under it to write that line on. The PDF's
pages are 3:4, the shape of the devices' pages, so a row lies at the same share of the page's height
wherever it is opened, and collect.py can tell which row a stroke belongs to from its height alone.

Two sets of lines, each 12 sheets of 10 rows on the same pages and rows. Set 1 is the first: writer
w01's sheets were written on it, so its lines, their order and its PDF stay as they are, byte for
byte (test_sheets.py pins them), and a notebook made from it is still labeled right. Set 2 is for
a writer's second sheets, to train on: it shares no line with set 1, nor one that differs from a
line of set 1 by a word or two, and has fewer sentences and more rows of words and of numbers. Its
rows are pinned too, from the day its PDF went to a device. Its rows of characters are printed in
Courier (CHARS_FACE), in which l, I and 1 differ; everything else is Helvetica.

The lines below were written for this file and are dedicated to the public domain (CC0 1.0), so a
set of handwriting copied from them can be given away with its labels.

Set 4 (2026-12-18) is printed: its header asks for print, letters apart (PRINT_SETS), so the
owner's print is learned beside their joined hand; it shares no line with sets 1 to 3.

No language model, word list or training text holds a line of any set: text.py takes any line it
finds out of a book's text (cut_lines below), and lm.py leaves out a unit that holds one.
"""

import argparse
import re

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

# Set 2: 4 sheets of sentences, 3 of words, 3 of numbers and 2 of characters, where set 1 has 6, 2,
# 2 and 2: 40, 30, 30 and 20 rows, of which the held-out slice (data.held_out, every 6th row) takes
# 6, 5, 5 and 4, leaving 34, 25, 25 and 16 to train on. The sentence and word rows, the joined
# writing, hold 288 gaps between words in 1,912 characters (245 in 1,623 outside the slice); set
# 1's hold 329 in 2,266 (278 in 1,915 with the same slice out). README.md, "Real handwriting", has
# the counts; test_sheets.py pins them. Aimed at what reads worst in a joined hand: a looped e
# beside i and c, l beside t, the gaps between words (short words), characters written apart, and
# numbers. The sentences are short and start with a capital, the fourth sheet's of short common
# words with 6 or 7 gaps a line; the word rows set the confusable joins side by side; the number
# rows hold dates, times, prices, phone-like numbers, decimals and a few lines of common marks; the
# character rows set the confusable shapes apart (e i c, l t I 1, a o u, n m h, r v, 0 O, 5 S, 2 Z,
# a capital beside its small letter) and hold every digit at least twice. b, d, g, k, p, x and the
# capitals A, F, J, K, P, X and Y are not written alone in set 2. Those counts are over all 20
# character rows: in the 16 outside the held-out slice, the ones trained on, the digits 3 and 4
# are written alone once each, v twice and y not at all (test_sheets.py pins it).
SENTENCES_2 = """Let the kettle cool a little.
Tell Neil the ceiling leaks.
Slice the celery thin.
The title needs a better font.
Felt tips bleed on thin paper.
Their niece visits in April.
A little salt lifts the sauce.
Check the electric bill twice.
Settle up after the game.
Mice left tracks in the cellar.
Delete the old files tonight.
I left it at the hotel.
Nice weather, so we cycled.
Fill the bottle with cold tea.
Seize the chance; decide later.
Wet paint! Use the side door.
Quiet please, the test began.
Kelly writes letters by hand.
The pilot felt the jet tilt.
Hold the ladder while I climb.
Recycle the glass, not the lids.
Was it eight or eighteen?
Fetch ice for the picnic.
Let Lily decide the theme.
Science club meets at the lab.
A receipt fell behind the desk.
Neither key fits the lock.
Put the lentils in to soak.
It is up to us now.
We met at the old inn.
Buy a belt and a tie for Friday.
A bit of salt will melt the ice.
I felt a chill once the sun set.
Use a felt tip on the nice card.
Give it a nice title, then post.
Tie a little knot at the end.
The deck was built in a week.
Each adult gets a slice of pie.
Oil the bolt once it is dry.
Just let the ice melt a bit.""".split("\n")

WORDS_2 = """piece field niece chief
receive ceiling deceit seize
little title kettle settle
melt belt felt pelt tilt
office notice device voice
nice rice slice price spice
electric eclipse decimal
lately totally gently subtly
hotel metal total petal
letter litter latte lotto
until lentil utensil
mammal hammer summer humming
human woman number nothing
river very over never ever
brave grave crave favor
about around amount account
cloud could count court
hollow follow mellow yellow
eleven eleventh twelve twelfth
excited decided reached
believe relief either weird
cereal cellar celery cement
tickle trickle tackle tactile
Atlantic Seattle Utah Toledo
Ireland Italy Iceland Chile
bottle battle cattle rattle
science conscience ancient
vehicle vertical vital visit
listen silent tinsel enlist
click clock cluck clack""".split("\n")

NUMBERS_2 = """Due 03/08/2027 at 4:15 pm
Backup ran 2027-01-19 07:05
Tue 9 Feb, 11:30 to 12:45
Fax 555-0163 or text 555-0129
$7.99 x 3 = $23.97
Tip 15%: $6.30 on $42.00
4.8 / 0.6 = 8.0
98.6 F is 37.0 C
Order #40718, 2 of 5 shipped
Gate B12, seat 31C, row 7
Bus 47 leaves at 08:10
pH 6.5 to 7.2, 1.8 g/L
3/4 cup + 1 1/2 tsp
12.5 cm x 8.75 cm
Code 0O8B-5S2Z-6G9q
v7.3.2 (build 3086)
Mar 3, 1999 - Oct 21, 2004
6 x 7 = 42; 81 / 9 = 9
15 Aug 2031, 6:05 am
1/3 = 0.333, 2/3 = 0.667
Pay $1,049.00 by 31 Jan
Low 2 C, high 11 C, rain 40%
Mile 26.2, split 1:47:09
6:10, 6:25, 6:40 and 6:55
Sum: 4,096 + 512 = 4,608
Locker 18, combo 24-6-31
Wait... really?! Yes; no; maybe.
Note: "done" (mostly), 'ok'?
@home #todo *now* +1 &more
a.b@example.net, ~/notes/x.txt""".split("\n")

CHARS_2 = """e i c e c i o e i c a e
c e i s e i c e c u i e
E e I i C c E i C e I c
l t I 1 l t i j f t l 1
1 l I 7 t f l 1 I t L T
a o u s a u o e a o c u
n m h n h m u n m r h w
r v r n v u r v y r w v
0 O o 0 O o Q D 0 o O C
5 S s 5 2 Z z 2 S 5 z Z
c C o O s S u U v V w W
h H i I l L m M n N q Q
r R t T u U v V e E c C
7 4 1 0 8 5 2 9 6 3 7 0
3 8 0 6 9 1 4 7 2 5 9 1
2 Z 5 S 0 O 1 l 6 G 8 B
( m ) [ n ] / h - u ' r
el le et te lt tl il li it ti
ei ie ec ce ic ci ee ll tt
ell ett ice ile ite tle ele""".split("\n")

# Set 3 (2026-12-18), for the owner's third sheets, written on the Kindle: what the owner's everyday notes hold
# and sets 1 and 2 did not ask for. Sentences in a diary's voice (contractions, names, days and months, quotes,
# an ellipsis), dates with ordinals, times and ranges as notes write them (5-6 PM), sums and lists; the capitals
# set 2 never had written alone, and the marks of notes (* -> [ ] TODO DONE). Like set 2 it shares no line with
# the sets before it, and its rows of characters are printed in Courier.
SENTENCES_3 = """I'm going to bed early tonight.
Don't forget to call Grandma.
We'd better leave by noon.
It's colder than I expected.
Can't sleep, so I'm writing.
What's the plan for Sunday?
She said, "Maybe next week."
The vet can see us Thursday.
Ask Uncle Vic about the van.
Our flight lands in Denver.
Mom's birthday is coming up!
I finally fixed the sink...
Why does this keep happening?
Remember: water the plants.
You'll love the new cafe.
He's been quiet all morning.
Too tired to cook; ordered in.
Grab my coat, it's freezing.
I wonder what Yuki would say.
Let's try again tomorrow.
My knee hurts after the run.
Nobody answered the phone.
Is the library open late?
Wow, that went well!
We're out of milk and eggs.
Quick note - pay the rent.
June was busy, July was worse.
I'll text you when I'm home.
The dog barked at 3 am again.
Who left the oven on, Quinn?
Oh well, maybe next time.
Patience is not my strength.
Things feel lighter today.
Xavier owes me twenty bucks.
Everyone's asleep but me.
Next year I want to travel.
Halfway done, keep going!
Should I take the job?
Zoe's car broke down twice.
Rain all week; stay inside.""".split("\n")

WORDS_3 = """over aver ever oven open
what whet that than then thin
do da to too two tea
occupied occur accrue accept
Mon Tue Wed Thu Fri Sat Sun
Thursday Friday Saturday Sunday
Jan Feb Mar Apr Jun Jul Aug
May June July August
September October November
December Spring Summer Autumn
journal journey jolly jelly
because became become bacon
I'm I'll I've I'd it's its
don't won't can't isn't wasn't
Quebec Zurich Vienna Yukon
Oslo Kyoto Dublin Austin
Xerox Jazz Quiz Fuzz
minimum maximum mime mimic
anything nothing something
within without whether weather""".split("\n")

NUMBERS_3 = """December 3rd, 2026
Jan 1st, Feb 2nd, Mar 23rd
Wed, Nov 4th at 7:30 pm
5-6 PM, maybe 6:15
Slept 5-7 hours
Back by 10:45 am
12/24/2026 and 01/02/2027
2026-12-31 23:59
The 21st, 22nd or 30th
Ran 3.1 miles in 28:40
1. eggs 2. bread 3. coffee
Step 4 of 9, page 117
Rent $1,250 due the 1st
Gas $3.89/gal, 12.4 gal
Call at 555-0198 ext. 42
Suite 9F, desk 31
Mile 13.1 at 1:52:30
Weight 172.4 lb (-1.6)
Temp 101.2 F at 3 am
50% off, now $19.50
v2.5.0-beta.1 on 12/17
Chapter 7, pp. 88-104
Apt 6C, 1820 Elm St
ZIP 78701, PO Box 340
Flight AA 2291 at 06:55
Score 3-2 in the 9th
x2, x10, 1e6, 2^8 = 256
1/4 + 3/8 = 5/8
7 days, 24 hrs, 60 min
Q3 2027: 14% growth
Tues 8-9:30, Thurs 4-5
Born 06/14/1990
Dose: 2 x 250 mg daily
Order 3 @ $4.25 = $12.75
Year 1, week 52, day 365
Ages 4, 7 and 11
Lot 19-B, row 8, #0306
Wake 6:00, gym 6:30
100 - 37 = 63; 63 x 2 = 126
Fri the 13th, 9 to 5""".split("\n")

CHARS_3 = """* - + = ~ / | _ # @ & %
( ) [ ] { } < > ( ) [ ]
. , ; : ! ? ' " . , ; :
-> => <- ... -- ** ++ ::
a d g q o a d g q o a q
b h k l f b h k l f t d
u v w n m u v w n m r i
A F J K P X Y A F J K P
x y z X Y Z k K p P b B
W M N H U V W M N H U V
G 6 b 6 g 9 q 9 B 8 b 8
D O 0 Q C G D O 0 Q C G
7th 8th 11th 12th 13th 31st
am pm AM PM a.m. p.m.
e.g. i.e. etc. vs. w/ w/o
TODO DONE NOTE IDEA WAIT
I l 1 | ! i j ; : I l 1
S 5 s $ Z 2 z 7 T t + f
c e o a c e o a C E O A
x X * + x X * + y Y v V""".split("\n")


# Set 4: the same kinds, PRINTED. The owner's sets 1 to 3 are in their joined hand; this one asks for
# print (letters apart, not joined), so the model learns the owner's print as well as their cursive.
# Its lines lean on letters print confuses (rn and m, cl and d, u and v, n and h, I, l and 1, O and
# 0) and on the text of everyday notes. 4 sheets of sentences, 3 of words, 3 of numbers, 2 of
# characters (printed in Courier).
SENTENCES_4 = """Pick up milk and two lemons.
Ask Sam about the Friday plan.
The printer jammed again today.
Bring the blue folder to work.
Water the fern on the porch.
Quiz on chapter nine is Monday.
Jot down every new idea here.
Fix the squeaky hinge, finally.
My zipper broke on the way in.
Check if the van needs oil.
Box up the old jackets for Kim.
Yes, the key is under the mat.
Vote early; the line gets long.
Pay Jo back for the pizza.
Weigh the flour, don't guess.
Return the drill to Uncle Vic.
Lunch with Max at half past one.
Wipe the board before class.
Gym, then groceries, then rest.
Is the oven still on? Check!
Rewrite the intro; too long.
Order new ink for the pen.
Feed Oscar at six, not seven.
Charge the camera battery.
Zoe's party is on the 14th.
Keep receipts in the red jar.
Email Dr. Patel about results.
Read twenty pages before bed.
Sweep the garage and the steps.
Quick note: the gate is stuck.
Text Liv when the train leaves.
Buy stamps, envelopes and tape.
Wear the warm coat tomorrow.
Hang the picture by the window.
Jazz night moved to Thursday.
Unplug the heater when you go.
Mix the paint before using it.
Never skip the warm-up again.
Plan: draft, edit, then submit.
Thank Yuki for the kind gift.""".split("\n")

WORDS_4 = """barn burn born corn horn
clip dip lip slip chip
modern modem moon noon
vine wine nine line fine
quiet quite quilt quote
jump jumbo jungle junk
hazel haze lazy dizzy
kayak knock kiosk kick
oxygen exit extra index
habit rabbit hobby bubble
would could should hold
Paris Tokyo Lima Oslo Cairo
Alex Beth Chris Dana Eli
March April June July
maybe perhaps likely surely
buy bye by be bee
cell sell seal sale sail
your you're yore year
Wednesday Saturday Sunday
meeting notes agenda minutes
receipt recipe receive recite
vacuum valve velvet vivid
gauge gauze gaze graze
sixth sixty fifth fifty
NASA FBI USA UK EU
OK FYI ASAP TBD RSVP
email inbox reply forward
laptop charger cable mouse
Mr. Mrs. Ms. Dr. St. Ave.
half full empty open shut""".split("\n")

NUMBERS_4 = """9 8 7 6 5 4 3 2 1 0
10 20 30 40 50 60 70 80 90
11 22 33 44 55 66 77 88 99
1/2 1/3 1/4 3/4 2/3
$4.99 $12.50 $100 $0.75
7:05 am, 12:40 pm, 9:58 pm
From 2026-12-18 to 2027-01-06
18/12/26 or 12/18/26
Room 214, floor 3, desk 17
555-0142 ext. 31
3.14 2.72 1.41 0.5 99.9
15% off, 20% tip, 8.25% tax
x2 x3 x10 -5 +7 =12
6th 9th 22nd 23rd 30th 101st
24 hours, 7 days, 52 weeks
6 ft 2 in, 180 lb, 72 kg
350 F, 180 C, 2 cups, 1 tsp
Mile 13.1, 26.2, 5K, 10K
Page 47, line 12, ch. 9
#1 #2 #3 #10 #42 #100
1,000 25,000 1,250,000
Flight 2208 at 6:40 am
Terminal 2, Gate D7, seat 14A
4 x 6 = 24, 81 / 9 = 9
2 + 2 = 4, 10 - 3 = 7
Kids: 3, 9, and 16 years
1999 2000 2010 2025 2030
0.1 0.01 0.001 1e3
Q1 Q2 Q3 Q4, FY27
v1.2.3, v2.0, rev 14""".split("\n")

CHARS_4 = """a b c d e f g h i j k l m
n o p q r s t u v w x y z
M L K J I H G F E D C B A
Z Y X W V U T S R Q P O N
rn m rn m cl d cl d vv w
u v u v n h n h a d a d
1 l I 7 1 l I 7 i 1 l I
O 0 o Q O 0 o Q D 0 O o
5 S 2 Z 6 b 9 g 4 A 7 T
E F 3 E P R P R B 8 B 3
c ( C ( e c e c o 0 o 0
? 7 ? 2 ! 1 : ; , . ' "
* + # = - _ ~ ^ * + # =
[ ] [x] -> <- => * - [x]
K k X x V v W w Z z S s
Y y U u J j G g Q q N n
h n r m h n r m b p q d
t f t f l t i j y g q p
@ & % $ < > { } ( ) @ &
M W M W N Z N Z H K H K""".split("\n")

SETS = {
    1: (("sentence", SENTENCES), ("words", WORDS), ("numbers", NUMBERS), ("chars", CHARS)),
    2: (("sentence", SENTENCES_2), ("words", WORDS_2), ("numbers", NUMBERS_2), ("chars", CHARS_2)),
    3: (("sentence", SENTENCES_3), ("words", WORDS_3), ("numbers", NUMBERS_3), ("chars", CHARS_3)),
    4: (("sentence", SENTENCES_4), ("words", WORDS_4), ("numbers", NUMBERS_4), ("chars", CHARS_4)),
}

# The sets a writer prints rather than writes in their own hand: their header says so.
PRINT_SETS = {4}

# The face and size a set's rows of characters are printed in, when not Helvetica at 9 points: in
# Courier, l, I and 1 differ (in Helvetica l and I are one glyph), and the space between two
# characters is as wide as a character.
CHARS_FACE = {2: ("Courier", 10), 3: ("Courier", 10), 4: ("Courier", 10)}


def rows(set=1):
    """Every row of a set in order: (sheet, row, kind, text). Sheets and rows count from 0."""
    out = []
    for kind, lines in SETS[set]:
        assert len(lines) % ROWS == 0, (kind, len(lines))
        for line in lines:
            assert len(line) <= MAX_CHARS and all(32 <= ord(c) < 127 for c in line), line
            out.append((len(out) // ROWS, len(out) % ROWS, kind, line))
    return out


def lines(sets=None):
    """The lines of the sets named (every set when None), in order."""
    return [t for s in (sorted(SETS) if sets is None else sets) for _, _, _, t in rows(s)]


# ---------------------------------------------------------------------------------------------
# Keeping the lines out of text a model learns from

_NOT_WORD = re.compile(r"[^0-9a-z]+")
_GUARDED = None


def normal(s):
    """s as lines are matched: lowercase letters and digits, each run of anything else one space."""
    return " ".join(_NOT_WORD.sub(" ", s.lower()).split())


def guarded():
    """The normal forms looked for: every line of every set of 3 words or more in normal form. A
    shorter one, or one of marks alone (normal form empty), cannot be told from ordinary text."""
    global _GUARDED
    if _GUARDED is None:
        _GUARDED = sorted({n for n in map(normal, lines()) if len(n.split()) >= 3})
    return _GUARDED


def find_lines(s):
    """The normal forms of the lines s holds, as whole words."""
    padded = " " + normal(s) + " "
    return [n for n in guarded() if " " + n + " " in padded]


def cut_lines(s):
    """(text, found): s with every line it holds taken out, and those lines' normal forms; s itself
    when it holds none. A line goes with each whitespace-separated piece of s its words touch, and
    what is left is joined by single spaces."""
    found = []
    while True:
        hits = find_lines(s)
        if not hits:
            return s, found
        found += hits
        pieces = s.split()
        parts, owner = [], []
        for i, p in enumerate(pieces):
            for w in normal(p).split():
                parts.append(w)
                owner.append(i)
        drop = set()
        for n in hits:
            want = n.split()
            for j in range(len(parts) - len(want) + 1):
                if parts[j] == want[0] and parts[j:j + len(want)] == want:
                    drop.update(owner[j:j + len(want)])
        s = " ".join(p for i, p in enumerate(pieces) if i not in drop)


def drop_units(units):
    """(kept, dropped): the units of text that hold no line whole, and how many were left out."""
    big = "\n".join(" %s " % normal(u) for u in units)
    hits = [" %s " % n for n in guarded() if " %s " % n in big]
    if not hits:
        return units, 0
    kept = [u for u in units if not any(h in " %s " % normal(u) for h in hits)]
    return kept, len(units) - len(kept)


def row_at(y_share):
    """The row of ink at this share of the page's height (0 = top), or None above the first."""
    r = int((y_share * PAGE_H - TOP - BAND) // PITCH)
    return r if 0 <= r < ROWS else None


def _esc(s):
    return s.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")


def header(sheet, sheets, set=1):
    """A page's first line: the sheet's number, the set when it is not set 1, and what to do."""
    named = "" if set == 1 else ", set %d" % set
    if set in PRINT_SETS:
        return ("Handwriting sheet %d of %d%s. PRINT each line once, letters apart (not joined), on the rule under it."
                % (sheet + 1, sheets, named))
    return ("Handwriting sheet %d of %d%s. Write each line once, on the rule under it, at your usual size and speed."
            % (sheet + 1, sheets, named))


def pdf_bytes(set=1):
    """A PDF by hand: one content stream per page, the standard Helvetica, no dependency. The same
    bytes every time (no date in it), so a notebook's record of the file it was made from (its
    source.ini) names the set."""
    all_rows = rows(set)
    sheets = len(all_rows) // ROWS
    objs = ["<< /Type /Catalog /Pages 2 0 R >>", None,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"]
    fonts = "/F1 3 0 R"
    face = CHARS_FACE.get(set)
    if face:
        objs.append("<< /Type /Font /Subtype /Type1 /BaseFont /%s /Encoding /WinAnsiEncoding >>" % face[0])
        fonts += " /F2 %d 0 R" % len(objs)
    kids = []
    for s in range(sheets):
        c = ["0.45 g BT /F1 7 Tf 20 %.2f Td (%s) Tj ET" % (PAGE_H - 16, _esc(header(s, sheets, set)))]
        for r in range(ROWS):
            top = PAGE_H - TOP - r * PITCH
            _, _, kind, line = all_rows[s * ROWS + r]
            font = "/F2 %d" % face[1] if face and kind == "chars" else "/F1 9"
            c.append("0.4 g BT %s Tf 20 %.2f Td (%s) Tj ET" % (font, top - 11, _esc(line)))
            c.append("0.75 G 0.5 w 20 %.2f m %.2f %.2f l S" % (top - RULE, PAGE_W - 20, top - RULE))
        stream = "\n".join(c)
        objs.append("<< /Length %d >>\nstream\n%s\nendstream" % (len(stream), stream))
        objs.append("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 %.1f %.1f] /Contents %d 0 R "
                    "/Resources << /Font << %s >> >> >>" % (PAGE_W, PAGE_H, len(objs), fonts))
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
    return out


def pdf(path, set=1):
    """Writes a set's PDF to path; returns its number of sheets."""
    with open(path, "wb") as f:
        f.write(pdf_bytes(set))
    return len(rows(set)) // ROWS


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--set", type=int, default=1, choices=sorted(SETS), help="the lines: 1 (the first sheets), 2 or 3")
    a = ap.parse_args()
    print("%d sheets, %d rows, set %d" % (pdf(a.out, a.set), len(rows(a.set)), a.set))


if __name__ == "__main__":
    main()
