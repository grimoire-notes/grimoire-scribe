# env: GRIMOIRE_SIM_SIZE=1404x1872
# settings: status_mode=1
# settings: grimacs_keyboard=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# copy: tests/fixtures/grimacs/init-leader grimacs
# Grimacs (#492) evil mode with no keyboard at 1404x1872: M-x evil-mode from the M-x chip; with the init file's
# (evil-set-leader 'normal (kbd "SPC")) upright the SPC chip takes C-x's place; the SPC chip's which-key sheet tapped
# down to find-file (SPC f f); the state chip goes into insert state (no leader chip there: it was set for normal
# state) and back; the C-g chip quits and insert state stays, as Evil's keyboard-quit (#607); sideways the six chips
# fit and C-x is back.
wait 300
tap library apps
wait 200
tap library app.grimacs
wait 300
expect screen is grimacs
tap grimacs chip.M-x
wait 200
expect grimacs.mini.touch is 1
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
wait 200
expect grimacs.mini.row.1 is evil-mode
tap grimacs mini.row.1
wait 300
expect grimacs.echo is Evil mode enabled
expect grimacs.evil is normal
expect grimacs.chips is C-c M-x C-g SPC <N>
tap grimacs chip.SPC
wait 200
expect grimacs.whichkey is SPC
expect grimacs.whichkey.row.6 is f → +file
expect grimacs.whichkey.row.10 is t → +toggle
tap grimacs wk.6
wait 200
expect grimacs.whichkey is SPC f
expect grimacs.whichkey.row.1 is f → find-file
tap grimacs wk.1
wait 300
expect grimacs.whichkey is
expect grimacs.mini has Find file
expect grimacs.mini.touch is 1
expect grimacs.mini.row.1 is b1.md
tap grimacs mini.row.1
wait 300
expect grimacs.buffer is b1.md
expect grimacs.modeline has <N> b1.md
# the state chip: insert state, again normal
tap grimacs chip.state
wait 200
expect grimacs.evil is insert
expect grimacs.chips is C-c M-x C-g <I>
expect grimacs.modeline has <I> b1.md
tap grimacs chip.state
wait 200
expect grimacs.evil is normal
# C-g quits; insert state stays (Evil's keyboard-quit); the state chip leaves it
tap grimacs chip.state
wait 200
expect grimacs.evil is insert
tap grimacs chip.C-g
wait 200
expect grimacs.evil is insert
expect grimacs.echo is Quit
tap grimacs chip.state
wait 200
expect grimacs.evil is normal
# sideways: six chips fit, C-x among them
rotate 1
wait 400
expect grimacs.chips is C-x C-c M-x C-g SPC <N>
tap grimacs chip.C-x
wait 200
expect grimacs.whichkey is C-x
tap grimacs chip.C-g
wait 200
expect grimacs.whichkey is
rotate 0
wait 400
expect grimacs.chips is C-c M-x C-g SPC <N>
