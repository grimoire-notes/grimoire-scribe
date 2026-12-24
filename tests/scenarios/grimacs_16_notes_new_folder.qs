# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#544): a note in folders that are not there yet. C-x C-f ideas/2026/x.org RET opens it as a new file and
# says how its folders are made (Emacs's words); the 2-second write leaves it; C-x C-s asks before making them: n says
# "Canceled" and writes nothing, C-g too; y makes the folders and writes the note.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 30 0
keyup 30 0
key 31 0
keyup 31 0
key 53 0
keyup 53 0
key 3 0
keyup 3 0
key 11 0
keyup 11 0
key 3 0
keyup 3 0
key 7 0
keyup 7 0
key 53 0
keyup 53 0
key 45 0
keyup 45 0
key 52 0
keyup 52 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 34 0
keyup 34 0
key 28 0
keyup 28 0
wait 200
expect grimacs.mini is
expect grimacs.buffer is x.org
expect grimacs.file is ideas/2026/x.org
expect grimacs.echo is Use M-x make-directory RET RET to create the directory and its parents
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 30 0
keyup 30 0
# the 2-second write leaves it
wait 2600
expect grimacs.saves is 0
expect grimacs.dirty is 1
expect grimacs.mini is
# C-x C-s asks; n writes nothing
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.mini is Directory ~/ideas/2026/ does not exist; create? (y or n)
key 49 0
keyup 49 0
wait 200
expect grimacs.echo is Canceled
expect grimacs.dirty is 1
expect grimacs.saves is 0
# C-g writes nothing either
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect grimacs.echo is Canceled
expect grimacs.dirty is 1
# y makes the folders and writes the note
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
key 21 0
keyup 21 0
wait 200
expect grimacs.echo is Wrote ideas/2026/x.org
expect grimacs.saves is 1
expect grimacs.dirty is 0
expect grimacs.disk has \n#+title: x\n#+date:
expect grimacs.disk has \n\nidea
