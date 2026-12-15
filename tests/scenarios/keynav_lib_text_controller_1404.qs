# settings: status_mode=1
# settings: files_card=1
# storage: 1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_text_controller on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# A text note by a controller (issue #526): the ring walks its header (Back and the keyboard button,
# where it starts); A on the keyboard button brings up the on-screen keyboard as the note's line composer,
# the d-pad and A type there, X is Backspace, Start is Done (the line goes into the note and the keyboard
# stays up), B closes the keyboard and then is the note's Back (saved, back to Files).
wait 300
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
tap library files-card
wait 300
tap library files.newtext
wait 300
expect screen is text
expect textnote.text is
key 545 0 1
keyup 545 0 1
wait 100
expect focus.surface is text
expect focus.id is 2:0
expect focus.count is 2
shot 01-note
key 304 0 1
keyup 304 0 1
wait 300
expect focus.surface is keyboard
expect focus.id is 19266:49
key 545 0 1
keyup 545 0 1
wait 100
expect focus.id is 19266:113
key 304 0 1
keyup 304 0 1
key 547 0 1
keyup 547 0 1
key 304 0 1
keyup 304 0 1
key 304 0 1
keyup 304 0 1
key 307 0 1
keyup 307 0 1
wait 100
expect textnote.text is
shot 02-keyboard
key 315 0 1
keyup 315 0 1
wait 300
expect textnote.text is qw\n
expect focus.surface is keyboard
expect focus.id is 19266:119
key 305 0 1
keyup 305 0 1
wait 300
expect focus.surface is text
expect focus.id is 2:0
expect textnote.text is qw\n
key 305 0 1
keyup 305 0 1
wait 400
expect screen is library
expect textnote.open is 0
