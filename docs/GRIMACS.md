# Grimacs

Grimacs (2.5, issue #492; Rust only) is a screen of Grimoire for notes kept as text: an Emacs-style editor over
the `.org` and `.md` files in Grimoire's own Notes folder, read and written in org-roam's file format so the same
files open unchanged in Emacs on a computer.

## 1. Overview

### 1.1 What Grimacs is

Grimacs looks and answers like a terminal Emacs: a start screen, buffers, a mode line, an echo area, a minibuffer
with a completion list, the pending prefix's keys shown as it is typed, and org-roam's keys for notes. Its editor
is the text note's (textview.rs and textedit.rs, the same engine, every Markdown feature kept) with an Org dialect
added. Its notes are org-roam nodes in `grimoire/notes`, indexed into a cache that can be thrown away at any time
and built again. A node can link to a notebook's page and a page can link to a node; each shows the other in its
backlinks, and the Graph of all notebooks shows the notes as one more island. Everything a key does has a touch
route, because a Kindle without a keyboard has no Ctrl key.

It is a copy in spirit. No Lisp, no evaluation, one window at a time, completion ranked by prefix with substring
matches after them, and e-ink rules first: no flash except on entering, `C-l`, and one easter egg.

### 1.2 How Grimacs is opened

| From | How | Back goes to |
|---|---|---|
| The All apps page | the built-in tile "Grimacs", the page's last launcher, after the installed packages. The home row is unchanged. | the All apps page |
| The Library or a page | the action `grimacs` (Buttons, Gestures and shortcuts: Menus; bound to nothing by default) | where it was opened |
| A page | following a link to a node (`id:`), from the page, the Links bar or the editor's Graph | that page |
| A page | the action `capture-note` ("Capture note", Index): a new node whose body links back to the page | that page |
| The Library's Graph | a note's dot, then Open | the Graph as it was |
| A text note opened from Files | a link to a node (`id:`, `[[Title]]`, `roam:`); a `file:` link only from a note inside Notes | Files at that folder |

Opening Grimacs from the All apps page or the `grimacs` action shows the start screen. Buffers opened before stay
in memory while Grimoire runs. Files still opens `.org` and `.md` notes in the plain text-note screen; Grimacs is
the workspace for nodes, the text note the quick reader. The tile's icon is drawn at run time from the start
screen's banner (its "G"): no new asset and no font change.

Grimacs opens and writes files inside Notes only: every path it uses goes through one resolver (`roam_rel_ok`,
`roam_resolve_rel`, `roam_abs_of` and `roam_autosave_of` in roam.rs), which refuses absolute paths, `~`, drives,
schemes, backslashes, `.` and `..` leaving Notes, names starting with `.` or `#`, and links of any kind on disk.

## 2. Screens and keys (L3)

(Written by L3.)

## 3. Org styling and links in text (L1)

(Written by L1.)

## 4. Nodes, files and the index (L2)

(Written by L2.)

## 5. Notebooks and nodes (L4)

(Written by L4.)

## 6. The Graph (L5)

The Graph of all notebooks shows the notes as one more island, named "Notes" (roamgraph.rs).

### 6.1 The notes' book

- The notes join the Graph as a book with the id `_roam`, which no notebook has: notebook ids are made of digits,
  `-` and hex. A notebook folder made by hand with that exact name leaves the notes out of the Graph, and the log
  says so once.
- Its pages are the nodes that link or are linked (the Graph shows linked things only). A node's page id is the
  FNV-1a 32 of its id; when two ids would share one, the later in id order is hashed again with a salt (1, 2, and
  on) until it is free, and 0 is made 1. The same ids give the same page ids, so a note's dot keeps its place.
- A node's links: to another node as a page of the same book, to a notebook's page as a link to another notebook.
  A page's links to nodes (links.ini `id:<ID>` targets) join that page's own notebook as links to `_roam`.
- Everything about the notes lives in memory. `libindex_graph` adds the book and the pages' links as it builds the
  model; the library index's entries, graph-index.ini and backlinks.ini never hold them (older versions read
  graph-index.ini, where `n:_roam:p..` would be a broken link). While the node index is still being built, the
  Graph shows what it has, and builds again when the index's generation moves.
- The layout child of a big Graph is forked: it inherits the node index as the app holds it and calls the same
  `libindex_graph`, so it lays out the same book. Nothing is read from disk for it and nothing is written before it.
- Positions are kept in graph-all.ini as every notebook's are: `pos._roam.<page id>=<x>,<y>`. They are kept while
  the notes are not in the model (the index being built), and never forgotten as a trashed notebook's are. Older
  versions drop those lines when their Graph saves: the file is a cache.
- The notes count toward the Graph's limits (8000 linked pages, 40000 links). Past them, the Graph opens one
  notebook, and its anchors beside the plot show the notes linked with its pages as a last group, "Notes".

### 6.2 What a note's dot shows and does

- Its label is the note's title (its id when the title is blank), never "Page N". The island's name tag is "Notes".
- Its card says "Waves (note)" and its links ("Links to 2, linked from 1."), with no page number. Rename is off.
- Open (or a second tap) goes to Grimacs at that node (`id:<ID>`). From the Library's Graph, Back in Grimacs shows
  the Graph again as it was, the note still picked; a note that does not open leaves the Graph as it was, its toast
  up. From the editor's Graph, the editor follows the link as it follows a page's.
- The List tab lists a notebook's links between pages only; a page's links to notes are the Graph's anchors and
  the Links bar's.

### 6.3 `C-c n g`

`C-c n g` opens the Library's Graph of all notebooks with the current node's dot picked
(`library_graph_from_grimacs`). However the Graph then closes (its Back, its two-finger gesture, the index-map key),
Grimacs comes back as it was left. A Graph that cannot be built, or a library past the limits (where only one
notebook's Graph can show), leaves Grimacs in front and the Library's toast says why. Opening the Graph of all
notebooks also starts a new pass of the node index over the notes' files.

### 6.4 Checks

- Unit tests: roamgraph.rs (page ids and their salting, the book, labels, the card, targets), libindex.rs (the
  notes in memory only, the same model twice, a notebook named `_roam`), mapview.rs (the island, titles, the card,
  Open, picking a note, kept positions, the limits' fallback with its "Notes" anchors), library.rs (every way the
  Graph closes returns to Grimacs when Grimacs opened it).
- Scenario `tests/scenarios/roam_graph_1.qs` (Rust only): the sim's node graph (`GRIMOIRE_SIM_ROAM_GRAPH`, items
  joined by `;`: `ID=Title` with `_` for a space, `ID>ID`, `ID>NOTEBOOK:PAGE`, `NOTEBOOK:PAGE>ID`) drawn as an
  island; a note picked with `tap map-node note:ID`; the probes `map.notes` (the notes' dots) and
  `map.selected.note` (the picked note's id).

## 7. Tests and device checks (L6)

(Written by L6.)
