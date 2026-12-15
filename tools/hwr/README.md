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
| Reading | A CTC prefix beam search with a character language model and a word list that prefers but does not require known words (`decode.py`, "Reading" below); CTC best path when there is no language model | Notes are full of names and terms no list has, so the list may never forbid a reading. |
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
from edge to edge.

**The word list.** A word is a run of ASCII letters, compared in lowercase; any other character
ends it (`don't` is `don` and `t`). The list holds every such run of two letters or more in the
source lists, sorted. It never forbids a reading: a word it does not hold costs `oov`, once, either
at the letter after which the word's letters no longer begin any listed word, or at the word's end
when they begin one but are not one. A word of one letter costs nothing, nor does a run of letters
right after a digit (`1st`, `3pm`, `5kg`). "Begins a listed word" is a binary search in the sorted
list (`lm.py` keeps a set of every beginning, which answers the same).

**Constants**, tuned as below and written into the model file's header, where a reader takes them:

| constant | value | what |
|---|---|---|
| `beam` | 64 | prefixes kept after each frame |
| `prune` | 0.0001 | a character is tried at a frame only when its probability there is at least this (below 1/96, so a frame's best output is always tried) |
| `alpha` | 0.7 | weight of the language model's log-probability of each character and of the end |
| `beta` | 2.5 | added for each character read |
| `oov` | 3 | the cost of a word the list does not hold |
| `order`, `keep` | 5; 2, 3, 5, 10 | n-gram length; smallest count kept for orders 2 to 5 |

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
(the word list's length in bytes), the constants above, and `sources`. A level's n-grams are sorted
by context, then by last symbol; node `i`'s children are the next level's nodes `child[i]` to
`child[i + 1] - 1`, sorted by symbol; level 1's node `i` is symbol `i`. A reader refuses a file
whose size is not what the header implies.

`fixtures/decode/` is the runtime's test of the reading: a language model file of order 3 made from
seven lines written for it (3 KB, with a word list of 25 words and the constants above), and
`expected.json` with the model's 96 values after six contexts (`\n` is the edge) and six units of
network output made by hand (each frame: every output at `rest` but those listed), each with its
best path, its beam reading and that reading's score. In three of them the model and the list
mend a letter (`roin`, `nap`, `thc`); a doubled letter, a word no list holds (`zork`) and letters
after a digit (`3pm`) are read as written.

The model as built (`en.lm`): 2,128,694 bytes, of which 1,457,736 are n-grams (96, 9,101, 34,773,
80,269 and 113,181 by order), 670,346 the word list (73,230 words) and 612 the header. For stage B
it goes into the package's one artifact, as a section of `model.bin` after the weights in place
of today's `lexicon` (a `model.bin` format 2); until then `evaluate.py --lm` reads the file on its
own.

**Sources**, and only these:

- The n-grams: the running text of 17 of the 21 books (public domain in the United States). Never
  the two held-out books, nor the two validation books (`lm.VAL_BOOKS`: The Time Machine, and The
  Strange Case of Dr Jekyll and Mr Hyde), kept out so that the constants are tuned on text the
  model has not seen. Added to it, 400,000 units of `text.py`'s sampler over the same 17 books
  (numbers, dates, times, prices, list marks, meaningless strings), about a third of the text. Never
  the sheets' lines (`prompts.py`) nor any test set's labels.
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

**Tuning.** The validation sets (`evaluate.py --val`): 1,000 units each of the validation books'
text in the held-out fonts and in the characters of UJI's 40 training writers. The constants are
those with the lowest mean character error rate over both sets and runs a1 and a2: first the
language model's size and sources at fixed constants, then `alpha`, `beta` and `oov` on a grid,
then `beam` and `prune`. w01 had no part in any choice. When UNIPEN's validation writers exist,
`evaluate.py --val --grid` is how the constants are tuned again on real joined writing.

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
and 3.10% (a2). a2 was trained on the 40 training writers' characters (not on this text), which
is why its second validation set reads so well. By kind, on the held-out fonts' test set (a1):
several words 14.94% to 4.12%, one word 19.05% to 7.56%, units with digits 16.67% to 12.69%,
other 20.50% to 12.79%.
The validation and test sets share the text sampler and the generated units in the language model
come from it too, so the gain on numbers, dates and marks here is likely more than on real notes.

**Cost.** The network is unchanged (2.3 million multiply-adds per written character). The beam, in
Python on the Mac, one core: 13.6 ms a unit at `beam` 64 against 3.3 ms at 16 and 25 ms at 128
(units of 101 frames and 13 characters on average; 1.9 characters tried a frame at `prune`
0.0001). Per frame it updates `beam` x (characters tried + 2) prefixes; each new prefix needs one
language model value: at most `order` walks down the trie, each at most `order` binary searches
among at most 96 children, most of them saved by keeping each context's 96 values once computed,
as `lm.py` does.

## Running it

The Python environment and all data live outside the repository. `DATA` is any folder outside it.

```sh
uv venv --python 3.12 ~/Library/Caches/grimoire-hwr-venv
VIRTUAL_ENV=~/Library/Caches/grimoire-hwr-venv uv pip install -r tools/hwr/requirements.txt
PY=~/Library/Caches/grimoire-hwr-venv/bin/python
cd tools/hwr
$PY fetch_data.py --data DATA                       # fonts, books, the UJI set, SCOWL; about 25 MB
$PY preview.py --data DATA --out /tmp/ink.png       # look at what the generator writes
$PY train.py --data DATA --run a1 --device mps      # DATA/runs/a1/; add --real 0.3 for run a2's mix
$PY lm.py --data DATA --out DATA/lm/en.lm           # the language model and word list, seconds
$PY evaluate.py --data DATA --run a1 --show 20      # best path only
$PY evaluate.py --data DATA --run a1 --lm DATA/lm/en.lm   # best path and beam, side by side
$PY evaluate.py --data DATA --run a1 --val --lm DATA/lm/en.lm --grid "alpha=0.4,0.6;oov=2,4"
$PY uji.py --data DATA --run a1 --show 20           # words in real, separately written characters
$PY export.py --data DATA --run a1 --out DATA/packages/org.grimoire.hwr.en
$PY export.py --fixture fixtures/tiny               # only when the format or the spec changes
$PY decode.py --fixture fixtures/decode             # only when the reading or its file changes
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
$PY evaluate.py --data DATA --run a1 --ink DATA/real/w01.jsonl --lm DATA/lm/en.lm --show 200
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
- **The reading**: `decode.py` and `lm.py`'s `LM` as Rust, tested against `fixtures/decode/`, and
  the language model in the package ("Reading" above). Per-character alternates with a confidence,
  for the index, are still open.
- **The scale of a part of a line**: the caller passes the line's `s` when it reads one word.
- **Speed**: 16-bit or 8-bit weights and the device's timing decide the last sizes.

## Files

| file | what |
|---|---|
| `features.py` | feature spec v1, the reference |
| `fonts.py`, `text.py`, `synth.py` | glyph paths, the text to write, the synthetic hand |
| `data.py`, `model.py`, `train.py`, `evaluate.py` | batches, the network, training, measuring |
| `decode.py`, `lm.py` | the reading (best path, beam search), the language model and word list |
| `export.py` | `model.bin` writer and reader, the reference forward pass, the fixture |
| `uji.py` | words from a public set of real, separately written characters |
| `pages.py`, `prompts.py`, `collect.py` | page files to ink, the sheets, labeled real ink |
| `fetch_data.py`, `requirements.txt` | the pinned sources and the pinned environment |
| `preview.py` | a picture of generated ink |
