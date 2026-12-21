# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# copy: tests/fixtures/grimacs/init-run grimacs
# Grimacs's init file (#548), commands and hooks: a defun from its key and from M-x; a keyboard macro; a defun whose
# steps wait for node-find's answer (C-g drops them, an answer runs them); a macro stopping at a question;
# find-file-hook; before-save-hook and after-save-hook on C-x C-s and not on the 2 s write.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.init.errors is 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 48 0
keyup 48 0
key 2 0
keyup 2 0
key 52 0
keyup 52 0
key 50 0
keyup 50 0
key 32 0
keyup 32 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is b1.md
expect grimacs.echo is Visited
# C-c s, then M-x my/stamp
key 46 1
keyup 46 1
key 31 0
keyup 31 0
wait 200
expect grimacs.text is stamped buffer 1\n
expect grimacs.echo is Stamped
key 45 4
keyup 45 4
wait 200
key 50 0
keyup 50 0
key 21 0
keyup 21 0
key 53 0
keyup 53 0
key 31 0
keyup 31 0
key 20 0
keyup 20 0
key 30 0
keyup 30 0
key 50 0
keyup 50 0
key 25 0
keyup 25 0
key 28 0
keyup 28 0
wait 200
expect grimacs.text is stamped stamped buffer 1\n
# C-c k: the macro C-a C-k
key 46 1
keyup 46 1
key 37 0
keyup 37 0
wait 200
expect grimacs.text is \n
# my/find-then-mark: C-g at its question drops the rest
key 45 4
keyup 45 4
wait 200
key 50 0
keyup 50 0
key 21 0
keyup 21 0
key 53 0
keyup 53 0
key 33 0
keyup 33 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 32 0
keyup 32 0
key 12 0
keyup 12 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 12 0
keyup 12 0
key 50 0
keyup 50 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 37 0
keyup 37 0
key 28 0
keyup 28 0
wait 200
expect grimacs.mini has Node:
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect grimacs.text is \n
expect grimacs.buffer is b1.md
# again, answered: the rest runs in the note found
key 45 4
keyup 45 4
wait 200
key 50 0
keyup 50 0
key 21 0
keyup 21 0
key 53 0
keyup 53 0
key 33 0
keyup 33 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 32 0
keyup 32 0
key 12 0
keyup 12 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 12 0
keyup 12 0
key 50 0
keyup 50 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 37 0
keyup 37 0
key 28 0
keyup 28 0
wait 200
expect grimacs.mini has Node:
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
wait 200
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is waves.org
expect grimacs.text has marked
expect grimacs.echo is Visited
# the save hooks: not on the 2 s write
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is b1.md
key 45 0
keyup 45 0
wait 2600
expect grimacs.dirty is 0
expect grimacs.disk is x\n
expect grimacs.echo not Saved by hand
# C-x C-s: before-save-hook's ! written, after-save-hook's echo
key 21 0
keyup 21 0
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 300
expect grimacs.dirty is 0
expect grimacs.disk is xy!\n
expect grimacs.echo is Saved by hand
# C-c q, the macro C-x C-c y: it stops at the question, which waits
key 44 0
keyup 44 0
key 46 1
keyup 46 1
key 16 0
keyup 16 0
wait 300
expect grimacs.mini has Save file
expect grimacs.open is 1
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect screen is grimacs
