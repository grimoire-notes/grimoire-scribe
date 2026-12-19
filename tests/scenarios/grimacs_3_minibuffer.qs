# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): the minibuffer with a paired keyboard. M-x with an empty input lists every command (n/N), C-n and
# C-p move, the page keys page; typing filters (the beginning of a name first); Tab completes the common prefix;
# RET runs the selected command; C-g quits ("Quit"); C-x b's default is the buffer shown last.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 4
keyup 45 4
wait 200
expect grimacs.mini has M-x
expect grimacs.mini.input is
expect grimacs.mini.count is 1/170
expect grimacs.mini.row.1 is backward-char
key 49 1
keyup 49 1
expect grimacs.mini.count is 2/170
key 108 0
keyup 108 0
expect grimacs.mini.count is 3/170
key 25 1
keyup 25 1
expect grimacs.mini.count is 2/170
key 109 0
keyup 109 0
expect grimacs.mini.count is 12/170
key 47 4
keyup 47 4
expect grimacs.mini.count is 2/170
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect grimacs.echo is Quit
# typing filters (rec: three commands, in their order); Tab completes the common prefix of what starts with the
# input (nothing more for rec, the whole name for reco)
key 45 4
keyup 45 4
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 46 0
keyup 46 0
expect grimacs.mini.input is rec
expect grimacs.mini.row.1 is recenter-top-bottom
expect grimacs.mini.row.2 is recentf
expect grimacs.mini.row.3 is recover-this-file
key 15 0
keyup 15 0
expect grimacs.mini.input is rec
key 24 0
keyup 24 0
key 15 0
keyup 15 0
expect grimacs.mini.input is recover-this-file
key 14 0
keyup 14 0
expect grimacs.mini.input is recover-this-fil
# M-x scratch: the *scratch* buffer by name
key 34 1
keyup 34 1
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
expect grimacs.mini has Switch to buffer (default *scratch*)
key 31 0
keyup 31 0
key 46 0
keyup 46 0
expect grimacs.mini.row.1 is *scratch*
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is *scratch*
expect grimacs.line.0 has This buffer is for notes you don't want to keep
expect grimacs.modeline has (Fundamental)
# M-x dashboard-open by typing, RET runs it
key 45 4
keyup 45 4
key 32 0
keyup 32 0
key 30 0
keyup 30 0
key 31 0
keyup 31 0
key 35 0
keyup 35 0
key 48 0
keyup 48 0
expect grimacs.mini.row.1 is dashboard-open
key 28 0
keyup 28 0
wait 200
expect grimacs.mini is
expect grimacs.buffer is *dashboard*
# C-x b with an empty answer: the default
key 45 1
keyup 45 1
key 48 0
keyup 48 0
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is *scratch*
# C-h e: *Messages* holds the echoes of this visit
key 35 1
keyup 35 1
key 18 0
keyup 18 0
wait 200
expect grimacs.buffer is *Messages*
expect grimacs.text has Quit
