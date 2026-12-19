# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs's init file (#548) on a reader: the start screen's fourth item, "Open private configuration", opens
# /grimacs/init.el, not there yet, as the starter (unsaved, in Emacs-Lisp mode); the 2 s write puts it in the data
# folder's grimacs folder; C-c C-e applies it ("Loaded"), and its C-c j opens today's daily note; C-c I goes back to
# the init file. (2551 bytes: the starter names evil-set-leader for a leader, #607.)
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.init.binds is 0
expect grimacs.dash.row.4 is Open private configuration
tap grimacs dash.4
wait 200
expect grimacs.buffer is init.el
expect grimacs.loc is config:init.el
expect grimacs.mode is Emacs-Lisp
expect grimacs.dirty is 1
expect grimacs.echo is A starter init file. C-c C-e applies it.
expect grimacs.disk is -
wait 2600
expect grimacs.dirty is 0
expect grimacs.disk.bytes is 2674
# C-c C-e: the starter applied
key 46 1
keyup 46 1
key 18 1
keyup 18 1
wait 200
expect grimacs.echo is Loaded /grimacs/init.el
expect grimacs.init.errors is 0
expect grimacs.init.binds is 3
# its C-c j: today's daily note
key 46 1
keyup 46 1
key 36 0
keyup 36 0
wait 300
expect grimacs.loc has note:daily/
expect grimacs.buffer has .org
# C-c I: the init file again
key 46 1
keyup 46 1
key 23 2
keyup 23 2
wait 200
expect grimacs.buffer is init.el
expect grimacs.dirty is 0
