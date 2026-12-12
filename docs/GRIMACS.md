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

The text note (textnote.rs) and Grimacs's buffers draw a text the same way (textview.rs). A file whose name ends in
`.org` (any case) is read as Org (orgline.rs); every other text file as Markdown (notemd.rs). The text is never
changed to style it: every marker stays on screen in a lighter gray, so what the caret edits is what is seen. Each
line is read with only what the line above it left open, so a key lays out again only the lines it changed.

### 3.1 The Org subset

| Kind | Read as | Drawn as |
|---|---|---|
| Heading | one or more `*` at the line's start, then a space (`*bold*` is not one) | bold; level 1 at 1.25 times the text, level 2 at 1.12, deeper at the text's size; the stars gray |
| Title | `#+title:` | bold at 1.5 times the text, `#+title:` gray |
| TODO keyword | `TODO` or `DONE` right after a heading's stars | TODO white on a black badge; DONE gray |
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

A Markdown text whose first line is `---` has front matter: that line, the lines after it that read as YAML (`key:
value`, a list's `- item`, a `#` comment, an indented or empty line) and the `---` that closes them are drawn gray as
keyword lines, not a heading or a rule. The first line that does not read as YAML ends it early and is read as
Markdown (so a note that starts with a `---` rule shows that one line gray). Nothing else changes for `.md` and
`.txt` notes, apart from links (below).

### 3.3 Links

Links are read the same way in both dialects (notelink.rs): `[[target][description]]` and `[[target]]` in Org,
`[description](target)`, `[[Title]]` and bare `https://` addresses in Markdown, and bare addresses in Org. They are
not read in code, comments, drawers, keyword lines or front matter.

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

## 4. Nodes, files and the index (L2)

(Written by L2.)

## 5. Notebooks and nodes (L4)

(Written by L4.)

## 6. The Graph (L5)

(Written by L5.)

## 7. Tests and device checks (L6)

(Written by L6.)
