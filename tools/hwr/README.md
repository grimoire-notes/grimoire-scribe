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
than 10 in the synthetic set's hand 1 (8.7 in hand 2, whose tight writers set words closer).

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
- **Donated handwriting** under CC0, when there is some: `prompts.py` makes the sheets a writer
  copies, `collect.py` turns the written notebook into labeled ink.

Left out on purpose: every research set of online handwriting licensed for non-commercial use,
models trained on them, and ink generated by models trained on them. That holds for evaluation too.

Three fonts (EMSTech, EMSNeato, EMSQwandry), two books and the UJI set's 20 test writers are never
trained on. Every report of a training run measures three test sets, all on the held-out books'
text: the training fonts, the held-out fonts, and words in the test writers' characters.

## First runs

5,000 steps of 256 units each (1.28 million units, made as it trains), about 30 minutes on an Apple
GPU. Character error rate by CTC's best path, 2,000 units per test set:

| Run | Training units | Training fonts | Held-out fonts | Real characters, 20 held-out writers |
|---|---|---|---|---|
| a1 | fonts only | 4.2% | 15.9% | 17.3% |
| a2 | 70% fonts, 30% real characters of 40 other writers (`--real 0.3 --warm 1500`) | 6.6% | 15.5% | 7.2% |

The real-character words are unjoined, and in a2 the training and test words are put together the
same way from different people's characters. Neither run has been measured on handwriting written
in lines.

The joined hand, a first check: 1,500 steps, seed 1, 6 workers, the same test sets (in hand 1). From
random weights 1,500 steps end inside CTC's blank-only start, near 95% on every set for both hands,
which compares nothing. From a1's weights, 1,500 more steps:

| Font units (`--joined`) | Training fonts | Held-out fonts | Real characters, 20 held-out writers | Held-out fonts in hand 2 |
|---|---|---|---|---|
| hand 1 (0) | 3.2% | 14.5% | 16.6% | 18.2% |
| half and half (0.5) | 3.6% | 14.9% | 14.7% | 12.8% |
| hand 2 (1) | 4.3% | 16.3% | 15.3% | 12.4% |

The last column is evaluate.py `--hand 2 --n 1000`: the held-out fonts and text written in the
joined hand. Half and half keeps hand 1's sets within half a point and reads the joined hand as
well as hand 2 alone does.

## Running it

The Python environment and all data live outside the repository. `DATA` is any folder outside it.

```sh
uv venv --python 3.12 ~/Library/Caches/grimoire-hwr-venv
VIRTUAL_ENV=~/Library/Caches/grimoire-hwr-venv uv pip install -r tools/hwr/requirements.txt
PY=~/Library/Caches/grimoire-hwr-venv/bin/python
cd tools/hwr
$PY fetch_data.py --data DATA                       # fonts, books and the UJI set, about 22 MB
$PY preview.py --data DATA --out /tmp/ink.png       # look at what the generator writes; --hand 2 the joined hand
$PY train.py --data DATA --run a1 --device mps      # DATA/runs/a1/; add --real 0.3 for run a2's mix
                                                    # and --joined 0.5 for half the font units in hand 2
$PY evaluate.py --data DATA --run a1 --show 20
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
| `cursive.py` | joined letter forms and connecting strokes for synth.py's hand 2 |
| `data.py`, `model.py`, `train.py`, `evaluate.py` | batches, the network, training, measuring |
| `export.py` | `model.bin` writer and reader, the reference forward pass, the fixture |
| `uji.py` | words from a public set of real, separately written characters |
| `pages.py`, `prompts.py`, `collect.py` | page files to ink, the sheets, labeled real ink |
| `fetch_data.py`, `requirements.txt` | the pinned sources and the pinned environment |
| `preview.py` | a picture of generated ink |
