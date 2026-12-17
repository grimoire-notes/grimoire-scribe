# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# copy: tests/fixtures/grimacs/init-keys grimacs
# Grimacs's init file (#548), keys: a key in Org buffers only, a built-in key unbound, a prefix's name in which-key,
# a key of evil's normal state under the leader; C-g and a prefix stay as they are (two errors) and an insert-state
# letter is skipped (a note); C-h k names init.el's line.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.init.errors is 2
expect grimacs.init.notes is 1
# C-x C-b unbound; C-g still quits
key 45 1
keyup 45 1
key 48 1
keyup 48 1
wait 200
expect grimacs.echo is C-x C-b is undefined
key 34 1
keyup 34 1
wait 200
expect grimacs.echo is Quit
# which-key: C-c n is named notes
key 46 1
keyup 46 1
wait 1300
expect grimacs.whichkey is C-c
expect grimacs.whichkey.row.10 is n → +notes
key 34 1
keyup 34 1
wait 200
# C-c t in an Org note, not in a Markdown one
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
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
wait 300
expect grimacs.buffer is waves.org
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 20 0
keyup 20 0
wait 200
expect grimacs.echo is C-c t runs the command org-todo (init.el:2)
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
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 20 0
keyup 20 0
wait 200
expect grimacs.echo is C-c t is undefined
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 21 0
keyup 21 0
wait 200
expect grimacs.echo is C-c y runs the command undo (init.el:5)
# evil mode on: SPC n t in normal state, today's daily note
key 45 4
keyup 45 4
wait 200
key 18 0
keyup 18 0
key 47 0
keyup 47 0
key 23 0
keyup 23 0
key 38 0
keyup 38 0
key 12 0
keyup 12 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 28 0
keyup 28 0
wait 200
expect grimacs.evil is normal
key 57 0
keyup 57 0
key 49 0
keyup 49 0
key 20 0
keyup 20 0
wait 300
expect grimacs.loc has note:daily/
key 45 4
keyup 45 4
wait 200
key 18 0
keyup 18 0
key 47 0
keyup 47 0
key 23 0
keyup 23 0
key 38 0
keyup 38 0
key 12 0
keyup 12 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 28 0
keyup 28 0
wait 200
expect grimacs.evil is off
