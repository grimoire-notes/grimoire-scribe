# Handwriting recognizer: model, data and training (issue #404)

This folder holds the design of Grimoire's handwriting recognizer and the tools that train it on a
computer. Nothing here runs on the device, and nothing here is built into the app. The on-device
runtime (plain Rust in the core, no new dependency) is a later step; `export.py` and
`fixtures/tiny/` say exactly what it has to compute.

Status: stage A. The pipeline trains on synthetic ink and on real handwriting (UJI Pen
Characters, UNIPEN) and exports a package. The recommended model, r3-2ab ("Results"), reads the
joined writing of UNIPEN's validation writers, 70 people it never trained on, at 7.15% character
error by CTC's best path and at 4.10% by the beam with the language model at the constants tuned
for it on those writers; characters and digits written alone read at 30.35% and 9.85%. These
writers chose the model and its constants, so the numbers are a validation measure, not a test.
There is no untouched test of new hands: UNIPEN's test writers were read at several model states
in round 2 and the set was retired by the owner on 2026-12-15. w01, the owner's own sheets, was
read once at round 3's end: 16.86% by best path and 12.86% by the beam. No weights are published.

## Decisions

| Question | Decision | Why |
|---|---|---|
| What is read at once | A line of ink, or a part of one (a word, a few words) | A line gives a steady measure of the writing's size, and the network finds the spaces itself, so a word joined to or split from its neighbour by the segmenter is still read. Word boxes come from where the network emitted each character. |
| Input | Pen positions only: 4 numbers per resampled point (`features.py`) | Time is unreliable on moved, pasted and cut strokes (docs/FORMAT.md: only differences matter), and synthetic ink has no true timing or pressure to learn from. |
| Size and slant | Size from the ink's own spread; slope of the line removed for wide units; slant left in | Training bends the ink's slant, width and size, which costs nothing on the device. A slant estimate can fail; a network that has seen every slant cannot. |
| Network | 1 strided convolution, 3 bidirectional LSTM layers of 128 cells (64 in the first runs), a linear layer, CTC | 1,015,712 weights, 8.4 million multiply-adds per written character, under the 10 million set for the device ("Results"). The convolution cuts the frames the LSTM runs over to a third, which is where the device's time goes. Sizes are data in the model file, so a deeper or wider model needs no new runtime. A network 5.5 times as large (46 million), trained for half the steps planned, reads joined writing no better after the language model ("The ceiling"). |
| Alphabet | Printable ASCII (95 characters) and CTC's blank | English first. The alphabet is data in the model file. |
| Reading | A CTC prefix beam search with a character language model and a word list that prefers but does not require known words (`decode.py`, "Reading" below); CTC best path when there is no language model | Notes are full of names and terms no list has, so the list may never forbid a reading. |
| Weights on disk | One artifact, `model.bin`, in a package `packages/recognizers/<id>/` | The existing package rules (one artifact, checked by size and SHA-256) apply unchanged. |
| Training framework | PyTorch | CTC loss and bidirectional LSTMs are built in and well tested, and it runs on Apple's GPU and on any other computer. |

Against the plan in the issue: 3 LSTM layers behind a strided convolution in place of 5 layers at
the full point rate. With 64 cells that is about a fifth of the arithmetic per written character
(2.3 million multiply-adds against 11 million), for a device whose processor is the limit. On real
handwriting 128 cells (8.4 million) read better than 64 at each of 20 evaluations of the same
training, so the recommended model has 128. The depth stayed at 3: 5 layers of 96 cells (8.6
million) took 1.75 times as long a training step as 3 of 128 on the training GPU, and depth at a
fixed cost was not trained to a result ("Results").

## Feature spec, version 1

`features.py` is the reference. In words:

1. A unit is a list of strokes, each a list of x, y in page pixels. Words are in reading order;
   inside a word the strokes are in the order they were written. The caller leaves out what is
   not writing: erase strokes and floor markers, highlighter, shader and spray strokes, and pixel
   art's cells (`pages.py` `is_writing`).
2. The unit's frame: a middle line `y = a + b x` and a scale `s`. `b` is the slope of a
   least-squares line through the ink (weighted by length), used only when the unit is more than 3
   times as wide as tall, fully from 8 times, and never more than 0.3. `a` is the median height of
   the ink over that slope, and `s` the distance between its 10th and 90th percentile, by length,
   at least a quarter of the unit's height and at least 1 pixel. A caller that has measured the
   whole line can pass its `s` for a part of it.
3. Each stroke is resampled to points 0.125 `s` apart along its length. Its last point is added
   when more than half a step is left over. A stroke shorter than half a step is one point.
4. One row per point: `dx`, `dy`, `up`, `yr`.
   - Inside a stroke `dx`, `dy` is the step from the previous point in resampling steps (a unit
     vector), and `up` is 0.
   - At a stroke's first point `up` is 1 and `dx`, `dy` is the jump from the previous stroke's
     last point in units of `s`, each held to -4..4 (0, 0 at the unit's first point).
   - `yr` is the point's height over the middle line in units of `s`, held to -3..3.

A unit of about 13 characters is about 330 rows; a character is about 25 rows, and never fewer
than 10 in the synthetic set's hand 1 (8.7 in hand 2, whose tight writers set words closer).

## Model

```
rows (T, 4)
  -> convolution: 64 filters over 7 rows, stride 3, zero padding 3, ReLU        T' = (T - 1) / 3 + 1
  -> 3 x bidirectional LSTM, 128 cells each way, 64 in the first runs (gates i, f, g, o)
  -> linear to 96 outputs, log-softmax                                           output 0 is the blank
```

Training (the section "Training" below has every setting): CTC loss, AdamW, batches of 256 units of
like length, dropout 0.1 between LSTM layers. The first runs used a one-cycle learning rate to 0.003
and PyTorch's own starting weights; CTC emitted only blanks for about the first 1,000 steps, then
the error fell fast. `--warm N` grows the longest unit from 6 characters to 48 over the first N
steps; in the one run that used it, it did not shorten that start.

## The package and `model.bin`

`packages/recognizers/<id>/package.yaml` is a manifest like a widget's, with `type: recognizer`
and one artifact, `model.bin`. Little-endian throughout:

| offset | size | field |
|---|---|---|
| 0 | 8 | magic: `GRMHWR`, 0, 1 |
| 8 | 4 | u32 n: the header's length |
| 12 | n | header: UTF-8 lines `key=value`, padded with newlines so the weights start at a multiple of 4 |
| 12 + n | ... | the weights, in the order below, with no headers between them |
| ... | `lexicon` | the word list: UTF-8, one word per line, most frequent first |
| ... | `lm` | the language model file (`lm.py`'s, "Reading" below), when the header names one |

Header keys: `format` (1), `features` (the feature spec's version, 1), `step`, `n_features`, `conv`,
`kernel`, `stride`, `hidden`, `layers`, `n_out`, `dtype` (`f32` or `f16`), `alphabet` (the
characters of outputs 1 and up as hexadecimal code points, separated by spaces), `lexicon` (its
length in bytes, 0 for none), and `lm` (the language model's length in bytes) when the model carries
one (`export.py --lm FILE`): the package's one artifact then holds all the device reads, and a model
without one is the file it always was. A reader refuses a file whose size is not exactly what the
header implies, a carried language model that is not one, and a `format` or `features` it does not
know.

Weights, row-major:

1. the convolution: `[conv][kernel][n_features]`, then its bias `[conv]`
2. for each layer, forward then backward: `w_ih [4 x hidden][inputs]`, `w_hh [4 x hidden][hidden]`,
   `b [4 x hidden]` (the two biases of the training framework, added)
3. the output layer: `[n_out][2 x hidden]`, then its bias `[n_out]`

`export.py`'s `read_model` and `run` are this section as code, without the training framework. The
recommended model's weights are 4.05 MB at 32-bit floats and 2.03 MB at 16-bit (1,012,640 numbers:
the training framework's two LSTM biases are stored as one); with the header and the word list
(166,196 bytes) `model.bin` is 4,217,188 bytes at f32 and 2,191,908 at f16. The first runs' model
was 1.1 MB and 0.56 MB, plus the word list. `package.yaml`'s description names the sources the run
and the runs it started from (`--init`, a run's name or a `.pt` file in a run's folder) or
averaged (`average.py`) trained on, read from their `args.json`. A run on the way without one (a1
and a2 came before `train.py` wrote it) records no sources: `export.py` then names those the later
runs record and warns, and the others are added by hand.

`fixtures/tiny/` is the runtime's test: a model of random weights (9.8 KB), three units of ink and
what `run` gives for them (the frame, every feature row, the best output per frame, the first and
last frame's log-probabilities, `decode.confidence`). It needs no trained weights and no font.

## Training data

Only data the project may train on and ship the result of, commercial use included:

- **Synthetic ink** (`synth.py`). Text set in single-line fonts, whose glyphs are pen paths and not
  outlines, then bent: slant, width, letter and word spacing, taller or shorter ascenders, a
  drifting and waving baseline, each letter a little off in size, place and angle, lowercase
  letters joined, dots and bars added after the word, rounded corners, the pen's sampling distance
  and noise, a stroke now and then split or drawn backwards.
- **The joined hand** (`synth.py` hand 2, `cursive.py`; `train.py --joined P` writes a share P of
  the font units in it). Fonts rarely write
  like a joined adult hand, so hand 2 adds what they lack, from the common school and adult forms
  of joined writing and not from anyone's ink. Each choice is made per writer with a probability,
  holds for the whole unit, and keeps hand 1's choice as one of its outcomes:
  - about a third of writers keep the font's letters, a third swap a share of their lowercase
    letters for joined forms, a third swap most of them;
  - joined forms of all 26 lowercase letters, with variants: looped and stick ascenders (b, d, h,
    k, l, a narrow loop for l), the looped e, f with two loops or one, looped and hooked
    descenders (g, j, y, z), the shouldered and the arched r, the pointed and the round s, the
    looped and the plain z, ovals (a, c, d, g, o, q) reached over the top or cut into;
  - letters joined more often (most pairs in a joined hand), capitals sometimes joined to the next
    letter, by curved connecting strokes that leave a letter the way the pen moved and arrive
    along the next letter's first stroke (straight lines for a fifth of writers, as in hand 1);
  - entry strokes before a word's first letter and exit strokes after its last;
  - dots, bars and crosses made at once (the pen lifts and comes back) or after the word;
  - word gaps measured on the ink between baseline and x-height, from wide down to touching and,
    rarely, two words in one stroke; for some writers hand 1's gaps by the font's advance.
  Hand 1 is unchanged: for a seed it writes the same strokes as before hand 2 existed. The test
  sets in every training report stay in hand 1.
- **Fonts**: 30 faces from a public collection of single-line SVG fonts at a pinned commit
  (`fetch_data.py` lists them with their SHA-256). 28 name the SIL Open Font License in their
  metadata, each derived from a font the file names: the 27 EMS faces and Twin Sans (Keith
  Packard, 2023), which is derived from Hershey Sans. The other 2 are Hershey fonts (Sans and
  Script, 1-stroke), whose notice allows any use, commercial included, and asks that Dr. A. V.
  Hershey (U.S. National Bureau of Standards) and James Hurt (Cognition, Inc.) be credited with
  the font data; Twin Sans carries that data too. The fonts are fetched, not copied into this
  repository. Blackletter and doubled-line faces and a face of unclear origin are left out. Before
  weights are published, each face's upstream license is to be confirmed once more and a face that
  cannot be confirmed dropped.
- **Text**: 21 books in the public domain in the United States, for running English, a word list
  with counts, and generated numbers, dates, list marks and meaningless strings. Each book is
  pinned in `fetch_data.py` by its size and SHA-256, as the fonts are: a book whose bytes changed
  at Project Gutenberg is refused, not written, and the fetch stops, naming it and saying whether
  its own text changed or only the header or license around it, so every training run and every
  rebuild of the language model reads the same text. A book changed or added after the fetch is
  refused too: `data.py` (the training sources and the test sets) and `lm.py` check the folder
  against the pins before they read it. The pins are the copies every model so far
  trained on (fetched on 2026-12-11; Project Gutenberg served the same bytes on 2026-12-15).
- **Real characters** (`uji.py`): the UJI Pen Characters set, version 2, under CC BY 4.0: 11,640
  characters written one at a time by 60 people, as pen paths with a baseline. A writer's
  characters set side by side make unjoined words in a real hand. The set's own 20 test writers
  are a test set here. Six of its 40 training writers (`uji.VAL_WRITERS`, from both of the set's
  sites) are a validation set; the other 34 can be mixed into training (`train.py --mix`). Runs a1
  and a2 came before this split and trained on all 40.
  Credit: F. Prat, M. J. Castro, D. Llorens, A. Marzal and J. M. Vilar, UJI Pen Characters
  (Version 2), UCI Machine Learning Repository, 2008, https://doi.org/10.24432/C5FG8S.
- **Real handwriting** (`unipen.py`): UNIPEN train_r01_v07 (International Unipen Foundation,
  1999): isolated characters, isolated printed, cursive and mixed words, and lines of free text,
  as pen paths, by several hundred writers on many tablets. `fetch_data.py --unipen` fetches it
  from its Zenodo record (https://doi.org/10.5281/zenodo.1195803), checks it by SHA-256 and writes
  its conditions of use beside it (`DATA/unipen/TERMS.txt`). The release's notice grants use for
  research and forbids distributing the data for commercial purposes; its conditions of use allow
  training a recognizer that is then sold (II.b), ask for the UNIPEN logo in that product's
  documentation (II.c), forbid commercial use of the data itself, its text and its coordinates
  (II.a), and ask that no writer or contributing organization be named (II.d). The Zenodo record's
  license field reads CC BY 4.0. Here it is used privately, to train and to measure, and never
  redistributed; a product with a model trained on it shows the UNIPEN logo in its documentation.
  A publication names the release (UNIPEN Train-R01/V07) and cites I. Guyon, L. Schomaker,
  R. Plamondon, M. Liberman and S. Janet, UNIPEN project of on-line data exchange and recognizer
  benchmarks, ICPR 1994, pp. 29-33.
- **Donated handwriting** under CC0, when there is some: `prompts.py` makes the sheets a writer
  copies, `collect.py` turns the written notebook into labeled ink. w01's sheets (set 1) are a
  test; a later writer's (set 2) train the `donated` source but for a held-out slice ("Real
  handwriting").

Left out on purpose: every research set of online handwriting licensed for non-commercial use only
(UNIPEN's conditions allow training a recognizer that is sold, II.b above), models trained on them,
and ink generated by models trained on them. That holds for evaluation too.

Three fonts (EMSTech, EMSNeato, EMSQwandry), two books, the UJI set's 20 test writers and UNIPEN's
validation and test writers are never trained on. Every report of a training run measures, on the
held-out books' text, the training fonts, the held-out fonts and words in the UJI test writers'
characters, and (once `unipen.py --build` has run) UNIPEN's validation writers' cursive words and
lines of text. UNIPEN's test writers were read in round 2, to report and never to choose ("Results"
lists each time); the owner retired the set on 2026-12-15, and `unipen.py` refuses to load it. Its
people stay out of training and validation, so the split stays as it was.

### What a model trained here owes when it ships

The recommended model ("Results") was trained on the first four sources below. SCOWL is the
language model's word list ("Reading"), and w01's sheets are only measured.

| Source | Used for | Terms | Owed when the model ships |
|---|---|---|---|
| 27 single-line fonts (`fetch_data.py`): 25 under the SIL Open Font License (24 EMS faces, and Twin Sans by Keith Packard, derived from Hershey Sans), 2 Hershey fonts | the synthetic ink; 3 more EMS faces are only measured | the SIL Open Font License, as each face's file states with its author; the Hershey notice allows any use, commercial included | credit to Dr. A. V. Hershey (U.S. National Bureau of Standards) and James Hurt (Cognition, Inc.) for the Hershey font data, which the 2 Hershey faces and Twin Sans carry. Each face's upstream license is confirmed once more before weights are published, and a face that cannot be confirmed is dropped. |
| 21 books in the public domain in the United States | the text the synthetic ink and the UJI words are written in (19 books); the language model's n-grams (17); `model.bin`'s word list (the 20,000 commonest words of the 19) | public domain | nothing |
| UJI Pen Characters, version 2 | training (34 writers); validation (6); the 20 test writers are only measured | CC BY 4.0 | credit: F. Prat, M. J. Castro, D. Llorens, A. Marzal and J. M. Vilar, UJI Pen Characters (Version 2), UCI Machine Learning Repository, 2008, https://doi.org/10.24432/C5FG8S |
| UNIPEN Train-R01/V07 | training (the units of 543 people: cursive and other words, lines of text, and characters written alone); the 86 validation people (70 with joined writing) are only measured; the 65 test people were measured in round 2, and the set is retired | its conditions of use (`DATA/unipen/TERMS.txt`): training a commercial recognizer is allowed (II.b); the data itself, its text and its coordinates, is not used commercially or passed on (II.a), so its labels never go into a language model or a word list; no writer or contributing organization is named (II.d) | the UNIPEN logo in the product's documentation (II.c). A publication names the release (UNIPEN Train-R01/V07) and cites I. Guyon, L. Schomaker, R. Plamondon, M. Liberman and S. Janet, UNIPEN project of on-line data exchange and recognizer benchmarks, ICPR 1994, pp. 29-33. |
| SCOWL 2020.12.07, sizes 10 to 50 | the language model's word list (`en.lm`) | any use, with its notices | its copyright and permission notices and those of WordNet 1.6, VarCon and Ispell in the supporting documentation (`Copyright`, kept by `fetch_data.py`) |
| Donated sheets (`prompts.py`, `collect.py`) | w01 (set 1): measured only, the test; a later writer (set 2): training, but every 6th row held out for validation | CC0 | nothing |

## First runs

5,000 steps of 256 units each (1.28 million units, made as it trains), about 30 minutes on an Apple
GPU. Character error rate by CTC's best path, 2,000 units per test set:

| Run | Training units | Training fonts | Held-out fonts | Real characters, 20 held-out writers |
|---|---|---|---|---|
| a1 | fonts only | 4.2% | 15.9% | 17.3% |
| a2 | 70% fonts, 30% real characters of 40 other writers (`--real 0.3 --warm 1500`) | 6.6% | 15.5% | 7.2% |

The real-character words are unjoined, and in a2 the training and test words are put together the
same way from different people's characters. Both trained on shorter units than they were
measured on (Round 2 checks, below).

Measured afterwards on UNIPEN's validation writers (86 people, all 26,130 of their units, best
path), neither run having seen UNIPEN: joined writing (cursive words and lines of text of 70
people, 106,801 characters) a1 39.6%, a2 33.6%; all units a1 41.1%, a2 34.8%.

## UNIPEN

`unipen.py --build` reads the release once (about a minute) into `DATA/unipen/units/` and fixes the
writer split in `DATA/unipen/split.json`. The release's writer ids name sessions, not people: one
source gives each session of a writer its own id and releases the same isolated characters again
under each, and others give a writer's second session a numbered suffix. So the split is by
person (`unipen.person_key`, version 2): each id is placed by the SHA-256 of the id, 80% training,
10% validation, 10% test, and a person whose ids fall on different sides goes, with all of them, to
the first of training, validation and test among them. The rule also joins ids it cannot tell
from one person's (at least two such groups in this release hold several hands), which costs only
the split's evenness. The file is kept once made, so the split is the same every time; the build
itself gives the same bytes every time. `unipen.py` describes the format as it is read and every
rule below.

The first split (version 1, by writer id, until 2026-12-15) put 8 ids on another side than other
ids of the same person. 691 of its validation and test units (404 and 287 isolated characters)
were the same ink as training units, and 97 validation and 165 test units of joined writing were
written by 3 people whose other sessions were in training. `unipen.py --build --resplit` turned it
into version 2 without moving a training id (3 ids went from validation to training, 4 from test
to training, 1 from test to validation; the old file is kept as `split-v1.json`), so the runs
trained on version 1 (r1a to r3c, "Results") saw no validation or test person of version 2. The
same ink on two sides of version 2 is left only in 45 units of 2 to 10 points (dots, commas,
apostrophes, short strokes, written alike by different people), none of them joined writing.

A unit is one labeled segment: a character, a word or a line of text, its pen-down strokes turned
so that y grows downward (every source of the release stores y growing upward; `--build` prints two
checks per source), its late i dots and t bars moved back to the ink they lie on, and its label in
printable ASCII. Categories and units per split (version 2), from 694 people as `person_key`
groups them (718 writer ids) with units:

| category | what | train | val | test |
|---|---|---|---|---|
| digits | an isolated digit | 11,909 | 2,508 | 1,536 |
| upper | an isolated capital | 24,103 | 2,631 | 1,335 |
| lower | an isolated small letter | 50,955 | 8,577 | 1,827 |
| symbols | an isolated mark | 12,745 | 2,042 | 914 |
| cursive | a cursive or mixed word, letters only | 56,411 | 8,312 | 7,545 |
| words | another word: printed, or with digits or marks | 8,036 | 755 | 765 |
| text | a line of free text | 8,861 | 1,305 | 1,531 |
| all | | 173,020 | 26,130 | 15,453 |
| people | | 543 | 86 | 65 |
| people with joined writing (cursive, text) | | 418 | 70 | 50 |

`counts.json` holds these, and the writer ids per split (566, 87 and 65).

Left out, and counted in `DATA/unipen/counts.json`: 802 segments marked BAD (illegible), 1,585
that are only a ligature (one source's own label for the stroke joining two letters), 2 whose
delineation names no ink, 2,531 words and lines of sources whose words are mostly not English
(German sentences, German words, German place names and random letter strings; their characters
stay), and 2,407 segments of text written on more than one line (a unit is at most a line; most are
lists whose words are also word segments). No label has a character outside the alphabet.

`train.py --mix fonts=0.5,uji=0.2,unipen=0.3` draws 30% of the training units from the training
writers (lines of up to 48 characters, as the synthetic text, each a little slanted, widened and
turned; `--unipen U` is the short form, Training below), `--unipen-cats` limits the categories, and
`best.pt` is the step with the lowest error on the validation writers' joined writing (`--select
auto`, the default, once the units are built). `evaluate.py --unipen val` prints every category,
`joined`, `all` and each kind of writing: `kind:characters` (upper, lower, symbols), `kind:digits`,
`kind:words` (cursive, words) and `kind:lines` (text). Some labels do not match their ink (a
lowercase b labeled B, a $ of which only the bar was segmented): many character segments are of
unchecked quality, and they are kept as the release gives them.

## Training

`train.py --help` lists every setting. The defaults:

| Setting | Default | What it does |
|---|---|---|
| `--steps`, `--batch` | 5000, 256 | updates, and units in each |
| `--lr`, `--sched`, `--warmup`, `--lr-end` | 0.003, cosine, 300, 0.02 | the rate climbs in a straight line from 0 to `--lr` over `--warmup` steps, then falls along a cosine to 2% of it at the last step. `--sched onecycle` is the first runs' schedule, step for step (the rate and Adam's first beta); `constant` holds `--lr` after the climb. The rate is a function of the step alone, so a resumed run goes on where it stopped. |
| `--clip` | 5 | the gradient's norm is held to this (0: not held) |
| `--wd` | 0.0001 | AdamW's weight decay |
| `--ema` | 0.999 | weight averaging: an exponential average of the weights, its decay growing as (1 + step) / (10 + step) up to this. The average is what is measured and saved; 0 measures and saves the raw weights. |
| `--forget-bias`, `--ortho` | 1, 1 | the LSTMs start with their forget gates leaning open and orthogonal recurrent weights. `--torch-init` is PyTorch's own start, as in a1 and a2. The runtime does not see either. |
| `--eval-every`, `--test`, `--val`, `--select` | 500, 2000, 2000, auto | when to measure, the units in each test and validation set, and the set best.pt is chosen on (below) |
| `--mix` | `fonts=0.7,uji=0.3` | the training sources and their shares (below). `--real R`, the first runs' flag, is `--mix fonts=1-R,uji=R`. |
| `--joined` | 0 | the share of the `fonts` source's units written in `synth.py`'s joined hand (hand 2); at 0 the stream is the one before hand 2 existed |
| `--chars-kinds`, `--chars-gap`, `--chars-uji` | `lone=0.25,spaced=0.4,digits=0.35`, `0.15,0.8`, 0.3 | the `chars` source's kinds of unit and their shares, its spaces (x-heights beyond the writer's gap between letters) and its share in UJI writers' characters (Sources below) |
| `--unipen-chars-cats`, `--unipen-chars-even` | all four, 0 | the `unipen_chars` source's categories (`digits`, `upper`, `lower`, `symbols`), and 1 to draw each category as often as the others in place of as the release holds them |
| `--donated` | `w02` | the writers whose donated sheets the `donated` source trains on, comma separated; their held-out rows are `donated_val`, and a test writer (w01) is refused |
| `--aug`, `--aug-sources`, `--aug-*` | 0.5, all | the share of each source's units bent for real pens, and how far (below) |
| `--resume` | | go on from `last.pt`: the run's own settings from `args.json`, and any flag given again over them (a larger `--steps` makes it longer: the cosine is laid over the new length, so a finished run's rate rises again) |
| `--init RUN` | | start from another run's `best.pt` (or a `.pt` path), with its sizes: a second stage on other data |
| `--conv --kernel --stride --hidden --layers --dropout` | 64 7 3 64 3 0.1 | the network's sizes, data in `model.bin` |

A run writes `DATA/runs/NAME/`: `args.json` (every setting, the commit, the parameters and
multiply-adds per character, and each resume), `log.jsonl` (one line per evaluation: the rate,
the loss, the gradient's norm, the share of time spent waiting for data, each set's error), `last.pt`
(the averaged and the raw weights and the optimizer: what a resume needs) and `best.pt` (the
weights `evaluate.py`, `uji.py` and `export.py` read). A name that exists is refused unless
`--resume`.

### Measuring, and the checkpoint kept

Every `--eval-every` steps the averaged weights are measured by CTC's best path on:

| Set | What | Role |
|---|---|---|
| `fonts_seen` | the training fonts, the held-out books' text | how well it fits |
| `fonts_held` | the three held-out fonts, the held-out books' text | a guard |
| `uji_test` | words in the characters of the UJI set's 20 test writers | a guard |
| `uji_val` | words in the characters of its 6 validation writers | chooses `best.pt` when there is no UNIPEN |
| `unipen_val` | the UNIPEN validation writers (`unipen.py`) | chooses `best.pt` |
| `chars_held` | the `chars` source's units in the three held-out fonts: characters alone and apart, numbers | reported |
| `unipen_val_chars`, `unipen_val_digits` | the UNIPEN validation writers' characters written alone: capitals, small letters and marks in equal parts, and digits | reported |
| `donated_val` | the held-out rows of the `--donated` writers' sheets, when the mix names `donated` | personal validation |

`best.pt` is the step with the lowest error on `--select`: `auto` is `unipen_val` when `unipen.py`
gives one, else `uji_val`. The guards are reported at every step and never chosen on (the first
runs chose on the held-out fonts, a test set), nor are the three sets of characters (`--kinds 0`
leaves them out). Between runs, the measure is the UNIPEN validation writers' error, by best path
and by beam; a run whose held-out fonts or UJI test writers are more than 2 points worse than the
best run so far is not taken. w01's sheets are a test: `train.py` does not read them (the
`donated` source refuses w01), and runs are not chosen on them.

### Sources

`data.py` holds the sources. Each gives one unit at a time as strokes in page pixels, its text, and
each stroke's word number when it knows it.

- `fonts`: training text in one of the 27 training fonts (`synth.py`), a share (`--joined`) of it in
  the joined hand.
- `uji`: training text in the separately written characters of one of the 34 UJI training writers.
- `unipen`: real writing of the UNIPEN training writers, through `tools/hwr/unipen.py`: either its
  `train_source(data, cats)` and `validation(data, n, seed)`, or its reader (`load`, `sample`,
  `bend`, `JOINED`), which `data.py` adapts. A real unit longer than the current limit is passed
  over, not cut. `--unipen-cats cursive,text` keeps to some categories. The validation set is
  every unit of the validation writers' joined writing (cursive words and lines of free text); the
  test writers are not read by training.
- `chars`: characters written alone or apart, and numbers (`text.chars_sample`, `data.Chars`), in
  a training font or, for a share `--chars-uji` (0.3), in the characters of a UJI training writer.
  Three kinds of unit (`--chars-kinds`): `lone`, one character; `spaced`, 2 to 16 characters each
  written apart (`a B 7`, `3 1 4`), half the units of one class; `digits`, one to three numbers
  (dates, times, prices, decimals, counts, measures, sums) joined by a space, a comma, a dash or a
  slash. Characters are drawn by class: small letters 0.3, capitals 0.3, digits 0.25, marks 0.15.
  A space is the writer's own gap between letters and a width drawn for the unit between the two
  values of `--chars-gap` (evenly on a log scale): the tight spacing of a hand writing characters
  apart, closer than the word spaces of the other sources. A font's gap between letters is
  measured (`synth._spacing`: the median ink gap between pairs of small letters, capitals and
  digits set by the font's advance) and the unit is written with the joined hand's spacing
  (`synth.ink(..., gap=)`, hand 2) on all of the ink, no letters touching; a UJI unit's space
  is the writer's gap between letters and that width (`uji.compose(..., space=)`).
- `unipen_chars`: the UNIPEN training writers' characters written alone, one a unit, bent as the
  `unipen` units are; `--unipen-chars-cats` keeps to some of `digits`, `upper`, `lower` and
  `symbols`. A unit whose ink is a validation unit's (`unipen.ink_key`) is left out, and `train.py`
  prints how many. The release holds 99,611 such units after that (small letters 51%, capitals
  24%, marks 13%, digits 12%); they are drawn in those shares, or with `--unipen-chars-even 1`
  each category as often as the others. None of its labels goes into a language model or word
  list.
- `donated`: the rows of donated sheets (`collect.py`'s `DATA/real/WRITER.jsonl`) of the writers
  `--donated` names (w02 by default), but the held-out slice ("Real handwriting"), which is
  `donated_val`. A test writer (w01, `data.TEST_WRITERS`), a row of set 1 and a row whose text is
  not its set's row in `prompts.py` are refused. A row longer than the current limit is passed over,
  and as no row of set 2 is shorter than 15 characters, `--warm` with `donated` alone in the mix is
  refused (the stream would wait for a unit of 6 characters forever). The other sources' units are
  held to 1,200 points (`data.MAX_T`); a donated row is not, as a joined hand can take more to write
  a line of the sheets (at most 32 characters) and the source is too small to spare its longest
  rows. Its own bound is 2,400 points, 75 a character for the sheets' longest line (32
  characters): three times `cost.py`'s 25, where UNIPEN's training writers' lines of text of 15
  characters or more take 46.2 at the most. A row over it is left out, and `train.py` prints how
  many.

The `chars` and `unipen_chars` sources' dots are never left out by the bending (`--aug-drop`): a
lone i without its dot is not an i, nor a colon without its upper dot.

The shares in `--mix` are scaled to add up to 1: `--mix fonts=0.4,uji=0.2,unipen=0.4`, or with
the characters `--mix fonts=0.2,uji=0.1,unipen=0.55,chars=0.1,unipen_chars=0.05`. The flags
`--real R` and `--unipen U` give the same as `--mix fonts=1-R-U,uji=R,unipen=U`, and `--select
unipen` the same as `--select unipen_val`.

### Augmentation for real pens

`augment.py` bends a share (`--aug`, 0.5) of the units of the sources in `--aug-sources` (all six)
before `features.py` reads them, so the feature spec and the runtime do not change. Lengths are in
the unit's scale s; each unit draws its own amount of each change between none and the strength,
as a writer would; a strength of 0 turns that change off. `preview.py --aug 1` (with `--source uji`
for the real characters) draws what it does.

| Flag | Default | Change |
|---|---|---|
| `--aug-slant` | 0.12 | shear x -= k y, k from a normal of this deviation (about 7 degrees) |
| `--aug-size` | 0.12 | letters grow and shrink along the line, heights times 1 plus up to this, in a slow wave |
| `--aug-aspect` | 0.1 | the width times exp of a normal of this deviation |
| `--aug-wander` | 0.1 | the baseline rises and falls by up to this, in a slow wave along the line |
| `--aug-rotate` | 2.5 | the unit turned by a normal of this many degrees |
| `--aug-spacing` | 0.015,0.1 | the pen's sampling distance, drawn per stroke between the two and changing along the stroke as a hand speeds up and slows down |
| `--aug-jitter` | 0.006 | noise on every sampled point, up to this deviation |
| `--aug-drop`, `--aug-drop-len` | 0.3, 0.15 | up to this share of the dots over the letters left out: strokes shorter than `drop-len` well above the middle line. Marks on the baseline (periods, commas) say something and stay, and so do bars: a t without its bar would teach the network that a bare stem may be a t. |
| `--aug-join`, `--aug-join-reach` | 0.6, 1.0 | up to this share of the pen lifts inside a word drawn as a joining stroke that sags below the straight line, when the pen moves on to the right by less than the reach. Never across a word's gap; a source that does not know its words gets half the reach. This turns the UJI writers' separate characters into joined words. |
| `--aug-split` | 0.03 | strokes broken in two where the pen skipped |

### What a size costs

`cost.py` prints the parameters and the multiply-adds per written character for any sizes:
per frame, the convolution's `conv * kernel * n_features`, each layer's
`2 * 4 * hidden * (inputs + hidden)` (inputs `conv` for the first, `2 * hidden` after) and the
output's `n_out * 2 * hidden`, times 25 rows per character divided by the stride. 25 is near the
high side: `--measure DATA` counts 24.5 for synthetic ink and 21.4 for words in UJI characters, and
UNIPEN's validation writers' joined writing has 21.0, so on real joined writing each figure below
is about 84% as much. (This said 18.1 until 2026-12-15: the validation writers' lines of text
alone.) `train.py` writes the figure into `args.json` and every
checkpoint.

| conv | stride | hidden | layers | parameters | f16 model | multiply-adds per character |
|---|---|---|---|---|---|---|
| 64 | 3 | 64 | 3 | 279,456 | 0.56 MB | 2.30 M (a1, a2) |
| 64 | 3 | 96 | 3 | 590,240 | 1.18 MB | 4.88 M |
| 64 | 3 | 160 | 2 | 938,912 | 1.87 MB | 7.78 M |
| 64 | 3 | 128 | 3 | 1,015,712 | 2.03 MB | 8.41 M |
| 64 | 3 | 96 | 5 | 1,035,680 | 2.06 MB | 8.57 M |
| 96 | 3 | 128 | 3 | 1,049,408 | 2.09 MB | 8.69 M |
| 64 | 4 | 128 | 4 | 1,410,976 | 2.81 MB | 8.77 M |
| 128 | 3 | 256 | 4 | 5,574,368 | 11.13 MB | 46.31 M |

### The grid planned before the rounds

What was run, and where it left this plan, is in "Results".

Error on real writing is first a question of data and then of size: a1 and a2 have the same size
and differ only in data, and the UJI test writers went from 17.3% to 7.2%. Joined writing in lines,
which no source had before UNIPEN, is the largest gap left. So the data comes first, at the cheap
size, and the sizes after, on the best data:

1. **Data, at 2.3 M (64 x 3), 10,000 steps each, best.pt on `unipen_val`.** `--mix` with UNIPEN at
   0.3 and 0.5 (UJI 0.2, fonts the rest), each with `--aug 0.5` and `--aug 0`: four runs. This says
   whether UNIPEN carries the real-writing error and whether the bending still helps once real
   joined writing is in the mix. Fonts stay in every run: they hold the numbers, marks and capitals
   a handwriting set has few of.
2. **Sizes, on the winning data, 20,000 steps each, `--ema 0.9995`.** At or under 10 M per
   character: 96 x 3 (4.9 M), 128 x 3 (8.4 M), 96 x 5 (8.6 M) and 128 x 4 at stride 4 (8.8 M). Width
   at a fixed depth is the plainest measure of what capacity buys; 96 x 5 against 128 x 3 is depth
   against width at one cost; stride 4 asks whether 6.25 frames a character (2.5 for the smallest
   characters, enough for CTC's blank between doubled letters) lose accuracy, which would pay for
   a fourth layer. For 128 cells, `--lr 0.002` and `--dropout 0.2`: larger LSTMs train better at a
   lower rate, and the real writers in the mix are few enough to be learned by heart.
3. **The ceiling, with no limit:** 256 x 4 with 128 filters (46 M per character), `--lr 0.001`,
   30,000 steps. It shows what the 10 M limit costs; it is not a model for the device.
4. Then the schedule's length: the best run at or under 10 M resumed (`--resume --steps 40000`)
   while `unipen_val` still falls.

Every run reports its multiply-adds per character; the recommended model is the best one at or
under 10 M, and the ceiling is reported beside it. Time: a 3,000-step run of the 2.3 M size takes
about 37 minutes beside another run on an Apple GPU (Round 2 checks); the larger sizes take longer
by less than their arithmetic, as a small LSTM leaves the GPU partly idle, so time the first
3,000 steps of each before planning the rest.

### Round 2 checks

Same seed (1), `--workers 6`, two runs sharing an Apple GPU, the 2.3 M size. Character error
rate by CTC's best path; 2,000 units for each synthetic and UJI set (the same units in the old and
the new code). UNIPEN: the validation writers' 9,617 joined units (8,312 cursive words, 1,305
lines; version 2 of the split, measured again on 2026-12-15); no run here trained on UNIPEN.

1,000 steps, the first runs' defaults (the code before this round) against the new ones: both
still emit only blanks (error 99.7% to 100% on every set). CTC leaves that start between steps
1,000 and 1,500 in every run so far, and a 1,000-step schedule has lowered its rate before then.
So the comparison was run to 3,000 steps, with two steps between:

| Run | What changed | Training fonts | Held-out fonts | UJI test writers | UJI validation writers | UNIPEN validation, joined |
|---|---|---|---|---|---|---|
| t3k-old | the code before this round, its defaults (fonts only) | 12.2% | 22.8% | 19.4% | 20.6% | 43.47% |
| t3k-plain | this code: `--mix fonts=0.7,uji=0.3`, the first runs' trainer (`--sched onecycle --torch-init --ema 0 --aug 0`) | 14.5% | 23.7% | 11.5% | 10.7% | 41.65% |
| t3k-noaug | and the new trainer: warmup and cosine, open forget gates and orthogonal start, weight averaging (`--aug 0`) | 14.0% | 22.1% | 11.4% | 10.0% | 40.30% |
| t3k-new | and the augmentation: the new defaults | 13.3% | 20.5% | 11.6% | 9.7% | 38.19% |
| a2, for reference | 5,000 steps, first runs' trainer, 70/30 mix of 40 UJI writers | 6.6% | 15.5% | 7.2% | trained on | 33.60% |

Each change lowers the UNIPEN error, which is real joined writing none of these runs saw: the mix
by 1.82 points, the trainer by 1.35, the augmentation by 2.11; 5.28 in all at the same step.
The guards improved too: held-out fonts by 2.4 points, the UJI test writers by 7.9 (that one is the
mix's, as in a2). t3k-plain cycled the learning rate but not Adam's first beta, which the first
runs' schedule also cycled; `--sched onecycle` now does both, step for step.

The stream the first runs trained on left out the longest units. A worker makes 2,048 units, drops
those over 1,200 rows and cuts the rest, sorted by length, into batches of 256; with even one
dropped, the last batch (the 255 longest) was not used. 0.79% of units are over 1,200 rows, so
every pool lost its longest batch: the first runs trained on units of 10.3 characters on average,
where the test sets hold 13.1. The stream now keeps every unit. A step therefore holds about a
quarter more characters and takes 1.7 to 2 times the GPU time of a first-runs step (0.33 to 0.35
seconds against 0.59 to 0.73 alone, the same loop on each stream's batches); a 3,000-step run took
37 minutes beside another run. The loop itself costs the same as before, and no step waits for data
(`data_wait` in the log, under 4%).

### The joined hand, a first check

1,500 steps, seed 1, 6 workers, the same test sets (in hand 1), the first runs' trainer. From
random weights 1,500 steps end inside CTC's blank-only start, near 95% on every set for both hands,
which compares nothing. From a1's weights (then through a wrapper; `train.py --init a1` does it
now), 1,500 more steps:

| Font units (`--joined`) | Training fonts | Held-out fonts | Real characters, 20 held-out writers | Held-out fonts in hand 2 |
|---|---|---|---|---|
| hand 1 (0) | 3.2% | 14.5% | 16.6% | 18.2% |
| half and half (0.5) | 3.6% | 14.9% | 14.7% | 12.8% |
| hand 2 (1) | 4.3% | 16.3% | 15.3% | 12.4% |

The last column is evaluate.py `--hand 2 --n 1000`: the held-out fonts and text written in the
joined hand. Half and half keeps hand 1's sets within half a point and reads the joined hand as
well as hand 2 alone does.

### Round 2 baseline

Run a2 (the 2.3 M size, 5,000 steps, the first runs' trainer and data), measured once on every
set after the four lanes of this round were merged, so later runs compare with it. Character
error rate by CTC's best path and by the beam with `en.lm` at the constants in its header (beam
64, prune 0.0001, alpha 0.7, beta 2.5, oov 3), on the same output of the network:

| Set | Units | Characters | Best path | Beam |
|---|---|---|---|---|
| UNIPEN validation writers, joined (cursive words and lines of text) | 9,617 | 106,801 | 33.60% | 22.74% |
| UNIPEN validation writers, every category | 26,130 | 124,033 | 34.84% | 25.81% |
| UJI, 20 held-out writers, held-out text (a guard) | 2,000 | 27,776 | 7.23% | 3.27% |
| held-out fonts, held-out text (a guard) | 2,000 | 26,394 | 15.52% | 6.50% |
| training fonts, held-out text | 2,000 | 26,464 | 6.61% | 3.28% |

On UNIPEN's validation writers the beam lowers the error on every kind of unit of more than one
character (cursive words 36.73% to 24.45%, lines of text 31.01% to 21.32%) and raises it on
isolated capitals (56.52% to 62.18%) and marks (65.72% to 80.80%): a character on its own is not
language, and the model and the word list pull it toward a lowercase letter. The UNIPEN numbers
here are on version 2 of the split (measured again on 2026-12-15; "UNIPEN"). UNIPEN's test writers
were read at several model states in round 2 ("Results") and the set was retired by the owner on
2026-12-15; its numbers are no longer reported. a2 trained on the
UJI validation writers (`uji.VAL_WRITERS`), so its `uji_val` is not a measure. The smoke run of
the merged code (`smoke300-all`: `--mix fonts=0.4,uji=0.2,unipen=0.4 --joined 0.5`, 300 steps)
drew every source and both hands, evaluated, saved, resumed and exported; at 300 steps it is
still in CTC's blank-only start, as every run is before step 1,000.

Commands: `evaluate.py --data DATA --run a2 --lm DATA/lm/en.lm` (the three test sets),
`--unipen val` and (until it was retired on 2026-12-15) `--unipen test` added to it for UNIPEN.

## Reading

`decode.py` turns the network's output into text, and `lm.py` makes and reads the language model
and word list it weighs. Both are written for the runtime to follow line by line.

**Best path.** The most likely output at each frame, repeats merged, blanks dropped. It is what
`evaluate.py` measures without `--lm`.

**Beam search.** A CTC prefix beam search. A hypothesis is a prefix, the text read so far, with
three numbers: `b` and `c`, the log-probabilities of the network's paths that give the prefix and
end in a blank or in its last character, and `prior`, what the text itself has earned. Its score
is `log(exp(b) + exp(c)) + prior`. The search starts from the empty prefix with `b = 0`,
`c = -inf`, `prior = 0`. At each frame, with `y(k)` the frame's log-probability of output `k` and
`+=` meaning `x = log(exp(x) + exp(v))`:

1. The characters tried are those with `y(k) >= log(prune)`.
2. For each prefix `p` in the beam, into the next beam:
   - `p` by a blank: `b(p) += log(exp(b) + exp(c)) + y(0)`;
   - `p` with its last character `l` held: `c(p) += c + y(l)`;
   - `p + k` for each character `k` tried: `c(p + k) += y(k) + b` when `k` is `p`'s last
     character (a doubled letter needs a blank between), else `+= y(k) + log(exp(b) + exp(c))`.
     A prefix new to the next beam gets `prior(p) + alpha * LM(k | p) + beta + word(p, k)`.
3. The `beam` prefixes of highest score are kept.

After the last frame each prefix gets `alpha * LM(end | p)` and the word list's cost for its last
word, and the prefix of highest score is the reading.

**The language model.** `LM(k | p)` is the natural-log probability of symbol `k` after the last
`order - 1` symbols of the edge followed by `p`. There are 96 symbols: 0 is the edge of a unit (its
start, as context, and its end, as the last symbol read), 1 to 95 the alphabet in the network's
numbering. It is a backoff model: when the n-gram context + `k` is stored, its own value; otherwise
the context's backoff weight (0 when the context is not stored) plus `LM(k | the context without
its oldest symbol)`, down to order 1, which stores all 96 symbols. `lm.py` builds it with
interpolated Kneser-Ney, one discount per order (`n1 / (n1 + 2 n2)`), keeps an n-gram of order `n`
when it was counted at least `keep[n]` times, and gives each kept context the backoff weight that
makes its distribution sum to 1. The training text is cut into units of 1 to 8 words, each read
from edge to edge, and a unit that would run on past the first word of a sentence ends before it
(`lm.py --starts`, the chance of that: 1, always), so that a unit, like a line of notes, begins
with a sentence and its capital as often as the books allow. A sentence begins at a word whose
first letter is a capital after a word that ends with `.`, `!` or `?` (closing quotes and brackets
allowed), unless that word is a title or an initial (`Mr.`, `Dr.`, `J.`). Of the books' units 24%
begin with a capital and 21% end a sentence, against 10% and 6% when the text was cut at any word,
and the model gives a capital 18% of the probability of a unit's first character, against 12%.

**The word list.** A word is a run of ASCII letters, compared in lowercase; any other character
ends it (`don't` is `don` and `t`). The list holds every such run of two letters or more in the
source lists, sorted. It never forbids a reading: a word it does not hold costs `oov`, once, either
at the letter after which the word's letters no longer begin any listed word, or at the word's end
when they begin one but are not one. A word of one letter costs nothing, nor does a run of letters
right after a digit (`1st`, `3pm`, `5kg`). "Begins a listed word" is a binary search in the sorted
list (`lm.py` keeps a set of every beginning, which answers the same).

**Reading as characters.** A character written alone, or a row of characters written apart (`a B
7`), is not language: weighed by the model and the list, a capital is pulled toward its small
letter, a mark toward a letter, a rare letter toward a common one. Such a unit is read with other
weights (`Reader.as_chars`). When `chars_spaced` is 1, a unit whose best path is two or more
characters each alone between single spaces is read as characters apart, and one whose best path is
a single character as a character alone; a unit of at most `chars_frames` frames is read as a
character alone too. Either is searched as above with `chars_alpha` in place of `alpha`, no
word-list cost, and in place of `beta` `chars_beta` (alone) or `chars_spaced_beta` (apart). At the
defaults the model has no say in such a unit; a beta below 0 is a cost for each character, which
keeps a lone character from gaining a second. The test is on the network's output, so a unit read
as a word by the best path is read as a word.

**Constants**, written into the model file's header, where a reader takes them: `alpha`, `beta`
and `oov` tuned on UNIPEN's validation writers' joined writing read by r3c, round 2's recommended
network ("Tuning on real writing" below), `beam` and `prune` on the first runs' validation sets
("Tuning"), and the `chars_` constants on the same writers' characters written alone ("Reading as
characters, tuned" below). Until 2026-12-15 the header held `alpha` 0.7, `beta` 2.5 and `oov` 3,
tuned for the first runs on synthetic ink, and no `chars_` constant:

| constant | value | what |
|---|---|---|
| `beam` | 64 | prefixes kept after each frame |
| `prune` | 0.0001 | a character is tried at a frame only when its probability there is at least this (below 1/96, so a frame's best output is always tried) |
| `alpha` | 0.3 | weight of the language model's log-probability of each character and of the end |
| `beta` | 1 | added for each character read |
| `oov` | 6 | the cost of a word the list does not hold |
| `chars_frames` | 14 | a unit of at most this many frames (about two characters at stride 3) is read as characters; 0: never by length |
| `chars_spaced` | 1 | 1: a unit whose best path is single characters apart is read as characters |
| `chars_alpha`, `chars_beta` | 0, -2 | `alpha` for a unit read as characters, and `beta` for a character alone (no word-list cost) |
| `chars_spaced_beta` | -2 | `beta` for characters apart |
| `order`, `keep` | 5; 2, 3, 5, 10 | n-gram length; smallest count kept for orders 2 to 5 |

A network trained otherwise may read best at other constants, and the file shipped beside its
package carries those: `lm.py --constants key=value,...` writes them over the table's. The 0.4.0
package's network, r3-2ab ("Results"), reads best at `alpha` 0.3, `beta` 0.5 and `oov` 5, and its
file (`DATA/packages/org.grimoire.hwr.en.lm`, from `lm.py --constants beta=0.5,oov=5`) is `en.lm`
byte for byte but for those two values.

**The file** (`lm.py`'s `write` and `LM`), little-endian:

| offset | size | field |
|---|---|---|
| 0 | 8 | magic: `GRMHLM`, 0, 1 |
| 8 | 4 | u32 n: the header's length |
| 12 | n | header: UTF-8 lines `key=value`, padded with newlines to a multiple of 4 |
| 12 + n | ... | levels 1 to `order`, each: symbols `u8[count]`, log-probabilities `i16[count]`, and below the top level backoff weights `i16[count]` and first children `u32[count + 1]`; each array padded with zeros to a multiple of 4 bytes |
| ... | `words` | the word list: ASCII, one word per line, sorted |

Header keys: `format` (1), `order`, `counts` (n-grams per level, separated by commas; level 1 is 96),
`scale` (a stored value over `scale` is a natural log; 1024), `alphabet` (as in `model.bin`), `words`
(the word list's length in bytes), the constants above, and `sources`. A file written before the
five `chars_` constants existed (`en.lm` of round 2) has none, and a reader takes the values above.
A level's n-grams are sorted by context, then by last symbol; node `i`'s children are the next
level's nodes `child[i]` to `child[i + 1] - 1`, sorted by symbol; level 1's node `i` is symbol `i`.
A reader refuses a file whose size is not what the header implies.

`fixtures/decode/` is the runtime's test of the reading: a language model file of order 3 made from
seven lines written for it (3 KB, with a word list of 25 words and its own constants: the first
ones, `alpha` 0.7, `beta` 2.5, `oov` 3, `beam` 64, `prune` 0.0001 (`decode.FIXTURE_DECODE`), and
the `chars_` constants above but `chars_frames` 3, as its units have 2 frames a character), and
`expected.json` with the model's 96 values after six contexts (`\n` is the edge) and eight units
of network output made by hand (each frame: every output at `rest` but those listed), each with
its best path, how it is read (0 as words, 1 a character alone, 2 characters apart), its beam
reading and that reading's score, and its confidence, beside the floor under which a line is a
drawing ("Everyday notes"; the lone capital, at a half, is under it). In three of them the model and
the list mend a letter (`roin`, `nap`, `thc`); a doubled letter, a word no list holds (`zork`) and letters
after a digit (`3pm`) are read as written; a lone capital (`A`) and a capital among letters apart
(`t B a`), which the model would read small, are read as characters.

The model as built (`en.lm`, since 2026-12-15): 2,115,686 bytes, of which 1,444,644 are n-grams
(96, 9,098, 34,741, 79,667 and 110,727 by order), 670,346 the word list (73,230 words) and 696 the
header (612 before its five `chars_` constants); 894,475 units of text, 16,656,663 characters. `lm.py` builds it byte for byte from the
pinned books and lists (`test_lm.py` checks this against `DATA/lm/en.lm` with `HWR_DATA`). The
model before it, cut at any word and with the first constants in its header, is kept as
`DATA/lm/en-r2.lm` (2,128,694 bytes); `lm.py --starts 0` builds its n-grams and word list again
byte for byte. The beam readings of "Round 2 baseline" and "Results" are with it. For stage B the
model goes into the package's one artifact, as a section of `model.bin` after the weights in place
of today's `lexicon` (a `model.bin` format 2); until then `evaluate.py --lm` reads the file on its
own.

**Sources**, and only these:

- The n-grams: the running text of 17 of the 21 books (public domain in the United States), the
  pinned files: `lm.py` refuses to build from a book folder that is not exactly them. Never
  the two held-out books, nor the two validation books (`lm.VAL_BOOKS`: The Time Machine, and The
  Strange Case of Dr Jekyll and Mr Hyde), kept out so that the constants are tuned on text the
  language model has not seen. The network has seen it: the fonts and UJI training sources write
  every book but the two held out (`data.load`), the validation books included. Added to it,
  400,000 units of `text.py`'s sampler over the same 17 books (numbers, dates, times, prices, list
  marks, meaningless strings), about a third of the text. Never a line of the sheets, of either
  set (`prompts.py`), nor any test set's labels.
- The word list: SCOWL (Spell Checker Oriented Word Lists) 2020.12.07 by Kevin Atkinson, fetched by
  `fetch_data.py` at a pinned SHA-256: sizes 10 to 50 of its English, American, British and
  Canadian lists of words, capitalized words, proper names, contractions and abbreviations. Its
  terms allow any use, commercial included, provided its copyright and permission notices appear
  in the supporting documentation. Up to size 50 the lists draw on sources in the public domain
  (Moby Words II, Brian Kelk's UK English word list, 12Dicts and its 3esl list, the 1990 US census
  names) and on three under notices of the same kind: WordNet 1.6 (Princeton University), VarCon
  (Kevin Atkinson, Benjamin Titze) and Ispell (Geoff Kuenning). When the word list ships, those
  notices go into the product's documentation; the `Copyright` file
  `fetch_data.py` keeps beside the lists has their full text. Sizes 80 and up, which add a
  dictionary whose notice must be displayed prominently, are not used.

**The sheets' lines** are kept out of every text a model learns from, not only by the choice of
sources: `text.read_book`, through which every book's text reaches the training sources, the
language model's text and `model.bin`'s word list (`en.lm`'s word list is SCOWL alone), takes out
each line of either set it finds (`prompts.cut_lines`: lines of 3 words or more, compared in
lowercase with marks and spaces aside), and `lm.lm_units` leaves out a unit that holds one
(`prompts.drop_units`). Their words stay in the word lists when SCOWL or the books hold them, as
any English word does. Neither takes anything out of the 21 books or the 400,000 generated units,
so `en.lm` and the training text are what they were; `test_sheets.py` checks both, and that a
set-2 line put into a book reaches none of the language model's text, the corpus, `model.bin`'s
word list and the sampler.

**Tuning.** The validation sets (`evaluate.py --val`): 1,000 units each of the validation books'
text in the held-out fonts and in the characters of UJI's 40 training writers. Both networks had
trained on that text, and a2 on those writers, so the constants below were tuned on network
output for text it had learned, not on held-out text; the constants tuned on UNIPEN's validation
writers ("Results") are not. The constants are those with the lowest mean character error rate
over both sets and runs a1 and a2: first the language model's size and sources at fixed
constants, then `alpha`, `beta` and `oov` on a grid, then `beam` and `prune`. w01 had no part in
any choice. On real joined writing the constants are tuned again with `evaluate.py --unipen val
--lm FILE --grid ...`, which measures UNIPEN's validation writers' joined units (cursive words and
lines of text) for each combination.

**Tuning on real writing** (2026-12-15). r3c's reading of UNIPEN's validation writers' joined
writing (9,617 units, 106,801 characters), by the beam, over `alpha` 0.2, 0.3 and 0.4, `beta` 0.5,
1 and 1.5 and `oov` 5, 6 and 7, for the model cut at any word (`en-r2.lm`) and for models cut where
sentences begin at the chances 0.5 and 1. Each read best at `alpha` 0.3, `beta` 1, `oov` 6, inside
the grid on every axis, on a shallow surface (4.10% to 4.34% over the grid; at `alpha` 0.2 or 0.4
the best was 4.16% to 4.21%). w01 and UNIPEN's test writers had no part.

| Language model | Constants | UNIPEN validation, joined | Lines of text | Cursive words |
|---|---|---|---|---|
| `en-r2.lm`, cut at any word | 0.7, 2.5, 3 (its header) | 4.77% | 5.49% | 3.90% |
| `en-r2.lm` | 0.3, 1, 6 | 4.11% | 4.68% | 3.43% |
| cut where sentences begin at the chance 0.5 | 0.3, 1, 6 | 4.12% | | |
| **`en.lm`, cut where sentences begin, always** | **0.3, 1, 6 (its header)** | **4.10%** | **4.65%** | **3.43%** |

At the same constants the new model reads 151 units of the 9,617 otherwise (69 better, 54 worse):
4.102% against 4.113%, a difference whose 95% interval over the 70 people is -0.036 to +0.024
points, so no change is measured. With each file's own header the reading goes from 4.77% to
4.10% (-0.67 points, -1.00 to -0.39), which is the constants. The guards, by the beam, read the
same at the same constants (`en-r2.lm` and `en.lm`: UJI's 20 test writers 1.86% and 1.89%, the
held-out fonts 3.34% and 3.38%, the training fonts 1.56% and 1.57%). At the first constants, which
were tuned on such sets, `en-r2.lm` read them at 1.92%, 3.14% and 1.71%: with the new file and its
constants the held-out fonts read 0.24 points worse, inside the guard's 2 points, and the others
better.

A line's first letter: of the joined units whose label begins with a capital (1,872), the beam
reads the first letter right in 1,572 with `en.lm` and 1,570 with `en-r2.lm` at the same
constants (best path 1,612), and in the other case in 179 and 181; at the first constants
`en-r2.lm` read 1,522 right and 239 in the other case. Of those that begin with a small letter
(7,610), 7,390 and 7,395 (best path 7,192). So the capitals that the beam read small at a line's
start (round 2's "Call", "Meeting", "Why") came mostly from the first constants, and at `alpha` 0.3
the model's lean at a unit's start moves few readings: models that give a capital 12%, 18% and 24%
of a unit's first character read 1,570, 1,572 and 1,577 of those capitals right (the last one,
not used, counted each unit that begins a sentence twice; joined 4.09%). Taking the network's own
case for the first letter where the beam reads the same letter in the other case reads 4.110%
against 4.102% (68 units changed: 29 better, 38 worse), because the network also reads small
letters as capitals there.

**What each choice gave**, as the mean character error rate over the four validation sets (two
sets, runs a1 and a2), at `beam` 16, `prune` 0.001, `alpha` 0.5, `beta` 2, `oov` 3 unless said:

| Language model | Bytes | Validation CER |
|---|---|---|
| none: best path | 0 | 13.23% |
| order 6, kept from counts 2, 3, 5, 10, 20, books only, no word list | 1,623,068 | 7.92% |
| the same with the word list (SCOWL size 35, 50 or 60: 7.10% each) | 2,293,434 | 7.10% |
| order 4, all kept, books only, word list | 1,083,594 | 7.42% |
| order 6 as above, with 200,000 generated units | 2,762,338 | 6.10% |
| **order 5, kept from counts 2, 3, 5, 10, with 400,000 generated units (`en.lm`)** | **2,128,694** | **6.00%** |
| order 5, kept from counts 2, 2, 3, 5, 400,000 generated units | 2,621,238 | 5.91% |
| order 6, kept from counts 2, 2, 3, 5, 10, 400,000 generated units | 4,169,646 | 5.88% |
| order 7, kept from counts 2, 2, 2, 3, 3, 3, 200,000 generated units | 8,841,218 | 5.80% |

Occurrence counts in place of Kneser-Ney's at the lower orders (orders 5 to 7, books only, word
list) gave 7.56% to 7.65%, against 7.10% for Kneser-Ney at order 6. Then, on `en.lm`: `alpha` 0.7,
`beta` 2.5 and `oov` 3 gave 5.71%; an `oov` of 4 or 4.5 came within 0.03 of it (at `beam` 16 and
at 64), and the smaller penalty was kept, as the safer one for names. Beam and prune, at those
weights:

| `beam` | `prune` 0.01 | 0.001 | 0.0001 | 0.00001 |
|---|---|---|---|---|
| 8 | 6.86% | 6.03% | 5.85% | |
| 16 | 6.72% | 5.71% | 5.49% | 5.47% |
| 32 | 6.68% | 5.59% | 5.30% | 5.29% |
| **64** | 6.65% | 5.49% | **5.19%** | 5.16% |
| 128 | | | 5.15% | 5.12% |

`alpha`, `beta` and `oov` tuned again at `beam` 64 and `prune` 0.0001 stayed where they were.
The largest model tried, order 7 with every n-gram counted twice or more kept (13,343,450 bytes,
the same sources), gives 4.80% at the same constants, which were also the best for it (`alpha`
0.4 to 1.0 and `beta` 1.5 to 3.5 tried): the ceiling of this kind of model on these sets, for six
times the bytes.

**Measured** with `en.lm` at the constants above, on the same output of the network: character
error rate by best path and by the beam. The test sets are 2,000 units each, the validation sets
1,000.

| Set | a1 best path | a1 beam | a2 best path | a2 beam |
|---|---|---|---|---|
| validation: held-out fonts, validation text | 16.13% | 5.55% | 15.03% | 6.32% |
| validation: UJI's 40 training writers, validation text | 18.95% | 7.15% | 2.82% | 1.74% |
| test: training fonts, held-out text | 4.24% | 2.40% | 6.61% | 3.28% |
| test: held-out fonts, held-out text | 15.88% | 5.77% | 15.52% | 6.50% |
| test: real characters, 20 held-out writers, held-out text | 17.34% | 7.15% | 7.23% | 3.27% |

With the 13 MB model the beam reads the test sets at 2.28%, 5.34% and 6.44% (a1) and 3.17%, 6.07%
and 3.10% (a2). a2 was trained on the 40 training writers' characters, and both runs on the
validation books' text, which is why a2's second validation set reads so well. By kind, on the
held-out fonts' test set (a1): several words 14.94% to 4.12%, one word 19.05% to 7.56%, units with
digits 16.67% to 12.69%, other 20.50% to 12.79%.
The validation and test sets share the text sampler and the generated units in the language model
come from it too, so the gain on numbers, dates and marks here is likely more than on real notes.

**Reading as characters, tuned** on UNIPEN's validation writers alone (2026-12-15), on r3c's output
with `en.lm` at the constants tuned for UNIPEN-trained networks (`alpha` 0.3, `beta` 1.0, `oov` 6).
The measure was the mean of the four categories written alone (digits, capitals, small letters,
marks), each counted the same, so a shift of errors from the commoner classes to the rarer does
not count as a gain, with joined writing not to get worse. The grid (not every combination of it):
`chars_frames` 0, 6, 8, 10, 12, 14, 16, 20 and 24, `chars_spaced` 0 and 1, `chars_alpha` 0, 0.05,
0.1 and 0.2, `chars_beta` -4, -3, -2, -1.5, -1, -0.5, 0 and 0.5, one beta for both readings
(`chars_spaced_beta` equal to `chars_beta`). Character error rate:

| Reading | digits | upper | lower | symbols | mean of the four | words | joined | all |
|---|---|---|---|---|---|---|---|---|
| best path | 24.20 | 26.26 | 38.93 | 56.27 | 36.41 | 38.33 | 7.31 | 11.42 |
| beam, no reading as characters | 21.69 | 29.15 | 37.23 | 59.75 | 36.95 | 37.72 | 4.11 | 8.60 |
| **beam, the defaults (14, 1, 0, -2)** | 23.76 | 25.24 | 38.56 | 55.04 | **35.65** | 37.18 | 4.12 | 8.58 |
| spaced units only (0, 1, 0, -2) | 24.12 | 25.96 | 38.80 | 55.68 | 36.14 | 37.31 | 4.12 | 8.63 |
| a little of the model (14, 1, 0.05, -3) | 23.29 | 25.62 | 38.07 | 55.29 | 35.57 | 36.50 | 4.13 | 8.55 |
| the rule's pick (14, 0, 0, -4) | 23.68 | 25.28 | 38.14 | 55.19 | 35.57 | 37.86 | 4.11 | 8.55 |
| longer units as characters (24, 1, 0, -3) | 23.72 | 24.71 | 37.87 | 53.97 | 35.07 | 37.38 | 4.21 | 8.58 |

The defaults are not what the rule, as stated, picks. Of the points where joined writing reads no
worse than with no reading as characters (4.11), the lowest mean of the four is (14, 0, 0, -4),
0.08 lower than the defaults' 35.65, on joined writing 0.01 lower (as rounded) and on every unit
0.03 lower; its `chars_beta` is the grid's edge, and nothing below -4 was tried. Units of up to 20
or 24 frames read as characters lower the mean further and make joined writing worse (4.16 to
4.25). The defaults were kept by decision, within those differences, which were not
tested against chance: `chars_spaced` 1 reads a row of characters written apart (`a B 7`) as
characters, the kind the sheets' rows of characters and the `chars` source hold, of which the
validation writers have too few to weigh it (21 units, below), and -2 lies inside the grid.

The model's pull is a trade between classes: it reads digits and small letters better because they
are common, and capitals and marks worse. Reading as characters gives back all of the capitals'
and marks' loss (both read better than by best path) and keeps a fifth of the digits' and small
letters' gain. Most of what is left is shape: a
character alone has no size to go by (features spec 1), so o, O and 0, s and S, 1, l and I are
one shape apart from context, which no reading supplies. A spaced row the network reads without its
spaces is read as one word: r3c, which never trained on characters apart, gives 127 of the 6,646
spaces in the held-out fonts' 799 spaced units (`chars_held`), and 320 steps on from it with the
`chars` and `unipen_chars` sources (`smoke300-chars`) gave 2,156, so for those the training
sources do the work, not the reading.

`chars_spaced_beta` is not settled by the validation writers: 21 of their units have a best path
of characters apart (171 characters; several labels have none of the spaces, `12345` written
`1 2 3 4 5`), and on them -2 reads 57.31%, 0 58.48% and 1 59.65%. On the held-out fonts' units of
characters apart (`chars_held`, a guard, not chosen on) the smoke run's output reads the other
way: on its 19 units read as characters apart, 53.49% at -2, 41.09% at 0, 38.76% at 1 and 37.98%
at 2, against 44.96% read as words; a cost per character drops the spaces the network is not sure
of. The default stays at the validation writers' -2 until a set of real characters apart can
choose it.

**Cost.** The network is unchanged (2.3 million multiply-adds per written character). The beam, in
Python on the Mac, one core: 13.6 ms a unit at `beam` 64 against 3.3 ms at 16 and 25 ms at 128
(units of 101 frames and 13 characters on average; 1.9 characters tried a frame at `prune`
0.0001). Per frame it updates `beam` x (characters tried + 2) prefixes; each new prefix needs one
language model value: at most `order` walks down the trie, each at most `order` binary searches
among at most 96 children, most of them saved by keeping each context's 96 values once computed,
as `lm.py` does.

## Results

Every number is a character error rate in percent, by CTC's best path and by the beam with the
language model, on the same output of the network. The primary measure is the joined writing of
UNIPEN's validation writers: 70 people, 8,312 cursive words and 1,305 lines of text, 106,801
characters, read by the better of the two (the beam, for every run so far). Their shares are
uneven: the two who wrote most hold 34.9% of the characters and the ten who wrote most 64.6%,
about as concentrated as 12 writers of equal shares, so the measure leans on a few hands, and
every interval below is a paired bootstrap that resamples people. A run is not taken if its UJI
test writers or held-out fonts read more than 2 points worse than the best so far; none did.
w01 is one writer's sheets ("Real handwriting"): never trained on, never chosen on, and from
round 3 read once, at the round's end, for the recommended model and the ceiling only. UNIPEN's
test writers were read at several model states in round 2 and the set was retired by the owner on
2026-12-15; its numbers are no longer reported.

### The recommended model: r3-2ab

r3-2ab is r3c's network (64 filters over 7 rows at stride 3, then 3 bidirectional LSTM layers of
128 cells: 1,015,712 parameters, 8.41 million multiply-adds per written character), trained on
from r3c ("Round 2") in two more stages that add two sources, characters written alone or apart
in the fonts and UJI's hands (`chars`) and UNIPEN's training writers' characters written alone
(`unipen_chars`), then in two third stages from the second, each on other data, whose `best.pt`
weights are averaged one for one (`average.py`). Averaging adds no arithmetic: the average is one
network of the same size.

| Stage | Run | Starts from | Steps | Rate | Mix: fonts, uji, unipen, chars, unipen_chars | Also | UNIPEN val, joined |
|---|---|---|---|---|---|---|---|
| 5 | r3-1a | r3c | 10,000, `best.pt` at 8,000 | 0.00035 | 0.2, 0.1, 0.55, 0.1, 0.05 | | 7.33 / 4.19 |
| 6 | r3-1b | r3-1a | 9,000, `best.pt` at 4,500 | 0.00025 | 0.15, 0.1, 0.55, 0.08, 0.12 | | 7.24 / 4.13 |
| 7a | r3-2a | r3-1b | 8,000, `best.pt` at 4,500 | 0.0002 | 0.12, 0.08, 0.6, 0.08, 0.12 | UNIPEN's other words too (`--unipen-cats cursive,text,words`) | 7.18 / 4.14 |
| 7b | r3-2b | r3-1b | 8,000, `best.pt` at 6,500 | 0.00025 | 0.12, 0.08, 0.5, 0.1, 0.2 | each character class of `unipen_chars` as often as the others (`--unipen-chars-even 1`) | 7.18 / 4.12 |
| 8 | r3-2ab | the average of 7a and 7b | | | | | 7.15 / 4.13 |

Every stage: `--joined 0.5`, every unit bent at r3c's strengths (`--aug 1.0`, about twice the
defaults), dropout 0.3, `--ema 0.9995`, the cosine schedule with 300 warmup steps, 6 workers,
seeds 5 to 8, and `--unipen-cats cursive,text` but in 7a. The beam here reads at `en.lm`'s
header (alpha 0.3, beta 1, oov 6). With r3c's 44,000 steps, r3-2ab's line of stages trained
63,000 steps to r3-1b and 8,000 more on each of two branches (77 minutes each, two runs sharing an
Apple GPU).

**Why r3-2ab.** Five networks of this size read the primary between 4.10 and 4.14 by the beam at
the constants tuned for each, and every paired interval between them includes zero: on joined
writing round 3 is a tie with r3c. r3-2ab reads it lowest, 4.10 at alpha 0.3, beta 0.5 and oov 5
(r3c 4.11 at its own 0.3, 1 and 6; at oov 5 for both, -0.02, interval -0.10 to +0.13), and it is
taken by that number, as the rule says. The two next lowest were read past their grids' edges too
(alpha 0.3, oov 4, 4.5 and 5, at beta 0.5 and 1 for r3-1b and at beta 0, 0.25, 0.5 and 1 for
r3-2a): neither read lower than at its grid's best, r3-1b 4.11 at oov 5 (4.12 at 4.5, 4.15 at 4)
and r3-2a 4.14 (at oov 4.5 too). Beside the tie it reads better than r3c by best path (7.15
against 7.31, -0.16, interval -0.26 to -0.00 over 10,000 resamples: a borderline gain; the lowest
of any run of this size), on every kind written alone (the mean of the four kinds 22.77 against
35.65; digits 9.85 against 23.76), on other words (24.49 against 37.31) and on every unit together
(7.26 against 8.57). Both guards hold: UJI's held-out writers 2.18 by the beam (best so far 1.80) and the held-out fonts 3.65 (best
so far 3.14).

**The alternative**, r3-2a (stage 7a, a trained run and no average), reads joined writing at 4.14
(+0.04, inside the tie) and reads more of what notes hold besides it: every unit together 7.08
against 7.26, other words (printed words, words with digits or marks) 22.39 against 24.49, and
characters written alone, pooled, 28.21 against 30.35; but digits alone 11.72 against 9.85, and
the mean of the four kinds 23.70 against 22.77.

**Its constants**, tuned on the same writers' joined writing over alpha 0.2, 0.3 and 0.4, beta
0.5, 1 and 1.5 and oov 5, 6 and 7, then, as the best lay on two edges, over beta 0, 0.25 and 0.5
and oov 4, 4.5 and 5 at alpha 0.3: best at alpha 0.3, beta 0.5, oov 5 (4.10), inside the grid on
every axis (beta 0.25 reads 4.13 and 1 reads 4.11, oov 4.5 reads 4.12 and 6 reads 4.12, alpha 0.2
reads 4.20 and 0.4 reads 4.17). The language model shipped beside its package carries them in its header
("Constants" in "Reading"). The `chars_` constants stay at their defaults, best for r3-2ab too.

**The package.** `export.py` writes it as version 0.4.0, 4,217,188 bytes (f32) or 2,191,908 (f16),
as r3c's. Its reference forward pass reads the check units as PyTorch does (largest difference in
a log-probability 0.000065 at f32 and 0.11 at f16, 20 of 20 units read the same), and from the
package `evaluate.py --model`, with the shipped language model, reads a sample of 420 of the
validation writers' units (60 of each category) at the same error as the PyTorch network, by best
path and by the beam, in every category and at both widths. w01 was not read for this check.

### Round 3 against r3c and the ceiling

Best path / beam. Each column reads UNIPEN's validation writers at its own tuned constants (r3c's
are `en.lm`'s header). r2c-s3's were tuned after the round's end, as the others' were (below); its
guards, fonts and w01 rows are at `en.lm`'s header, which are r3c's constants and not its own, and
w01 was not read again. The ceiling is r2c-s3 ("The ceiling" below).

| Set | r3c, round 2's model | **r3-2ab, recommended** | r2c-s3, the ceiling |
|---|---|---|---|
| Network: filters; LSTM cells x layers | 64; 128 x 3 | 64; 128 x 3 | 128; 256 x 4 |
| Parameters | 1,015,712 | 1,015,712 | 5,574,368 |
| Multiply-adds per character | 8.41 M | 8.41 M | 46.31 M |
| Training steps, all stages | 44,000 | 63,000, then 2 x 8,000, averaged | 17,000 |
| Constants: alpha, beta, oov | 0.3, 1, 6 | 0.3, 0.5, 5 | 0.4, 1.5, 6 (UNIPEN rows); 0.3, 1, 6 (the rest) |
| **UNIPEN validation writers, joined (the primary)** | 7.31 / 4.11 | **7.15 / 4.10** | 6.97 / 4.19 |
| cursive words | 6.91 / 3.44 | 6.85 / 3.56 | 6.62 / 3.54 |
| lines of text | 7.64 / 4.67 | 7.40 / 4.54 | 7.26 / 4.74 |
| other words: printed, or with digits or marks | 38.33 / 37.31 | 27.20 / 24.49 | 36.97 / 34.26 |
| capitals alone | 26.26 / 25.28 | 25.31 / 25.20 | 26.45 / 25.81 |
| small letters alone | 38.93 / 38.53 | 33.99 / 33.87 | 39.07 / 38.66 |
| marks alone | 56.27 / 55.04 | 22.38 / 22.18 | 54.60 / 53.72 |
| digits alone | 24.20 / 23.76 | 9.85 / 9.85 | 24.20 / 24.12 |
| the four kinds alone, each counted the same | 36.41 / 35.65 | 22.88 / 22.77 | 36.08 / 35.58 |
| every unit together | 11.42 / 8.57 | 9.94 / 7.26 | 11.09 / 8.61 |
| UJI, 20 held-out writers (a guard) | 3.44 / 1.89 | 3.94 / 2.18 | 3.19 / 1.80 |
| held-out fonts (a guard) | 7.20 / 3.38 | 6.95 / 3.65 | 5.84 / 3.31 |
| training fonts, held-out text | 2.25 / 1.57 | 2.73 / 1.78 | 2.01 / 1.53 |
| held-out fonts in the joined hand (best path) | 6.63 | 6.62 | 6.08 |
| UJI, 6 validation writers (best path) | 3.11 | 3.28 | 3.10 |
| **w01, read once: 120 lines of one writer's sheets** | 21.12 / 16.51 | **16.86 / 12.86** | 19.26 / 16.10 |
| w01 sentences (60 lines) | 15.09 / 8.66 | 14.20 / 7.60 | 13.36 / 8.05 |
| w01 words (20) | 13.63 / 6.71 | 13.84 / 7.76 | 8.60 / 4.82 |
| w01 numbers and marks (20) | 18.86 / 17.83 | 15.76 / 14.47 | 21.71 / 20.67 |
| w01 characters written apart (20) | 50.38 / 51.54 | 29.62 / 34.42 | 47.50 / 50.77 |

r3c's w01 column is round 2's one reading (2026-12-15, at the same constants with `en-r2.lm` and
without reading as characters); w01 was not read for r3c again. r2c-s3's guards were read with the
code of round 3's start (dac9d8bd), which reads r3c's guards as today's code does. On w01 the recommended model
reads 4.26 points better than r3c by best path and 3.65 by the beam, most of it in the rows of
numbers and of characters; its sentences read 1.06 points better by the beam, its words 1.05
worse. The beam reads w01's rows of characters apart worse than the best path does (34.42 against
29.62): those rows are what `chars_spaced_beta` was not set on ("Reading as characters, tuned").

### Every run of round 3

Best path / beam at `en.lm`'s header unless said; "tuned" is the beam at each run's best constants
on the validation writers' joined writing. The guards are by the beam.

| Run | Network | UNIPEN val, joined | tuned | Characters alone, mean of the four kinds | Digits alone | Other words | Every unit | UJI test writers | Held-out fonts |
|---|---|---|---|---|---|---|---|---|---|
| r3c (round 2) | 128 x 3 | 7.31 / 4.11 | 4.11 (0.3, 1, 6) | 36.41 / 35.65 | 24.20 / 23.76 | 38.33 / 37.31 | 11.42 / 8.57 | 1.89 | 3.38 |
| r3-1a | 128 x 3 | 7.33 / 4.19 | 4.19 (0.3, 1, 6) | 26.79 / 26.62 | 19.22 / 19.14 | 36.97 / 35.01 | 10.21 / 7.44 | 2.30 | 3.56 |
| r3-1b | 128 x 3 | 7.24 / 4.13 | 4.11 (0.3, 1, 5) | 25.35 / 25.23 | 18.70 / 18.66 | 35.21 / 33.65 | 9.94 / 7.23 | 2.22 | 3.64 |
| r3-2a | 128 x 3 | 7.18 / 4.14 | 4.14 (0.3, 1, 6) | 23.87 / 23.70 | 11.80 / 11.72 | 22.39 / 22.39 | 9.72 / 7.08 | 2.18 | 3.48 |
| r3-2b | 128 x 3 | 7.18 / 4.12 | 4.12 (0.3, 1, 6) | 22.35 / 22.32 | 8.29 / 8.29 | 33.24 / 31.75 | 10.18 / 7.52 | 2.34 | 3.52 |
| **r3-2ab** | 128 x 3 | 7.15 / 4.13 | **4.10 (0.3, 0.5, 5)** | 22.88 / 22.77 | 9.85 / 9.85 | 27.20 / 25.71 | 9.94 / 7.30 | 2.26 | 3.57 |
| r2c-s2 | 256 x 4, 128 filters | 7.64 / 4.46 | | | | | | 1.79 | 3.45 |
| r2c-s3 | 256 x 4, 128 filters | 6.97 / 4.23 | 4.19 (0.4, 1.5, 6) | 36.08 / 35.53 | 24.20 / 24.12 | 36.97 / 34.26 | 11.09 / 8.63 | 1.80 | 3.31 |

r3-2ab at its own constants: joined 4.10, other words 24.49, every unit 7.26, UJI test writers
2.18, held-out fonts 3.65. Read with beam 128 in place of 64, r3-1b gains 0.02 (4.13 to 4.11), and
a prune of 0.00001 nothing. r2c-s2 was read with round 3's starting code, which had no reading as
characters, so only its joined writing and guards are given; r2c-s3's UNIPEN numbers are from
today's code. r2c-s3 was tuned after the round's end: over alpha 0.2, 0.3 and 0.4, beta 0.5, 1 and
1.5 and oov 5, 6 and 7 it read best at 0.4, 1.5 and 6, on two edges, then over alpha 0.4, 0.5 and
0.6 and beta 1.5, 2 and 2.5 (oov 5 to 7) best at the same point, 4.19, inside the grid on every
axis (alpha 0.3 reads 4.25 and 0.5 4.23, beta 1 4.21 and 2 4.23, oov 5 and 7 4.21). Its own
optimum lies at a higher alpha and beta than the small networks', which read best at 0.3 and 0.5
to 1. Until then it had been read at r3c's constants, 4.23.

### The ceiling

r2c, the 46.31 M network of round 2 (128 filters, 4 layers of 256 cells, 5,574,368 parameters),
went on in two more stages on round 2's data, the mix r3c trained on (`--mix
fonts=0.25,uji=0.15,unipen=0.6`, `--unipen-cats cursive,text`), with r3c's later bending and
rates: r2c-s2 (5,000 steps, rate 0.0007, `--aug 0.8` at 1.5 to 1.7 times the defaults, dropout
0.3, seed 2) and r2c-s3 (5,000 steps, rate 0.0005, `--aug 1.0` at about twice the defaults,
seed 3): 17,000 steps in all, 532 minutes. The round planned about 20,000 steps more than r2c's
7,000 (about 8 hours of the GPU alone); 10,000 were run, about 3.8 hours alone (500 steps of this
size take about 11.5 minutes alone, about 29 beside another run), and the two further stages
planned, r2c-s4 and r2c-s5 (5,000 steps each, rates 0.00035 and 0.00025), were dropped for the
round's time and usage budget. s3 read best at its last step, so the ceiling is not yet reached.

So what the 10 M limit costs is not settled; at this training, half the planned run, it is not
measured on the primary. Each at its own tuned constants, r2c-s3 reads joined writing at 4.19 by
the beam, 0.10 worse than r3-2ab (95% interval over the 70 people -0.22 to +0.28) and 0.08 worse
than r3c (-0.10 to +0.21): no difference is measured either way. By best path it reads 6.97, 0.18
better than r3-2ab (-0.48 to +0.03) and 0.34 better than r3c (-0.58 to -0.16), and the language
model takes that lead back. The large network holds both guards better (UJI's held-out writers
1.80 against 2.18, held-out fonts 3.31 against 3.65) and reads w01's words better (4.82 against
7.76 by the beam, at r3c's constants); r3-2ab reads w01 better overall (12.86 against 16.10), most
of it in the rows of numbers and of characters, which r3-2ab's sources cover and the ceiling's mix
did not. The comparison is not at equal training: r2c-s3 had 17,000 steps, r3c 44,000 and r3-2ab
more. r2c-s4 and r2c-s5, in a later round, say whether the large network opens a gap.

### What round 3 showed

1. **Joined writing is flat at this size with this language model.** The best path fell over the
   round (r3c 7.31, r3-1b 7.24, r3-2a and r3-2b 7.18, r3-2ab 7.15), and the beam took the gain back: 4.10 to 4.14 at each run's
   constants, every paired interval over the 70 people spanning zero. The constants' optimum
   stayed at alpha 0.3, beta 0.5 to 1, oov 5 to 6, on a shallow surface.
2. **The two sources of characters written alone are the round's gain.** A stage with `chars`
   and `unipen_chars` took characters alone from 38.45 to 28.44 by the beam, marks from 55.04 to
   30.36, digits from 23.76 to 19.14 (r3-1a), and joined writing did not move. UNIPEN's other
   words (7a) took digits alone from 18.66 to 11.72 and other words from 33.65 to 22.39.
3. **Much of what is left on characters alone is case and look-alikes, and the shares move it.**
   About half of the wrong letters written alone are right but for case (o and O, c and C, s and
   S), and most wrong digits are read as letters (9 as g, 1 as l or I, 0 as o or O). A character
   alone has no size to go by (feature spec 1) and no context, so the training shares decide which
   of the look-alikes the network guesses: drawing each class as often as the others (7b) took
   capitals from 28.96 to 21.93 and digits from 18.66 to 8.29, but small letters from 26.62 to
   37.75, and with case ignored both kinds of letter read worse. The mean of the four kinds
   rewards an even guess; pooled over every unit written alone, 7b reads worst of the round.
4. **Averaging two stages from one start works.** r3-2ab lost nothing on joined writing against
   either part, read the lowest best path of any run of this size, and landed between its parts
   on every kind written alone.
5. **The large network leads by best path and not by the beam**, at half its planned training
   ("The ceiling").

### Round 2: the runs to r3c

Three rounds of training on the merged code (commit 61e6ac83), nine runs, each measured as in
"Measuring, and the checkpoint kept", by best path and by the beam with `en.lm` at the constants
then in its header (alpha 0.7, beta 2.5, oov 3; that file is now `en-r2.lm`, "Reading") unless
said.

**The split.** The runs were trained, their `best.pt` chosen and the reading's constants tuned on
version 1 of the UNIPEN split ("UNIPEN"), where one validation person (97 units of joined writing)
and two test people (165) had other sessions in training. The runs trained only on joined writing
(`--unipen-cats cursive,text`), so of version 1's leaks only those people's joined writing reached
them, never the re-released isolated characters. Every UNIPEN number in this section was measured
again on version 2 on 2026-12-15, and nothing was chosen again: the joined writing moved by 0.06
points or less, every category by up to 0.36, lower on both sets (they hold fewer isolated
characters, which read worse than joined writing). The training logs (`log.jsonl`) and the
step-by-step comparisons below are on version 1's validation writers.

**The test writers.** UNIPEN's test writers were read at several model states in round 2 (a2 at
the baseline, then r1c, r2b and r3c as each stage ended, and the four again after the re-split), to
report and never to choose. The set was retired by the owner on 2026-12-15, and its numbers are no
longer reported.

### Round 2's recommended model: r3c

64 filters over 7 rows at stride 3, then 3 bidirectional LSTM layers of 128 cells: 1,015,712
parameters and 8.41 million multiply-adds per written character at `cost.py`'s 25 rows a
character (7.07 million at the 21.0 rows of the UNIPEN validation writers' joined writing), under
the 10 million set for the device. It was trained in four stages,
each started from the stage before's `best.pt` (`--init`) with a new seed and a lower rate:

| Stage | Run | Steps | Rate | Mix: fonts, uji, unipen | Bending: `--aug`, strengths | Dropout | Minutes | UNIPEN validation, joined |
|---|---|---|---|---|---|---|---|---|
| 1 | r1c | 10,000 | 0.002 | 0.3, 0.2, 0.5 | 0.5, the defaults | 0.2 | 126 | 9.59 / 6.07 |
| 2 | r2b | 10,000 | 0.001 | 0.25, 0.15, 0.6 | 0.5, the defaults | 0.2 | 140 | 8.37 / 5.23 |
| 3 | r3b | 12,000 | 0.0007 | 0.25, 0.15, 0.6 | 0.8, 1.5 to 1.7 times the defaults | 0.3 | 192 | 7.72 / 4.95 |
| 4 | r3c | 12,000, `best.pt` at 9,500 | 0.0005 | 0.25, 0.15, 0.6 | 1.0, 1.9 to 2.1 times the defaults | 0.3 | 114 | 7.31 / 4.77 |

Every stage: `--joined 0.5 --unipen-cats cursive,text --ema 0.9995`, batches of 256, the cosine
schedule with 300 warmup steps, 6 workers. In all, 44,000 steps, 11.3 million units and 9.5 hours
on an Apple GPU, more than half of it beside another run. `export.py` writes it as a package of
4,217,188 bytes (f32) or 2,191,908 (f16); its reference forward pass reads the check units as
PyTorch does (largest difference in a log-probability 0.0002 at f32 and 0.099 at f16, 20 of 20
units read the same), and from the package `evaluate.py --model` reads each of w01's 120 lines
exactly as the PyTorch network does, by best path and by beam, at both widths.

### Round 2: shortlisted runs on every set

Best path / beam. "Tuned" is the beam at alpha 0.3, beta 1.0, oov 6, the constants tuned on
UNIPEN's validation writers (point 6 below). An empty cell was not measured.

| Set | a2 | r1c | r2b | r2c, the largest | **r3c, recommended in round 2** |
|---|---|---|---|---|---|
| Network: filters; LSTM cells x layers | 64; 64 x 3 | 64; 128 x 3 | 64; 128 x 3 | 128; 256 x 4 | 64; 128 x 3 |
| Parameters | 279,456 | 1,015,712 | 1,015,712 | 5,574,368 | 1,015,712 |
| Multiply-adds per character | 2.30 M | 8.41 M | 8.41 M | 46.31 M | 8.41 M |
| Training steps, all stages | 5,000 | 10,000 | 20,000 | 7,000 | 44,000 |
| UNIPEN validation writers, joined (the primary) | 33.60 / 22.74 | 9.59 / 6.07 | 8.37 / 5.23 | 8.84 / 5.93 | **7.31 / 4.77** |
| the same, tuned | | 5.45 | 4.60 | 5.30 | **4.11** |
| UNIPEN validation writers, every category | 34.84 / 25.81 | 13.23 / 10.29 | 12.24 / 9.57 | 12.73 / 10.50 | 11.42 / 9.24 |
| UJI, 20 held-out writers (a guard) | 7.23 / 3.27 | 4.04 / 2.25 | 3.77 / 1.97 | 3.55 / 2.03 | 3.44 / 1.92 |
| held-out fonts (a guard) | 15.52 / 6.50 | 9.23 / 3.92 | 8.22 / 3.40 | 8.12 / 4.18 | 7.20 / 3.14 |
| training fonts, held-out text | 6.61 / 3.28 | 3.25 / 2.14 | 2.61 / 1.73 | 3.24 / 2.22 | 2.25 / 1.71 |
| held-out fonts in the joined hand (best path) | | 8.60 | 7.38 | 8.16 | 6.63 |
| UJI, 6 validation writers (best path) | trained on | 3.71 | 3.36 | 3.62 | 3.11 |
| w01, 120 lines of one writer's sheets | 44.12 / 35.36 | 22.44 / 18.85 | 21.78 / 17.08 | 21.21 / 18.44 | 21.12 / 16.55 |

UNIPEN's test writers were read at several model states in round 2 and the set was retired by the
owner on 2026-12-15; its rows are no longer reported. Tuned, w01 reads at 16.51 (r3c).

### Round 2: every run

128 x 3 is 64 filters and 3 layers of 128 cells (8.41 M). UNIPEN validation joined, the guards
and w01 are best path / beam at the header's constants.

| Run | Starts from | Network | Mix: fonts, uji, unipen | Bending | Steps | Rate | Dropout | UNIPEN val, joined | UJI test writers | Held-out fonts | w01 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| r1a | random weights | 64 x 3 (2.30 M) | 0.5, 0.2, 0.3 | 0.5, defaults | 10,000 | 0.003 | 0.1 | 13.31 / 8.52 | 4.45 / 2.48 | 10.82 / 4.81 | 28.08 / 21.87 |
| r1b | random weights | 128 x 3 | 0.5, 0.2, 0.3 | 0.5, defaults | 10,000 | 0.002 | 0.2 | 10.70 / 6.68 | 3.73 / 2.05 | 8.04 / 3.40 | 24.71 / 18.72 |
| r1c | random weights | 128 x 3 | 0.3, 0.2, 0.5 | 0.5, defaults | 10,000 | 0.002 | 0.2 | 9.59 / 6.07 | 4.04 / 2.25 | 9.23 / 3.92 | 22.44 / 18.85 |
| r2a | r1c | 128 x 3 | 0.3, 0.2, 0.5 | 0.5, defaults | 10,000 | 0.001 | 0.2 | 8.50 / 5.31 | 3.65 / 1.90 | 7.88 / 3.13 | 21.94 / 17.30 |
| r2b | r1c | 128 x 3 | 0.25, 0.15, 0.6 | 0.5, defaults | 10,000 | 0.001 | 0.2 | 8.37 / 5.23 | 3.77 / 1.97 | 8.22 / 3.40 | 21.78 / 17.08 |
| r2c | random weights | 256 x 4, 128 filters (46.31 M) | 0.25, 0.15, 0.6 | 0.5, defaults | 7,000 | 0.001 | 0.2 | 8.84 / 5.93 | 3.55 / 2.03 | 8.12 / 4.18 | 21.21 / 18.44 |
| r3a | r2b | 128 x 3 | 0.25, 0.15, 0.6 | 0.5, defaults | 12,000 | 0.0007 | 0.2 | 7.88 / 4.87 | 3.59 / 1.91 | 7.48 / 3.23 | 21.24 / 17.21 |
| r3b | r2b | 128 x 3 | 0.25, 0.15, 0.6 | 0.8, stronger | 12,000 | 0.0007 | 0.3 | 7.72 / 4.95 | 3.57 / 1.96 | 7.48 / 3.29 | 21.56 / 16.86 |
| r3c | r3b | 128 x 3 | 0.25, 0.15, 0.6 | 1.0, stronger again | 12,000 | 0.0005 | 0.3 | 7.31 / 4.77 | 3.44 / 1.92 | 7.20 / 3.14 | 21.12 / 16.55 |

Every run: `--joined 0.5 --unipen-cats cursive,text`, batches of 256, the cosine schedule with 300
warmup steps, `--ema 0.9995` (0.999 for r1a), seed 1 from random weights and 2, 3 and 4 for the
later stages. Every run read best at its last step, or (r3a, r3b, r3c) as well there as at its
best: none had begun to get worse.

### What round 2 showed

1. **Real joined writing carries most of the gain.** At the first runs' size, r1a (a UNIPEN share
   of 0.3, with this round's trainer, bending and joined hand, 10,000 steps) read 13.31 / 8.52
   against a2's 33.60 / 22.74, and both guards improved (UJI test writers 7.23 to 4.45, held-out
   fonts 15.52 to 10.82). Without UNIPEN, the trainer, the bending and the mix had together taken
   3,000-step runs only from 43.5 to 38.2 ("Round 2 checks").
2. **Size pays once real writing is in the mix.** 128 x 3 led 64 x 3 at each of 20 evaluations on
   the same data (the training logs; 10.70 against 13.31 at step 10,000).
3. **Training longer, in stages, is the next gain.** A stage restarts the schedule from `best.pt`
   at a lower rate with a new seed; in the training logs, at step 500 its error was at most 0.30
   above where the stage started, and below it by step 2,500 at the latest. Best path by stage:
   9.59, 8.37, 7.72, 7.31. For the third and fourth stages, a paired bootstrap over the 70
   validation people puts the 95% interval of the gain below zero, by best path and by beam.
4. **More UNIPEN and more bending help a little.** A UNIPEN share of 0.6 against 0.5 read 8.37 /
   5.23 against 8.50 / 5.31 (r2b, r2a), for 0.34 points on the held-out fonts; more of it would
   press that guard. Stronger bending with dropout 0.3 (r3b) led the same stage without them (r3a)
   by best path at every evaluation from step 1,500 and ended at 7.72 against 7.88 (a 95%
   interval over people of -0.31 to +0.02), but not by the beam (4.95 against 4.87), most likely
   because the language model already mends most of the letters the bending fixes. The fourth
   stage, every unit bent at about twice the default strengths, lowered both.
5. **The ceiling is not measured.** 256 x 4 with 128 filters (r2c, 46.31 M), from random weights
   on r2b's data, read 8.84 / 5.93 after 7,000 steps: better than 128 x 3 after 10,000 (r1c, 9.59
   / 6.07), not as well as 128 x 3 after 20,000 in two stages (r2b, 8.37 / 5.23), and still
   improving at its last step. Round 3 took it on to 17,000 steps ("The ceiling").
6. **Reading networks trained on UNIPEN.** The header's constants were tuned on synthetic sets
   for a1 and a2. On UNIPEN's validation writers alpha 0.3, beta 1.0, oov 6 read best for every
   round-3 run, on a shallow surface (r3c: 4.11 to 4.27 over alpha 0.3 to 0.4, beta 1 to 1.5 and
   oov 5 to 7). A larger language
   model now gains little: r3c reads 4.11 with `en.lm` (2.1 MB), 4.03 at order 6 (4.2 MB) and
   4.02 with the 13.3 MB model.
7. **Where r3c's errors are.** Spaces are 17.5% of the tuned beam's errors (0.44% of characters
   missed, 0.28% inserted), case 0.34% (A read as a, S as s), and lines of text carry
   62% of the beam's errors. By best path the commonest confusions are i, r and n dropped, n read
   as r or u, m as n, l as t, a as o. A character written alone reads worst, and the beam reads
   isolated capitals and marks worse than the best path does: alone, a character is not language,
   and the model pulls it toward a small letter.
8. **The gap is new hands, not new text.** r2b reads 3,000 of its own training writers' joined
   units at 3.31% and the validation writers' at 8.37%. Most validation labels were also written
   by some training writer (92% of the cursive words, 70% of the lines), yet they read no better
   than labels never seen in training (r3c: 7.35% against 7.27%), and within each category they
   read worse. So the primary measures reading new hands, not remembered text.

### Reproducing r3-2ab

The units a run trains on are fixed by `--seed` and `--workers`; the GPU's arithmetic is not
promised to be the same bit for bit, so a rerun reads close to these numbers, not exactly at them.
r1c to r3c trained on version 1's training writers; `unipen.py --build` makes version 2, whose
training side also holds 7 more writer ids grouped with people already in it (285 more units of
joined writing), so a rerun draws from slightly more of the same people. The round 3 stages
trained on version 2. `average.py` itself is exact: from r3-2a's and r3-2b's `best.pt` it writes
r3-2ab's weights bit for bit.

```sh
PY=~/Library/Caches/grimoire-hwr-venv/bin/python
cd tools/hwr
$PY fetch_data.py --data DATA && $PY fetch_data.py --data DATA --unipen
$PY unipen.py --data DATA --build
$PY lm.py --data DATA --out DATA/lm/en.lm
A="--joined 0.5 --aug 1.0 --aug-slant 0.25 --aug-size 0.25 --aug-aspect 0.19 --aug-wander 0.19 \
    --aug-rotate 5 --dropout 0.3 --ema 0.9995 --device mps --workers 6"
$PY train.py --data DATA --run r1c --device mps --workers 6 --steps 10000 --hidden 128 --layers 3 \
    --mix fonts=0.3,uji=0.2,unipen=0.5 --joined 0.5 --unipen-cats cursive,text --aug 0.5 \
    --lr 0.002 --dropout 0.2 --ema 0.9995
$PY train.py --data DATA --run r2b --init r1c --seed 2 --device mps --workers 6 --steps 10000 \
    --mix fonts=0.25,uji=0.15,unipen=0.6 --joined 0.5 --unipen-cats cursive,text --aug 0.5 \
    --lr 0.001 --dropout 0.2 --ema 0.9995
$PY train.py --data DATA --run r3b --init r2b --seed 3 --device mps --workers 6 --steps 12000 \
    --mix fonts=0.25,uji=0.15,unipen=0.6 --joined 0.5 --unipen-cats cursive,text --aug 0.8 \
    --aug-slant 0.2 --aug-size 0.2 --aug-aspect 0.15 --aug-wander 0.15 --aug-rotate 4 \
    --lr 0.0007 --dropout 0.3 --ema 0.9995
$PY train.py --data DATA --run r3c --init r3b --seed 4 --steps 12000 --lr 0.0005 \
    --mix fonts=0.25,uji=0.15,unipen=0.6 --unipen-cats cursive,text $A
$PY train.py --data DATA --run r3-1a --init r3c --seed 5 --steps 10000 --lr 0.00035 \
    --mix fonts=0.2,uji=0.1,unipen=0.55,chars=0.1,unipen_chars=0.05 --unipen-cats cursive,text $A
$PY train.py --data DATA --run r3-1b --init r3-1a --seed 6 --steps 9000 --lr 0.00025 \
    --mix fonts=0.15,uji=0.1,unipen=0.55,chars=0.08,unipen_chars=0.12 --unipen-cats cursive,text $A
$PY train.py --data DATA --run r3-2a --init r3-1b --seed 7 --steps 8000 --lr 0.0002 \
    --mix fonts=0.12,uji=0.08,unipen=0.6,chars=0.08,unipen_chars=0.12 --unipen-cats cursive,text,words $A
$PY train.py --data DATA --run r3-2b --init r3-1b --seed 8 --steps 8000 --lr 0.00025 \
    --mix fonts=0.12,uji=0.08,unipen=0.5,chars=0.1,unipen_chars=0.2 --unipen-chars-even 1 \
    --unipen-cats cursive,text $A
$PY average.py --data DATA --run r3-2ab r3-2a r3-2b                     # the weight average
$PY evaluate.py --data DATA --run r3-2ab --unipen val --lm DATA/lm/en.lm --grid \
    "alpha=0.2,0.3,0.4;beta=0.5,1,1.5;oov=5,6,7"                         # the constants
$PY evaluate.py --data DATA --run r3-2ab --unipen val --lm DATA/lm/en.lm --grid \
    "alpha=0.3;beta=0,0.25,0.5;oov=4,4.5,5"                              # past two edges
$PY evaluate.py --data DATA --run r3-2ab --unipen val --lm DATA/lm/en.lm --grid \
    "chars_frames=0,14;chars_beta=-2,0" --by-kind                        # reading as characters
$PY lm.py --data DATA --out DATA/packages/org.grimoire.hwr.en.lm --constants beta=0.5,oov=5
L=DATA/packages/org.grimoire.hwr.en.lm
$PY evaluate.py --data DATA --run r3-2ab --unipen val --lm $L           # the primary, by kind
$PY evaluate.py --data DATA --run r3-2ab --lm $L                        # guards, fonts
$PY evaluate.py --data DATA --run r3-2ab --hand 2 --n 1000              # the joined hand
$PY uji.py --data DATA --run r3-2ab --split val                         # UJI validation
$PY export.py --data DATA --run r3-2ab --out DATA/packages/org.grimoire.hwr.en --version 0.4.0
$PY export.py --data DATA --run r3-2ab --out DATA/packages/org.grimoire.hwr.en-f16 \
    --version 0.4.0 --dtype f16
```

w01 is read once a round, at its end, for the recommended model and the ceiling:
`evaluate.py --data DATA --run r3-2ab --ink DATA/real/w01.jsonl --lm $L --show 200`.

## Running it

The Python environment and all data live outside the repository. `DATA` is any folder outside it.

```sh
uv venv --python 3.12 ~/Library/Caches/grimoire-hwr-venv
VIRTUAL_ENV=~/Library/Caches/grimoire-hwr-venv uv pip install -r tools/hwr/requirements.txt
PY=~/Library/Caches/grimoire-hwr-venv/bin/python
cd tools/hwr
$PY fetch_data.py --data DATA                       # fonts, books, the UJI set, SCOWL; about 25 MB
$PY fetch_data.py --data DATA --unipen              # and UNIPEN, about 156 MB (see its terms first)
$PY unipen.py --data DATA --build                   # UNIPEN's units and the writer split
$PY preview.py --data DATA --out /tmp/ink.png       # look at what the generator writes (--aug 1: bent)
$PY preview.py --data DATA --out /tmp/j.png --hand 2   # the joined hand
$PY preview.py --data DATA --out /tmp/u.png --unipen cursive --n 12   # or at UNIPEN's units
$PY cost.py --hidden 128 --layers 3                 # what a size costs on the device
$PY train.py --data DATA --run a1 --device mps      # DATA/runs/a1/; "Training" has the settings
$PY lm.py --data DATA --out DATA/lm/en.lm           # the language model and word list, seconds
$PY evaluate.py --data DATA --run a1 --show 20      # the test sets, best path only
$PY evaluate.py --data DATA --run a1 --lm DATA/lm/en.lm   # best path and beam, side by side
$PY evaluate.py --data DATA --run a1 --unipen val --lm DATA/lm/en.lm   # UNIPEN's validation writers, by category
$PY evaluate.py --data DATA --run a1 --unipen val --lm DATA/lm/en.lm --grid "alpha=0.4,0.6;oov=2,4"
$PY uji.py --data DATA --run a1 --show 20           # words in real, separately written characters
$PY export.py --data DATA --run a1 --out DATA/packages/org.grimoire.hwr.en
$PY export.py --fixture fixtures/tiny               # only when the format or the spec changes
$PY decode.py --fixture fixtures/decode             # only when the reading or its file changes
$PY -m unittest -v test_sheets                      # the sheets, collect.py, the donated source, the guard
HWR_DATA=DATA $PY -m unittest -v test_sheets        # and the checks on the books
HWR_DATA=DATA HWR_W01=1 $PY -m unittest test_sheets.PrivateData.test_w01_collects_as_it_did
                                                    # collect.py on w01's notebook ("Real handwriting")
$PY -m unittest test_fetch_data test_lm             # the pinned books, the language model's text and constants
$PY -m unittest -v test_hwr                         # characters and numbers, the samplers' pinned draws, reading as characters
HWR_DATA=DATA $PY -m unittest test_fetch_data test_lm  # and DATA's books against the pins, en.lm against a rebuild
```

## Real handwriting

```sh
$PY prompts.py --out DATA/hwr-sheets.pdf            # set 1: 12 sheets of 10 rows
$PY prompts.py --set 2 --out DATA/hwr-sheets-2.pdf  # set 2: the same pages and rows, other lines
$PY prompts.py --set 3 --out DATA/hwr-sheets-3.pdf  # set 3: the lines of everyday notes
```

The PDF goes into the device's `import/` folder and becomes a notebook. The writer copies each
line onto the rule under it, at their usual size and speed, with a pen or pencil tool, and uses
Undo and not the eraser for a slip. The notebook's folder (`notebooks/<id>/`) is then copied to a
computer, and:

```sh
$PY collect.py --notebook DATA/donated/<id> --writer w01 --out DATA/real/w01.jsonl
$PY evaluate.py --data DATA --run a1 --ink DATA/real/w01.jsonl --lm DATA/lm/en.lm --show 200
```

Sheets 1 to 6 are sentences, 7 and 8 words, 9 and 10 numbers and marks, 11 and 12 single
characters three times each. Sheets 1 to 10 are the test of a model: 100 lines, about 2,300
characters, enough to tell a character error rate of 10% from one of 13%. A writer's sheets are
either all in the test set or all for training, never split between the two. w01 wrote set 1 and
is the test, and only the test: no run trains on w01 nor is chosen on it. From round 3 it is
read once a round, at the round's end, for the recommended model and the ceiling only. One test
opens its ink otherwise, and only with `HWR_W01=1`: `test_sheets.PrivateData.test_w01_collects_as_it_did`
collects w01's notebook again and compares the result with `DATA/real/w01.jsonl` byte for byte. No model reads the ink
and nothing is measured; it is run only when `collect.py` or the sheets change, and a round's
report records each time it ran.

**Set 2** has the same page, rows and kinds as set 1, in other lines: sheets 1 to 4 sentences, 5
to 7 words, 8 to 10 numbers and marks, 11 and 12 characters (40, 30, 30 and 20 lines), 3,091
characters. Every page's header names the set. No line is one of set 1's or close to one
(`test_sheets.py` says what close is), none comes from a book, and all are CC0. The lines lean on
what the first runs read worst in w01's sheets: e beside i, c and l (niece, ceiling, kettle,
little), l against t, I and 1, short words whose spaces are easy to lose (the fourth sheet's
sentences have 6 or 7 gaps a line), joined letters (ell, ett, ice), numbers with their marks
(dates, times, prices, fractions, codes), and characters written apart. Against set 1's 6, 2, 2
and 2 sheets of each kind, set 2 has 4, 3, 3 and 2: fewer rows of sentences, more of words and
numbers. Its sentence and word rows, the joined writing, hold 1,912 characters and 288 spaces
between words, set 1's 2,266 and 329; outside the held-out slice (below) that is 1,623 and 245,
against set 1's 1,915 and 278 with the same slice out. Spaces are 15.1% of those rows' characters
(set 1: 14.5%), and the rows hold more of e, l, t, i and c (280, 160, 206, 134 and 100, against
234, 72, 133, 96 and 43). The 20 rows of characters set the confusable shapes apart
(e i c, l t I 1, a o u, n m h, r v, 0 O, 5 S, 2 Z), each written alone at least 3 times, and every
digit at least twice; b, d, g, k, p, x and the capitals A, F, J, K, P, X and Y are not written
alone in set 2. Those counts are over all 20 rows. In the 16 outside the held-out slice (below),
the rows a model trains on, v is written alone twice, the digits 3 and 4 once each (one of the
two rows of digits alone, `7 4 1 0 8 5 2 9 6 3 7 0`, is held out) and y not at all (its one row,
`r v r n v u r v y r w v`, is held out). The rows of characters are printed in Courier, where l,
I and 1 differ (in Helvetica l and I are one glyph); the PDF import (hayro) draws Courier with the
fixed-pitch face it carries, as it draws Helvetica with its sans face.

**Set 3** (2026-12-18) has the same page, rows and kinds again, for a writer's third sheets, and
aims at what the owner's everyday notes hold that sets 1 and 2 did not ask for: sheets 1 to 4 are
sentences in a diary's voice (contractions such as I'm and won't, names, days and months, quotes, an
ellipsis), 5 and 6 words (days and months, look-alikes of joined writing such as over and aver,
contractions, place names with Q, Z, V, Y and X), 7 to 10 numbers as notes write them (dates with
ordinals, times and ranges such as 5-6 PM, prices, a list, sums) and 11 and 12 characters: the
capitals A, F, J, K, P, X and Y that set 2 never had written alone, look-alikes of joined writing
(a d g q o, b h k l f, u v w n m) and the marks of notes (`* - -> [ ] TODO DONE`), in Courier
(40, 20, 40 and 20 lines). No line is one of sets 1 or 2 or close to one, none is in a book the
language model learned from, and all are CC0. Set 3 went to the Kindle's `import/` folder; its
held-out slice is every 6th row, as for set 2.

```sh
$PY collect.py --notebook DATA/donated/<id> --set 2 --writer w02 --out DATA/real/w02.jsonl
$PY evaluate.py --data DATA --run a1 --donated w02 --lm DATA/lm/en.lm   # the held-out rows, by kind
```

`collect.py` reads which PDF a notebook was made from (`source.ini` records its SHA-256) and
labels its rows only when that is the PDF `prompts.py` makes for `--set`. It refuses, writing
nothing, another set's PDF (and names the `--set` to give), a retired build (`collect.RETIRED`
says what each was; set 2 as first built, 3 sheets of each kind, is one) and a PDF this
`prompts.py` does not make: such a notebook is collected with the `prompts.py` that made its PDF.
A notebook with no record of its PDF is labeled as `--set`, with a warning. A row of set 2
carries `"set": 2`, and set 1's output is as it always was. A run trains on a writer's set-2 rows
when its `--mix` names `donated` (`--donated w02` is the default):
`train.py ... --mix fonts=0.3,unipen=0.5,donated=0.2`.

w02 is w01's hand again, so a model trained on w02 and measured on w01 shows what a writer's own
sheets do for their reading, not how it reads a new writer. w02's sheets split by row, not by
writer: every 6th row, counted from the first sheet's first row (`(sheet * 10 + row) % 6 == 5`,
`data.held_out`), is held out as `donated_val`, personal validation that is never trained on. In
set 2 that is 20 rows of 493 characters (6 of sentences, 5 of words, 5 of numbers and 4 of
characters), each on an odd-numbered row of a page (1, 3, 5, 7 or 9, counting from 0), and 100
rows to train on. The `donated` source refuses w01 by name (`data.TEST_WRITERS`), every row of
set 1 under any name, and a row whose text is not its set's.

**Everyday notes.** A page of notes is read as a free page: `pagereader.py` finds its lines by
writing order (a stroke near the height of the one before continues its line; one far above or
below, or lower after the pen came back to the left margin, starts one), and inside a line reads
words left to right. A stroke at least two letter heights from end to end and nearly straight (a
strike through words, a stroke of an X over them, a rule, an underline) is not writing and is left
out of every line (`segment`'s `rule`, since 2026-12-18). `notescore.py` scores whole pages against a person's transcription, so a line
found wrong costs what it costs the reading; `notes.py` turns transcribed pages into donated rows
of set `"notes"`, one a line, each line's ink as the page reader finds it:

```sh
$PY notescore.py DATA/real/n01-truth.jsonl MODEL.bin LM.lm --roots DIR[:DIR...]
$PY notes.py LABELS.jsonl --writer notes1 --roots DIR[:DIR...] --out DATA/real/notes1.jsonl --test DATA/real/n01-truth.jsonl
$PY segscore.py DATA/real/d01-truth.jsonl --roots DIR[:DIR...] [rule=0] [--show]
```

A labels file has one label for each line the page reader finds (null for a drawing, a struck word
or a line found wrong) and the lines whose reading was guessed, which are left out; `notes.py`
refuses a page whose labels do not count the reader's lines and a page of the `--test` file. The
`donated` source takes a notes row's text as given (there is no sheet to hold it to), with the
sheets' held-out rule. The owner's first set (2026-12-18): n01, 8 pages and 3,758 characters, is
the test of whole pages and is never trained on; notes1, 20 other pages of their Grimoire notebooks
(301 lines, 5,103 characters, 51 lines held out), trains. Both are private.

A labels file names the line finder its labels were made against (`"finder"`, `notes.FINDERS`; 1,
the finder before the rule, when absent), so a change to the finder never moves a label onto
another line's ink. `segscore.py` measures the finder itself against pages whose written lines
carry boxes: exact lines, a line split into fragments, two lines merged, a line lost, a drawing
read as a line. The line finder is tuned on d01, the owner's development set (12 other pages, 191
lines, private), never on n01. On d01 the rule took exact lines from 158 to 167 of 191, fragments
from 24 to 11, and the reading from 13.17% to 12.16% CER; n01 from 6.95% to 6.81% with the owner's
word list.

A found line the network reads with little confidence is a drawing, a sketch or a scribble, and the
page's reading leaves it out: `decode.confidence` is the mean probability of the network's likeliest
output over the frames where it names a character, and under `decode.DRAWING_FLOOR` (0.6) the line
goes (`notescore.py --floor F`, 0 for none). On d01 it took the reading from 12.16% to 10.88% (a
perfect filter: 10.67%; at 0.75 real lines go, 11.81%); n01 from 6.81% to 6.73%. A page reader in
the runtime has both: the finder's rule and the floor.

## The runtime (stage B, issue #595)

What the device does with a model, in `rust/src/`: `hwr.rs` (feature spec 1, the model file,
the network), `hwrread.rs` (the language model and the beam search: `decode.py` and `lm.py`'s
`LM`, tested against `fixtures/decode/`, reading lone characters as `Reader.as_chars` does),
`hwrpage.rs` (the page reader: `pagereader.py`, tested against `fixtures/pages/`), `hwrpkg.rs`
(recognizer packages) and `hwrindex.rs` (the background reading into `.ink-index/`, which leaves
drawings out by `decode.py`'s floor, and the search). docs/FORMAT.md has the package and the index
files. A change to what the page reader or the floor decides raises `hwrindex.rs`'s `READING`, so the
pages a device has read are read again.

- **Erased ink.** The index job leaves out what erasing hid (`page_droppable`, in the
  background child, at the dpi compaction checks it at). A word erased in part is an open case.
- **Per-character alternates** with a confidence, for the index, are still open: a line's
  best reading and its box are kept.
- **The reading's constants** come from the language model the model file carries: `lm.py`
  writes its `DECODE`, or `--constants` over it, into every file it makes. A network trained
  otherwise may read better at other values: tune them again with `evaluate.py --unipen val
  --grid`.
- **Speed**: the recommended model costs 8.4 million multiply-adds per written character. On a
  Kindle (one core of a Cortex-A53 in 32-bit mode) a line of writing takes about 0.8 s through
  the network and 0.14 s to read; 16-bit weights halve the file, not the time.

## Files

| file | what |
|---|---|
| `features.py` | feature spec v1, the reference |
| `fonts.py`, `text.py`, `synth.py` | glyph paths, the text to write, the synthetic hand |
| `cursive.py` | joined letter forms and connecting strokes for synth.py's hand 2 |
| `data.py`, `model.py`, `train.py`, `evaluate.py` | sources and batches, the network, training, measuring |
| `augment.py` | bending any source's ink the way real pens and hands differ |
| `cost.py` | parameters and multiply-adds per written character for any sizes |
| `average.py` | the weight average of runs of one size, as a new run |
| `decode.py`, `lm.py` | the reading (best path, beam search), the language model and word list |
| `test_fetch_data.py`, `test_lm.py` | tests: the pinned books (and their check before training and test sets read them), the language model's training text, book check and constants |
| `test_hwr.py` | tests: the characters' sampler and sources, the samplers' pinned draws, UNIPEN's retired split, reading as characters, the decode fixture, `average.py` (and r3-2ab as its output), the donated source's bound |
| `export.py` | `model.bin` writer and reader, the reference forward pass, the fixture |
| `uji.py` | words from a public set of real, separately written characters |
| `unipen.py` | UNIPEN's real handwriting: the format, the units, the split by person |
| `pages.py`, `prompts.py`, `collect.py` | page files to ink, the sheets (two sets), labeled real ink |
| `test_sheets.py` | the sheets' pins, `collect.py`, the donated source and its held-out slice, the guard on the sheets' lines |
| `fetch_data.py`, `requirements.txt` | the pinned sources and the pinned environment |
| `preview.py` | a picture of generated or UNIPEN ink |
