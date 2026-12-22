# settings: status_mode=1
# settings: shortcuts_enabled=1
# settings: grimacs_keyboard=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# keynav_grimacs_controller at 1404 x 1872 (issue #526): the start screen's items, which-key's sheet from the C-x
# chip, dread from its `d` row with Start as the keyboard's Done, the ring on the entry at point.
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
expect focus.id is 11:0
shot 01-dashboard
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
key 304 0 1
keyup 304 0 1
wait 300
expect grimacs.whichkey is C-x
expect focus.surface is grimacs.which-key
expect focus.id is 9:0
shot 02-which-key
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
expect grimacs.mini is Dread (directory): 
expect focus.surface is grimacs.minibuffer
shot 03-dread-prompt
key 315 0 1
keyup 315 0 1
wait 300
expect grimacs.mode is dread
expect focus.id is 18227:1
shot 04-dread
