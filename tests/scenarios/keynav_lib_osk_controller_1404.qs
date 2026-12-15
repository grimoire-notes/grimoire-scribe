# settings: status_mode=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_osk_controller on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The on-screen keyboard by a controller (issue #526): the first d-pad press shows the ring on its first
# key, the d-pad walks the keys and A types the one under the ring; X is Backspace, Y a space, Start is
# Done and B is Cancel.
wait 200
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
tap library add
tap library add.new-folder
wait 100
expect library.sheet is keyboard
expect library.text is
key 547 0 1
keyup 547 0 1
wait 100
expect focus.surface is keyboard
expect focus.id is 19266:49
shot 01-keyboard
key 545 0 1
keyup 545 0 1
key 547 0 1
keyup 547 0 1
wait 100
key 304 0 1
keyup 304 0 1
wait 100
expect library.text is w
key 547 0 1
keyup 547 0 1
wait 100
key 304 0 1
keyup 304 0 1
wait 100
expect library.text is we
key 308 0 1
keyup 308 0 1
wait 100
expect library.text is we 
key 307 0 1
keyup 307 0 1
key 307 0 1
keyup 307 0 1
wait 100
expect library.text is w
key 304 0 1
keyup 304 0 1
wait 100
expect library.text is we
shot 02-typed
key 315 0 1
keyup 315 0 1
wait 300
expect library.sheet is none
expect library.card.1.name is we
# B is Cancel: a name typed and dropped, no folder made (the ring is back on the key it was on, E)
tap library add
tap library add.new-folder
wait 100
expect library.sheet is keyboard
key 547 0 1
keyup 547 0 1
wait 100
key 304 0 1
keyup 304 0 1
wait 100
expect library.text is e
key 305 0 1
keyup 305 0 1
wait 300
expect library.sheet is none
expect library.items is 1
