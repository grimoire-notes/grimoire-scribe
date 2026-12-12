# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): nodes. C-c n f lists the nodes; a title that names none makes a new note at once with the default
# template only (no template menu): a capture buffer with its header line, Check and Close; C-c C-c saves it and
# leaves capture (the file's bytes are org-roam's: the id drawer, #+title, #+date, a blank line, then what was
# typed). C-c n i in another note puts a link in at the caret.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
wait 300
expect grimacs.mini has Node:
expect grimacs.mini.count is 1/2
# a new title: the [Create] row, and RET makes the note
key 31 2
keyup 31 2
key 18 0
keyup 18 0
key 30 0
keyup 30 0
key 57 0
keyup 57 0
key 31 0
keyup 31 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 38 0
keyup 38 0
key 38 0
keyup 38 0
key 31 0
keyup 31 0
expect grimacs.mini.input is Sea shells
expect grimacs.mini.row.1 is [Create] Sea shells
key 28 0
keyup 28 0
wait 300
expect grimacs.mini is
expect grimacs.capture is 1
expect grimacs.buffer has -sea_shells.org
expect grimacs.disk has :PROPERTIES:\n:ID:
expect grimacs.disk has \n:END:\n#+title: Sea shells\n#+date: 20
expect grimacs.text has #+title: Sea shells
key 35 2
keyup 35 2
key 18 0
keyup 18 0
key 38 0
keyup 38 0
key 38 0
keyup 38 0
key 24 0
keyup 24 0
expect grimacs.dirty is 1
key 46 1
keyup 46 1
key 46 1
keyup 46 1
wait 300
expect grimacs.capture is 0
expect grimacs.dirty is 0
expect grimacs.saves is 1
expect grimacs.disk has \n\nHello
expect grimacs.disk not \n\nHello\n
# C-c n i in Waves at its end: the node picked, its link put in
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is waves.org
expect grimacs.modeline has (Org)
key 52 6
keyup 52 6
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 23 0
keyup 23 0
wait 300
expect grimacs.mini has Node:
key 20 2
keyup 20 2
key 23 0
keyup 23 0
key 32 0
keyup 32 0
expect grimacs.mini.row.1 is Tide tables
key 28 0
keyup 28 0
wait 300
expect grimacs.text has - [ ] a task\n[[id:0A1B2C3D-0000-4000-8000-000000000002][Tide tables]]
# following it: C-b into the link, RET visits the node; C-c & comes back
key 48 1
keyup 48 1
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is tide.org
key 46 1
keyup 46 1
key 8 2
keyup 8 2
wait 300
expect grimacs.buffer is waves.org
