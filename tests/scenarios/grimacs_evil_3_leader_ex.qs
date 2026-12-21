# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# copy: tests/fixtures/grimacs/init-leader grimacs
# Grimacs (#492) evil mode's leader and `:` line with a paired keyboard: on the start screen j and k move and SPC is
# the leader the init file's evil-set-leader set (#607; which-key after the pause; SPC f f); :e completes files as C-x C-f does, :b buffers; an unknown command;
# a change in a read-only buffer refused; SPC t e turns evil mode off; :q leaves as Back does.
wait 300
action grimacs
wait 300
expect screen is grimacs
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
expect grimacs.buffer is *dashboard*
key 36 0
keyup 36 0
expect grimacs.dash.sel is 1
key 36 0
keyup 36 0
expect grimacs.dash.sel is 2
key 37 0
keyup 37 0
expect grimacs.dash.sel is 1
key 57 0
keyup 57 0
expect grimacs.prefix is SPC
wait 1200
expect grimacs.whichkey is SPC
expect grimacs.whichkey.row.6 is f → +file
key 33 0
keyup 33 0
wait 200
expect grimacs.whichkey is SPC f
key 33 0
keyup 33 0
wait 300
expect grimacs.whichkey is
expect grimacs.mini has Find file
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
expect grimacs.modeline has <N> waves.org
# :e with completion
key 39 2
keyup 39 2
wait 200
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 37 0
keyup 37 0
key 18 0
keyup 18 0
expect grimacs.mini.row.1 is e keys.md
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is keys.md
# :b with completion
key 39 2
keyup 39 2
wait 200
key 48 0
keyup 48 0
key 57 0
keyup 57 0
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 47 0
keyup 47 0
expect grimacs.mini.row.1 is b waves.org
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is waves.org
key 39 2
keyup 39 2
wait 200
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 25 0
keyup 25 0
key 18 0
keyup 18 0
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is Not an editor command: nope
# a read-only buffer: x refused; q goes back
key 35 1
keyup 35 1
key 18 0
keyup 18 0
wait 300
expect grimacs.buffer is *Messages*
expect grimacs.evil is normal
key 45 0
keyup 45 0
expect grimacs.echo is Buffer is read-only
key 16 0
keyup 16 0
wait 300
expect grimacs.buffer is waves.org
# SPC t e: off; M-x evil-mode: on again
key 57 0
keyup 57 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
wait 200
expect grimacs.echo is Evil mode disabled
expect grimacs.evil is off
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
# :q leaves, as Back does
key 39 2
keyup 39 2
key 16 0
keyup 16 0
key 28 0
keyup 28 0
wait 400
expect screen is library
expect grimacs.open is 0
