# settings: status_mode=1
# settings: grimacs_keyboard=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492) with no keyboard: every binding through the chips and which-key. The C-x chip's sheet, its C-f row:
# find-file on the on-screen keyboard, its rows tapped; the header's keyboard composes a line (Done puts it in with
# a line break); the header's Search (node-find) and Link (*org-roam*, again back); the M-x and C-g chips; a tap
# outside which-key's sheet closes it.
wait 300
tap library apps
wait 200
tap library app.grimacs
wait 300
expect screen is grimacs
expect grimacs.from is apps
tap grimacs chip.C-x
wait 200
expect grimacs.whichkey is C-x
expect grimacs.whichkey.row.25 is C-f → find-file
tap grimacs wk.25
wait 300
expect grimacs.whichkey is
expect grimacs.mini has Find file
expect grimacs.mini.touch is 1
expect grimacs.mini.row.1 is b1.md
tap grimacs mini.row.4
wait 300
expect grimacs.mini is
expect grimacs.buffer is b4.md
# the composer: a line, then Done
tap grimacs keys
wait 300
expect grimacs.keyboard is 1
key 35 2
keyup 35 2
key 23 0
keyup 23 0
key 28 0
keyup 28 0
wait 200
expect grimacs.text is Hi\nbuffer 4\n
expect grimacs.keyboard is 1
key 1 0
keyup 1 0
wait 200
expect grimacs.keyboard is 0
# Search: node-find on the on-screen keyboard, a row tapped
tap grimacs find
wait 300
expect grimacs.mini has Node:
expect grimacs.mini.touch is 1
expect grimacs.mini.count is 1/2
tap grimacs mini.row.1
wait 300
expect grimacs.mini is
expect grimacs.buffer has .org
# Link: *org-roam* for the node, again back
tap grimacs links
wait 300
expect grimacs.buffer is *org-roam*
expect grimacs.modeline has (Org-Roam)
tap grimacs links
wait 300
expect grimacs.buffer has .org
# the M-x chip, then the C-g chip
tap grimacs chip.M-x
wait 200
expect grimacs.mini has M-x
expect grimacs.mini.count is 1/169
tap grimacs chip.C-g
wait 200
expect grimacs.mini is
expect grimacs.echo is Quit
# which-key's sheet closed by a tap outside it
tap grimacs chip.C-c
wait 200
expect grimacs.whichkey is C-c
tap 930 600
wait 200
expect grimacs.whichkey is
tap grimacs back
wait 300
expect screen is library
expect library.ui_has.app.grimacs is 1
