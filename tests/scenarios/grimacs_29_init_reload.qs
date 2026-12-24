# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# copy: tests/fixtures/grimacs/init-reload grimacs
# Grimacs's init file (#548), applied again: init.el loads keys.el beside it; with that line killed, C-c C-e applies
# the file as it is (C-c j gone); C-x C-e applies the form before the caret and M-: one typed; the line yanked back
# and written by the 2 s write, Grimacs opened again reads the files once more (C-c j back).
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.init.files is init.el keys.el
expect grimacs.init.binds is 2
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 36 0
keyup 36 0
wait 200
expect grimacs.echo is C-c j runs the command org-roam-dailies-goto-today (keys.el:2)
# C-c I, the load line killed (C-SPC C-n C-w), C-c C-e
key 46 1
keyup 46 1
key 23 2
keyup 23 2
wait 300
expect grimacs.buffer is init.el
expect grimacs.caret is 0
key 57 1
keyup 57 1
key 49 1
keyup 49 1
key 17 1
keyup 17 1
wait 100
expect grimacs.line.0 is ;;; applied again (grimacs_29_init_reload)
key 46 1
keyup 46 1
key 18 1
keyup 18 1
wait 200
expect grimacs.echo is Loaded /grimacs/init.el
expect grimacs.init.files is init.el
expect grimacs.init.binds is 1
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 36 0
keyup 36 0
wait 200
expect grimacs.echo is C-c j is undefined
# M->, C-x C-e: the setq before the caret
key 52 6
keyup 52 6
key 45 1
keyup 45 1
key 18 1
keyup 18 1
wait 200
expect grimacs.echo is => 0.5
# M-: which-key-idle-delay
key 39 6
keyup 39 6
wait 200
expect grimacs.mini has Eval:
key 17 0
keyup 17 0
key 35 0
keyup 35 0
key 23 0
keyup 23 0
key 46 0
keyup 46 0
key 35 0
keyup 35 0
key 12 0
keyup 12 0
key 37 0
keyup 37 0
key 18 0
keyup 18 0
key 21 0
keyup 21 0
key 12 0
keyup 12 0
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
key 12 0
keyup 12 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 21 0
keyup 21 0
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is => 0.5
# the line yanked back at the top, written; Grimacs left and opened again
key 51 6
keyup 51 6
key 21 1
keyup 21 1
wait 100
expect grimacs.line.0 is (load "keys")
wait 2600
expect grimacs.dirty is 0
tap grimacs back
wait 300
expect screen is library
action grimacs
wait 300
expect screen is grimacs
expect grimacs.init.files is init.el keys.el
expect grimacs.init.binds is 2
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 36 0
keyup 36 0
wait 200
expect grimacs.echo is C-c j runs the command org-roam-dailies-goto-today (keys.el:2)
