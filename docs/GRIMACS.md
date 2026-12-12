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

The screen is grimacs.rs (the frame, keys, taps, probes), grimacskeys.rs (the keymap and M-x's names),
grimacsmini.rs (the minibuffer), grimacsdash.rs (the start screen) and grimacscmd.rs (the commands, buffers, files
and grimacs.ini).

### 2.1 The frame

From the top: Grimoire's header (Back, the buffer's name, its actions), the body (the buffer's lines), the mode line
(`-:---  name   Top   L12   (Org)`: `**` edited, `%%` read only; the window's place; the caret's line; the mode),
and the echo row: the four chips `C-x`, `C-c`, `M-x` and `C-g`, then the last message (or the minibuffer). The
header's actions are the keyboard (a line typed on the on-screen keyboard, put in with a line break; Done closes
it), Search (`C-c n f`), Insert link (`C-c n i`) and Links (`C-c n l`); a capture buffer has Check (`C-c C-c`) and
Close (`C-c C-k`) instead of Search and Insert link, and a read-only buffer only Search and Links. While an
on-screen keyboard is up on a screen too short for the header and a row above it (1404x1872 sideways), the header
is put away until the keyboard closes.

The feather under the start screen's items says Grimoire's version.

### 2.2 Buffers

| Buffer | What it is | `q` |
|---|---|---|
| `*dashboard*` | the start screen: the banner, four items, the start line | the buffer shown last |
| `*scratch*` | text that is never saved | |
| `*Messages*` | every echo of this run, the notes the index skipped and why (C-h e) | the buffer it came from |
| a file's name | a note in Notes (`name<2>` for a second of the same name) | |
| `*Buffer List*`, `*Bookmark List*` | C-x C-b, C-x r l: one line each, the file a link | the buffer it came from |
| `*Help*` | C-h k, C-h b | the buffer it came from |
| `*org-roam*` | the node's backlinks (C-c n l, the header's Links; again goes back) | the buffer it came from |
| `*Org Agenda*` | the agenda (the start screen's Open org-agenda, then `t`; M-x org-todo-list): the TODO list | the buffer it came from |

At most eight file buffers: opening a ninth kills the saved one shown least recently ("Killed buffer %s to make
room"); with every one edited, that one is written first. The three Grimacs starts with cannot be killed. A file
that is not there yet opens as an empty buffer and is made at its first save.

The start screen's items are Open project (a notebook, opened at its first page), Open org-agenda (its
dispatcher: `t` the TODO list), Jump to bookmark and Recently opened files, each with its keys in gray. The arrows,
C-n and C-p, `j` and `k`, and Tab move the selection (round past either end); RET or a tap does the item; `g` draws
the screen again; `q` shows the buffer shown last.

### 2.3 Keys

A paired keyboard's keys go to Grimacs while it is in front, with Shortcuts on or off. Everything a key does has a
touch route: the chips open which-key's sheet for their prefix at once, and its rows are tapped through to the
command (C-c, then `n +roam`, then `f`). M-x reaches every command by name.

| Keys | Command | Touch |
|---|---|---|
| C-g | keyboard-quit: a prefix, a question, the mark | the `C-g` chip |
| M-x | execute-extended-command | the `M-x` chip |
| C-x C-f | find-file (Notes only) | `C-x` chip, `C-f` |
| C-x C-s, C-x s | save-buffer, save-some-buffers ("Saved %d buffers") | `C-x` chip |
| C-x b, C-x C-b, C-x k | switch-to-buffer, list-buffers, kill-buffer (it saves first) | `C-x` chip |
| C-x C-c | save every buffer and leave | `C-x` chip, Back |
| C-/, C-_, C-x u | undo | `C-x` chip, `u` |
| C-SPC, C-x h, C-x C-x | the mark: moves select; mark-whole-buffer; exchange-point-and-mark | `C-x` chip |
| C-w, M-w, C-y | kill-region, copy (the keyboard's clipboard), yank | |
| C-k, M-d, M-DEL, C-d | kill-line, kill-word, backward-kill-word, delete-char | |
| C-f C-b C-n C-p C-a C-e, M-f M-b, M-< M->, C-v M-v | moves (the arrows, Home, End and the page keys too) | a finger's swipe turns a screen |
| C-s, C-r | isearch (C-s and C-r again: the next; RET stays; C-g goes back) | |
| C-l | the screen cleaned (a flash) | |
| C-x r m, C-x r b, C-x r l | bookmark-set, bookmark-jump, bookmark-bmenu-list | `C-x` chip, `r` |
| C-x p p | project-switch-project: a notebook | dashboard's Open project |
| C-x 1, 2, 3, 0, o | "One window: this is paper." | |
| C-h k, C-h b, C-h e | describe-key, describe-bindings, view-echo-area-messages | |
| C-c d | the start screen | |
| C-c n f, C-c n i | org-roam-node-find, org-roam-node-insert | header's Search, Insert link |
| C-c n l, C-c n g, C-c n c | the backlinks buffer, the Graph, a chord chart | header's Links |
| C-c n d d y t n f b c v . | the dailies: today, yesterday, tomorrow, a capture, the next and previous, a date, its capture, the folder | `C-c` chip, `n`, `d` |
| RET, C-c C-o | follow the link at the caret (a page, a node, a file in Notes, a web link's message) | a tap on the link |
| C-c C-l, C-c & | insert or edit a link; back along the mark ring | |
| C-c C-t, C-c C-q | the TODO keyword cycled; tags | |
| C-c C-c | a checkbox toggled; in a capture, finish it | header's Check |
| C-c C-k | a capture aborted: its file deleted | header's Close |
| M-RET, M-Left, M-Right | a new item or heading; a heading's level | |
| C-x C-e, M-: | "Grimacs has no Lisp. Try the pen." | |

M-x has the rest by name: org-roam-capture, grimacs-capture-markdown, grimacs-chord-chart, the alias, ref and tag
add and remove commands, org-id-get-create, org-roam-node-random, org-roam-db-sync, org-agenda, org-todo-list,
recentf, revert-buffer, recover-this-file, butterfly. A key bound to nothing says "%s is undefined"; Ctrl with Alt
does nothing. TAB on an Org heading says folding comes later; elsewhere it is the text note's Tab.

### 2.4 The minibuffer and which-key

A question opens the minibuffer: with a paired keyboard in the echo row, its candidates in up to ten rows above
the mode line; after a tap, on the on-screen keyboard with the prompt as its title and a card of up to eight rows
(five sideways, fewer on a short screen). An empty input lists every candidate; typing filters (a name's beginning
first, then the rest); C-n and C-p or the arrows move; the page keys page; Tab completes the common prefix; RET
takes the selected row; M-RET takes the input as typed; a `[Create] %s` row makes a new note; C-g quits ("Quit").
y-or-n questions take only `y`, `n` and C-g. A prefix typed and a pause of 1 s shows which-key's sheet for it at
the foot of the screen; the next key or a tap on a row goes on, C-g or a tap outside closes it.

### 2.5 Refreshes

Entering Grimacs is the only flash besides C-l and M-x butterfly. A typed key redraws only the lines that changed
(fast, presented at once), and the grayscale settles 0.9 s after typing pauses. The mode line and the echo row are
drawn again on their own (fast) when they change. A buffer switch, a minibuffer or which-key opening or closing
redraws the screen in grays.

### 2.6 Saving, files changed on disk, auto-save files

A buffer with edits is written to its file 2 s after typing pauses (retried 10 s later if the write fails), and on
C-x C-s, C-x s, C-x C-c, Back, leaving, and before sleep. Before every write, and when a buffer is shown, Grimacs
is entered or the Kindle wakes, the file is looked at (its size, time and inode):

| File | Buffer | What happens |
|---|---|---|
| unchanged | any | nothing |
| changed | no edits | read again ("Reverted buffer from file"), one undo step |
| gone | no edits | the buffer kept as it is; a save makes the file again |
| changed | edits, Grimacs in front | "%s changed on disk; save anyway? (y or n)": `y` writes over it; `n` keeps the edits in the auto-save file `#name#` and reads the file again ("Your edits are in %s") |
| changed | edits, nobody to ask (sleep, leaving) | the edits written to `#name#`, the file left as it is; asked when the buffer is next shown |

M-x recover-this-file puts `#name#` back into the buffer as one undo step; the next save removes `#name#`. A note
opened while a newer `#name#` is beside it says so. A note Grimacs could not write back byte for byte (not UTF-8,
a control character such as a form feed, mixed line endings) opens read only, says why, and is never written.

### 2.7 grimacs.ini

In Grimoire's data folder beside settings.ini, written atomically and only when it changes, at most 64 KiB:

    # Grimoire: Grimacs's recent files, bookmarks and buffers (deleting it forgets them)
    recent=waves.org
    recent=n:<notebook id>:p<page id>
    bookmark=<offset>,<path>\t<name>
    buffer=<caret>,<path>
    transcriber=<name>

Twenty recent entries at most, newest first. It is read strictly: a line whose path leaves Notes (or whose page
form is not a page's) is dropped, an unknown key is carried as it is, and a file there but unreadable is never
written over. The buffers come back at the next start unread, each read when it is first shown.

### 2.8 Probes and taps

`expect grimacs.KEY` reads: `open`, `from` (library, apps, page, graph, files), `buffer`, `buffers` (file buffers),
`buffer.list`, `file`, `caret`, `selection`, `mark`, `text`, `disk`, `disk.bytes`, `lines`, `dirty`, `saves`,
`echo`, `modeline`, `mini` (the prompt), `mini.input`, `mini.count` (`3/12`), `mini.touch`, `mini.row.N`,
`whichkey` (its prefix), `whichkey.row.N` (`key → command`), `capture`, `readonly` (0, utf8, controls, endings,
asked), `conflict`, `autosave`, `keys`, `keyboard`, `prefix`, `dash.sel`, `dash.row.N`, `line.N` and
`line.N.style`. Text is escaped (`\n`, `\t`, `\\`).

`tap grimacs NAME` taps: `back`, `keys`, `find`, `insert`, `links`, `finish`, `abort`, `footer`, `chip.C-x`,
`chip.C-c`, `chip.M-x`, `chip.C-g`, `wk.N`, `mini.row.N`, `dash.N`, `link.N` and `line.N` (each from 1).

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
