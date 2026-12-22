# settings: status_mode=1
# settings: shortcuts_enabled=1
# settings: grimacs_keyboard=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs by a controller (issue #526), on a 1860 x 2480 screen; a keyboard's keys stay Grimacs's own. The d-pad walks
# the start screen's items, its feather and the echo row's chips; A on the C-x chip shows which-key's sheet, its rows
# the ring's (the chips it covers are not); B closes the sheet and Grimacs stays. A on `d → dread` asks for the folder
# with the on-screen keyboard (the ring on the minibuffer's row), Start is its Done; in dread the ring starts on the
# entry at point and point follows the ring; A opens the entry. B with the minibuffer up closes it, and once nothing
# is up B leaves Grimacs, as Esc does.
wait 300
action grimacs
wait 300
expect screen is grimacs
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
key 545 0 1
keyup 545 0 1
wait 200
expect focus.surface is grimacs
expect focus.kind is menu
expect focus.id is 11:0
expect grimacs.chips is C-x C-c M-x C-g
shot 01-dashboard
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 11:2
# (the fourth item, Open private configuration, #548)
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 11:3
# (the fifth item, Guide and quickstart, #592)
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 11:4
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 12:0
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 8:3
key 546 0 1
keyup 546 0 1
wait 100
key 546 0 1
keyup 546 0 1
wait 100
key 546 0 1
keyup 546 0 1
wait 200
expect focus.id is 8:0
# which-key's sheet: its rows (27), not the chips under it
key 304 0 1
keyup 304 0 1
wait 300
expect grimacs.whichkey is C-x
expect focus.surface is grimacs.which-key
expect focus.count is 27
expect focus.id is 9:0
shot 02-which-key
key 305 0 1
keyup 305 0 1
wait 300
expect grimacs.whichkey is 
expect screen is grimacs
expect focus.id is 8:0
key 304 0 1
keyup 304 0 1
wait 300
expect grimacs.whichkey is C-x
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 200
expect grimacs.whichkey.row.8 is d → dread
expect focus.id is 9:7
key 304 0 1
keyup 304 0 1
wait 300
expect grimacs.whichkey is 
expect grimacs.mini is Dread (directory): 
expect grimacs.mini.input is /notes/
expect focus.surface is grimacs.minibuffer
expect focus.id is 10:0
shot 03-dread-prompt
# Start: the keyboard's Done
key 315 0 1
keyup 315 0 1
wait 300
expect grimacs.mini is 
expect grimacs.mode is dread
expect grimacs.dread.sel is b1.md
expect focus.surface is grimacs
expect focus.id is 18227:1
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 18227:2
expect grimacs.dread.sel is b2.md
shot 04-dread
key 304 0 1
keyup 304 0 1
wait 300
expect grimacs.buffer is b2.md
expect grimacs.mode is Markdown
expect focus.surface is grimacs
# the M-x chip: the minibuffer with the on-screen keyboard; B closes it, Grimacs stays; B again leaves Grimacs
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 8:3
key 546 0 1
keyup 546 0 1
wait 200
expect focus.id is 8:2
key 304 0 1
keyup 304 0 1
wait 300
expect grimacs.mini is M-x 
expect focus.surface is grimacs.minibuffer
shot 05-m-x
key 305 0 1
keyup 305 0 1
wait 300
expect grimacs.mini is 
expect screen is grimacs
expect grimacs.buffer is b2.md
key 305 0 1
keyup 305 0 1
wait 500
expect screen is library
