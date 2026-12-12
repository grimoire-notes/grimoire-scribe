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

### 4.1 Where nodes live

Nodes are the `.org` and `.md` files in Grimoire's Notes folder, `grimoire/notes` (store_root()/notes), at any
depth up to eight path components. New nodes are made at its top, named as org-roam names them:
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

Emacs's own files are left out without a word: auto-save files `#name#` and lock files `.#name`. Nothing is
followed through a link, and nothing deeper than eight components is listed.

### 4.2 `.org`, as org-roam reads it

Checked against org-roam 20260425.1623 in Emacs 31.1 (`tools/roam_emacs_check.sh`, 4.8):

- The file's node is a property drawer before the first heading, holding `:ID:`. Only blank lines and `#`
  comment lines may come before it: a `#+title:` before the drawer means no file node. Its title is every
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
| an alias or ref added | the property line written `%-10s %s`, the new value first, values with spaces or quotes quoted; the drawer and id made first | `roam_aliases: ["New", "Old one"]`; `roam_refs: https://x @key` |
| an alias or ref removed | the value taken out; the line goes with the last one | the same |
| a tag added or removed | the file's node: the first `#+filetags:` line, or a new one after the drawer as org-roam places it; a heading: its tags, which (as org-roam's tag commands do) include the inherited ones, aligned to end at column 77 | `tags: #a #b` |
| the TODO keyword (`C-c C-t`) | the next keyword of the heading's sequence, then none; only the keyword changes | none |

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
`Café` becomes `cafe`, `ブラウニー` stays. The `daily` folder is made when missing, never through a link.

### 4.6 The index: `grimoire/roam-index.ini`

A cache like backlinks.ini: deleting it loses nothing, and a file that does not read (a bad line, over 4 MiB,
another `v=`) is built again. Every answer comes from the notes.

```
# Grimoire: notes' nodes and links for Grimacs (a cache: deleting it loses nothing)
v=1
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
```

Link kinds: `n` a node (its id), `p` a notebook's page (`n:<nb>:p<pid>`), `t` a title, `f` a file (with its
`::search`), `w` the web. `book=` and `page=` are the notebooks' links to nodes, read from their `links.ini`
(`link.<pid>=<seed>,id:<ID>` lines, read the same way however an older version carried them).

It is kept current a step at a time on quiet ticks (Grimacs's own, the editor's idle chain after backlinks and the
Graph's index, and the Graph's tick): a step reads the cache; or lists one folder; or checks 16 notes' stamps and
reads at most one changed note; or checks 8 notebooks' `links.ini` stamps and reads at most one. A pass starts when
the index is first used and whenever Grimacs, a notebook or the Graph of all notebooks opens; at its end what is
gone is dropped and the file is written atomically, only when it changed. A note Grimacs saves is indexed from
its text at once. When there is no cache to read, the first use also reads the notes at the top of Notes (at most
64), so they are found at once. Queries never step. The index is per thread and starts again when the store's
root changes.

### 4.7 Safety

Every path Grimacs uses inside Notes goes through `roam_rel_ok`, `roam_resolve_rel`, `roam_abs_of` and
`roam_autosave_of` (1.2): no absolute path, no `~`, no drive or scheme, no backslash, no `.` or `..` leaving
Notes, no name starting with `.` or `#`, no folder or note that is a link. Notes are read with O_NOFOLLOW up to 256
KiB; new notes are made with O_EXCL; the cache is written atomically. Grimacs never reads or writes org-roam's
database or any Emacs file.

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
- org-roam also reads bare `id:X` and `<id:X>` links; Grimacs reads id links in brackets only.
- Citations (`[cite:@key]`) are not reflinks in Grimacs: a reflink is a web link to one of the node's refs.
- Changing a TODO keyword leaves the heading's tags where they are; Org aligns them again.

Grimacs's own state (recent files, bookmarks, buffers) is `grimoire/grimacs.ini`, written up in section 2.

## 5. Notebooks and nodes (L4)

(Written by L4.)

## 6. The Graph (L5)

(Written by L5.)

## 7. Tests and device checks (L6)

(Written by L6.)
