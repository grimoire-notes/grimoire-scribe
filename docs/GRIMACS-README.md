# Grimacs: a README

Grimacs is Grimoire's built-in Emacs: an editor for notes, with org-roam's keys. Open it from the home row's
Grimacs tile. Every key below also has a touch route: the chips at the foot of the screen (C-x, C-c, M-x, C-g)
open a list of what comes next.

No keyboard at hand? Turn on Settings > Controls > On-screen keyboard in Grimacs (off by default). Grimacs then has
a keyboard button at the top, and a tapped or clicked question (M-x, a file's name) opens the on-screen keyboard.

How keys are written:

- `C-` is Ctrl (the real Control key, on a Mac too).
- `M-` is Alt (Option on a Mac).
- `s-` is Cmd on a Mac, the Windows key on Windows.
- `C-x C-f` means Ctrl+X, then Ctrl+F.

Where files are: your notes are in the Notes folder of Grimoire's data folder. On a reader (Kindle, Supernote) and on
Windows, Grimacs works inside Notes. On a Mac or Linux, C-x C-f and dread also reach your home folder, and an
existing org-roam folder can be your notes: put `(setq org-roam-directory "~/notes")` in `~/.grimacs.d/init.el`
(or keep your notes in `~/org-roam`, org-roam's own default), and from the next start Grimacs, the graph and
backlinks use that folder.

## Getting around

| Keys | What they do |
|---|---|
| C-g, Esc | quit what is pending (a prefix, a question, the mark) |
| M-x | run any command by name (type to filter, Tab completes) |
| C-x C-c | save and leave Grimacs (asks about unsaved files) |
| C-c d | the start screen |
| C-h k | say what a key runs |
| C-h t | the guide and quickstart: keys, packages, init file recipes (also the start screen's last item) |
| (pause 1 s after C-x or C-c) | which-key lists what can come next |

## Files and buffers

| Keys | What they do |
|---|---|
| C-x C-f | find a file (a new `.org` or `.md` note starts with its header) |
| C-x C-s | save |
| C-x s | save every buffer |
| C-x b, C-x C-b | switch buffer |
| C-x k | kill buffer |
| C-x d | dread: a folder's listing |
| C-x r m, C-x r b | set a bookmark, jump to one |

## Moving

| Keys | What they do |
|---|---|
| C-f, C-b, C-n, C-p | forward, back, next line, previous line (the arrows too) |
| C-a, C-e | start and end of the line |
| M-f, M-b | a word forward and back |
| M-<, M-> | start and end of the buffer |
| C-v, M-v | a screen down and up |
| C-s, C-r | search forward and back (again for the next; RET stays; C-g goes back) |
| C-l | clean the screen |

## Editing

| Keys | What they do |
|---|---|
| C-/, C-_, C-x u | undo |
| C-SPC | set the mark (then moving selects) |
| C-x h | select all |
| C-w, M-w, C-y | cut, copy, paste |
| C-k | kill to the end of the line |
| M-d, M-DEL | kill a word forward, back |
| C-d | delete a character |
| C-x C-+, C-x C--, C-x C-0 | text larger, smaller, back to the default (then `+`, `-`, `0` alone repeat) |
| Ctrl or Command with `+` or `-` | text larger or smaller at once |
| C-t, M-t | swap two characters, two words |
| M-u, M-l, M-c | a word in capitals, small letters, capitalized |
| M-q | fill the paragraph to 70 columns (`(setq fill-column N)` in the init file to change it) |

## Search and replace

| Keys | What they do |
|---|---|
| C-s, C-r | search forward, back |
| M-% | replace, asking at each match: `y` or SPC replaces, `n` skips, `!` does the rest, `q` stops |
| M-x replace-string | replace every match at once |
| M-s o | list the lines that match in *Occur*; RET there goes to the line |

A search with no capital letter matches any case, and the replacement follows the case of what it replaces. In a
region, a replace works only there; otherwise from the caret to the end.

## Macros, registers, rectangles

| Keys | What they do |
|---|---|
| C-x (, C-x ) | start, stop recording a keyboard macro (Def shows in the mode line) |
| C-x e | play it (then `e` alone plays it again) |
| F3, F4 | start recording, stop or play; F3 while recording puts in a counter (0, 1, 2...) |
| C-x r s, C-x r i | copy the region to a register, insert a register (then a key names it: `a`, `b`...) |
| C-x r SPC, C-x r j | keep the caret's place in a register, jump back to it |
| C-x r k, C-x r y | kill the rectangle between the mark and the caret, put it back |
| C-x r o, C-x r t | open a rectangle of spaces, put a text on each of its lines |

## Notes (org-roam)

| Keys | What they do |
|---|---|
| C-c n f | find a note by name (a new name makes one) |
| C-c n i | insert a link to a note (elsewhere: open it) |
| C-c n l | backlinks |
| C-c n g | the Graph |
| C-c n d d, C-c n d y, C-c n d t | today's, yesterday's, tomorrow's daily note |
| RET, C-c C-o | follow the link at the caret |
| C-c C-l | insert or edit a link |

## Org

| Keys | What they do |
|---|---|
| `* ` at a line's start | a heading (`** ` a level deeper) |
| C-c C-t | cycle a heading's TODO keyword: TODO, DONE, none |
| C-c C-q | a heading's tags |
| C-c C-c | tick a checkbox (`- [ ] item`); finish a capture |
| C-c C-k | abort a capture |
| M-RET | a new item or heading (a blank line before a new item; init.el's `org-blank-before-new-entry` changes it) |
| M-Left, M-Right | a heading's level |
| TAB on a heading | fold it, then show its children, then all of it (a folded heading ends in `...`) |
| S-TAB | fold the whole note: top headings, every heading, everything |
| M-Up, M-Down | move a heading with everything under it past the one before or after (elsewhere: the line) |
| M-S-Left, M-S-Right | a heading and everything under it a level up or down |
| S-Up, S-Down on a heading | its priority: `[#B]`, then `[#A]` or `[#C]`, then none |
| S-Right, S-Left on a heading | its TODO keyword forward, back |
| C-c # | count `[/]` and `[%]` cookies again (C-c C-c and C-c C-t do it too) |
| C-x n s, C-x n w | show only the heading at the caret and what is under it; show all again |
| C-x n n | show only the lines of the region |

A `#+TODO: TODO WAITING | DONE CANCELLED` line in a note sets its own TODO keywords (those after `|` are done).

A cookie in a heading (`* Shopping [/]` or `[%]`) counts the checkboxes in its list, or, with none, how many of the
headings under it are done. A cookie in a list item counts the boxes of the items under it.

`M-x org-pretty` turns the drawn symbols (flowers for headings, hidden markup) off and on. A link, emphasis or symbol
shows its markup only while the caret is inside it, so a link you insert shows its title at once. `M-x evil-mode`
turns on vim's keys.

Headings and the text under them are indented by level, as Emacs's org-indent-mode does: a heading sits under its
parent's title, its text under its own title. The file is not changed. `M-x org-indent-mode` turns it off and on in
a buffer; `#+STARTUP: noindent` in a file starts that file without it, and `(setq org-startup-indented nil)` in the
init file starts every file without it.

## Dates and the agenda

| Keys | What they do |
|---|---|
| C-c . | put in a date (`<2026-12-16 Wed>`); on one, change it |
| C-c ! | the same, a date the agenda leaves out (`[2026-12-16 Wed]`) |
| C-c C-s, C-c C-d | schedule the heading, give it a deadline (a line under it) |
| S-Up, S-Down on a date | the year, month, day, hour or minutes under the caret later or earlier |
| S-Right, S-Left on a date | a day later or earlier |
| C-c a a | the agenda: this week's scheduled headings, deadlines and dates |
| C-c a t | every TODO that is not done, in every note |

When a date is asked: RET alone is today (or the date it had); `2026-12-24`, `12-24` or `24`; `+3` days on, `-2`,
`+2w`, `+1m`; a weekday's name (`fri`); a time (`14:30`) with any of them.

In the agenda: RET goes to the heading, `n` and `p` move, `f` and `b` a week on and back, `.` this week, `g` again,
`q` closes it. Today also shows what was scheduled before and is not done, and the deadlines of the next 14 days.

## Tables

| Keys | What they do |
|---|---|
| `\|` then TAB | start a table: type `\|Name\|Qty` and TAB lines it up and goes to the next cell |
| TAB, S-TAB | the next cell, the cell before (past the last cell, a new row) |
| RET | the next row, same column |
| `\|-` then TAB, C-c - | a rule under the row |
| C-c C-c | line the table up again |
| C-c \| | a new table (asks its size, `5x2`); with a region, the region made a table |
| M-Left, M-Right, M-Up, M-Down | move the column or the row |
| M-S-Left, M-S-Right | delete the column, put an empty one in |
| M-S-Up, M-S-Down | delete the row, put an empty one in |

A column whose cells are mostly numbers lines up on the right. Outside a table, C-c - makes the line a list item
(or an item a plain line), and M-S-Up and M-S-Down move the line.

## Refile, archive, export

| Keys | What they do |
|---|---|
| C-c C-w | move the heading (and what is under it) under another heading, in this note or another |
| C-c M-w | the same, a copy |
| C-c $ | move it to the note's archive note (`plan_archive.org` for `plan.org`) |
| C-c C-x a | tag the heading ARCHIVE, or untag it |
| C-c C-x A | move it under an `Archive` heading beside it |
| C-c C-e | export the note: `m` Markdown, `h` HTML, `t` plain text; then the same letter for a file beside the note (`plan.md`), or the capital letter for a buffer |

## The init file

Grimacs reads an init file as Emacs does: `C-c I` opens it (on a computer `~/.grimacs.d/init.el`). It is read as
settings and key bindings, never run as code; `C-c C-e` in it applies it.
