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

### 5.1 The two link forms

| From | To | Form | Where |
|---|---|---|---|
| A notebook page | a node | the target `id:<ID>` of a page link | the notebook's `links.ini`, e.g. `link.12=0a1b2c3d,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9` |
| A node | a notebook page | `[[grimoire:n:<notebook>:p<page id>][Notebook / Page name]]` (Org), `[Notebook / Page name](grimoire:n:<notebook>:p<page id>)` (Markdown) | the note's text |

A page's link to a node is a page link like any other: the same lasso area, outline, seed, long-press card, undo,
clipboard and Copy page. Its target is `id:` and the node's ID, 13 to 60 bytes from `!` to `~` (`nav_node_target`,
nav.rs). Every UUID fits; a node whose ID does not cannot be linked from a page ("This note's ID can't be linked
from a page."). Such a link is never a page of the notebook: the PDF export, the notebooks' backlinks and the
Recent chips of Link to... leave it out, and nothing about pages is said for it.

### 5.2 Making a link to a node

- On a page: Links bar > New link (or the `add-link` action), the lasso, then Link to...'s chip **Note...**, after
  Somewhere Else. The chip is there once the notes have a node.
- Note... opens the node picker in the Find sheet's place: a keyboard titled "Link to a note" and up to five rows
  (three sideways). With nothing typed it lists every node, newest file first; typing finds titles (the beginning of
  the title, then of a word, then anywhere; accents and capitals ignored), best first. Once something is typed
  that is no node's title, the last row is "[Create] %s". A tap on a row, or Done on the first row, picks it;
  Cancel goes back to Link to....
- A node picked: the area is linked to it, saved, one undo step; the toast names the node ("Linked to Waves.").
- Create: a new `.org` node at the top of Notes with that title (the FromPage template: its ID drawer, `#+title:`,
  `#+date:` and a line `From [[grimoire:n:<notebook>:p<page id>][Notebook / Page name]]`, or "Notebook, page N"
  for a page with no name in the Index), then the area is linked to it, "Linked to new note «%s»." The page stays
  on the screen: both directions are linked at once.
- Retargeting a page link (its card's Change where it goes...) offers Note... too.

### 5.3 Following links both ways

- A page's link to a node, followed (a finger tap on its area, its Links bar row, its card's **Open note**, or the
  editor's Graph): the page is saved and the notebook's links written, then Grimacs opens the node
  (`grimacs_open_target`, with the page as where it came from). If it cannot, the page stays and Grimacs says why.
  Grimacs's Back returns to that page as it was left (`editor_return_from_grimacs`): the same page, view and back
  list, while the editor still holds the notebook; otherwise the notebook opens at that page.
- The `grimacs` action on a page opens Grimacs the same way; Back returns to the page.
- A node's link to a page, followed in Grimacs, opens the notebook at that page (`editor_open_from_grimacs`). In a
  notebook Grimacs opened, Back with nothing before it on the page's back list, the Links bar's back chip ("Back
  to Grimacs") and the Library button all save the page, close the notebook and return to Grimacs
  (`grimacs_resume`). That holds across links followed into other notebooks, as a notebook the Graph opened goes
  back to the Graph.
- A page's Links bar lists, under Linked from, after the notebooks' rows, one row per node whose note links to the
  page (`roam_page_backlinks`): its title, to `id:<ID>`. A tap opens the node in Grimacs, Back returns. The bar is
  built again when the notes' index moves on.

### 5.4 Labels

| Where | A link to a node shows |
|---|---|
| Links bar rows, Linked from rows, the long-press card's title | the node's title (`roam_title_of`) |
| the same while the notes' index has not read every note yet | "Note" |
| the same once the index has read every note and none has the ID | "Note not found" |
| the long-press card's rows | Open note, Delete link |

### 5.5 What older versions do

| Thing | Older 2.x builds (2.0.0-beta.0 on) |
|---|---|
| `id:` link lines in `links.ini` | carried byte for byte with their area and outline lines: unseen, not tappable, written back after the links they read. Their Copy page, Cut, Paste and Clear page leave them out. A new link of theirs may take a carried link's seed on the same page (32-bit seeds; this build keeps the last line). Inside the budget below they never meet the 16 KiB refusal. |
| `grimoire:` links in notes | plain text in a text note |
| `.org` files in Notes | not listed by Files there (it lists `.md` and `.txt`): unseen, untouched |
| `roam-index.ini`, `grimacs.ini` | never read |
| the notes' positions in the Graph of all notebooks (`pos._roam.<n>` in graph-all.ini) | dropped when their Graph saves: a cache, made again |
| graph-index.ini, backlinks.ini | unchanged: nothing of notes is written there |

### 5.6 The budget

An older build keeps the lines of `links.ini` it does not read in 16 KiB, each line at most 255 bytes, and refuses
to write its links past that. So that every older build can carry a notebook's links to nodes:

- a link to a node's outline line is simplified to at most 255 bytes (points that change the shape least go first;
  an open outline keeps its ends);
- a notebook's links to nodes take at most 12 KiB (`NODE_CARRY_BUDGET`, nav.rs) of their link, area and outline
  lines, line ends counted (`nav_node_carry_bytes`). A new link to a node, a new area or outline, a restored link
  (undo, paste) or a copied page past it is refused: "This notebook has as many note links as older versions of
  Grimoire can keep." A link to a UUID with an area and no outline takes about 90 bytes, so about 130 of them fit.

## 6. The Graph (L5)

(Written by L5.)

## 7. Tests and device checks (L6)

(Written by L6.)
