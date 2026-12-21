# Grimacs

For the keys as a user's guide, see [GRIMACS-README.md](GRIMACS-README.md). For the owner's design decisions, in their own words,
see [DESIGNER-FEEDBACK.md](DESIGNER-FEEDBACK.md).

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

It is a copy in spirit. No Lisp evaluation: the init file is read as data, a fixed set of forms, each doing what keys
can do (section 2.12). One window at a time, completion as Emacs's default completion styles find it (with
matches inside a word too), and e-ink rules first: no flash except on entering, `C-l`, and one easter egg.

### 1.2 How Grimacs is opened

| From | How | Back goes to |
|---|---|---|
| The home row | the built-in launcher "Grimacs", after Files, Package Store and Share (#524) | the home |
| The All apps page | the same launcher, once, in the home row's order (Files, Package Store, Share, Grimacs, then the installed packages) | the All apps page |
| The Library or a page | the action `grimacs` (Buttons, Gestures and shortcuts: Menus; bound to nothing by default) | where it was opened |
| A page | following a link to a node (`id:`), from the page, the Links bar or the editor's Graph | that page |
| A page | the action `capture-note` ("Capture note", Index): a new node whose body links back to the page | that page |
| The Library's Graph | a note's dot, then Open | the Graph as it was |
| A text note opened from Files | a link to a node (`id:`, `[[Title]]`, `roam:`); a `file:` link only from a note inside Notes | Files at that folder |

Opening Grimacs from a launcher or the `grimacs` action shows the start screen. It is left by the header's Back
(every buffer saved first), by C-x C-c (as Emacs's, section 2.3), and by evil mode's `:q`, each to where it was
opened from. Buffers opened before stay
in memory while Grimoire runs. Files still opens `.org` and `.md` notes in the plain text-note screen; Grimacs is
the workspace for nodes, the text note the quick reader. The tile's icon, the Hungry Tome (a horned book opened like a mouth, one eye on its cover, its pages for
teeth), is drawn at run time from a 24 x 24 grid in grimacsdash.rs: no new asset and no font change.

On a reader (a device whose platform names no files reach, as the Kindle's), Grimacs opens and writes files inside
Notes only: every path it uses goes through one resolver (`roam_rel_ok`, `roam_resolve_rel`, `roam_abs_of` and
`roam_autosave_of` in roam.rs), which refuses absolute paths, `~`, drives, schemes, backslashes, `.` and `..` leaving
Notes, names starting with `.` or `#`, and links of any kind on disk. On a computer it reaches the account's files
as Emacs does, and inside Grimoire's data folder still writes only notes and its own files (section 2.11).

## 2. Screens and keys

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

**The on-screen keyboard is a setting** (#563): Settings > Controls > On-screen keyboard in Grimacs, off by default
on every platform (Kindle, Supernote, computers, iPad), for when no keyboard is at hand. Off, the header has no
keyboard button, and a question a tap or a click opens is the minibuffer in the echo row, its candidate rows
tappable, as with a keyboard (section 2.5). On, the keyboard button is in the header, and a tap or a click on a
question (a chip, which-key's row, the header's Search) brings up the on-screen keyboard with the question as its
title, on a computer too: each key is a tap, and the chips give C-x, C-c, M-x and C-g. `M-x
grimacs-on-screen-keyboard` turns the same setting on and off ("On-screen keyboard enabled", "On-screen keyboard
disabled").

The feather under the start screen's items says Grimoire's version.

### 2.2 Buffers

| Buffer | What it is | `q` |
|---|---|---|
| `*dashboard*` | the start screen: the banner, five items, the start line | the buffer shown last |
| `*scratch*` | text that is never saved | |
| `*Messages*` | every echo of this run, the notes the index skipped and why (C-h e) | the buffer it came from |
| `*Grimacs Guide*` | the guide and quickstart, read-only Org (C-h t, section 2.13) | the buffer it came from |
| a file's name | a note in Notes (`name<2>` for a second of the same name) | |
| `*Bookmark List*` | C-x r l: one line each, the file a link | the buffer it came from |
| `*org-roam*` | the node's backlinks, reflinks and (when the init file lists them) unlinked references as org-roam's sections (C-c n l, the header's Links; again goes back; section 2.3) | the buffer it came from |
| `notes/` (a folder's name and `/`; `/` for the data folder) | dread's listing of a folder (C-x d, section 2.10); one at a time | the buffer it came from |

At most eight file buffers: opening a ninth kills the saved one shown least recently ("Killed buffer %s to make
room"); with every one edited, that one is written first. The three Grimacs starts with cannot be killed. A file
that is not there yet opens as an empty buffer and is made at its first save; a new `.org` or `.md` note in Notes
starts with the header a node made by C-c n f has (its id drawer or front matter, its title from the file's name,
today's date), modified, typing after it (#550). A computer file outside Notes starts empty, as in Emacs.

The start screen's items are Open project (a notebook, opened at its first page), Jump to bookmark, Recently
opened files, Open private configuration (the init file, section 2.12) and Guide and quickstart (section 2.13),
each with its keys in gray. The arrows,
C-n and C-p, `j` and `k`, and Tab move the selection (round past either end); RET or a tap does the item; `g` draws
the screen again; `q` shows the buffer shown last.

### 2.3 Keys

A paired keyboard's keys go to Grimacs while it is in front, with Shortcuts on or off. Everything a key does has a
touch route: the chips open which-key's sheet for their prefix at once, and its rows are tapped through to the
command (C-c, then `n +roam`, then `f`). M-x reaches every command by name.

| Keys | Command | Touch |
|---|---|---|
| C-g, Esc | keyboard-quit: a prefix, a question, the mark. Esc with nothing pending does only that too (#524) | the `C-g` chip |
| M-x | execute-extended-command | the `M-x` chip |
| C-x C-f | find-file (Notes only on a reader; any path on a computer) | `C-x` chip, `C-f` |
| C-x C-s, C-x s | save-buffer, save-some-buffers ("Saved %d buffers") | `C-x` chip |
| C-x b, C-x C-b, C-x k | switch-to-buffer (C-x C-b too), kill-buffer (a note is saved first; a computer file with edits asks) | `C-x` chip |
| C-x C-c | save-buffers-kill-terminal (below) | `C-x` chip, `C-c` |
| Back (the header's) | save every buffer and leave | Back |
| C-x d | dread: a folder's listing (section 2.10) | `C-x` chip, `d` |
| C-/, C-_, C-x u | undo | `C-x` chip, `u` |
| C-SPC, C-x h, C-x C-x | the mark: moves select; mark-whole-buffer; exchange-point-and-mark | `C-x` chip |
| C-w, M-w, C-y | kill-region, copy (the keyboard's clipboard), yank | |
| C-k, M-d, M-DEL, C-d | kill-line, kill-word, backward-kill-word, delete-char | |
| C-f C-b C-n C-p C-a C-e, M-f M-b, M-< M->, C-v M-v | moves (the arrows, Home, End and the page keys too) | a finger's swipe turns a screen |
| C-s, C-r | isearch (C-s and C-r again: the next; RET stays; C-g goes back) | |
| C-l | the screen cleaned (a flash) | |
| C-x C-+, C-x C-=, C-x C--, C-x C-0 | text-scale-increase, text-scale-decrease, text-scale-set: every buffer's text a step of 1.2 larger or smaller, or back to the default 85% of the body's size; right after one, `+`, `=`, `-` or `0` alone again (text-scale-adjust's repeat). grimacs.ini keeps it (#550) | |
| C-+, C-=, C--; Command (s-) with +, =, - | grimacs-zoom-in, grimacs-zoom-out: the same step at once, with no repeat keys after it, so a `-` typed next is a dash. (In Emacs C-- is negative-argument; Grimacs's prefix argument is C-u and M-0 to M-9, M--, for the dailies' commands: section 4.5.) (#569) | |
| C-x r m, C-x r b, C-x r l | bookmark-set, bookmark-jump, bookmark-bmenu-list | `C-x` chip, `r` |
| M-%, M-x replace-string | query-replace (`y`/SPC replace, `n`/DEL skip, `!` the rest, `.` this one and stop, `q`/RET/Esc stop, C-g quit, `?` the keys; another key stops and does its own), replace-string: the text as typed, not a regexp; a search with no capital matches any case and the replacement then follows the case it replaces (case-fold-search, case-replace); in the region, else from the caret to the end; nothing typed: the last pair again ("Replaced %d occurrences"). `!` and replace-string are one undo step (#551) | |
| M-q | fill-paragraph: the paragraph at the caret to fill-column (70; the init file's `(setq fill-column N)`), a list item's hang kept; a heading, keyword, drawer, table or comment line is no paragraph (#551) | |
| C-t, M-t, M-u, M-l, M-c | transpose-chars, transpose-words, upcase-word, downcase-word, capitalize-word (#551) | |
| M-s o | occur: *Occur* lists the lines with the text (as typed), RET or `o` goes to one, `n` `p` move, `q` leaves (#551) | |
| C-x ( C-x ) C-x e, F3 F4 | kmacro-start-macro, kmacro-end-macro, kmacro-end-and-call-macro (then `e` alone again), kmacro-start-macro-or-insert-counter, kmacro-end-or-call-macro: the keyboard's keys recorded as Grimacs takes them, Def in the mode line meanwhile; F3 in a macro puts in its counter (#551) | |
| C-x r s (x), C-x r i (g), C-x r SPC, C-x r j | copy-to-register, insert-register, point-to-register, jump-to-register: the next key names the register (a run's; not kept) (#551) | `C-x` chip, `r` |
| C-x r k, C-x r y, C-x r o, C-x r t | kill-rectangle, yank-rectangle, open-rectangle, string-rectangle: the rectangle between the mark and the caret, a column a character (a tab counts one) (#551) | `C-x` chip, `r` |
| TAB on a heading, S-TAB | org-cycle (FOLDED, then CHILDREN: its own text and its children each folded, then SUBTREE; EMPTY ENTRY with nothing under it), org-global-cycle (OVERVIEW: the top headings, CONTENTS...: every heading, SHOW ALL). Markdown's `#` headings too (markdown-cycle). A folded heading's last line ends in `...` (org-ellipsis); the file is written whole. M-x outline-show-all opens every fold (#552). S-TAB works from anywhere in the buffer: a fold that closes over the caret moves it to the end of the heading line the fold hangs from, where Emacs draws point, and the fold stays shut (#569) | |
| M-Up, M-Down | org-metaup, org-metadown (org-move-subtree-up, -down): a heading's subtree past the subtree of its level before or after it (not past its parent: "Cannot move past superior level or buffer limit"), its folds kept; elsewhere the line past the line before or after it (#552) | |
| M-S-Left, M-S-Right | org-promote-subtree, org-demote-subtree: every heading of the subtree at the caret a level up or down ("Cannot promote to level 0"; Markdown's stops at `######`) (#552) | |
| S-Up, S-Down, S-Right, S-Left on an Org heading | org-priority-up, org-priority-down (none → `[#B]`, then `[#A]` or `[#C]`, past them none), org-shiftright, org-shiftleft (the TODO keyword a step on or back; back from none: the last keyword). Off a heading, the shifted arrows select (#552) | |
| C-c # | org-update-statistics-cookies: `[n/m]` and `[n%]` counted again, as after C-c C-c, C-c C-t and S-Left/S-Right: a heading's counts the checkboxes of its own text's top items, or with none its child headings with a TODO keyword and how many are done; an item's counts its child items' checkboxes (Org's defaults) (#552) | |
| C-x n s, C-x n n, C-x n w | org-narrow-to-subtree (markdown's too), narrow-to-region (the region's whole lines), widen: Narrow in the mode line; the caret stays inside, what is typed at the end is inside; C-s, M-%, replace-string and M-s o keep inside it; the file is written whole (#552) | |
| C-c ., C-c ! | org-time-stamp, org-time-stamp-inactive: the date asked (`Date+time [YYYY-MM-DD]: `, read as org-read-date reads one: RET today, `.`, `+3`, `-2`, `+2w`, `+1m`, `+1y`, `2026-12-24`, `12-24` and `24` (the next such day), a weekday's name or its first three letters (the nearest, today too), `14:30` with any) and written as Org writes one, `<2026-12-16 Wed 14:30>` or `[...]`, the weekday in English. On a timestamp it is changed, `+N` counting from its own date (#554) | |
| C-c C-s, C-c C-d | org-schedule, org-deadline: the heading at or above the caret's planning line (the line after it) gets `SCHEDULED: <...>` or `DEADLINE: <...>` (both on the one line); again, it is changed (#554) | |
| S-Up, S-Down, S-Right, S-Left on a timestamp | the part under the caret a step on or back (S-Up, S-Down: the year, the month, the day, the hour, the minutes by 5), the day (S-Right, S-Left); a repeater or a range's end is kept. Before a heading's priority and keyword (#554) | |
| TAB, S-TAB, RET on a table's line | org-table-next-field (the table aligned first: each column as wide as its widest cell, a column right-aligned when at least half its filled cells are numbers, org-table-number-fraction; a rule drawn `\|---+---\|`; past the last cell a new row; `\|-` typed then TAB a rule), org-table-previous-field ("Cannot move to previous table field"), org-table-next-row (a new row when the next is a rule or there is none; RET at the line's very start breaks the line). No formulas (#555) | |
| C-c C-c, C-c -, C-c \| in a table | org-table-align; org-table-insert-hline (a rule under the row); org-table-create-or-convert-from-region (with a region its lines split at tabs when every line has one, else at commas when every line has one, else at runs of spaces; with none `Table size Columns x Rows [e.g. 5x2]: `, the table on the caret's line when it is blank, else after it, a rule after its first row). Off a table C-c - is org-toggle-item: the line an item (a heading's stars too), an item a line (#555) | |
| M-Left, M-Right, M-Up, M-Down, M-S-Left, M-S-Right, M-S-Up, M-S-Down in a table | org-table-move-column-left, -right, org-table-move-row-up, -down ("Cannot move column further left", "Cannot move row further"), org-table-delete-column, org-table-insert-column (to the left, the caret in it), org-table-kill-row, org-table-insert-row (above). Off a table M-S-Up and M-S-Down drag the line (org-drag-line-backward, -forward) (#555) | |
| C-c C-w, C-c M-w | org-refile, org-refile-copy: `Refile to: ` with every heading of the `.org` notes the index holds, as Org lists them with org-refile-use-outline-path `file` (`plan.org/Projects/Garden`; the subtree's own headings left out); a note's name alone, its end. The subtree goes last under its target, a level below it (a top heading at a note's end); another note is changed in its buffer when one visits it (written unless it had edits of its own), else in its file. "Cannot refile to position inside the tree or region" (#555) | |
| C-c $, C-c C-x C-s | org-archive-subtree: to the archive note beside the note, `plan_archive.org` (Org's default `plan.org_archive` is no note Grimoire keeps), made with Org's line `Archived entries from file plan.org`; the subtree a top heading at its end with ARCHIVE_TIME (`2026-12-16 Wed 17:02`), ARCHIVE_FILE, ARCHIVE_OLPATH, ARCHIVE_CATEGORY and ARCHIVE_TODO in its drawer; the archive note written. "Subtree archived in file: plan_archive.org" (#555) | |
| C-c C-x a, C-c C-x A | org-toggle-archive-tag (the tags ending at column 77, org-tags-column); org-archive-to-archive-sibling: the subtree last under its sibling `Archive` (made with the ARCHIVE tag when missing), with ARCHIVE_TIME (#555) | |
| C-c C-e in an Org note | org-export-dispatch: `m` Markdown (ox-md: `m` to `plan.md` beside the note, a note the index keeps; `M` *Org MD Export*), `h` HTML (ox-html: `h` to `plan.html`, `H` a buffer), `t` plain text (ox-ascii: `a`, `u` or `l` to `plan.txt`; `A`, `U` or `L` a buffer). Written over, as Org writes. The title, headings with their TODO keywords, paragraphs, lists and checkboxes, tables (the rows before the first rule a header), src, example and quote blocks, fixed-width lines, rules, the inline markup and links (`id:` and `file:` links to the other note's export); no comments, keywords, drawers, planning lines, priorities or tags; no table of contents or section numbers (as `#+OPTIONS: toc:nil num:nil`). The M-x names org-md-export-to-markdown, org-md-export-as-markdown, org-html-export-to-html, org-html-export-as-html, org-ascii-export-to-ascii, org-ascii-export-as-ascii. In Emacs-Lisp buffers C-c C-e stays eval-buffer (#555) | |
| C-c a, then a or t | org-agenda: `a` (org-agenda-list) the week from Monday: each day's headings scheduled, due, or with an active timestamp in their line or their text, timed ones first; today also what was scheduled before and is not done (`Sched. 2x:`) and the deadlines of the next 14 days (`In 6 d.:`) or missed (`2 d. ago:`). `t` (org-todo-list) every heading with a TODO keyword not done. The `.org` notes the index holds (an open buffer's text in place of its file's; Markdown notes have no planning). *Org Agenda*: RET or `o` the heading, `n`, `p`, `f` and `b` a week, `.` this week, `g` again, `q` (#554) | |
| C-x p p | project-switch-project: a notebook | dashboard's Open project |
| C-x 1, 2, 3, 0, o | "One window: this is paper." | |
| C-h k, C-h e | describe-key (the echo area says what the keys run), view-echo-area-messages | |
| C-h t | grimacs-guide (or help-with-tutorial): the guide, section 2.13 | dashboard's Guide and quickstart |
| C-c d | the start screen | |
| C-c n f, C-c n i | org-roam-node-find, org-roam-node-insert (where no link can go, as on the start screen, it opens the node asked for, as C-c n f does: #550). A new node is made through the init file's capture templates when it sets them (section 4.5, #611) | header's Search, Insert link |
| M-TAB | completion-at-point: the note title in `[[...]]` at the caret, in corfu's popup (section 2.4). Emacs's other key for it, C-M-i, is Ctrl with Alt, which Grimacs never reads (#610) | a tap on the popup's row |
| C-c n l, C-c n g, C-c n c | org-roam-buffer-toggle (the *org-roam* buffer, below), the Graph, a chord chart | header's Links |
| C-c n d d y t n | the dailies: today, yesterday, tomorrow (each with a count: C-u 3 C-c n d y is three days ago), a capture today (C-u: today's note) | `C-c` chip, `n`, `d` |
| C-c n d f b c v . | org-roam-dailies-goto-next-note, -goto-previous-note (with a count: that many notes on), -goto-date, -capture-date (the date asked with the calendar: section 4.5), -find-directory (dread on the dailies' folder) (#611) | `C-c` chip, `n`, `d` |
| RET, C-c C-o | follow the link at the caret (a page, a node, a file in Notes, a web link's message). C-c C-o off a link, as Org 9.8's org-open-at-point: on a heading's line the links of its entry (up to the next heading, each once, none in a source block) are offered: one is followed at once, several are listed in the minibuffer as Org lists them, `[1]  description (link)`, under "Select link to open, RET to open all:" (a row's digit or a tap follows it, RET every one, `q` "Abort", any other key "Invalid link selection"); a heading with none says "No links"; anywhere else "No link found" | a tap on the link |
| C-c C-l, C-c & | insert or edit a link; back along the mark ring | |
| C-c C-t, C-c C-q | the TODO keyword cycled; tags | |
| C-c C-c | a checkbox toggled; in a capture, finish it | header's Check |
| C-c C-k | a capture aborted: its file deleted; a template's capture into a note that was there takes out what it put in and writes the note, as org-capture does (#611) | header's Close |
| M-RET, M-Left, M-Right | a new item or heading; a heading's level. M-RET puts a blank line before the new entry as org-blank-before-new-entry says: by default before every new item, and before a new heading when the heading at the caret has one before it (`auto`) (#570) | |
| C-x C-e, M-: | "Grimacs has no Lisp. Try the pen." | |

A function key bound by Grimacs or the init file runs its command; one bound to nothing types nothing (#551).
M-x has the rest by name: org-roam-capture (with the init file's templates: a node asked for, new or there, and a
template's text put in it), org-roam-dailies-capture-yesterday and -capture-tomorrow, grimacs-capture-markdown,
grimacs-chord-chart,
grimacs-on-screen-keyboard (section 2.1), the alias, ref and tag
add and remove commands, org-id-get-create, org-roam-node-random, org-roam-db-sync,
recentf, revert-buffer, recover-this-file, make-directory, butterfly, org-pretty (section 3.6), org-indent-mode (section
3.7), dread, and org-roam-extract-subtree, org-roam-refile, org-roam-ref-find, org-roam-promote-entire-buffer and
org-roam-demote-entire-buffer (below; org-roam's maps bind none of them). A key
bound to nothing says "%s is undefined"; Ctrl with Alt does nothing. On a computer Command is `s-` (section 2.11).

C-x C-c leaves as Emacs's save-buffers-kill-terminal does (#524). With nothing unsaved Grimacs is left at once, for
where it was opened from. Each file buffer holding edits is asked about in turn, "Save file %s? (y or n)": `y`
writes it, `n` leaves it unsaved. When one is left unsaved, "Modified buffers exist; exit anyway? (yes or no)" is
asked, its first row `no` (RET alone stays, the edits kept): `yes` kills the unsaved buffers, their edits gone and
their files as they were, and leaves. As Emacs's yes-or-no-p, a yes-or-no question takes what is typed as it is:
`yes` typed whole (or its row picked), never `y`, which is asked again. C-g at either question stays. Every
question has rows a finger taps. TAB on a heading folds (below); elsewhere it is the text note's Tab.

#### The *org-roam* buffer (#612)

C-c n l shows the node at point in *org-roam* as org-roam-mode draws it: the node's title and a blank line (org-roam's
header line), then each section org-roam-mode-sections lists (the init file's, GRIMACS-INIT.md; by default Backlinks
and Reflinks). A section is its heading with its count, `Backlinks (2)`, its entries, and a blank line; one with no
entries is left out. An entry is its source's link and outline path, `[[id:A][Alpha]] (Top)` (a file node's `Top`),
its preview (the text around the link, as org-roam-preview-default-function takes it) and a blank line;
`:unique t` lists a node once. The notebook pages that link to the node come after the backlinks as `Pages (N)`, a link
a line (Grimoire's own). Previews are read from at most 32 files a section, as before.

Sections fold as magit-section's: a hidden section's body is left out of the view, `...` after its heading
(magit's `…`). The keys are magit-section-mode-map's and org-roam-mode-map's:

| Keys | Command |
|---|---|
| TAB | magit-section-toggle (the root: "Cannot hide root section") |
| C-c TAB, C-TAB, M-TAB | magit-section-cycle: the section, then its children's headings, then all of it |
| S-TAB (`<backtab>`) | magit-section-cycle-global: every section shown, then headings only, then all hidden |
| `^`, `n`, `p`, M-n, M-p | magit-section-up, -forward, -backward, -forward-sibling, -backward-sibling ("No next section", "No previous section", "No parent section") |
| `1` to `4`, M-1 to M-4 | magit-section-show-level-N (the section at point), magit-section-show-level-N-all |
| `g` | revert-buffer: built again, point at the start, every section shown |
| RET, C-RET | org-roam-buffer-visit-thing: an entry's heading its node (org-roam-node-visit), a preview the source at the link (org-roam-preview-visit: the caret on the link, its line shown), an unlinked reference's line its place (org-roam-grep-visit), a page its page; a section's heading "There is no thing at point that could be visited" |
| a tap | on an entry's link or a preview: as RET; on a heading off its link: TAB (magit's double click) |
| `q` | quit-window: back to the buffer it came from |
| SPC, DEL, `<`, `>` | scroll-up-command, scroll-down-command, beginning-of-buffer, end-of-buffer (special-mode-map's, the parent of magit-section-mode-map) |

`h` and `?` (describe-mode), `0`, `5` to `9` and `-` (digit-argument, negative-argument) are special-mode-map's too;
Grimacs has neither command.

**In evil mode** the keys are looked up as Emacs looks them up in org-roam's buffer with Evil alone (#607).
magit-section puts a section's keymap on its text as a `keymap` text property, and that ranks above the emulation
keymaps evil's states are; so what a key does depends on the line point is on:

| Point on | Keys |
|---|---|
| an entry (org-roam-node-map), a preview (org-roam-preview-map), an unlinked reference (org-roam-grep-map), a page's line (as an entry) | every key of the table above, before evil's: TAB, C-TAB, M-TAB, S-TAB, C-c TAB, `^`, `n`, `p`, M-n, M-p, `1` to `4`, M-1 to M-4, `g` (org-roam-buffer-refresh, so no `gg` or `gj` there), RET and C-RET (org-roam-node-visit, org-roam-preview-visit, org-roam-grep-visit), `q`, SPC, DEL, `<`, `>`. The keys it leaves free are evil's: `j`, `k`, `w`, `G`, `/`, `v`... (and `h`, `?`, `0`, `-`, which Emacs gives describe-mode and the arguments there) |
| the title's lines, a section's heading (`Backlinks (2)`; magit-section-heading-map binds only the mouse) | evil's keys: TAB is C-i, evil-jump-forward (evil-want-C-i-jump), RET evil-ret, `n` evil-search-next, `p` evil-paste-after ("Buffer is read-only"), `1` to `4` a count, `q` evil-record-macro, `^` and `g` evil's. The keys evil leaves free fall to org-roam-mode-map: S-TAB, C-TAB, M-TAB, C-c TAB, M-n, M-p, M-1 to M-4, C-RET |

A count typed before a key of the entry's map is dropped, as digit-argument's is by magit-section's commands. So
`q` leaves the buffer from an entry or a preview, and is evil's on a heading (evil-collection binds no `q` here).

evil-collection's keys are there only when the init file turns them on: `(evil-collection-init)` (the modes of
evil-collection-mode-list: magit-section and org-roam by default), `(evil-collection-init 'magit-section)`,
`(evil-collection-init '(magit-section org-roam))`, the same in `(use-package evil-collection ... :config ...)` or
`:init`, or a hook (GRIMACS-INIT.md). They are evil-collection's own, read from its source at commit bbb8153
(2026-12-14), `modes/magit-section` and `modes/org-roam`: normal state keymaps of magit-section-mode-map and
org-roam-mode-map (evil-collection-define-key), which rank below an entry's keymap and above evil's own maps:

| Keys (normal state) | Command | Mode |
|---|---|---|
| TAB, S-TAB | magit-section-toggle, magit-section-cycle-global | magit-section |
| C-TAB, M-TAB | magit-section-cycle | magit-section |
| `1` to `4`, M-1 to M-4 | magit-section-show-level-N, -N-all | magit-section |
| C-j, C-k | magit-section-forward, magit-section-backward | magit-section |
| `gj`, `gk`; `]]`, `[[` | magit-section-forward-sibling, -backward-sibling (`]` and `[` alone with evil-collection-want-unimpaired-p nil) | magit-section |
| `gh` | magit-section-up | magit-section |
| `z1` to `z4`, `zr`, `za`, `zo`, `zO`, `zc`, `zC` | with evil-collection-magit-section-use-z-for-folds t, in place of M-1 to M-4: show-level-N-all, -4-all, toggle, show, show-children, hide, hide-children | magit-section |
| RET, C-RET | org-roam-buffer-visit-thing | org-roam |
| `gr` | org-roam-buffer-refresh | org-roam |

So on a section's heading TAB folds, `1` shows level 1 and RET says "There is no thing at point that could be
visited"; `n` and `p` stay evil's there (evil-collection binds neither). On an entry the entry's map still comes
first: `g` builds the buffer again, so `gj`, `gk`, `gh` and `gr` are keys of the headings and the title only; C-j,
C-k, `]]` and `[[` work everywhere. evil-collection's other modes are not Grimacs's.

When org-roam-mode-sections lists `org-roam-unlinked-references-section`, `Unlinked References:` comes last with
`Searching...` under it: the notes the index holds (`.org` and `.md`, the node's own file left out) are searched a
part at a time on idle steps (none over 10 ms on the Kindle), each line where the node's title or an alias is a whole
word, any case, as org-roam's ripgrep pattern means it (text in brackets, a link's, passed over), listed as
org-roam lists them, `name:row:col line` (the name cut at 15). At the end `Searching...` goes and the heading
counts them, `Unlinked References (3)`. Typing never waits for it; a key or touch in the buffer first finishes the
build (not the search). org-roam searches with `rg` over the `.org` files with that pattern; there is no ripgrep on
a reader, and the pattern's bracket part as org-roam writes it misses links inside a line.

The first showing builds what the screen holds (and the lists of what comes after it) and paints it; the rest is
added on idle steps after it, each under 10 ms on the Kindle (`roam bench`, section 4.9).

#### org-roam's node commands (#612)

By M-x, with org-roam's names:

- org-roam-extract-subtree: the heading at point becomes a note of its own. `Extract node to: ` offers
  org-roam-extract-new-file-path filled in (`20261219052220-top_heading.org`, in Notes); the subtree, given an id
  when it has none, is cut, made a top heading and then the note's file node (promote-entire-buffer below), written
  (never over a file: "%s exists. Aborting") and indexed at once; the source is saved, and one undo there takes the
  cut back. Before the first heading (or on a heading at the very start): "Already a top-level node". C-g at the
  path changes nothing (org-roam gives the heading its id and saves before it asks).
- org-roam-refile: `Node: ` with node-find's rows, the nodes alone; the subtree at point, or the region when it is a
  tree ("The kill is not a (set of) tree(s).  Use ‘C-y’ to yank anyway" when not), goes last under the node, a level
  below it (a file node: a top heading at its note's end), its tags aligned, in the node's buffer (made without
  being shown when no buffer visits it): undo works in both buffers, which are saved as any edit is. Before the
  first heading the whole note goes (demoted first, as org-roam does); a note left empty is deleted and its buffer
  killed, without a question, but only after the target's note is written (org-roam deletes it first and leaves the
  target to be saved; a note has no auto-save file to fall back on): when the target cannot be written, "Cannot
  write %s" and nothing moves. "Target is the same as current node"; a node inside what moves: "Cannot refile to
  position inside the tree or region" (org-roam would paste it into itself and delete both); a Markdown note's node:
  "Not an Org note: %s". org-roam deletes the region from point, which is the region only when point is at its start;
  Grimacs deletes the region.
- org-roam-ref-find: `Ref: ` over every node's refs as org-roam's refs table keeps them (`//example.org/page`, a
  citation's key without its `@`), the node's title in gray beside each; the node picked is visited.
- org-roam-promote-entire-buffer: a note of one top heading and nothing before it becomes its file node: the
  heading's line goes, `#+title:` (its title without keyword, priority or tags) and its tags as `#+filetags:` go
  after the drawer, every other heading a level up; else "Cannot promote: multiple root headings or there is extra
  file-level text". A planning line under the heading goes after the keywords, so the drawer stays first and the
  note keeps its id (org-roam leaves it first and its tag step fails, "No node at point").
- org-roam-demote-entire-buffer: every heading a level down, `#+title:` the top heading with `#+filetags:` as its
  tags (column 77), both keywords taken out; a note with no `#+title:` takes its name (org-roam stops with an error
  there, its headings already demoted).

Each is one undo step; the tags of a heading that moves are aligned again, as Org's promote and demote align them.

### 2.4 The minibuffer and which-key

A question opens the minibuffer: with a paired keyboard in the echo row, its candidates in up to ten rows above
the mode line; after a tap, on the on-screen keyboard with the prompt as its title and a card of up to eight rows
(five sideways, fewer on a short screen). An empty input lists every candidate; typing filters (a name's beginning
first, then the rest); C-n and C-p or the arrows move; the page keys page; Tab completes the common prefix; RET
takes the selected row; M-RET takes the input as typed; a `[Create] %s` row makes a new note; C-g quits ("Quit").
y-or-n questions take only `y`, `n` and C-g. A prefix typed and a pause of 1 s shows which-key's sheet for it at
the foot of the screen; the next key or a tap on a row goes on, C-g or a tap outside closes it. The candidates' names
are folded (accents, capitals) once for a list, and a character that only adds to the input searches only the rows
the input before it found; node-find's list is made again only when the index, the notebooks' index, the notes folder
or the language changed since it was last made (#606).

**Completion styles** (complstyle.rs, #610). Every minibuffer matches as Emacs's default `completion-styles` (basic,
partial-completion, emacs22) do, with Grimoire's folding on top (accents and capitals ignored, and a match inside a
word as well as at its start). One word ranks as before: a name's beginning, a word's beginning, then inside. Several
words (or a `*`) match as partial-completion cuts them, at `-`, `_`, `.`, `/`, `:`, `|` and spaces: `gar pl` finds
"Garden plan" and `o-r-n` finds org-roam-node-find, ranked after the names the input matches as one string. With the
caret moved inside the input, what is before it and what is after it are matched in that order (basic's), and when
that finds nothing, what is before it alone (emacs22). An input that only grew at its end still searches only the
rows found before.

**Node rows** (roamdisplay.rs, #610). node-find's and node-insert's rows follow `org-roam-node-display-template`, as
org-roam-node--format-entry makes them: the string form, `(concat ...)` of strings and `(propertize S 'face F)`, with
`${title}`, `${tags}` (each `#tag`), `${olp}` (joined by ` > `), `${file}`, `${aliases}`, `${refs}` and `${id}`, each
with a width (`${tags:10}`, padded or cut) or `*` (the room left: the row's columns less one, less org-roam's own count
of the template). A propertized part, such as the manual's tags with org-tag's face, is drawn gray. The minibuffer
matches the whole text the template makes, so a tag cut short is still found; C-c n i's description is the title or
alias picked. A field Grimacs lacks (`${todo}`) is empty and noted in *Warnings*; a function is noted there too, and
the rows stay `${title}`, the default. The rows are made once for each generation of the index.

**Completion at point** (grimacscapf.rs, #610). M-TAB runs completion-at-point with org-roam's completion functions.
In a note's `[[...]]` or `[[roam:...]]` (org-roam-bracket-completion-re: the caret from the title's start to its
end, the closing `]]` there, not in a src block) it completes the title against every title and alias. The title
taken makes the link `[[id:X][Title]]` from its `[[`, with the caret after the `]]`, in one undo step; in a `.md`
note it is md-roam's `[[Title]]`. A name two nodes have is put in as it is and said ("Multiple nodes exist with title
or alias"), as org-roam's error leaves it. With `org-roam-completion-everywhere` the word at the caret (not in a link)
completes too, and becomes the link. Nothing found says "No match"; a whole title no other one starts with says "Sole
match" and is taken; one title is taken at once; several put in the part they start with and open corfu's popup
under the field: up to ten rows, by length and then alphabetically, those starting with the input first, the input
itself first of all, a bar when there are more. C-n, C-p, M-n, M-p and the arrows move the selection (never round),
the page keys page, M-< and M-> go to the first and the last; TAB and RET take it; M-TAB puts in the part they share;
C-g and Esc close it; a tap on a row takes it, and a press anywhere else closes it. Typing, deleting and moving along
the line keep it while the caret stays in the field, and it is found again once typing pauses (an input with a space
that finds nothing shows a "No match" row); any other key closes it first. With `(global-corfu-mode)` and
`corfu-auto` it opens by itself: after a typed character or a delete, `corfu-auto-delay` (0.2 s) with no other key,
and `corfu-auto-prefix` (3) characters of the field before the caret; not when its one title is the input already.
Grimacs has no electric-pair-mode: as in Emacs without it, the field needs its `]]` (type `[[]]`, then C-b C-b).

Under Evil the popup leaves Evil its keys, as Emacs does with Evil alone (#610). corfu's map is a minor mode's
(completion-in-region-mode, in minor-mode-overriding-map-alist) and Evil's state maps come before it
(emulation-mode-map-alists), so a key Evil binds is Evil's with the popup up; and corfu reaches C-n, C-p, C-v, M-v,
C-a, C-e, M-< and M-> only by `<remap>` of next-line, previous-line, scroll-up-command and the rest, which never
see a key Evil's map took. In insert state Esc (evil-normal-state), C-n and C-p (evil-complete-next, -previous),
C-v (evil-quoted-insert), C-a (evil-paste-last-insertion), C-e (evil-copy-from-below) and C-d (evil-shift-left-line)
close the popup and go on to Evil, Esc also making the state normal; C-g, RET, TAB, M-TAB, the arrows, M-n and M-p,
which corfu binds itself and Evil's insert map does not, stay the popup's. In normal and visual state Evil's motion
map also takes the arrows, RET, TAB (C-i), C-f, C-b and the scroll keys. A key the init file binds in the state's
evil map is Evil's; one it takes out of it (`(define-key evil-insert-state-map (kbd "C-n") nil)`) is the popup's
again. evil-collection's corfu keys (evil-collection-corfu) come with Grimacs's evil-collection reader (#612).

### 2.5 Refreshes

Entering Grimacs is the only flash besides C-l and M-x butterfly. A typed key redraws only the lines that changed
(fast, presented at once), and the grayscale settles 0.9 s after typing pauses. The mode line and the echo row are
drawn again on their own (fast) when they change. A buffer switch, a change of frame (an on-screen keyboard docked or
put away, so the touch minibuffer and the composer), C-l and the text scale redraw the whole screen in grays.

A minibuffer with a paired keyboard and which-key's sheet opening or closing (#606) refresh in grays only what the
overlay covers and covered, with the mode line, the echo row and the body's lines that changed: what the old one
covered is cleared, the body's lines under it drawn again (the dashboard drawn again inside it only), and nothing
else of the screen is touched, so no pixel of it stays and the header never flashes. Rows that a narrowing input
takes away refresh fast with the rest of the typing and settle in grays. When anything else of the frame changed
with it (another buffer, its name, an overlay reaching the header or a capture buffer's line) it is the whole screen
in grays, as a buffer switch. The status bar's clock is drawn again when the minute changes, the bar alone refreshed
in grays, as the home screen's is: no overlay redraws the whole screen to bring it up to date any more.

Completion's popup (#610) opens in one gray refresh of its own rect. As it narrows or its selection moves, what it
covers and covered is refreshed fast and settles in grays; a line typed under it is drawn with the popup over it, in
that line's own refresh. Closed, it is cleared, the lines under it are drawn again, and exactly its rect is refreshed
in grays. Typing never waits for it: it is found again and drawn once input pauses.

### 2.6 Saving, files changed on disk, auto-save files

A buffer with edits is written to its file 2 s after typing pauses (retried 10 s later if the write fails), and on
C-x C-s, C-x s, Back, leaving, and before sleep (C-x C-c asks first, section 2.3). Before every write, and when a buffer is shown, Grimacs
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

A note in folders not made yet opens as "(New file)" with "Use M-x make-directory RET RET to create the directory
and its parents"; the 2 s write leaves it, and a save asks "Directory %s does not exist; create? (y or n)" (`n` or
C-g: "Canceled", the edits kept). Entering Grimacs makes the Notes folder when it is not there; a file or a link in
its place says "Notes (%s) is not a folder Grimacs can use."

On a computer (section 2.11) a note keeps every rule above. A file outside Notes is written only on a save asked
for, never 2 s after typing; its edits go to an auto-save copy in `grimacs/auto-save/` 30 s after typing pauses
and on Back, leaving and sleep. The stamps and the question above hold for it as for a note.

### 2.7 grimacs.ini

In Grimoire's data folder beside settings.ini, written atomically and only when it changes, at most 64 KiB:

    # Grimoire: Grimacs's recent files, bookmarks and buffers (deleting it forgets them)
    recent=waves.org
    recent=n:<notebook id>:p<page id>
    bookmark=<offset>,<path>\t<name>
    buffer=<caret>,<path>
    file-recent=~/Documents/plan.txt
    file-bookmark=<offset>,~/Documents/plan.txt\t<name>
    file-buffer=<caret>,~/Documents/plan.txt
    transcriber=<name>
    evil=1
    pretty=0
    zoom=71

`pretty=0` is written while org-pretty is off (section 3.6); without it, it is on. `zoom=` is the text's size in
percent of the body's, 50 to 200, written when it is not the default 85 (section 2.3's C-x C-+, #550). Recent entries newest first:
`recentf-max-saved-items` of them (20 unless the init file sets it, at most 100), written up to half the file's
64 KiB. It is read strictly: a line whose path leaves Notes (or whose page
form is not a page's) is dropped, an unknown key is carried as it is, and a file there but unreadable is never
written over. The buffers come back at the next start unread, each read when it is first shown.

The `file-` keys hold files outside Notes on a computer (section 2.11), by their paths with `~`; `recent=`,
`bookmark=` and `buffer=` stay Notes only. Where there is no files reach the `file-` keys are unknown keys, carried as
they are, so a grimacs.ini copied to a reader reads as before. On a computer a `file-` line whose path cannot be
read as one is dropped; a path that no longer opens (a disk not plugged in) is kept, and refused only when opened.
The recent entries are of both kinds.

### 2.8 Probes and taps

`expect grimacs.KEY` reads: `evil` (off, normal, insert, visual, replace, emacs), `evil.keys` (a command's keys typed so far),
`evil.reg` (the unnamed register), `chips` (the echo row's chips as drawn), `open`, `from` (library, apps, page, graph, files), `buffer`, `buffers` (file buffers),
`buffer.list`, `file`, `caret`, `selection`, `mark`, `text`, `disk`, `disk.bytes`, `lines`, `dirty`, `saves`,
`echo`, `modeline`, `mini` (the prompt), `mini.input`, `mini.count` (`3/12`), `mini.touch`, `mini.row.N`,
`whichkey` (its prefix), `whichkey.row.N` (`key → command`), `capture`, `readonly` (0, utf8, controls, endings,
asked; on a computer grimoire, notanote, hardlinks, owner, protected), `loc` (`note:<path in Notes>`,
`file:<path with ~>`), `backup` (a computer file's `name~` as read, `-` when none), `conflict`, `autosave`, `keys`,
`keyboard` (1 while the header's keyboard is up), `osk` (1 while Settings' On-screen keyboard in Grimacs is on),
`prefix`, `dash.sel`, `dash.row.N`, `line.N`,
`line.N.style`, `line.N.seen` (the line as drawn: hidden markers left out, a flower or bullet as `✿ ❀ ✾ ❁ – ◦ •`, an
entity as its character), `line.N.x` (the line's indent from the body's left in pixels: org-indent's, a list item's
hang), `pretty` (1 while org-pretty is on), `indent` (1 while org-indent is on in the buffer), `mode` (the mode line's
mode: Org, Markdown, dread...),
and dread's `dread.dir` (`/notes`), `dread.sel` (the entry at point), `dread.entries` (the names in order, a mark
before a marked one: `*a.org`, `Dc.org`) and `dread.count`. Text is escaped (`\n`, `\t`, `\\`).

`tap grimacs NAME` taps: `back`, `keys`, `find`, `insert`, `links`, `finish`, `abort`, `footer`, `chip.C-x`,
`chip.C-c`, `chip.M-x`, `chip.C-g`, `chip.SPC` (evil mode's leader, by its key, when the init file set one) and
`chip.state`, `wk.N`, `mini.row.N`, `dash.N`, `link.N` and `line.N` (each from 1).

### 2.9 Evil mode

`M-x evil-mode` (or the init file's `(evil-mode 1)`) turns vim's keys on and off; it is off at first and
grimacs.ini keeps it (`evil=1`). The keys are standard Evil's, a copy of evil-maps.el at emacs-evil/evil 76e094309f
with Evil's defaults (#607). What Doom changes in Evil comes from the init file, as it does in Emacs: a leader with
`evil-set-leader`, `evil-want-C-u-scroll`, `evil-want-Y-yank-to-eol` (docs/GRIMACS-INIT.md: "Keys" for the leader,
"Settings" for the variables). The echo area
says "Evil mode enabled" or "Evil mode disabled". The mode line shows the state before the buffer's name: `<N>`
normal, `<I>` insert, `<V>` visual (by character or by line), `<R>` replace, `<E>` Emacs. Every buffer shown starts
in normal state. The code is grimacsevil.rs.

**States.** In normal and visual state the keys below are Evil's, and a held key Evil does not bind (C-x, C-c, M-x,
C-s, C-a...) goes on to Emacs's, as Evil's global map has it. Insert state takes Evil's insert keys (below) and leaves
every other key to Emacs, typing included. Replace state (`R`, or `<insert>` in insert state) types over the text; DEL
gives back what it took; `<insert>` there is insert state a character on. Emacs state (`C-z`) leaves every key but C-z to Emacs; `\` runs one Emacs command. Esc and
C-[ go back to normal state; in normal state Esc says nothing. C-g is keyboard-quit, as in Evil: it drops a command
being typed, a prefix, which-key or the minibuffer and leaves visual state, but insert, replace and Emacs state stay.
A change typed in a read-only buffer says "Buffer is read-only"; a key Evil does not have says "%s is undefined".
Lines are the text's lines, not the rows a long line wraps to (gj, gk, g0, g^ and g$ go by the rows).

| Keys (normal state) | What they do |
|---|---|
| h j k l, the arrows, SPC DEL | a character, a line (the column kept); SPC as l, DEL as h |
| w b e ge, W B E gE | words (letters, digits, `_`; punctuation a word of its own), WORDs (anything but blanks) |
| 0 ^ $ g_, N\| | the line's start, its first non-blank, its end, its last non-blank; column N |
| gg G, N% go gM | the first line, the last (a count: that line; the column kept); N percent down; the Nth character; the line's middle |
| f F t T, ; , | to (before) a character on the line; again, reversed |
| % [( [{ ]) ]}, { } | the matching bracket, the unmatched one; the paragraph's end, start |
| H M L, RET + -, _ | the screen's top, middle, bottom line; the next, previous line's first non-blank; N-1 lines down |
| C-d, C-f C-b, C-e C-y | half a screen down; a screen down, up; the view a line down, up |
| zt zz zb, z RET z. z- | the cursor's line to the top, middle, bottom; the same with the cursor on its first non-blank |
| m, \` and ' | a mark set (a to z, and \` ' < > [ ]); to it, to its line. Marks of Evil's own: `<` `>` the last selection's ends, `^` where insert state was left, `.` the last change, \` the place before the last jump |
| C-o, C-i (TAB) | the jump list, back and on (G, gg, %, { }, searches, marks are jumps); \`\` and '' the place before the last |
| g; g, | the last change |
| a count before any | that many times (`3w`, `2dd`, `d2w`, `2d3w` six words); C-u a count of 4 (C-u C-u 16, C-u 3 the 3) |
| d c y, > <, g~ gu gU g?, gq gw | with a motion or an object: delete, change (then insert state), yank; shift by evil-shift-width (4) to a multiple of it; turn the case, down, up; rot13; fill the lines to fill-column (gw the cursor stays) |
| iw aw iW aW io ao, i" i' i\` a" a' a\`, i( ib i[ i{ iB i< and a..., ip ap | text objects: inner and around |
| dd cc yy >> <<, g~~ guu gUU g?? gqq gww | whole lines (`cc` keeps the indent) |
| D C Y; x X s S | to the line's end; Y the line (evil-want-Y-yank-to-eol: to its end); a character after, before; s and S change |
| r, J gJ, ~ | replace a character; join lines (one space between, none); turn the case |
| p P gp gP; C-p (M-y) C-n after one | put after, before (gp gP: the cursor after it); the kill ring's earlier, later text in its place |
| u, C-r, . | undo, redo (a change and its typing are one step); the last change again (with what was typed after it; a count replaces its own) |
| i a I A o O, gi gI | insert state: here, after, at the first non-blank, at the end, a new line below, above; where insert state was last left, at the line's start |
| v V, gv | visual state by character, by line; the last selection again |
| R, C-z, \\ | replace state; Emacs state; one Emacs command |
| / ?, n N, * # g* g# | search forward, backward (the minibuffer, as isearch); again, reversed; the word at the cursor (whole; or within words) |
| gd | to the word's first use in the buffer |
| q and a register, q; @ and a register, @@; Q | record a macro, stop; play it (a count times), the last again; play the last recorded |
| :, & g& | the `:` line; the last `:s` again on the line, on every line |
| zo zO zc za zr zm | in Org and Markdown: show the heading's children, all below it; hide it; toggle; show all; hide all |
| ZZ ZQ | `:x`, `:q!` |
| gf [f ]f, gF [F ]F, gx, C-^ C-6 | visit the file named at the cursor (gF [F ]F: at the line after its colon, `notes.org:12`); open the web address at the cursor as C-c C-o does; the buffer shown before |
| "x before a command | the register it reads or keeps |

**Visual state:** the motions move the cursor and the selection follows; `d` `x` delete, `c` `s` change, `y` yanks;
`X` `D` `Y` `C` `S` `R` take whole lines; `>` `<` shift the lines; `~` `u` `U` (and `g~` `gu` `gU` `g?`) turn the case;
`gq` `gw` fill; `J` `gJ` join; `r` and a character replace every character; `p` puts the register in the selection's
place and keeps what it held, `P` the same but keeps the register as it was; `I` `A` insert at its start, after its
end; `i` and `a` with an object select it; `o` `O` go to the other end; `gv` the last selection; `v` and `V` switch or
leave; Esc and C-g leave.

**Insert state:** C-w deletes the word before; C-t C-d shift the line by evil-shift-width; C-y C-e copy the
character above, below; C-n C-p complete the word from the buffer (the nearest first, again for the next); C-r and a
register puts it in; C-k and two characters type a digraph (`a:` is ä, `Eu` €); C-q and C-v a character as it is; C-a
types the last insertion again (C-@ then leaves); C-o runs one normal-state command; S-left S-right go a word;
`<insert>` replace state; C-z Emacs state. TAB, RET, DEL, C-u and everything else are Emacs's.

**Registers,** as Evil's: the unnamed one (the kill ring's latest, which also goes on the keyboard's clipboard as
M-w), `"a` to `"z` (`"A` to `"Z` append), `"0` the last yank, `"1` to `"9` the kill ring, `"-` a delete within a line,
`"_` nothing kept, `"+` and `"*` the clipboard, and `".` (the last insertion), `":` (the last `:` line), `"/` (the last
search) and `"%` (the buffer's name) to read. When the clipboard holds something else (M-w, a copy made elsewhere),
`p` and `P` put that, as Evil does with Emacs's kill ring.

**The `:` line** takes `w`, `q` (leave, as Back), `wq` and `x` (save every buffer and leave), `q!` (the buffer's
edits not yet written dropped, then leave), `wa`, `qa`, `wqa`, `up`, `e FILE` (find-file; after `e ` the files in
Notes complete as C-x C-f's do; `e` alone is C-x C-f; `e!` reverts), `b NAME` (a buffer, completing; `b` alone is C-x
b), `bn` `bp`, `bd`, `ls`, `noh`, a line's number, and with a range (`N`, `N,M`, `.`, `$`, `%`, `'x`, `'<,'>` from
visual state, `+N` `-N`): `d`, `y` (a register after it), `j`, `>` `<`, `m N`, `t N` (or `co`), `s/old/new/flags`
(`g`, `i`; `&` and `&&` again), `sor`, `u`, `red`. Anything else says "Not an editor command: %s".

**The leader.** As in Evil there is none at first: SPC is evil-forward-char. The init file sets one:

```elisp
(evil-set-leader 'normal (kbd "SPC"))   ; as Doom: SPC in normal state
(evil-set-leader 'motion (kbd ","))     ; or another key, in normal and visual state
(evil-set-leader nil (kbd "C-SPC"))     ; in every state, insert too
```

Its key then runs `<leader>`'s keys, which-key's sheet after the pause, and those you bind with `(kbd "<leader>...")`
in evil-define-key or define-key. Grimacs's own, as Doom has them (written with SPC):

| Keys | Command |
|---|---|
| SPC f f, SPC ., SPC f s, SPC f r | find-file, find-file, save-buffer, recentf (`+file`) |
| SPC b b, SPC ,, SPC b k, SPC b s | switch-to-buffer, switch-to-buffer, kill-buffer, save-buffer (`+buffer`) |
| SPC : | execute-extended-command |
| SPC h k | describe-key (`+help`) |
| SPC q q | save every buffer and leave (`+quit`) |
| SPC n r f, i, r, g, n | node-find, node-insert, the backlinks buffer, the Graph, org-roam-capture (`+notes`, `+roam`) |
| SPC n r d t, y, m | the dailies: today, yesterday, tomorrow (`+dailies`) |
| SPC n c | a chord chart |
| SPC t e | evil mode off (`+toggle`) |
| SPC d | the start screen |

On the start screen in normal state `j`, `k` and RET work as before, and the leader and `:` are evil's.

**Kept different,** where Grimacs cannot do what Evil does: TAB on an Org heading or table row is org-cycle (Evil's
C-i, the jump list, elsewhere), as Grimacs has no evil-org; RET in the start screen, dread and the special buffers
keeps their own (in a note it is Evil's, the next line; C-c C-o opens a link). Grimacs has no windows (C-w, `:sp`
`:vs` `:new` `:clo` `:on` `:res`), tabs (gt gT, `:tabnew`...), tags (C-] g C-] C-t), outside programs (K, `!`, `:!`,
`:make`) or sideways scrolling (zh zl ze zs zH zL: it wraps lines), so those keys say "%s is undefined" and those
commands "Not an editor command: %s". `/`, `?` and `:s` match text as it is written (Grimacs has no regular
expressions); a jump list is the buffer's own; `>` and C-t indent with spaces (Evil follows indent-tabs-mode); the `:`
line is Grimacs's minibuffer, with its rows and keys (C-n C-p go through the completions). Not here yet: C-v (block
visual), ( ) is as (sentences), it at (tags), [[ ]] [] ][ (sections), ]' ]\` [' [\` (the marks in order), z^ z+, gm,
gn gN, g8 ga, = (indent), z= ]s [s (spelling), C-. M-. (repeat-pop), C-x C-n C-x C-p in insert state, and `:`
commands beyond those above (`:g`, `:norm`, `:pu`, `:reg`, `:marks`...).

In the *org-roam* buffer a key is looked up as Emacs looks it up there with Evil: the keymap the section at point
puts on its text first (an entry's binds TAB, `n`, `p`, `g`, RET...), then evil's; evil-collection's keys only when
the init file calls evil-collection-init (section 2.3, The *org-roam* buffer).

With evil mode on the echo row has a chip or two more after C-g: the leader's (its key, while one is set for the
state) and the state (`<N>`: a tap goes into insert state at the cursor, again back to normal). When the chips would
leave the echo text less than 400 px (1404x1872 upright), the state takes C-x's place, and C-x's keys stay on the
keyboard and in M-x.

### 2.10 dread (C-x d)

dread is Grimacs's dired (dread.rs, #524): `C-x d` (or `M-x dread`) asks "Dread (directory): ", the visited note's
folder offered as Emacs offers its default directory (`/notes/` from any other buffer; point starts on that note)
and every folder below Grimoire's data folder among the rows, `/` standing for the data folder itself. Its buffer,
named for the folder (`notes/`), lists one entry a line in the fixed face, as `ls -l` does: the mark, `d` for a
folder, the size (`1.2K`), the date (the time within half a year, else the year) and the name, a folder's with
`/`; folders first, `..` above them below the top. The entry at point is drawn inverse; the mode line says
`(dread)`, the buffer read only (`%%`).

| Keys | What they do |
|---|---|
| n, p, SPC, j, k, the arrows, C-n, C-p | the next or previous entry |
| M-<, M->, C-v, M-v, the page keys | the first or last entry, a screen down or up |
| RET, `f`, `e`; a finger's tap | a folder entered (`..` up); a `.org` or `.md` note inside Notes opened in Grimacs; anything else "Grimacs visits files in Notes only." A pen's tap moves point there |
| `^` | the folder above, point on the one left |
| `g` | listed again, marks kept |
| `+` | "Create directory: ", a new folder in the one listed |
| `R` | "Rename %s to: ", the name offered: a new name, or a folder to move it into (a name ending `/`, or a folder there) |
| `C` | "Copy %s to: ": a file copied (at most 64 MB), never over another |
| `m`, `d`, `u`, DEL, `U` | marked `*`, flagged `D` for deletion, unmarked (each moves on); DEL unmarks the entry above; `U` unmarks all. With entries marked `*`, R and C take them all, into a folder |
| `x` | the flagged moved to Grimoire's trash, after "Move %s to the trash? (yes or no)" (no first; `yes` typed whole, as C-x C-c's question in section 2.3): a file, or a folder with what is in it, as Files' Delete moves it (never deleted; Files' Trash lists it and puts it back). A saved buffer visiting it, or a note inside it, is killed |
| `q` | the buffer dread was opened from |

The entry at point is the line the caret is on: after C-s, or any other key that moves the caret, RET, `m`, `d`,
`R` and the rest act on that line, as dired's do.

Where it reaches: nothing above Grimoire's data folder, and nothing the storage layer keeps to itself (fsview.rs):
no dot-names, names ending in a dot or a space, sidecars, Grimoire's own folders (`notebooks`, `app`, `bluetooth`,
`.cache`) or the data folder's own `.ini` files. Every path is walked a name at a time without following a link: a
link is neither listed nor entered, nor is a folder on another device. It writes (makes, renames, moves, copies,
moves to the trash) inside Notes only, on names Grimacs may hold (`roam_rel_ok`), and never Notes itself; a rename never
replaces an entry (`rename_noreplace`), a copy is made with O_EXCL. Anything else says "dread writes inside Notes
only." Open buffers follow a note renamed or moved, and the node index is read again.

On a computer (section 2.11) C-x d asks with the file prompt at the folder in front, and RET on a folder row of C-x
C-f lists it too. Inside Grimoire's data folder dread is as above. Outside it, the header shows the folder with `~`,
dot names are listed and links to folders followed, `^` climbs up to `/`, RET on a file visits it as C-x C-f does,
and nothing is written: `+`, `R`, `C` and `x` say "dread writes inside Notes only."

### 2.11 Files on a computer

Where the platform names a files reach (platform.rs's `files_reach`: a computer, or the sim with
`GRIMOIRE_SIM_COMPUTER=1`, docs/SIM.md), Grimacs reaches the account's files as Emacs does (#544). Where it names
none (the Kindle; the sim by default) everything above holds as it is, "Find file: ~/" and "Grimacs visits files in
Notes only." with it. gfile.rs has the paths, the checks and the writes (std only); grimacspath.rs the file prompt's
rows.

| | A reader | A computer |
|---|---|---|
| `~` | Notes | the home folder |
| C-x C-f | "Find file: ~/", the notes in one list | "Find file: ", a path (below) |
| Opens | notes | any regular text file the account may read; a path whose real place is in Notes, and that roam.rs's rules take, is a note |
| Writes | notes, grimacs.ini, roam-index.ini | the same; Grimacs's own `grimacs/` folder (auto-save copies); a file outside the data folder only on a save asked for |
| dread | the data folder as `/` | the computer's folders (section 2.10) |

**The prompt.** C-x C-f (and `s-o`, evil's `:e`) asks "Find file: " with the folder in front as its input, written
with `~`: the visited file's folder as its path was typed (a linked folder stays the link, as Emacs's
default-directory; relative `file:` links go from it too), else `~/`. The rows are the entries of the input's folder whose names start
with what is typed after its last `/` (case folded where the platform's disk folds it): folders with `/` (links to
folders too) and dot names, never `./` or `../`. Names ending in `~` and the folders `.git/`, `.svn/` and `.hg/` are
rows only when nothing else matches. Files visited lately come first, then shorter names, then the alphabet; the
name typed whole goes first. A folder lists at most 2000 entries. As Vertico's `vertico-preselect 'directory`, the
prompt line is selected (the count says `*/N`) when there are no rows or the input names a folder there; otherwise
the first row is. The input takes up to 1024 bytes; a long one is scrolled so that its caret stays on the line.

| Keys | What they do |
|---|---|
| RET | the selected row's path taken: a file visited, a folder listed in dread; on the prompt line, the input as typed (a folder listed, a file visited, anything else a new file) |
| M-RET | the input as typed, whatever is selected |
| TAB | the selected row's path (the first row's from the prompt line) into the input: TAB on a folder enters it |
| C-n, C-p, the arrows, C-v, M-v | the rows; C-p on the first selects the prompt line |
| M-DEL | back to the `/` before: a folder up |
| `~/` or `/` typed after a `/` | a fresh start at home or at the root; the text before it drawn gray and ignored (file-name-shadow-mode) |
| M-p, M-n | the files visited lately (`file-recent=`), older and newer |
| a row's click or tap | as RET |

`$VAR` is left as typed. `~name` says "~%s: other users' folders are not opened." M-x make-directory ("Make
directory: ") and C-x d ("Dread (directory): ") ask with the same prompt.

**Where a path leads** (`gfile::locate`). The input is expanded (a fresh start, `~`, a path from the folder in
front, `.` and `..` folded; at most 32 names and 1024 bytes; a control character refused), then made real (links
resolved; for a path not there yet, its deepest folder that is). Inside Notes, where roam.rs's rules take it, it is a
note: its index, its `#name#` and its 2 s write, as on a reader. Anywhere else in Grimoire's data folder it opens
read only: "Inside Grimoire's folder, Grimacs edits notes only." in Notes, else "Grimoire's own files open read
only." A folder opens dread. Anything else is a file outside the data folder, shown by its path with `~`. Its buffer
is named for the file (a second of the same name `name<folder>`), and two paths to one file share one buffer. Its
mode is its name's: `.org` Org, `.md` and `.markdown` Markdown (styled as notes are), `.el` Emacs-Lisp, `.txt` Text,
anything else Fundamental (drawn as written: org-pretty hides nothing there).

**Opening a file**, the checks in order (Emacs's words where Emacs has them):

| Check | Then | Echo |
|---|---|---|
| its bytes are not on the computer (online only) | not opened | "%s is online only: download it first." |
| not a regular file | not opened | "%s is not a regular file." |
| over 256 KiB | not opened | "File too large to open." |
| it cannot be read | not opened | "File exists, but cannot be read" |
| a NUL in its first 8 KiB | not opened | "%s is not a text file." |
| not UTF-8, a control character, mixed line endings | read only | as a note's (section 2.6) |
| other names (hard links) | read only | "%s has other names (hard links): opened read only." |
| another user's | read only | "%s belongs to another user: opened read only." |
| the account may not write it | read only | "Note: file is write protected" |
| not there, its folder writable | a new file | "(New file)" |
| not there, its folder not writable | a new file, read only | "File not found and directory write-protected" |
| not there, its folders missing | a new file | "Use M-x make-directory RET RET to create the directory and its parents" |
| its auto-save copy newer | visited | "%s has auto save data; consider M-x recover-this-file" |

The open is O_NOFOLLOW on the real path, then the file is looked at again before it is read.

**Saving.** A file outside Notes is written only when a save is asked for: C-x C-s, `s-s`, evil's `:w` (and `:wq` and
`:x`, which write the file in front, then leave), `y` to C-x s or C-x C-c. A buffer without edits says "(No changes need to be saved)". A save:

1. looks the path up again: when it now leads to another file (a link changed), "%s now names another file: not
   saved.";
2. looks at the file: changed since it was read, section 2.6's question;
3. asks before making missing folders, "Directory %s does not exist; create? (y or n)" (`n` or C-g: "Canceled", the
   edits kept);
4. keeps a backup once a run, before the first write over a file that was there: its bytes as `name~` beside it,
   with its permission bits. A `name~` that is a folder, a link, another user's or a file with other names is never
   written over: "Couldn't keep a backup of %s; save anyway? (y or n)";
5. writes the text to a new name beside the file, `.<name>.grimacs-<pid>-<n>`, made with O_EXCL (mode 0600; a new
   file's 0666 less the umask), and syncs it; sets the file's permission bits and group on it, keeps the platform's
   metadata, puts it in the file's place in one rename (a link to the file stays a link) and syncs the folder. A
   file whose group the account cannot give a new file is written into itself instead (Emacs's
   backup-by-copying-when-mismatch), so it keeps its group;
6. says "Wrote %s" and removes the auto-save copy.

On a failure the temporary is removed, the file is as it was, the buffer keeps its edits and its text goes to the
auto-save copy: "Couldn't save %s: permission denied.", "Couldn't save %s: the disk is full." or "Couldn't save %s:
%s." (the system's words). Nothing retries. Line endings are written as they were read; a new file's are LF. Inside
Grimoire's data folder `gfile::write_beside` writes only in Grimacs's own `grimacs` folder.

**Auto-save copies** of files outside Notes are in `grimacs/auto-save/` in Grimoire's data folder, named as Emacs
names a folder of them (`#!home!me!Documents!plan.txt#`: `!` doubled, `/` and a drive's `:` made `!`; a name over
200 bytes cut to its last 150 and a hash). They are written with mode 0600, 30 s after typing pauses and at once on Back, leaving
and sleep, and removed by a save or by killing a buffer without edits. M-x recover-this-file reads them. Notes keep
`#name#` beside them.

**Leaving and quitting.** Back, leaving and sleep keep a modified file's edits in memory and in its auto-save copy.
C-x s and C-x C-c ask "Save file %s? (y or n)" about each, then C-x C-c asks "Modified buffers exist; exit anyway?
(yes or no)". C-x k on a modified file asks "Buffer %s modified; kill anyway? (yes or no)": yes kills it, its edits
kept in its auto-save copy only; no or C-g keeps it. A ninth buffer never puts away a modified file: "No room: save or kill a buffer first (C-x s)." The
app's own quit asks the same through `grimacs_quit_veto` (grimacs.rs), which the platform calls.

**Another Emacs.** At a file's first edit, Emacs's lock `.#name` beside it (a link naming `user@host`) says "%s is
locked by %s (another Emacs): edits may clash." Grimacs makes no lock files.

**Folders.** M-x make-directory asks "Make directory: " at the folder in front; RET RET makes it and its parents (at
most 8 new, each a real folder); a folder that is there says "%s exists."; one that cannot be made, "Couldn't make
%s." On a reader it asks "Make directory: ~/" and makes folders inside Notes.

**Links in notes.** A `file:` link followed in a Grimacs buffer goes where its path leads, from the note's folder or
from home (`~`, an absolute path); a link to a file not there opens a new file. `shell:` and `elisp:` links never
run: "Grimacs never runs shell: or elisp: links."

**Keys.** Command (Super, the Windows key) is `s-`, as in Emacs.app: `s-a` mark-whole-buffer, `s-c` kill-ring-save,
`s-x` kill-region, `s-v` yank, `s-z` undo, `s-S-z` undo-redo, `s-s` save-buffer, `s-f` isearch-forward, `s-k`
kill-buffer, `s-u` revert-buffer, `s-j` exchange-point-and-mark, `s-o` find-file, `s-S-d` dread, `s-<left>` and
`s-<right>` the line's start and end, `s-<up>` and `s-<down>` the buffer's; C-h k says so. Other `s-` keys go to the
text note's own keys; `s-q`, `s-w`, `s-h`, `s-m` and `s-TAB` stay the system's. Where the platform puts the keyboard
first, a click opens no on-screen keyboard and the keyboard's minibuffer takes a click on a row. The kills (C-w,
M-w, C-k, M-d, M-DEL) put their text on the system's clipboard too; C-y and `s-v` first take what another program
put there. `grimacs_has_keys()` says whether Grimacs has the keys, for the platform's Command key.

**The platform's hooks** (platform.rs; the default in brackets): `files_reach` (None), `sys_system_type`
("gnu/linux"), `sys_clipboard_text` (None), `sys_clipboard_set` (nothing), `input_keyboard_first` (false). The
sim's are in docs/SIM.md.

Not yet (docs/BACKLOG.md): C-x C-w, dread's writes outside the data folder, a held key repeated by Grimacs itself,
`$VAR`, numbered backups, other keyboard layouts.

### 2.12 The init file

Grimacs reads an init file when it opens, as Emacs does (#548): settings, keys in every map, commands and keyboard
macros of one's own, hooks, use-package blocks and conditions on the machine. It is read as data, never run as Lisp:
grimacsread.rs reads the text into lists (no file, no evaluation), grimacsinit.rs turns the forms it knows into a
config (one `Rc<Config>`, built aside and put in place whole), and grimacsrun.rs runs a config's commands, macros and
hooks through the keys Grimacs already has. docs/GRIMACS-INIT.md is the reference, every one of its `elisp` blocks
loaded by a unit test.

| | A reader | A computer |
|---|---|---|
| The folder | `grimacs/` in the data folder, shown as `/grimacs/` (roam.rs's `config_abs_of`, `config_autosave_of`, `config_dir_ensure`: plain `.el` names, no links) | `~/.grimacs.d/`; `<config_home>/grimacs/` when `.grimacs.d` is not there and it is, as Emacs picks |
| The buffer | `Loc::Config`, written by the 2-second write, as a note | a computer file, written on `C-x C-s`; the folder made at that save, mode 0700 |
| Reached from outside | USB, `grimoire/grimacs/init.el` | any editor |

**Opening it:** `C-c I`, `M-x find-user-init-file` (`crux-find-user-init-file`), `SPC f P`, and the start screen's
fourth item, "Open private configuration". A missing init.el opens as the starter (grimacsinit.rs's `STARTER`),
marked modified, with "A starter init file. C-c C-e applies it." On a reader, dread lists `/grimacs/` and RET on an
`.el` file there visits it the same way. Only saves of its buffer write it (on a reader, the 2-second write, as for a
note; on a computer, C-x C-s): Grimacs has no Customize, and M-x evil-mode and org-pretty write grimacs.ini.

**When it applies:** at Grimacs's first open in a run (after grimacs.ini, then `after-init-hook` and
`emacs-startup-hook`, then `initial-buffer-choice`); when Grimacs opens again and a file it read has a new stamp (no
startup hooks); on `C-c C-e` (eval-buffer, Emacs-Lisp mode's key only: Org keeps `C-c C-e`) in init.el, from the
defaults; on `C-c C-e` in another Emacs-Lisp buffer, `C-x C-e` (eval-last-sexp) and `M-:` (eval-expression,
"Eval: "), on top. The echo says `Loaded %s`, or `=> VALUE` for one form; a form that is none of the init file's
keeps "Grimacs has no Lisp. Try the pen." `C-x C-s` in the init folder says `Wrote %s (C-c C-e applies it)`.

**Errors:** a top-level form is applied whole or skipped whole, and so is each form of a block (`progn`, `when`,
`with-eval-after-load`, a use-package's `:init` and `:config`, each `:bind` pair and `:custom` entry), so a mistake
never takes the block's other forms with it. A command Grimacs does not have is a note; a near misspelling is an
error that names the command meant. `*Warnings*` (Special mode) lists `Errors in %s` then
`Not in Grimacs (skipped)`, a line each, `FILE:LINE: text`; RET visits the line, `g` reads the files again, `n` and
`p` move, `q` leaves; at most 200 lines, then how many more. At a start the echo says `%s has errors (C-x b
*Warnings*)` only when there are errors. A file that cannot be read (over 256 KiB, not UTF-8, a link on a reader) is
one error; Grimacs always opens.

**Keys** are looked up in six levels, the same for a key, which-key and C-h k: the evil state's map for the mode, the
evil state's global map, the mode's map, the global map, Grimacs's per-mode keys (`C-c C-e` in Emacs-Lisp), then
Grimacs's own keys (`[remap]` applied to them). C-h k names the line, `(init.el:LINE)`. `C-g`, `ESC` and `M-x` can
never be bound (grimacsinit.rs's `RESERVED`), nor a key with keys under it. A keyboard macro is played through the
keys' own dispatch (a chord to its key code and back) and stops at a y-or-n or yes-or-no: no macro or step answers a
question. `mac-command-modifier` turns Command into Ctrl or Meta where system-type is darwin.

**Bounds:** 256 KiB a file, 8 files and 1 MiB in all; 1000 bindings, 500 commands, 64 steps a command, 256 keys a
macro; commands calling commands 16 deep and 10,000 steps a run; 64 functions a hook. A load is timed in the log
("grimacs: init file read in %.1f ms").

**The init file and grimacs.ini:** grimacs.ini keeps the app's state (recent files, bookmarks, buffers, `evil=`,
`pretty=`). At a start, a variable init.el sets wins over grimacs.ini's toggle; one it does not set keeps grimacs.ini's.
M-x evil-mode and M-x org-pretty still toggle and write grimacs.ini, and add `(your init file sets it again at the
next start)` when init.el sets the same.

**What an init file never does** (docs/DESIGN.md, held by rust/tests/test_sec_invariants.rs): run a program, open a
connection or read a file outside its folder (grimacsinit.rs has one `std::fs` use, in `init_read`; grimacsread.rs
none; none of the three names `std::process` or `std::net`); write a file by itself; widen what Grimacs reaches
(`grimacs-file-reach` only narrows to `'notes`); take the way back (C-g, ESC, M-x, Back, `C-c I`; startup hooks
cannot leave); answer a question; change anything outside Grimacs; stop Grimacs from opening.

Completion's settings are read too (section 2.4, #610): `org-roam-node-display-template`, `org-roam-link-auto-replace`,
`org-roam-completion-everywhere`, and corfu's `global-corfu-mode` (or `corfu-mode`, in a hook too), `corfu-auto`,
`corfu-auto-prefix` and `corfu-auto-delay`. The starter has corfu's two lines commented out.

Not yet (docs/BACKLOG.md): snippets and org-tempo, `vertico-map`.

### 2.13 The guide (#592)

`C-h t`, `M-x grimacs-guide` (or `help-with-tutorial`) and the start screen's last item show `*Grimacs Guide*`:
docs/GRIMACS-GUIDE.org, built into the app (grimacsguide.rs), as read-only Org. It opens unfolded at its start;
TAB and S-TAB fold it as any Org text, and `q` goes back to the buffer it was opened from. It is a quickstart: the
first keys, notes and links, Org, evil's leader, the packages Grimacs has, recipes for the init file, what is not
in Grimacs yet, and what is new, by version. It is in English, as this page is.

It is rolling: a change to Grimacs updates it, and grimacsguide.rs's tests hold it to the code. Its Packages are
PACKAGES exactly; each line `- KEYS :: NAME, what` of its key sections is bound to NAME (BINDINGS, the leader's,
Org's mode keys or Org's own keys), and NAME is an M-x command; each `M-x NAME` it writes is a command; each
emacs-lisp block loads as the init page's do (grimacsrun.rs's `blocks_load`); no `~NAME~` of its Not yet in
Grimacs section is a command, package or variable of Grimacs, so a feature that lands fails the test until its line
moves to New in Grimacs; and New in Grimacs's versions are newest first, none after the app's, each line dated.

## 3. Org styling and links in text

The text note (textnote.rs) and Grimacs's buffers draw a text the same way (textview.rs). A file whose name ends in
`.org` (any case) is read as Org (orgline.rs); every other text file as Markdown (notemd.rs). The text is never
changed to style it: every marker stays on screen in a lighter gray, so what the caret edits is what is seen (in
Grimacs, org-pretty puts them out of sight but for the link, emphasis or entity the caret is in: section 3.6). Each
line is read with only what the line above it left open, so a key lays out again only the lines it changed.

### 3.1 The Org subset

| Kind | Read as | Drawn as |
|---|---|---|
| Heading | one or more `*` at the line's start, then a space (`*bold*` is not one) | bold; level 1 at 1.15 times the text, level 2 at 1.07, deeper at the text's size; the stars gray. (Grimacs's sizes, #550: its text is 85% of the body's by default; a text note in Files keeps 1.25 and 1.12 at the body's size) |
| Title | `#+title:` | bold at 1.25 times the text (a text note's: 1.5), `#+title:` gray |
| TODO keyword | `TODO` or `DONE` right after a heading's stars | TODO white on a black badge; DONE black on a light gray badge, as org-modern's done label (#569) |
| Priority, tags | `[#A]` after the keyword; `:a:b:` as a heading's last word | gray |
| Keyword line | any other `#+key:` line, and any other line starting `#+` | gray |
| Block | `#+begin_<kind>` .. `#+end_<kind>`, in any case | its begin and end lines gray in the fixed face; inside `src`, `example`, `export` and `comment` blocks the fixed face, nothing read as Org; inside others (`quote`, `center`, ...) Org, but no heading |
| Drawer | `:NAME:` alone on a line .. `:END:` (a heading also ends one) | gray |
| Comment | `# ` at the line's start (after white space) | gray |
| Fixed width | `: ` at the line's start | the fixed face |
| Table row | `\|` at the line's start | the fixed face, its bars gray |
| Rule | five or more `-` alone | its dashes gray, then a line |
| List item | `-`, `+`, `1.`, `1)`, and `*` only when indented, then a space | a hanging indent, the marker gray |
| Box | `[ ]`, `[X]` (`[x]` read too) or `[-]` after an item's marker | a box: empty, checked, or with a dash |
| Emphasis | `*bold*`, `/italic/`, `_underline_`, `+strike+`, `=verbatim=`, `~code~` | bold; regular (no italic face); underlined; struck through; the fixed face; the fixed face. The markers gray |

Emphasis follows Org's rules: an opening marker at the line's start or after white space or one of `-('"{`, a
closing one before the line's end, white space or one of `-.,:!?;'")}\[`; no white space just inside either; the
first closing marker that fits ends it. Emphasis nests (`*bold /and italic/*`), except inside `=..=` and `~..~`,
where nothing is read, links included. A block or a drawer never closed runs to the text's end (Org would read its
first line as text: the screen cannot look ahead without laying out every line below it).

Keys in Org: Enter on a list item starts the next item (the next number, a box unchecked) and on an empty item ends
the list; on a heading, and inside a block, it is a plain line break. Tab indents a list item (or the lines
selected) two spaces and Shift+Tab takes two away. Ctrl (or Cmd) with B and I put `*` and `/` around the selection
or take them off, and with nothing selected put in a pair, the caret between. A tap on a box writes `X` (and a
space back); `[-]` becomes `[X]`.

### 3.2 Markdown's front matter

A Markdown text whose first line is `---`, with a closing `---` line within the 64 lines after it (md-roam's front
matter is closed), has front matter: that line, the lines after it that read as YAML (`key: value`, a list's
`- item`, a `#` comment, an indented or empty line) and the `---` that closes them are drawn gray as keyword lines,
not a heading or a rule. The first line that does not read as YAML ends it early and is read as Markdown. A note that
only starts with a `---` rule (no closing line) reads as it always has: a rule, then its headings, lists and tasks.
Nothing else changes for `.md` and `.txt` notes, apart from links (below).

### 3.3 Links

Links are read the same way in both dialects (notelink.rs): `[[target][description]]` and `[[target]]` in Org,
`[description](target)`, `[[Title]]` and bare `https://` addresses in Markdown, and bare addresses, plain `id:X` and
angle `<id:X>` links in Org (org-roam indexes those two as id links). They are not read in code, comments, drawers,
keyword lines or front matter.

What a link shows (its description, or its target when it has none) is black and underlined; its brackets are gray.
A target behind a description is collapsed to its scheme and an ellipsis (`[[id:…][Pitch]]`) while the caret is not
on that line, and shown whole while it is, so it can be edited. A read-only text shows no caret and keeps its targets
collapsed. Zero-width characters (U+200B, which Org's writer puts in a description that holds `]`, and the like)
take no room.

A finger's tap on a link in a text note follows it, the note saved first; a pen's tap puts the caret there, as
anywhere else in the text:

| Link | A finger's tap |
|---|---|
| `grimoire:n:<notebook>:p<page>` | opens the notebook at that page; "Notebook or page no longer exists." when it is gone |
| `id:X`, `roam:<Title>`, `[[Title]]` | opens the node in Grimacs (Back returns to Files); "Couldn't open that note." when it cannot |
| `file:<path>[::search]`, a Markdown relative link | only from a note inside Notes, read from that note's folder and never out of Notes (roam_resolve_rel): opens it in Grimacs. From anywhere else, or to anywhere else, "Couldn't open that note." |
| `http:`, `https:`, `mailto:` | opens in the computer's browser on the desktop app; on the Kindle "Web links open on your computer." |
| any other scheme | "Couldn't open that note." |

### 3.4 Opening `.org` files

Files lists `.org` files as text files beside `.md` and `.txt`. An `.org` file opens writable only when saving it
would write back exactly the bytes it was read from: valid UTF-8, no control character other than tab and line
breaks (a form feed is one), and line breaks all `\n` or all `\r\n`. Otherwise it opens read only and says so:
"<name> opened read only: saving would change it." A file outside Grimoire's folders opens read only as before,
without that toast. `.md` and `.txt` notes open as they did.

### 3.5 The probes' style names

`textnote.line.N.style` (and Grimacs's line probes, through textview.rs's `ViewLine.style`) is one of: `plain`,
`h1` to `h8` (a heading's level), `item`, `task` (an empty box), `done` (a checked box), `partial` (`[-]`), `rule`,
`fence` (a Markdown fence's line; an Org block's begin and end lines), `code` (inside a fence or a verbatim block; a
fixed-width line), `title`, `keyword` (another `#+key:` line; a front matter line), `drawer`, `comment` and `table`.
The text note's probes add `line.N.shown` (the line as drawn, a collapsed target as its scheme and `…`),
`line.N.links`, `line.N.todo`, `line.N.underline` and `line.N.strike` (those parts of the line's paragraph, joined
by `|`), and `links` (how many links' parts are on screen); `tap text link.N` taps the Nth.

### 3.6 org-pretty (Grimacs)

In Grimacs, org-pretty draws a note with its markup out of sight (orgpretty.rs, #524), as org-bullets,
org-hide-emphasis-markers and org-appear do together. It is on at first; `M-x org-pretty` turns it off and on ("Org-
pretty mode enabled", "Org-pretty mode disabled") and grimacs.ini keeps it (`pretty=0`). The text note in Files
draws as before. The text is never changed: as org-appear does, a link, emphasis or an entity shows its markup again
while the caret is strictly inside it (#561), so what is edited is what is seen there, and the rest of the line stays
pretty: a link C-c n i inserts, the caret right after it, is drawn as its description, and emphasis closed by its
last marker shows at once. The caret anywhere in a link shows the whole link (its brackets and target gray), any
emphasis in it too. A `#+title:` line and a rule show their markup while the caret is on them. Only the paragraph the
caret leaves or enters such a part of is drawn again. A heading keeps its flower, as org-bullets draws it (#550): a
heading typed by hand shows its flower as soon as its space is typed, its stars taking no room, the caret before the
flower at the line's start; a list's bullet stays too. With org-pretty off (and in the text note) the line the caret
is on shows its links' targets whole, as before.

| Kind | Drawn as |
|---|---|
| Heading (Org's stars, Markdown's `#`) | one flower in place of the stars, by level: ✿ ❀ ✾ ❁, then round again. The fonts have none of them, so each is drawn as a shape at the heading's size |
| `#+title:` | the title alone |
| List item | `-` as `–`, `+` as `◦`, `*` as `•`; a numbered one as it is; a box as before |
| Emphasis | the markers hidden, the emphasis shown: bold, italic (slanted; Org's `/italic/` only), underline, `=verbatim=` and `~code~` in the fixed face, struck through; Markdown's `**` and backticks hidden too |
| Link | its description, or its target when it has none; the brackets and the target hidden |
| Rule | the line alone |
| Entity | Org's `\alpha`, `\to`, `\times`, `\deg`... (Greek, arrows, math and Latin-1 symbols) as their characters |

Nothing else changes: keyword lines, drawers, blocks, tables and comments draw as in section 3.1.

### 3.7 org-indent (Grimacs)

In Grimacs an Org buffer is drawn as Emacs's org-indent-mode draws it (#560): a heading starts where its parent's
title starts, and its title's later lines and everything under it (paragraphs, lists, tables, drawers, blocks) start
where its title starts; a list item's later lines keep their hang on top of that. Before the first heading nothing
moves. Each level's step is measured on its own heading (its flower and the space after it, at its size), so a
child's flower sits under its parent's title; a heading that skips a level is placed by its own level. With
org-pretty off the stars stay at the edge (they show the level) and the text under a heading starts at its title.
No line is indented past 2/5 of the body's width. The text is never changed: the indent is drawn, as Emacs's
line-prefix is, and the caret, taps and the selection follow it.

It is on in every Org buffer at first. `M-x org-indent-mode` turns it off and on in the current buffer ("Org-Indent
mode enabled in current buffer", "Org-Indent mode disabled in current buffer"; in another buffer "Org-Indent mode
indents Org buffers only"). A file decides it for itself with `#+STARTUP: indent` or `#+STARTUP: noindent` (the last
such word saying), and the init file for files that say nothing with `(setq org-startup-indented nil)`. Called by the
init file's code (`(add-hook 'org-mode-hook #'org-indent-mode)`) the command turns it on, as Lisp's call does in Emacs,
and `(org-indent-mode -1)` in a hook's function turns it off in the buffer visited. The mode line does not name it.

## 4. Nodes, files and the index

### 4.1 Where nodes live

Nodes are the `.org` and `.md` files in the notes folder, at any depth up to eight path components. That is
Grimoire's Notes folder, `grimoire/notes` (store_root()/notes), except on a computer that chose another (#565):
there, the init file's `org-roam-directory` names it (an existing org-roam folder: Grimacs, the index and the graph
then use it in place of Notes), else org-roam's own default, `~/org-roam`, when that is a folder. The folder must
be a real one inside home (a link to it is followed once, so `~/notes` linked to a Dropbox folder works), not home
itself, Grimoire's data folder, a folder holding it or one inside it but its Notes. The choice is settled once, at
the run's first use of the notes, and kept to its end (buffers hold paths inside it): a changed `org-roam-directory`
takes effect at the next start, and *Warnings* says so (`org-roam-directory: the notes move to %s at Grimoire's next
start (until then %s)`); one Grimacs cannot use is an error there, and the notes stay where they are. Off a computer
(Kindle, Supernote, Windows) the notes are always Notes. New nodes are made at its top, named as org-roam names them:
`%Y%m%d%H%M%S-<slug>.org` in local time (`.md` for the Markdown template), taken with O_EXCL; when the name is
taken the time moves on a second, up to 10 tries. Dailies are `daily/YYYY-MM-DD.org`. Text notes made by the text
note (`Note 2026-12-12.md`) share the folder and become nodes only once they have an id.

The index reads every `.org` and `.md` file below Notes and leaves out, naming each in `roam_skipped` (at most 100,
which Grimacs shows in `*Messages*`):

| Left out | Why |
|---|---|
| a folder or note whose name starts with `.` or `#`, or holds `:`, `\` or a control character | Name |
| a note that is a link, or not a regular file | NotRegular |
| a note over 256 KiB (the editor's TEXT_MAX) | TooBig |
| anything past 4000 files (by path), 20000 nodes, 50000 links or 20000 notebook links to nodes | PastCap |
| a cloud file not on this computer yet (Dropbox, iCloud: `FileReach::online_only`), never read, so never waited on; the next pass looks again | OnlineOnly |

Emacs's own files are left out without a word: auto-save files `#name#` and lock files `.#name`. Nothing is
followed through a link, and nothing deeper than eight components is listed.

### 4.2 `.org`, as org-roam reads it

Checked against org-roam 20260425.1623 in Emacs 31.1 (`tools/roam_emacs_check.sh`, 4.8):

- The file's node is a property drawer before the first heading, holding `:ID:`. Only `#` comment lines may come
  before it: a blank line or a `#+title:` before the drawer means no file node. Its title is every
  `#+title:` line joined by a space, links shown as their descriptions; with none, the path without its
  extension.
- A heading's node is a heading (`*`s and a space) whose drawer comes right after its heading line, or after its
  planning line (`SCHEDULED:`, `DEADLINE:`, `CLOSED:`). A blank line between them, or a drawer holding anything but
  property lines, makes no node. Its title is the heading without TODO keyword, priority and tags; its outline path
  is its ancestors' titles (statistics cookies such as `[1/2]` taken out).
- `:ROAM_EXCLUDE:` with any value but `nil` makes no node. `KEY+:` lines add to KEY.
- Aliases (`:ROAM_ALIASES:`) and refs (`:ROAM_REFS:`) are split as Emacs's split-string-and-unquote splits them, so
  `"Alias with spaces" alias2` is two aliases. Tags are `#+filetags:` for the file's node; a heading's node has the
  file's tags, every ancestor's and its own.
- TODO keywords are the file's `#+TODO:`, `#+SEQ_TODO:` and `#+TYP_TODO:` lines (before `|` not done, after it
  done), or TODO and DONE when it has none.
- Links count everywhere but in src, example, export and comment blocks (only when the block ends before the next
  heading), `#` comment lines, `:` fixed-width lines, `=verbatim=` and `~code~`, `:ROAM_REFS:` and
  `#+transclude:`. A link belongs to the nearest enclosing node: its heading's, else the nearest ancestor that is a
  node, else the file's. Outside every node it counts for nothing.

What is kept exactly as found: the case of ids and keywords, custom keywords and property keys, src blocks, CRLF
line endings (written back as CRLF), a missing final line break and a byte order mark. A note the editor cannot
write back byte for byte (not UTF-8, a control character such as a form feed, mixed line endings) is still indexed
but opens read only.

### 4.3 `.md`, as md-roam reads it

md-roam is not part of Grimoire; its rules were read from md-roam.el at commit
`1113a568138c1e1084a3cd41a04a9cff2ff14a72` (github.com/nobiot/md-roam, 2025-04-19) and are not checked by the
Emacs batch run unless `MD_ROAM_DIR` names a checkout.

- Front matter: a first line `---`, closed by the next `---` line. `id:` and `title:` lines (with no title: the
  path without its extension); `roam_aliases: ["One", "Two words"]` (a list in brackets); `roam_refs:` (space
  separated, quoted values kept whole).
- Tags: `#tag` and `@tag` words anywhere in the front matter but the `roam_refs:` line, and also `tags: [a, b]`.
  Grimacs writes them as `tags: #a #b`.
- One node per file. Links: `[d](id:X)` and `[[id:X]]` are id links; `[[Title]]` names a node by title, then
  alias, then the same with white space folded, then as an id. Fenced code is skipped.

### 4.4 Ids and what Grimacs writes

New ids are uppercase UUID v4 (`F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9`), as org-id makes them; ids are read as
any string and compared exactly. Every edit is a replacement of the bytes it changes, one undo step, never a
rewrite of the file:

| Edit | `.org` | `.md` |
|---|---|---|
| an id (`M-x org-id-get-create`) | `:PROPERTIES:` / `:ID:       <UUID>` / `:END:` after the heading or its planning line; for the file, at the top after any `#` comment lines; or the `:ID:` line before an existing drawer's `:END:` | `id: <UUID>` as the front matter's first line (front matter made when there is none) |
| an alias or ref added | the property line written `%-10s %s`, the new value first, values with spaces or quotes quoted; the drawer and id made first | none: read only (cut for the zip); M-x says "org-roam-alias-add is undefined" |
| an alias or ref removed | the value taken out; the line goes with the last one | none, as above |
| a tag added or removed | the file's node: the first `#+filetags:` line, or a new one after the drawer as org-roam places it; a heading: its tags, which (as org-roam's tag commands do) include the inherited ones, aligned to end at column 77 | none, as above |
| the TODO keyword (`C-c C-t`) | the next keyword of the heading's sequence, then none; only the keyword changes | none |
| roam: links, on a save (`org-roam-link-auto-replace`, t by default; #610) | before the note is written, as org-roam-link-replace-all: each `[[roam:Title]]` and `[[roam:Title][desc]]` where Org reads links (a paragraph, a heading, a table, a verse block, `#+caption:`, a drawer that is not the property drawer; not a comment, a fixed-width line, another keyword, a src, example, export or comment block, `=verbatim=` or `~code~`) that names one node by its title, then an alias (exactly, case kept) becomes `[[id:X][Title]]` or `[[id:X][desc]]`, all of a save's in one undo step. A name several nodes have is left and said ("Multiple nodes exist with title or alias"), and the note is still written (org-roam's error stops its save). The 2-second write leaves the link the caret is in | none (md-roam turns it off) |

### 4.5 Templates and dailies

| Template | File | Text (`<id>` a new UUID; the caret where `%?` is) |
|---|---|---|
| default | `<time>-<slug>.org` | `:PROPERTIES:\n:ID:       <id>\n:END:\n#+title: <title>\n#+date: <YYYY-MM-DD>\n\n%?` |
| Markdown note | `<time>-<slug>.md` | `---\nid: <id>\ntitle: <title>\ndate: <YYYY-MM-DD>\n---\n\n%?` |
| chord chart | `<time>-<slug>.org`, title `<artist> - <song>` | the drawer, `#+title:`, `#+CHART_NAME: <song>`, `#+COMPOSER: <artist>`, `#+TRANSCRIBER: <transcriber>`, then `\n* Intro\n\n%?\n\n* A\n\n\n\n* B\n\n` |
| from a page | as default | default's text, then `\nFrom [[grimoire:n:<nb>:p<pid>][<Notebook / Page>]]\n\n%?` |
| daily | `daily/YYYY-MM-DD.org` | the drawer and `#+title: YYYY-MM-DD\n` |

The slug is org-roam-node-slugify's: accents taken off (21 combining marks, from a table made by
`tools/roam_slug_table.py`), every run of characters that are not letters or digits one `_`, trimmed, lowercased:
`Café` becomes `cafe`, `ブラウニー` stays. A slug that would make the name longer than 249 bytes is cut at a
character's end (the title stays whole in the note), so that a save's `<name>.tmp` and the auto-save file's
`#<name>#.tmp` fit in a 255-byte file name. A note with a longer name, made elsewhere, opens read only ("its name is
too long to save"). The `daily` folder is made when missing, never through a link.

**Templates of one's own (#611).** The init file's `org-roam-capture-templates` (setq, use-package's `:custom`,
`add-to-list`, which adds to org-roam's default) replaces the default template for C-c n f, C-c n i and M-x
org-roam-capture; `org-roam-dailies-capture-templates` the dailies' (org-roam's own, `* %?` under `#+title:
%<%Y-%m-%d>`, when it sets none). A template is read as org-roam reads it: `plain` or `entry`; `:target` `file`,
`file+head`, `file+olp` or `file+head+olp` (the path relative to Notes, or to the dailies' folder; `.org` only);
`${title}`, `${slug}`, `${id}`, a node's fields from a node that is there (`${file}`, `${olp}`...), any other
`${key}` (or `${key=default}`) asked as `key: `; Org's `%?`, `%<FORMAT>`, `%t %T %u %U`, `%^{prompt}` (with
`|default|choices` as rows), `%^t %^T %^u %^U` (the calendar), `%i` (the selection), `%a` (a link to the note and
heading the capture started from), `%A`, `%l`, `%L`, `%c`, `%x`, `%n`, `%f`, `%F`, `%%`, `%\N`; `:unnarrowed`,
`:immediate-finish` (no capture buffer: from C-c n i the link is put in at once), `:jump-to-captured`, `:prepend`,
`:empty-lines`, `:empty-lines-before`, `:empty-lines-after`. The text goes where org-capture puts it, the ID drawer
where org-roam does (none added to a node that is there), and the caret on `%?`. Anything else a template has
(`file+datetree`, `item`, `%(sexp)`, `%^g`, `:clock-in`...) is named once in *Warnings* with the template's key
(`Not in Grimacs: org-roam-capture-templates "d" file+datetree`); a template with a target or type Grimacs lacks is
left out. One template is used without asking; with several Org's menu comes up over the body ("Select a capture
template", `[d]     default` rows, `[g]...  Group...` for a group's key, `[C]     Customize org-capture-templates`
opening the init file, `[q]     Abort`): its key, or a tap on its row, picks; a key it does not have says "Invalid
key: `x'" in the menu (a control key as Emacs writes it, `^N`); C-g and q "Abort". A menu taller than the screen
scrolls as org-mks scrolls it: its first line says "Use C-n, C-p, C-v, M-v to navigate.", C-n and C-p move it a
line, C-v and M-v a screen less two lines, and past an end that line says "End of buffer" or "Beginning of buffer";
a key picks whether its row is in sight or not. It opens as the minibuffer does; a group's key or a scroll redraws
what it covers.

**The dailies by date (#611).** C-c n d c and C-c n d v ask `Find daily-note:  Date+time [2026-12-19]: ` (or
`Capture to daily-note: `) with a calendar over the body: three months, weeks from Sunday, today underlined, the days
with a daily note in bold (from the index's notes: the first `YYYY-MM-DD` in a note's name below the dailies' folder),
the day chosen inverted. Only org-read-date-minibuffer-local-map's keys move it: S-Left and S-Right a day, S-Up and
S-Down a week, M-S-Left and M-S-Right a month, M-S-Up and M-S-Down a year, `<` and `>` scroll a month and C-v, M-v
three (the day kept when still shown), C-. today, and `.` today when the caret is right after a prompt of one colon
(`Date+time [2026-12-19]: `, a `%^t`'s), else typed (org-calendar-goto-today-or-insert-dot: org-roam's two-colon
prompts here, a `%^T`'s with its time), where it still reads as today; `!` (the diary's entries) does nothing,
Grimacs having no diary. Every other key is the minibuffer's,
as in Emacs: C-f, C-b, the arrows, C-n and C-p move the caret or go through the history as in any other prompt, and
q is typed. What is typed is read as C-c . reads it, the past taken (org-read-date-prefer-future is nil for the
dailies: `12-01` is this year's), and the date it makes shows after the input as org-read-date shows it (`=>
<2026-12-01 Tue>`), the calendar staying where it is; RET takes it, or the chosen day with nothing typed; a tap on a
day takes that day. The calendar opens as the minibuffer does; a move redraws its two days alone, a scroll the calendar.
C-c n d f and b go to the next and the previous daily note in org-roam's order ("Not in a daily-note", "Already at
newest note", "Already at oldest note"). The prefix argument (C-u, C-u C-u, C-u 3, M-3, M--, typed before) counts
for goto-yesterday, goto-tomorrow, the capture-yesterday and -tomorrow commands and next and previous note; with
capture-today and capture-date, C-u goes to the note instead.

### 4.6 The index: `grimoire/roam-index.ini`

A cache like backlinks.ini: deleting it loses nothing, and a file that does not read (a bad line, over 4 MiB,
another `v=`, a checksum that does not match) is built again. Every answer comes from the notes. For a notes folder a computer chose (4.1) the
cache is `roam-index-<16 hex>.ini` (FNV-1a of the folder's path), so each folder keeps its own.

```
# Grimoire: notes' nodes and links for Grimacs (a cache: deleting it loses nothing)
v=2
file=<stamp, 16 hex>,<mtime s>,<o|m>,<path relative to notes>
node=<level>,<pos>,<id>\t<title>
olp=<id>\t<ancestor>...
alias=<id>\t<alias>
tag=<id>\t<tag>
ref=<id>\t<ref>
link=<pos>,<n|p|t|f|w>,<source id, or ->\t<target>
todo=<pos>,<level>,<0|1 done>,<line>\t<KEYWORD>\t<title>\t<file title>[\t<tag>...]
book=<notebook id>,<links.ini stamp, 16 hex>
page=<page id>\t<node id>
end=<checksum of every byte before this line, 16 hex>
```

`v=2` (2.5.0, #606) added the `end=` line: the file is written to `roam-index.ini.tmp` and renamed over the old one
without an fsync (a cache, as the page previews are: on the Kindle an fsync of megabytes would hold the screen), and a
file a crash tore, cut short or with a block of zeros or of another file in it, fails its checksum and is built
again. A `v=1` file from an earlier version is built again once.

Link kinds: `n` a node (its id), `p` a notebook's page (`n:<nb>:p<pid>`), `t` a title, `f` a file (with its
`::search`), `w` the web. `book=` and `page=` are the notebooks' links to nodes, read from their `links.ini`
(`link.<pid>=<seed>,id:<ID>` lines, read the same way however an older version carried them).

It is kept current a step at a time on quiet ticks (Grimacs's own, the editor's idle chain after backlinks and the
Graph's index, and the Graph's tick), each step short however big the notes are (#606: about 10 ms on the Kindle at
most at 5,000 nodes, the parse of a 3,000-line note the longest): a step reads and parses 64 KiB of the cache; or
reads 128 entries of a folder, or looks at 128 of them; or checks up to 16 notes' stamps, stopping at a changed one;
or reads and parses that one note, alone in its step; or checks 8 notebooks' `links.ini` stamps and reads at most
one; or writes about 64 KiB of the cache (a long note's lines a part of their own). A pass starts once the cache is
read and whenever Grimacs, a notebook or the Graph of all notebooks opens (opening one never reads the cache at
once: its steps do); at its end what is gone is dropped and, when what the file holds changed, its writing begins, a
part a step (begun again from the start when the index changes under it). A note Grimacs saves is indexed from its
text at once. A query reads whatever of the cache is still unread at once; when there was no cache to read and no
pass has ended, the first query also reads the notes at the top of Notes (at most 64), so they are found at once.
Queries never step; node-find waits up to 300 ms for a pass only when the index has nothing from before (no cache
read, no pass ended). The index is per thread and starts again when the store's root changes.

### 4.7 Safety

Every path Grimacs uses inside Notes goes through `roam_rel_ok`, `roam_resolve_rel`, `roam_abs_of` and
`roam_autosave_of` (1.2): no absolute path, no `~`, no drive or scheme, no backslash, no `.` or `..` leaving
Notes, no name starting with `.` or `#`, no folder or note that is a link. Notes are read with O_NOFOLLOW up to 256
KiB; new notes are made with O_EXCL; the cache is written to a temporary made afresh and renamed into place (4.6).
Grimacs never reads or writes org-roam's database or any Emacs file.

On a computer (section 2.11) a path is expanded and made real before anything opens it. Inside Grimoire's data folder
only notes are written, under the rules above, and Grimacs's own `grimacs/` folder; anything else there opens read
only. A file outside it is opened with O_NOFOLLOW on its real path and read up to 256 KiB; it is written only on a
save asked for, through a temporary made with O_EXCL beside it and one rename, so a failed save leaves it as it was.
Hard-linked and other users' files open read only; a backup is never written over a link, a folder or another user's
file; dread deletes and moves nothing outside the data folder. `~name`, `shell:` and `elisp:` are refused.

### 4.8 Bringing notes over, and the Emacs check

To use notes from a computer: make sure the files are downloaded (not online-only placeholders of a sync
service), then copy only the `.org` files, keeping their folders (`posts/`, `daily/`), into `grimoire/notes` over
USB or MTP (on a desktop, into its storage folder). Other files (exports, editor state, names holding `:`) stay
behind; some USB targets refuse a name with `:` and would fail a folder copy. Grimacs indexes them on quiet ticks,
or at once with `M-x org-roam-db-sync`. Back: copy `grimoire/notes/**/*.org` to the computer and run
`M-x org-roam-db-sync` there. One direction at a time; the newer copy wins.

`sh tools/roam_emacs_check.sh` (not part of the gate) copies `tests/fixtures/roam/notes` to a temporary folder,
runs `org-roam-db-sync` on it in `emacs --batch` (a temporary HOME and database, never the user's), and compares
nodes, aliases, tags, refs and id links with the index's view (the ignored test `roam_dump` in
`rust/tests/test_roam.rs`). It skips with a note when Emacs or org-roam is missing. org-roam rules not mirrored:

- A file with no `#+title:` gets an empty title in this org-roam (its fallback to the file name is not reached);
  Grimacs shows the path without its extension, as org-roam documents.
- org-roam's default excludes `data/` (org-attach's folder) and indexes names starting with `.`; Grimacs indexes
  `data/` and leaves out `.` and `#` names. The check runs org-roam with Grimacs's exclusions.
- Citations are not reflinks in Grimacs: a reflink is a web link to one of the node's refs. A `[cite:@key]` in
  `:ROAM_REFS:` is kept as the ref `@key`, as org-roam keeps it.
- Changing a TODO keyword leaves the heading's tags where they are; Org aligns them again.

Grimacs's own state (recent files, bookmarks, buffers) is `grimoire/grimacs.ini`, written up in section 2.

### 4.9 The roam bench

`rust/src/roambench.rs` (#606) times Grimacs's org-roam over synthetic notes folders of 300, 1,000 and 5,000 nodes
(file and heading nodes, aliases, refs, tags, about five id links in each node's text aimed so a few nodes have
hundreds of backlinks, one note in twelve a `.md` node, folders, five long notes of about 3,000 lines of Org markup,
accented and non-Latin titles; made from a fixed seed). Each operation runs as Grimacs runs it, keys through
`grimacs_key` on the Scribe's 1860x2480 screen, the median of several runs, and the table gives this machine's
milliseconds, the Kindle's estimate (x20, a Cortex-A53 in 32-bit mode), the budget, and at 5,000 nodes what the panel
is asked to refresh (each mode's share of the screen) or what the slowest index step did. It is not part of the gate:

```
cd rust && GRIMOIRE_TEST_TMP=<a folder> cargo test --release --lib roam_bench -- --ignored --nocapture --test-threads=1
```

`GRIMOIRE_BENCH_STEPS=<ms>` also prints each index step slower than that, with what it did. The budgets (the
Kindle's): a character typed in node-find under 5 ms; node-find opened, a link followed and the backlinks buffer
under 50 ms; any one index step under 10 ms; a save's reindex under 20 ms; a character typed in a long note under
8 ms. #611 adds the init file's capture templates (one: expanded and its capture buffer opened at RET; two: Org's
menu shown) and the dailies, with a daily note more for every five nodes (1,000 at 5,000 nodes): the days with a
note found from the index, the calendar opened (C-c n d c) and its day moved (S-Left). Their budgets: under 50 ms,
and a day moved under 5 ms.

#610 added completion's operations: its titles made (once for each generation of the index), the popup opened by
M-TAB on every title, a character typed with the popup up (its key and the tick that finds it again; under 5 ms),
node-find with a two-word query (partial-completion; under 5 ms a character), node-find opened when its rows are made
with a display template, and a save with 20 roam: links. At 5,000 nodes, this Mac and the Kindle's estimate:
| Operation, 5,000 nodes | This Mac (ms) | Kindle x20 (ms) | Budget | Refresh |
|---|---|---|---|---|
| completion: titles made (once per index) | 0.936 | 18.71 | | |
| completion: popup opened (M-TAB, all titles) | 0.481 | 9.61 | | gray 4% |
| completion: a character typed (filter, draw) | 0.068 | 1.37 | 5 | fast 2% |
| completion: slowest of 6 characters | 0.139 | 2.77 | 5 | |
| node-find: a character, two-word query | 0.079 | 1.59 | 5 | fast 19% |
| node-find: slowest of a two-word query | 0.183 | 3.66 | 5 | |
| node-find: opened, display template rows made | 2.261 | 45.21 | 50 | fast 29% gray 7% |
| save (C-x C-s) with 20 roam: links | 0.861 | 17.23 | | fast 17% |

The template's rows are made with no string a row can borrow (the title, a field not cut short), which took them
from 3.6 ms to 2.3 ms here.

#612 added the *org-roam* buffer's idle steps after its first showing (the slowest under 10 ms), a fold and
its showing again (TAB on Backlinks), the unlinked references' search (all its steps, and the slowest, under 10 ms)
and org-roam-extract-subtree and org-roam-refile of a long note's heading. At 5,000 nodes (Mac / Kindle): the first
showing 1.3 / 27 ms (60 to 80 before), the rest's slowest step 0.32 / 6.3, a fold 0.39 / 7.8 and showing it again
1.3 / 25, the unlinked search 47 / 936 in all with its slowest step 0.28 / 5.7, extract-subtree 1.1 / 23 and refile
1.7 / 34.

## 5. Notebooks and nodes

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

## 6. The Graph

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

## 7. Tests and device checks

### 7.1 On the Mac

- Unit tests in every module above, `rust/tests/test_roam.rs` (the index, the round trips through `textdoc_open`
  and `textdoc_bytes`, the slug's goldens) and `rust/tests/test_nav_node_links.rs` (a links.ini with `id:` lines
  read, written and carried as an older build carries them).
- `rust/tests/test_sec_invariants.rs` holds docs/DESIGN.md's sentence "Grimacs opens and writes files inside Notes
  only" on the code of `roam_rel_ok`, `roam_resolve_rel`, `roam_abs_of`, `roam_autosave_of` and the folder check
  they share, on `roam_dir`, and on the text note's `note_file_target`: a change to any of them fails there until the
  sentence is read again. Its paragraph on a computer is held on platform.rs's default `files_reach` (and the Kindle's
  platform never naming it), `roam_abs_planned` and `roam_mkdirs`, gfile's `inside_data`, `tmp_beside` and the guard
  in `write_beside`, and fsview.rs's writable folders. Its words on the init file are held on `config_abs_of` and
  `config_autosave_of` (and what they call), on the three init modules naming no `std::process` or `std::net`,
  grimacsread.rs no `std::fs` and grimacsinit.rs one, in `init_read`, and on the `RESERVED` line.
- gfile.rs's tests (expand, abbreviate, locate, open_text's checks in order, listings, the save's write beside the
  file, backups and auto-save names, folders made, another Emacs's lock), grimacspath.rs's (the prompt's rows, order
  and restarts) and grimacs.rs's on a computer (a file written only when saved, a refused save leaving the file as it
  was, the system's clipboard, a click keeping the keys, the file prompt at 1404x1872 upright and sideways).
- grimacsread.rs's tests (every form of the reader, its bounds, a fuzz of random bytes), grimacsinit.rs's (settings
  and their ranges, keys in every map and the lookup's order, commands and macros, hooks, use-package and conditions,
  each bound one error, the starter with no warnings on either machine) and grimacsrun.rs's (the init folder found as
  Emacs finds its own; docs/GRIMACS-INIT.md's `elisp` blocks loaded); grimacs.rs's (the init file at the first open,
  `*Warnings*`, the starter and C-c C-e, steps waiting at a prompt, a macro at a question, the run's bounds, a
  hostile file changing nothing).
- Scenarios (all `# rust-only`): `grimacs_0_open` to `grimacs_16_notes_new_folder` (the screen on a reader),
  `grimacs_17_find_home` to `grimacs_23_keys_computer` (on a computer: `# storage: 1` and
  `GRIMOIRE_SIM_COMPUTER=1`: the file prompt, saving, missing folders, read-only reasons, notes by path and links,
  dread, the `s-` keys and the clipboard), `grimacs_24_init_starter` to `grimacs_29_init_reload` (the init file: the
  starter, a computer's `~/.grimacs.d`, `*Warnings*`, keys, commands and hooks, applying again), `grimacs_evil_1_keys`,
  `grimacs_evil_2_touch` (1404x1872, upright and sideways) and `grimacs_evil_3_leader_ex` (evil mode), `roam_1_index` (the
  index), `text_8_org` and `text_9_links` (Org and links in text notes), `roam_page_1_link` to `roam_page_3` (pages
  and notes), `roam_graph_1` (the Graph), and end to end across all of them:

| Scenario | What it follows |
|---|---|
| `grimacs_e2e_1` | `C-c n i` puts a page's link in a note; RET on it opens the page; the editor's Back returns to Grimacs at the same caret |
| `grimacs_e2e_2` | a page's link to a note, tapped, opens Grimacs; Back returns to the page |
| `grimacs_e2e_3` | `C-c n l` lists a note linking to the node under Backlinks (N) and the page linking to it under Pages (N) |
| `grimacs_e2e_4` | the Graph's Notes island; a note's Open, then Back to the Graph; `C-c n g`, then the Graph's Back, and its gesture |
| `grimacs_e2e_5` | a text note's `id:` link, opened from Files, opens Grimacs; Back returns to Files at that folder |
| `grimacs_e2e_6` | `capture-note` on a page makes a note linking back to it, and the page lists it under Linked from |
| `grimacs_e2e_7` | a text note outside Notes links to settings.ini and `/etc/passwd`: nothing opens or is written; a grimacs.ini whose lines leave Notes loads without them and its next write drops them |
| `grimacs_e2e_8` | a buffer with edits whose file is replaced across sleep: the file is not written over, `#name#` holds the edits, and Grimacs asks on waking |

- Languages: `tests/l10n/grimacs.qs` (run by `make l10n-check` in every language and style, every text checked for
  fit) visits the node picker, the Graph's note card, the start screen, which-key, the minibuffer, a buffer,
  `*org-roam*` and a capture buffer.
- `tools/roam_emacs_check.sh` (not in the gate; section 4.8) compares the index with org-roam's own.

### 7.2 Size

The zip guard is 8,000,000 bytes (tests/package_check.sh); the wave keeps under 7,950,000. Measured with
`make kindle` and `make package`:

| Build | Kindle binary | Zip |
|---|---|---|
| main before the wave (cd1f52b0) | 14,995,248 | 7,683,075 |
| the five parts merged | 15,575,424 | 7,986,746 |
| after DESIGN 8's five cuts | 15,545,152 | 7,970,679 |
| after the review's fixes | 15,552,432 | 7,973,784 |
| #525's head (12fed0bd) | 15,682,824 | 8,043,232 |
| #544, files on a computer | 15,733,416 | 8,070,448 |
| #548, the init file | 15,954,408 | 8,189,091 |

The cuts, in DESIGN 8's order: the `*Help*` buffer (3,411 bytes of zip), `*Buffer List*` (932), the dailies
beyond d, y, t and n (2,892), the agenda (5,897) and writing a `.md` node's aliases, tags and refs (2,935). The
review's fixes added 3,102. The zip is 23,784 bytes over 7,950,000 and 26,216 under the guard: what comes next is
the owner's call (docs/BACKLOG.md). Files on a computer (#544) add 50,592 bytes to the binary and 27,216 to the
zip over #525's head; main's guards are now 18,000,000 and 9,000,000. The init file (#548) adds 220,992 bytes to the
binary and 118,643 to the zip over #544: 2,045,592 and 810,909 under main's guards.

### 7.3 On the Kindle

docs/TESTING.md, "2.5, Grimacs (issue #492): device checks", asks them on the Scribe's new firmware with and without
a paired keyboard: the start screen's grays, typing in a large note, capture from a page, a page's link to a note
and Back, the Graph's island, and the owner's notes copied in, edited, copied back and synced in Emacs with only
the edits changed. None is reported yet. The Manta gets Grimacs through a later core sync of its own port. Its
section "2.6, Grimacs's init file (issue #548)" asks for the starter, C-c C-e, an edit over USB and `*Warnings*` on
the Kindle, and the init folder on a computer.
