# Handwriting recognizer: model, data and training (issue #404)

This folder holds the design of Grimoire's handwriting recognizer and the tools that train it on a
computer. Nothing here runs on the device, and nothing here is built into the app. The on-device
runtime (plain Rust in the core, no new dependency) is a later step; `export.py` and
`fixtures/tiny/` say exactly what it has to compute.

Status: stage A. The pipeline trains on synthetic ink and exports a package. No weights are
published: a model trained only on synthetic ink has not been measured on real handwriting yet.

## Decisions

| Question | Decision | Why |
|---|---|---|
| What is read at once | A line of ink, or a part of one (a word, a few words) | A line gives a steady measure of the writing's size, and the network finds the spaces itself, so a word joined to or split from its neighbour by the segmenter is still read. Word boxes come from where the network emitted each character. |
| Input | Pen positions only: 4 numbers per resampled point (`features.py`) | Time is unreliable on moved, pasted and cut strokes (docs/FORMAT.md: only differences matter), and synthetic ink has no true timing or pressure to learn from. |
| Size and slant | Size from the ink's own spread; slope of the line removed for wide units; slant left in | Training bends the ink's slant, width and size, which costs nothing on the device. A slant estimate can fail; a network that has seen every slant cannot. |
| Network | 1 strided convolution, 3 bidirectional LSTM layers of 64 cells, a linear layer, CTC | 279,456 weights. The convolution cuts the frames the LSTM runs over to a third, which is where the device's time goes. Sizes are data in the model file, so a deeper or wider model needs no new runtime. |
| Alphabet | Printable ASCII (95 characters) and CTC's blank | English first. The alphabet is data in the model file. |
| Reading | CTC best path today; a beam with a word list that prefers but does not require known words, with the runtime | Notes are full of names and terms no list has, so the list may never forbid a reading. |
| Weights on disk | One artifact, `model.bin`, in a package `packages/recognizers/<id>/` | The existing package rules (one artifact, checked by size and SHA-256) apply unchanged. |
| Training framework | PyTorch | CTC loss and bidirectional LSTMs are built in and well tested, and it runs on Apple's GPU and on any other computer. |

Against the plan in the issue: 3 LSTM layers behind a strided convolution in place of 5 layers at
the full point rate. That is about a fifth of the arithmetic per written character (2.3 million multiply-adds against 11 million), for a device
whose processor is the limit. Whether the smaller network gives up accuracy can only be
measured on real handwriting; the depth is one number in the training command.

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
than 10 in the synthetic set.

## Model

```
rows (T, 4)
  -> convolution: 64 filters over 7 rows, stride 3, zero padding 3, ReLU        T' = (T - 1) / 3 + 1
  -> 3 x bidirectional LSTM, 64 cells each way (gates in the order i, f, g, o)
  -> linear to 96 outputs, log-softmax                                           output 0 is the blank
```

Training: CTC loss, AdamW, one-cycle learning rate to 0.003, gradient norm held to 5, dropout 0.1
between LSTM layers, batches of 256 units of like length. CTC emits only blanks for about the first
1,000 steps, then the error falls fast. `--warm N` grows the longest unit from 6 characters to 48
over the first N steps; in the one run that used it, it did not shorten that start.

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

Header keys: `format` (1), `features` (the feature spec's version, 1), `step`, `n_features`, `conv`,
`kernel`, `stride`, `hidden`, `layers`, `n_out`, `dtype` (`f32` or `f16`), `alphabet` (the
characters of outputs 1 and up as hexadecimal code points, separated by spaces), `lexicon` (its
length in bytes, 0 for none). A reader refuses a file whose size is not exactly what the header
implies, and a `format` or `features` it does not know.

Weights, row-major:

1. the convolution: `[conv][kernel][n_features]`, then its bias `[conv]`
2. for each layer, forward then backward: `w_ih [4 x hidden][inputs]`, `w_hh [4 x hidden][hidden]`,
   `b [4 x hidden]` (the two biases of the training framework, added)
3. the output layer: `[n_out][2 x hidden]`, then its bias `[n_out]`

`export.py`'s `read_model` and `run` are this section as code, without the training framework. At
32-bit floats the model above is 1.1 MB, at 16-bit 0.56 MB, plus the word list.

`fixtures/tiny/` is the runtime's test: a model of random weights (9.8 KB), three units of ink and
what `run` gives for them (the frame, every feature row, the best output per frame, the first and
last frame's log-probabilities). It needs no trained weights and no font.

## Training data

Only data the project may train on and ship the result of, commercial use included:

- **Synthetic ink** (`synth.py`). Text set in single-line fonts, whose glyphs are pen paths and not
  outlines, then bent: slant, width, letter and word spacing, taller or shorter ascenders, a
  drifting and waving baseline, each letter a little off in size, place and angle, lowercase
  letters joined, dots and bars added after the word, rounded corners, the pen's sampling distance
  and noise, a stroke now and then split or drawn backwards.
- **Fonts**: 30 faces from a public collection of single-line SVG fonts at a pinned commit
  (`fetch_data.py` lists them with their SHA-256). 27 name the SIL Open Font License in their
  metadata, each derived from a font the file names; 3 derive from the Hershey fonts, whose notice
  allows any use, commercial included, and asks that Dr. A. V. Hershey (U.S. National Bureau of
  Standards) and James Hurt (Cognition, Inc.) be credited with the font data. The fonts are
  fetched, not copied into this repository. Blackletter and doubled-line faces and a face of
  unclear origin are left out. Before weights are published, each face's upstream license is to be
  confirmed once more and a face that cannot be confirmed dropped.
- **Text**: 21 books in the public domain in the United States, for running English, a word list
  with counts, and generated numbers, dates, list marks and meaningless strings.
- **Real characters** (`uji.py`): the UJI Pen Characters set, version 2, under CC BY 4.0: 11,640
  characters written one at a time by 60 people, as pen paths with a baseline. A writer's
  characters set side by side make unjoined words in a real hand. The set's own 20 test writers
  are a test set here; its 40 training writers can be mixed into training (`train.py --real`).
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
  copies, `collect.py` turns the written notebook into labeled ink.

Left out on purpose: every research set of online handwriting licensed for non-commercial use only
(UNIPEN's conditions allow training a recognizer that is sold, II.b above), models trained on them,
and ink generated by models trained on them. That holds for evaluation too.

Three fonts (EMSTech, EMSNeato, EMSQwandry), two books, the UJI set's 20 test writers and UNIPEN's
validation and test writers are never trained on. Every report of a training run measures, on the
held-out books' text, the training fonts, the held-out fonts and words in the UJI test writers'
characters, and (once `unipen.py --build` has run) UNIPEN's validation writers' cursive words and
lines of text. UNIPEN's test writers are measured once a round, with `evaluate.py --unipen test`.

## First runs

5,000 steps of 256 units each (1.28 million units, made as it trains), about 30 minutes on an Apple
GPU. Character error rate by CTC's best path, 2,000 units per test set:

| Run | Training units | Training fonts | Held-out fonts | Real characters, 20 held-out writers |
|---|---|---|---|---|
| a1 | fonts only | 4.2% | 15.9% | 17.3% |
| a2 | 70% fonts, 30% real characters of 40 other writers (`--real 0.3 --warm 1500`) | 6.6% | 15.5% | 7.2% |

The real-character words are unjoined, and in a2 the training and test words are put together the
same way from different people's characters.

Measured afterwards on UNIPEN's validation writers (89 writers, all 26,449 of their units, best
path), neither run having seen UNIPEN: joined writing (cursive words and lines of text, 107,525
characters) a1 39.7%, a2 33.6%; all units a1 41.3%, a2 34.9%.

## UNIPEN

`unipen.py --build` reads the release once (about a minute) into `DATA/unipen/units/` and fixes the
writer split in `DATA/unipen/split.json`: every writer id of the release, by the SHA-256 of the id,
80% training, 10% validation, 10% test. The file is kept once made, so the split is the same every
time; the build itself gives the same bytes every time. `unipen.py` describes the format as it is
read and every rule below.

A unit is one labeled segment: a character, a word or a line of text, its pen-down strokes turned
so that y grows downward (every source of the release stores y growing upward; `--build` prints two
checks per source), its late i dots and t bars moved back to the ink they lie on, and its label in
printable ASCII. Categories and units per split, from 718 writers with units:

| category | what | train | val | test |
|---|---|---|---|---|
| digits | an isolated digit | 11,743 | 2,531 | 1,679 |
| upper | an isolated capital | 23,653 | 2,706 | 1,710 |
| lower | an isolated small letter | 50,492 | 8,635 | 2,232 |
| symbols | an isolated mark | 12,527 | 2,093 | 1,081 |
| cursive | a cursive or mixed word, letters only | 56,133 | 8,417 | 7,718 |
| words | another word: printed, or with digits or marks | 8,023 | 757 | 776 |
| text | a line of free text | 8,854 | 1,310 | 1,533 |
| all | | 171,425 | 26,449 | 16,729 |
| writers | | 559 | 89 | 70 |

Left out, and counted in `DATA/unipen/counts.json`: 802 segments marked BAD (illegible), 1,585
that are only a ligature (one source's own label for the stroke joining two letters), 2 whose
delineation names no ink, 2,531 words and lines of sources whose words are mostly not English
(German sentences, German words, German place names and random letter strings; their characters
stay), and 2,407 segments of text written on more than one line (a unit is at most a line; most are
lists whose words are also word segments). No label has a character outside the alphabet.

`train.py --unipen 0.3` draws 30% of the training units from the training writers (lines of up to
48 characters, as the synthetic text, each a little slanted, widened and turned), `--unipen-cats`
limits the categories, and `--select unipen` keeps as `best.pt` the weights with the lowest error
on the validation writers' joined writing. `evaluate.py --unipen val` prints every category,
`joined` and `all`. Some labels do not match their ink (a lowercase b labeled B, a $ of which only
the bar was segmented): many character segments are of unchecked quality, and they are kept as the
release gives them.

## Running it

The Python environment and all data live outside the repository. `DATA` is any folder outside it.

```sh
uv venv --python 3.12 ~/Library/Caches/grimoire-hwr-venv
VIRTUAL_ENV=~/Library/Caches/grimoire-hwr-venv uv pip install -r tools/hwr/requirements.txt
PY=~/Library/Caches/grimoire-hwr-venv/bin/python
cd tools/hwr
$PY fetch_data.py --data DATA                       # fonts, books and the UJI set, about 22 MB
$PY fetch_data.py --data DATA --unipen              # and UNIPEN, about 156 MB (see its terms first)
$PY unipen.py --data DATA --build                   # UNIPEN's units and the writer split
$PY preview.py --data DATA --out /tmp/ink.png       # look at what the generator writes
$PY preview.py --data DATA --out /tmp/u.png --unipen cursive --n 12   # or at UNIPEN's units
$PY train.py --data DATA --run a1 --device mps      # DATA/runs/a1/; add --real 0.3 for run a2's mix
$PY evaluate.py --data DATA --run a1 --show 20
$PY evaluate.py --data DATA --run a1 --unipen val   # UNIPEN's validation writers, by category
$PY uji.py --data DATA --run a1 --show 20           # words in real, separately written characters
$PY export.py --data DATA --run a1 --out DATA/packages/org.grimoire.hwr.en
$PY export.py --fixture fixtures/tiny               # only when the format or the spec changes
```

## Real handwriting

```sh
$PY prompts.py --out DATA/hwr-sheets.pdf            # 12 sheets of 10 rows
```

The PDF goes into the device's `import/` folder and becomes a notebook. The writer copies each
line onto the rule under it, at their usual size and speed, with a pen or pencil tool, and uses
Undo and not the eraser for a slip. The notebook's folder (`notebooks/<id>/`) is then copied to a
computer, and:

```sh
$PY collect.py --notebook DATA/donated/<id> --writer w01 --out DATA/real/w01.jsonl
$PY evaluate.py --data DATA --run a1 --ink DATA/real/w01.jsonl --show 200
```

Sheets 1 to 6 are sentences, 7 and 8 words, 9 and 10 numbers and marks, 11 and 12 single
characters three times each. Sheets 1 to 10 are the test of a model: 100 lines, about 2,300
characters, enough to tell a character error rate of 10% from one of 13%. A writer's sheets are
either all in the test set or all in the training set, never split.

## Left for the runtime (stage B)

- **Erased ink.** An erase stroke hides ink without removing it from the page file, so a reader
  of strokes sees words that are no longer on the page. Compaction drops strokes erasing hid
  entirely; the index job has to leave out the rest (the same rule, without its cost on a heavy
  page), and a word erased in part is an open case.
- **The lexicon beam** and per-character alternates with a confidence, for the index.
- **The scale of a part of a line**: the caller passes the line's `s` when it reads one word.
- **Speed**: 16-bit or 8-bit weights and the device's timing decide the last sizes.

## Files

| file | what |
|---|---|
| `features.py` | feature spec v1, the reference |
| `fonts.py`, `text.py`, `synth.py` | glyph paths, the text to write, the synthetic hand |
| `data.py`, `model.py`, `train.py`, `evaluate.py` | batches, the network, training, measuring |
| `export.py` | `model.bin` writer and reader, the reference forward pass, the fixture |
| `uji.py` | words from a public set of real, separately written characters |
| `unipen.py` | UNIPEN's real handwriting: the format, the units, the writer split |
| `pages.py`, `prompts.py`, `collect.py` | page files to ink, the sheets, labeled real ink |
| `fetch_data.py`, `requirements.txt` | the pinned sources and the pinned environment |
| `preview.py` | a picture of generated or UNIPEN ink |
