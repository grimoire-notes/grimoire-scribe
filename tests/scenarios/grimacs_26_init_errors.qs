# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# copy: tests/fixtures/grimacs/init-errors grimacs
# Grimacs's init file (#548) with mistakes: Grimacs opens all the same, and the echo area says so; *Warnings* lists
# the errors (a misspelled command with its near name, a prefix bound, a list not closed) and, apart, what Grimacs
# does not have (a package); the rest of the file applies (C-c y, with its line in C-h k). RET on a line visits
# init.el there; with the misspelling mended and saved, g reads the file again.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.buffer is *dashboard*
expect grimacs.echo is /grimacs/init.el has errors (C-x b *Warnings*)
expect grimacs.init.errors is 3
expect grimacs.init.notes is 1
expect grimacs.init.binds is 1
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 21 0
keyup 21 0
wait 200
expect grimacs.echo is C-c y runs the command undo (init.el:7)
# C-x b *Warnings*
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 9 2
keyup 9 2
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 49 0
keyup 49 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 34 0
keyup 34 0
key 31 0
keyup 31 0
key 9 2
keyup 9 2
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is *Warnings*
expect grimacs.mode is Special
expect grimacs.line.0 is Errors in /grimacs/init.el
expect grimacs.line.1 is init.el:3: Not a command: org-todoo. Did you mean org-todo?
expect grimacs.line.2 is init.el:4: C-x has keys under it: bind a key under it instead
expect grimacs.line.3 is init.el:8: Unbalanced parentheses: skipped to line 9
expect grimacs.line.4 is
expect grimacs.line.5 is Not in Grimacs (skipped)
expect grimacs.line.6 is init.el:5: Package magit is not in Grimacs; its block is skipped
# n to the first error, RET: init.el at its line
key 49 0
keyup 49 0
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is init.el
expect grimacs.loc is config:init.el
expect grimacs.caret is 83
# the misspelling mended (C-e C-b DEL) and saved
key 18 1
keyup 18 1
key 48 1
keyup 48 1
key 14 0
keyup 14 0
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.echo is Wrote /grimacs/init.el (C-c C-e applies it)
expect grimacs.line.2 is (keymap-global-set "C-c j" #'org-todo)
# C-x b RET (the buffer shown last), g: read again, two errors left
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is *Warnings*
key 34 0
keyup 34 0
wait 200
expect grimacs.echo is /grimacs/init.el has errors (C-x b *Warnings*)
expect grimacs.init.errors is 2
expect grimacs.line.1 is init.el:4: C-x has keys under it: bind a key under it instead
expect grimacs.line.2 is init.el:8: Unbalanced parentheses: skipped to line 9
# q: back to init.el
key 16 0
keyup 16 0
wait 200
expect grimacs.buffer is init.el
