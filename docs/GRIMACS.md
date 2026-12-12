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

(Written by L5.)

## 7. Tests and device checks (L6)

(Written by L6.)
