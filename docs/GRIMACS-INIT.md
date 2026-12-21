# Grimacs's init file

Grimacs reads an init file when it opens, as Emacs reads its own (#548). The file is Emacs Lisp, and the forms below
are the ones Grimacs takes. It is read as data, never run as Lisp: each form does what keys can do. A form Grimacs
does not have is skipped and listed, and the rest still applies.

docs/GRIMACS.md section 2.12 tells how Grimacs uses the file. This page is the reference for what goes in it. Every
block marked `elisp` here is loaded by a test (rust/tests/test_grimacs_init_doc.rs), with no errors, so the page and
Grimacs say the same.

## Where the file is

| Machine | The file | Shown in Grimacs as |
|---|---|---|
| A computer | `~/.grimacs.d/init.el`. When `~/.grimacs.d/` is not there and `~/.config/grimacs/` is (`$XDG_CONFIG_HOME/grimacs/` when that is set), that folder instead | `~/.grimacs.d/init.el` (or `~/.config/grimacs/init.el`) |
| A reader (Kindle) | `grimoire/grimacs/init.el` in the data folder (USB: `grimoire/grimacs/init.el`) | `/grimacs/init.el` |

There is one init folder. `(load "keys")` reads `keys.el` beside init.el; nothing outside the folder is read.
`user-emacs-directory` reads as the folder and `user-init-file` as the file. There is no `early-init.el` and no
custom file: Grimacs never writes the init file itself.

**Opening it:** `C-c I`, `M-x find-user-init-file` (or `crux-find-user-init-file`), `<leader> f P` with evil mode on and a leader set,
or the start screen's fourth item, "Open private configuration". When there is no init file yet, the buffer holds
a starter, marked modified: on a computer `C-x C-s` writes it and makes `~/.grimacs.d/` (mode 0700); on a reader
the 2-second write puts it in the data folder, as it writes a note.

## Applying changes

| When | What Grimacs does |
|---|---|
| Grimacs's first open in a run | Reads init.el and what it loads, applies it, runs `after-init-hook` and `emacs-startup-hook`, then shows `initial-buffer-choice` (the start screen by default) |
| Grimacs opened again | When a file it read has changed (over USB, in another editor), reads them again. No startup hooks |
| `C-c C-e` (`M-x eval-buffer`) in init.el | The defaults, then the buffer's text, saved or not: what a fresh start gives, without the startup hooks |
| `C-c C-e` in another Emacs-Lisp buffer | Its forms on top of what is applied, for this session |
| `C-x C-e` | The form before the caret, on top. The echo shows what it did: `=> 0.5`, or `C-c j runs the command my/inbox` |
| `M-:` | `Eval: ` reads one form and applies it on top, with the same echo |
| `C-x C-s` in the init folder | Writes the file: `Wrote ~/.grimacs.d/init.el (C-c C-e applies it)` |

`C-c C-e` is Emacs-Lisp mode's key only (Org has it for export). A form that is not an init file's, such as
`(+ 1 2)`, keeps the old line: "Grimacs has no Lisp. Try the pen."

**Errors.** A form is applied whole or skipped whole. A mistake (a key Grimacs cannot read, a value out of range, a
command misspelled, a string or list not closed) skips that form only, and lists it in `*Warnings*` (`C-x b
*Warnings*`) as `init.el:LINE: what`, under `Errors in ...`; at a start the echo says `... has errors (C-x b
*Warnings*)`. Inside a block (`progn`, `when`, `with-eval-after-load`, a use-package's `:init` and `:config`, each
`:bind` pair and `:custom` entry) every form counts on its own, so a mistake skips that form and the rest of the
block still applies. Forms Grimacs does not have are listed under `Not in Grimacs (skipped)`, without an echo; so
is a command Grimacs does not have (`Not in Grimacs: org-roam-graph`), while a name spelled nearly as one of its
commands is an error (`Not a command: org-todoo. Did you mean org-todo?`). In
`*Warnings*`, RET visits the line, `g` reads the files again, `n` and `p` move, `q` leaves. Grimacs always opens,
whatever the file holds.

**The init file and grimacs.ini.** `M-x evil-mode` and `M-x org-pretty` still switch for the session and are kept in
grimacs.ini. At a start, what init.el sets wins; what it does not set keeps grimacs.ini's. When init.el sets the
one a toggle just changed, the echo says so: `(your init file sets it again at the next start)`.

## Settings

```elisp
(setq which-key-idle-delay 0.5)              ; several pairs too: (setq a 1 b 2)
(setq-default auto-save-visited-interval 10)
(setopt recentf-max-saved-items 50)
(customize-set-variable 'default-directory "~/Documents/")
(custom-set-variables '(make-backup-files nil))  ; the block Customize writes
(defvar my/journal "journal/")               ; a variable of your own: a string, number, t or nil
(add-to-list 'auto-mode-alist '("\\.txt\\'" . org-mode))
(defalias 'yes-or-no-p 'y-or-n-p)            ; the same as (setq use-short-answers t)
(evil-mode 1)                                ; a mode: 1 or no argument turns it on, -1 or 0 off
(which-key-mode -1)
(auto-save-visited-mode 1)
(org-pretty -1)                              ; Grimacs's Org display (M-x org-pretty)
(add-to-list 'org-roam-mode-sections #'org-roam-unlinked-references-section t)
```

A value of the wrong type, or out of range, is an error that names the range or the values the variable takes;
nothing is changed to fit. A variable that only a computer uses is taken quietly on a reader, so one file serves
every machine. Setting a variable Grimacs does not have is a note (`Not in Grimacs: my-inbox`), but a string,
number, `t` or `nil` is kept, as `setq` makes the variable in Emacs, so the forms after it can read it.

| Variable | Default | Takes | Does |
|---|---|---|---|
| `evil-mode` (a mode) | off, or what M-x evil-mode last left | on, off | Vim's keys |
| `evil-want-C-u-scroll` | nil (Evil's: C-u is universal-argument, a count of 4) | t, nil | t: C-u scrolls up half a screen in normal and visual state, as Doom has it |
| `evil-want-Y-yank-to-eol` | nil (Evil's: Y yanks the line) | t, nil | t: Y yanks to the line's end, as Doom has it |
| `evil-want-C-i-jump` | t (Evil's: C-i and TAB go on in the jump list) | t, nil | nil: TAB in normal state is the mode's |
| `evil-want-C-u-delete` | nil (Evil's: C-u in insert state is universal-argument) | t, nil | t: C-u in insert state deletes back to the indentation |
| `evil-want-C-d-scroll` | t (Evil's: C-d scrolls down half a screen) | t, nil | nil: C-d in normal state is Emacs's delete-char |
| `evil-want-C-w-delete` | t (Evil's: C-w in insert state deletes the word before) | t, nil | nil: C-w in insert state is Evil's window map, which Grimacs has not ("C-w is undefined") |
| `evil-shift-width` | 4 (Evil's) | 1 to 16 | the columns `>`, `<`, C-t and C-d shift by |
| `which-key-mode` (a mode) | on | on, off | the keys that can follow a prefix |
| `which-key-idle-delay` | 1.0 | 0 to 10 | seconds before that list |
| `org-pretty` (a mode, Grimacs's own) | on, or what M-x left | on, off | Grimacs's Org display |
| `org-startup-indented` | t | t, nil | org-indent in an Org file whose `#+STARTUP:` says nothing (GRIMACS.md 3.7); `org-indent-mode` is a buffer's mode: in a hook it turns on (or with -1 off) the buffer visited, and at the top level it is taken quietly |
| `auto-save-visited-mode` (a mode) | off | on, off | on a computer, files outside Notes are written after the interval too (notes always are); it never asks, so a file whose backup cannot be kept waits for C-x C-s |
| `auto-save-visited-interval` | 5 | 1 to 3600 | seconds after the last edit |
| `auto-save-default` | t | t, nil | auto-save copies `#name#` of computer files |
| `auto-save-timeout` | 30 | 5 to 3600 | seconds of idle before an auto-save copy |
| `make-backup-files` | t | t, nil | `name~` before a run's first save of a computer file |
| `backup-directory-alist` | nil | `(("." . "DIR"))` only | backups in DIR instead of beside the file (DIR made, mode 0700, when missing) |
| `default-directory` | `"~/"` | a folder | where C-x C-f starts in a buffer with no file |
| `initial-buffer-choice` | nil: the start screen | nil, t (`*scratch*`), a path | the buffer shown at the first open |
| `inhibit-startup-screen` | nil | t, nil | t: `*scratch*` when initial-buffer-choice is nil |
| `recentf-max-saved-items` | 20 | 0 to 100 | recent files kept |
| `fill-column` | 70 | 1 to 1000 | M-q's line length (#551) |
| `org-blank-before-new-entry` | `'((heading . auto) (plain-list-item . t))` | an alist of `heading` and `plain-list-item`, each t, nil or auto; a key left out is nil | a blank line before M-RET's new heading or item: t always, nil never, auto as around it (an item: the spacing before its next item, else before itself; a heading: whether the heading at the caret has a blank line before it). Org's default is auto for both (#570) |
| `use-short-answers` | nil | t, nil | t: yes-or-no questions take y or n |
| `mac-command-modifier` (or `ns-command-modifier`) | `'super` | `'super`, `'control`, `'meta` | the Command key, on a Mac |
| `grimacs-file-reach` | `'home` on a computer | `'notes` only | narrows C-x C-f and C-x d to Notes |
| `org-roam-dailies-directory` | `"daily/"` | a folder in Notes | the dailies' folder |
| `org-roam-node-display-template` | `"${title}"` | a string, or `(concat ...)` of strings and `(propertize S 'face F)`; fields `${title}`, `${tags}`, `${olp}`, `${file}`, `${aliases}`, `${refs}`, `${id}`, each with `:N` or `:*` | node-find's and node-insert's rows (GRIMACS.md 2.4); a propertized part is gray; another field is empty, with a note; a function is a note and the rows stay `${title}` (#610) |
| `org-roam-link-auto-replace` | t | t, nil | a save turns `[[roam:Title]]` into `[[id:X][Title]]` (GRIMACS.md 4.4) (#610) |
| `org-roam-completion-everywhere` | nil | t, nil | M-TAB and corfu's popup complete the word at the caret outside a link too, and make it a link (#610) |
| `global-corfu-mode`, `corfu-mode` (modes) | off | on, off | completion's popup opens by itself when `corfu-auto` is t; `corfu-mode` in a mode hook turns it on for every note (#610) |
| `corfu-auto` | nil | t, nil | with corfu's mode, the popup opens after a pause in typing (#610) |
| `corfu-auto-prefix` | 3 | 0 to 100 | characters of the field before the caret it needs (#610) |
| `corfu-auto-delay` | 0.2 | 0 to 10 | seconds of pause before it opens (#610) |
| `org-roam-capture-templates` | Grimacs's own (GRIMACS.md 4.5) | org-roam's templates (see New notes) | C-c n f, C-c n i and M-x org-roam-capture's new nodes (#611) |
| `org-roam-dailies-capture-templates` | org-roam's: `* %?` in `%<%Y-%m-%d>.org` | org-roam's templates | the dailies' notes (#611) |
| `org-roam-mode-sections` | `(list #'org-roam-backlinks-section #'org-roam-reflinks-section)` | a list of `org-roam-backlinks-section` (also as `(org-roam-backlinks-section :unique t)`, a node's entry once), `org-roam-reflinks-section` and `org-roam-unlinked-references-section`, as `(list #'a #'b)` or `'(a b)`; `add-to-list` adds one (APPEND at the end); another section is a note and left out | the *org-roam* buffer's sections, in order: unlinked references only when listed (GRIMACS.md 2.3, #612) |
| `org-roam-extract-new-file-path` | `"%<%Y%m%d%H%M%S>-${slug}.org"` | a string: `%<format>` as format-time-string, `${slug}`, `${title}`, `${id}` | the path org-roam-extract-subtree offers, in Notes (#612) |
| `evil-collection-mode-list` | evil-collection's (magit-section and org-roam in it) | a list of modes, or `(remove 'MODE evil-collection-mode-list)` (delete, delq) | the modes `(evil-collection-init)` turns on: Grimacs has magit-section's and org-roam's (#612) |
| `evil-collection-want-unimpaired-p` | t | t, nil | the *org-roam* buffer's sibling keys: `]]` and `[[`, or `]` and `[` (#612) |
| `evil-collection-magit-section-use-z-for-folds` | nil | t, nil | t: `z1` to `z4`, `za`, `zo`, `zO`, `zc`, `zC`, `zr` fold, in place of M-1 to M-4 (#612) |
| `auto-mode-alist` | Grimacs's modes by name | `("\\.EXT\\'" . MODE)`, MODE one of org-mode, markdown-mode, text-mode, emacs-lisp-mode, fundamental-mode (another mode is a note) | modes by extension |
| `user-full-name`, `user-mail-address` | `""` | strings | kept |
| `create-lockfiles` | | t, nil | taken; Grimacs makes none |

`org-roam-directory`, `user-emacs-directory`, `user-init-file` and `system-type` read as they are. Setting the
last three is an error. On a computer, `(setq org-roam-directory "~/notes")` chooses the notes folder from the next
start (GRIMACS.md 4.1): an existing org-roam folder inside home, which Grimacs, the index and the graph then use in
place of Grimoire's Notes; with none set, `~/org-roam` when it is a folder. On a reader it is a note (`Grimacs keeps
its notes in ...`).

## Keys

```elisp
(keymap-global-set "C-c j" #'org-roam-dailies-goto-today)
(global-set-key (kbd "C-c j") 'org-roam-dailies-goto-today)
(define-key global-map (kbd "<f5>") #'revert-buffer)
(keymap-set org-mode-map "C-c t" #'org-todo)
(define-key org-mode-map "\C-ct" 'org-todo)            ; an old-style key string
(keymap-global-unset "C-z")
(global-unset-key (kbd "C-z"))
(keymap-global-set "C-x C-b" #'switch-to-buffer)       ; over a built-in key
(global-set-key [remap undo] #'undo-redo)              ; every key that runs undo runs undo-redo
(keymap-global-set "s-k" #'kill-buffer)                ; Command+K on a Mac
(evil-set-leader 'normal (kbd "SPC"))                  ; SPC as evil's leader, as Doom has it
(evil-define-key 'normal 'global (kbd "<leader>fz") #'org-roam-node-find)
(evil-define-key '(normal visual) org-mode-map (kbd "gh") #'org-metaleft)
(evil-global-set-key 'normal (kbd "gb") #'switch-to-buffer)
(define-key evil-normal-state-map (kbd "C-u") #'scroll-down-command)
(setq evil-want-C-u-scroll t)                          ; or Evil's own C-u scroll, as Doom has it
(which-key-add-key-based-replacements "C-c n" "notes")
(which-key-add-keymap-based-replacements org-mode-map "C-c t" "todo")
```

**Maps:** `global-map`; `org-mode-map`, `markdown-mode-map`, and `text-mode-map` for every text buffer;
`emacs-lisp-mode-map`; `dired-mode-map` (or `dread-mode-map`); `dashboard-mode-map`; `evil-normal-state-map`,
`evil-insert-state-map`, `evil-visual-state-map` and `evil-motion-state-map` (normal and visual); and `'global` in
evil-define-key.

**A key can run** a command, built in or your own (even one defined further down); `nil`, which unbinds it; a
string or `(kmacro "...")`, which plays those keys; or `(lambda () (interactive) STEPS...)`.

**Key syntax** is kbd's: the modifiers `C-`, `M-`, `S-` and `s-`; `RET`, `TAB`, `SPC`, `DEL`, `ESC`; `<f1>` to
`<f10>`; `<up>`, `<down>`, `<left>`, `<right>`, `<home>`, `<end>`, `<prior>`, `<next>`, `<delete>`, `<backspace>`,
`<return>`, `<tab>`, `<escape>`, `<insert>`; `<leader>` in evil's maps; and `<remap> <command>`.
At most 6 keys in a sequence. No keyboard gives Grimacs a `C-M-` chord (Ctrl with Alt is AltGr, which types) or
`<f11>` and `<f12>`: a binding with one is skipped, with a note.

**Which binding wins,** the first of: the evil state's map for the buffer's mode; the evil state's global map; the
mode's map; the global map; Grimacs's own keys for the mode; Grimacs's keys. C-h k and which-key look in the same
order, and C-h k names the line: `C-c j runs the command org-roam-dailies-goto-today (init.el:12)`.

**Rules:**
- `C-g`, `ESC` and `M-x` can never be bound or unbound (`C-g can't be bound`).
- A key with keys under it (`C-x`, `C-c`, `C-h`, `C-c n`, `<leader>`) cannot be bound: `C-x has keys under it: bind
  a key under it instead`.
- With evil mode on, your keys in normal and visual state run when no count or operator is waiting; a sequence
  that is none of yours goes on to evil's own keys.

**The leader,** as in Evil: there is none until `(evil-set-leader STATE KEY)` sets one. STATE is `'normal`,
`'visual`, `'insert`, `'replace`, `'emacs`, `'motion` (normal and visual), a list of them, or `nil` for all; KEY is one
key (`(kbd "SPC")`, `(kbd ",")`, `(kbd "C-SPC")`). That key then runs `<leader>`'s keys: Grimacs's own, Doom's
(`<leader> f f` find-file, `<leader> b b`, `<leader> n r f`, `<leader> t e` evil-mode, docs/GRIMACS.md section 2.9),
and those you bind with `<leader>` in evil-define-key or define-key. Without it SPC in normal state is Evil's
`evil-forward-char`, and a `<leader>` binding waits for a leader. A local leader (the third argument) is a note.
- Keys in insert state start with a modifier or a named key (`C-c a`, `<f5>`), never a plain letter.
- The chips at the bottom of the screen and Back are not keys, and stay as they are.

## Commands of your own

```elisp
(defun my/inbox ()
  "Open the inbox note in Notes and go to its end."   ; shown by C-h k and in M-x
  (interactive)
  (find-file (expand-file-name "inbox.org" org-roam-directory))
  (end-of-buffer))

(defalias 'my/save-all #'save-some-buffers)
(defalias 'my/kill-whole-line (kmacro "C-a C-k C-k"))     ; what insert-kbd-macro writes
(fset 'my/top (kmacro "M-<"))                              ; older files write fset
(keymap-global-set "C-c k" (kmacro "C-a C-k C-k"))
(keymap-global-set "C-c y" "C-a C-SPC C-e M-w C-e RET C-y") ; a string is a macro too
(keymap-global-set "C-c t" (lambda () (interactive) (find-file "~/todo.org")))
```

- A `defun` with `(interactive)` is a command: M-x lists it, its docstring beside it, and keys may run it.
- A `defun` without `(interactive)` runs from hooks and other defuns only; binding a key to one is an error.
- A built-in command cannot be defined again (`org-todo is a built-in command`).

**The steps a body may have,** run in order as if typed:

| Step | Does |
|---|---|
| `(COMMAND)` | any command, built in or your own |
| `(COMMAND N)` | a moving, deleting or scrolling command N times (at most 1000) |
| `(find-file PATH)`, `(dired PATH)`, `(switch-to-buffer NAME)`, `(bookmark-jump NAME)` | visit, list, switch, jump; PATH as C-x C-f takes it |
| `(insert STRING...)` | the text |
| `(message FORMAT ARGS...)` | an echo, with `%s` and `%d` |
| `(execute-kbd-macro KEYS)`, `(kmacro KEYS)` | plays keys |
| `(org-roam-node-find)`, or any command that asks | the steps after it wait for the answer; C-g drops them |
| `(goto-char (point-min))`, `(goto-char (point-max))` | the buffer's start, its end |
| `(setq VAR VALUE)`, `(MODE ARG)` | as at the top |

**Values,** wherever one is read: strings, numbers, `t`, `nil`, quoted data; `(concat ...)`,
`(format-time-string FMT)`, `(expand-file-name NAME DIR)`, `(file-name-concat ...)`, `(file-truename X)`;
`user-emacs-directory`, `org-roam-directory`, `default-directory`; and your own defvar'd variables.

Not in a body: `let`, loops, arithmetic, a condition on the buffer. The defun then defines nothing, and
`*Warnings*` names the first such form.

**Keyboard macros** press keys as the keyboard does; a plain character types itself. A macro stops at the first key
that fails (undefined, a search that finds nothing, a read-only buffer). **A macro never answers a question:** when a
y-or-n or yes-or-no opens, it stops and the question waits for you. It may fill other prompts (`Find file:`, M-x).

## Hooks

```elisp
(defun my/org-setup () (message "An Org buffer"))
(add-hook 'emacs-startup-hook #'org-roam-dailies-goto-today)
(add-hook 'org-mode-hook #'my/org-setup)
(add-hook 'after-save-hook (lambda () (message "Saved")))
(remove-hook 'org-mode-hook #'my/org-setup)
(add-hook 'org-mode-hook #'visual-line-mode)    ; Grimacs already wraps lines: taken, does nothing
```

| Hook | Runs |
|---|---|
| `after-init-hook`, `emacs-startup-hook` | once, at Grimacs's first open in a run, after init.el. A command that leaves Grimacs (`save-buffers-kill-terminal`, `butterfly`, `kill-emacs`) is refused there, so a start can always be undone |
| `find-file-hook` | after a file or note is visited |
| `org-mode-hook`, `markdown-mode-hook`, `text-mode-hook` (all three text modes), `emacs-lisp-mode-hook` | when a buffer of that mode is made |
| `before-save-hook`, `after-save-hook` | on the saves you ask for (`C-x C-s`, `s-s`, `:w`, `<leader> f s`); never on the 2-second write or an auto-save copy |

A hook never runs inside itself, and holds at most 64 functions.

## Structure

```elisp
(use-package org-roam
  :custom (org-roam-dailies-directory "journal/")
  :bind (("C-c n l" . org-roam-buffer-toggle)
         :map org-mode-map
         ("C-c n a" . org-roam-alias-add))
  :config (which-key-add-key-based-replacements "C-c n" "roam"))

(with-eval-after-load 'org (keymap-set org-mode-map "C-c t" #'org-todo))
(when (eq system-type 'darwin) (setq default-directory "~/Documents/"))
(unless (grimacs-computer-p) (setq which-key-idle-delay 2.0))
(if (display-graphic-p) (setq recentf-max-saved-items 50) (setq recentf-max-saved-items 20))
(cond ((featurep 'grimacs) (evil-mode 1)))
(progn (evil-mode 1) (which-key-mode 1))
(load "keys")                       ; keys.el beside init.el
```

**Packages Grimacs has,** whose use-package blocks run: `emacs`, `evil`, `evil-collection`, `which-key`, `vertico`,
`corfu`, `crux`, `dashboard`, `org`, `org-roam`, `org-roam-dailies`, `md-roam`, `markdown-mode`, `recentf`,
`savehist`, `saveplace`, `dired`, `bookmark`. Another package's block is skipped, with one note. For example, completion
at point as org-roam's manual sets it up (#610):

```elisp
(use-package corfu
  :custom (corfu-auto t)
  :init (global-corfu-mode))
(use-package org-roam
  :custom (org-roam-completion-everywhere nil)
  :config
  (setq org-roam-node-display-template
        (concat "${title:*} " (propertize "${tags:10}" 'face 'org-tag))))
```

**evil-collection** (#612): its keys come only from the init file, as in Emacs. `(evil-collection-init)` turns on
the modes of evil-collection-mode-list, `(evil-collection-init 'MODE)` and `(evil-collection-init '(MODE...))` (a
mode also as `(MODE FEATURE...)`) those named, and so do `(evil-collection-magit-section-setup)` and
`(evil-collection-org-roam-setup)`, at the top level, in use-package's `:init` or `:config`, after
`with-eval-after-load`, or in a hook (`(add-hook 'after-init-hook #'evil-collection-init)`). Grimacs has the keys of
two of its modes, `magit-section` and `org-roam`, in the *org-roam* buffer (GRIMACS.md 2.3); the others are taken
quietly, as evil-collection-init says nothing of a mode whose package is never loaded.

```elisp
(use-package evil-collection
  :after evil
  :config (evil-collection-init '(magit-section org-roam)))
```

**use-package's keywords:** `:custom`, `:bind` and `:bind*` (with `:map`), `:hook`, `:init`, `:config`, `:if`,
`:when`, `:unless`, `:disabled` and `:mode` are run; `:ensure`, `:defer`, `:demand`, `:after`, `:commands`, `:vc`,
`:straight`, `:pin`, `:load-path`, `:diminish` and `:delight` are taken quietly; any other is a note.

`with-eval-after-load`, `eval-after-load` and `after!` run their bodies at once. `progn`, `when`, `unless`, `if`
and `cond` are worked out as the file is read, never on a buffer: their conditions are `(eq system-type 'X)` (X
`darwin`, `windows-nt` or `gnu/linux`), `(display-graphic-p)` (t), `(grimacs-computer-p)` (t on a computer),
`(featurep 'X)` (t for the packages above and `grimacs`), `(fboundp 'X)`, `(boundp 'X)`, and `not`, `null`, `and`,
`or`, `eq`, `eql`, `equal`, `string=`, `memq`, `member` of those.

**`load`** reads a file of the init folder, `.el` added to a plain name: `(load "keys")` reads `keys.el`. A path
outside the folder is an error, and `(load "keys" t)` says nothing when the file is not there. At most 8 files and
1 MiB in all.

## New notes

`C-c n f`, `C-c n i` and the dailies make notes as org-roam's default template does: an ID drawer, `#+title:`, and
`#+date:` for a new node; `org-roam-dailies-directory` sets the dailies' folder (a folder in Notes, made when a daily
is). Templates of your own replace them, as in Emacs:

```elisp
(setq org-roam-capture-templates
 '(("d" "default" plain "%?"
    :target (file+head "%<%Y%m%d%H%M%S>-${slug}.org"
                       "#+title: ${title}\n#+date: %<%Y-%m-%d>\n\n")
    :unnarrowed t)
   ("r" "reference" entry "* ${title}\n%?"
    :target (file+head "refs/${slug}.org" "#+title: ${title}\n"))))

(setq org-roam-dailies-capture-templates
 '(("d" "default" entry "* %<%H:%M> %?"
    :target (file+head "%<%Y-%m-%d>.org" "#+title: %<%Y-%m-%d>\n"))))
```

`use-package org-roam`'s `:custom` sets them too, and `(add-to-list 'org-roam-capture-templates '(...))` adds one to
org-roam's default (at the end with a third argument). With one template C-c n f uses it; with several Org's
template menu asks for its key. What a template may hold, and the dailies' calendar, are in GRIMACS.md 4.5; what
Grimacs does not carry (`file+datetree`, `%(sexp)`, `:clock-in`...) is a note in *Warnings* naming the template's
key, and a template whose type or target Grimacs lacks is left out.

## Snippets

Not in Grimacs yet: `org-tempo`'s `<s TAB`, yasnippet and Grimacs's own snippets. Their forms are notes.

## What Grimacs skips

Taken quietly, because Grimacs already behaves so or has nothing to set:

```elisp
(require 'org-roam)
(package-initialize)
(setq package-archives '(("melpa" . "https://melpa.org/packages/")))
(setq custom-file (expand-file-name "custom.el" user-emacs-directory))
(setq gc-cons-threshold 100000000)
(set-language-environment "UTF-8")
(global-visual-line-mode 1)
(menu-bar-mode -1)
(tool-bar-mode -1)
(scroll-bar-mode -1)
(recentf-mode 1)
(savehist-mode 1)
(save-place-mode 1)
(vertico-mode 1)
(org-roam-db-autosync-mode)
(put 'narrow-to-region 'disabled nil)
```

Listed under `Not in Grimacs (skipped)`, one line each:

```elisp skipped
(load-theme 'modus-operandi t)        ; Grimacs's font and size are in Settings
(set-face-attribute 'default nil :height 140)
(setq dashboard-items '((recents . 5)))   ; Not in Grimacs: dashboard settings
(map! :leader "n t" #'org-roam-dailies-goto-today)   ; see "From an Emacs config"
(use-package magit)                   ; Package magit is not in Grimacs; its block is skipped
(doom-modeline-mode 1)
(let ((x 1)) (message "%d" x))
(shell-command "make")
(require 'init-evil)                  ; a file of the init folder loads with (load "init-evil")
(evil-set-leader 'normal (kbd "SPC m") t)   ; no local leader in Grimacs
```

## Limits, and what an init file never does

**Limits,** each one error, after which that kind stops: 256 KiB a file; 8 files and 1 MiB in all; lists nested 64
deep; 10,000 forms; a string of 16 KiB; a list of 4096 members; 1000 key bindings; 500 commands; 64 steps a command;
256 keys a macro (4096 played for one key in all, macros calling macros 4 deep); commands calling commands 16 deep;
10,000 steps a run; 64 functions a hook. Grimacs logs how long a load took.

**An init file never:**
1. runs a program, opens a connection, or reads a file outside its own folder;
2. writes a file by itself: only commands write, as keys would;
3. widens what Grimacs reaches: `grimacs-file-reach` only narrows, and every path goes through the machine's own
   rules;
4. takes the way back: C-g, ESC and M-x stay, no prefix is bound, Back leaves Grimacs, startup hooks cannot leave,
   and C-c I and the start screen's item always open init.el;
5. answers a question Grimacs asks, or reaches a safety rule (read-only reasons, the size cap, how a save is made);
6. changes anything outside Grimacs: Grimoire's settings, shortcuts, Share, Live view, Sync or the Store;
7. stops Grimacs from opening.

## From an Emacs config

Copy across what this page lists: settings, keys, your commands and macros, hooks, use-package blocks. The rest is
skipped and listed, so a whole init.el can be tried as it is; `*Warnings*` then says what Grimacs left out.

Doom's `map!` and general.el's `general-define-key` are not read. Write the same keys with evil-define-key:

```elisp
;; (map! :leader "n t" #'org-roam-dailies-goto-today) becomes
(evil-define-key 'normal 'global (kbd "<leader>nt") #'org-roam-dailies-goto-today)
;; (map! :map org-mode-map :n "gh" #'org-metaleft) becomes
(evil-define-key 'normal org-mode-map (kbd "gh") #'org-metaleft)
```

A Doom `config.el` reads as it is: `after!` blocks run, `use-package!` is not read (write `use-package`), and
`(setq doom-theme ...)` and the other doom- variables are listed as skipped.
