# settings: status_mode=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# settings: shortcuts_enabled=1
# generate: tests/keys_fixture.py --books 13
# rust-only
# keynav_4_controller on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# A controller with the keys (issue #526), the starter map's shortcuts on: the d-pad and the left stick move the
# ring (the first press shows it), A opens what it is on, B goes back, L1 and R1 turn the grid's screens, Mode goes
# home from a notebook. A Switch-layout controller's A and B are its own labels' (305 and 304).
wait 200
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
tap library folder.Shelf
wait 300
key 545 0 1
keyup 545 0 1
wait 100
expect focus.shown is 1
expect focus on library card.1
key 547 0 1
keyup 547 0 1
wait 100
expect focus on library card.2
# the stick: down past half its travel, a press of the d-pad's Down; back to the middle, its release
axis 1 60000
wait 100
expect focus on library card.6
axis 1 32768
wait 100
axis 0 2000
wait 100
expect focus on library card.5
axis 0 32768
wait 100
shot 01-stick
# R1 and L1: the grid's screens, the ring at the new screen's top (or foot) in its column
key 311 0 1
keyup 311 0 1
wait 200
expect library.page is 2
expect focus on library card.9
key 310 0 1
keyup 310 0 1
wait 200
expect library.page is 1
expect focus on library card.5
# A opens the notebook; Start gives the arrows the toolbar and B gives them back, in the notebook
key 304 0 1
keyup 304 0 1
wait 300
expect screen is editor
expect focus.kind is page
key 315 0 1
keyup 315 0 1
wait 200
expect focus.toolbar is 1
expect focus.shown is 1
shot 02-toolbar
key 305 0 1
keyup 305 0 1
wait 200
expect focus.toolbar is 0
expect screen is editor
# (out of the notebook with the keyboard's Esc)
hid keys
key 1 0
keyup 1 0
wait 700
expect screen is library
hid keys Xbox Wireless Controller
# Mode: home, the Library's top level; B there: Exit Grimoire?, and B again its No
key 316 0 1
keyup 316 0 1
wait 300
expect library.folder is
key 305 0 1
keyup 305 0 1
wait 200
expect library.sheet is exit
key 305 0 1
keyup 305 0 1
wait 200
expect library.sheet is none
expect running is 1
expect focus on library folder.Shelf
# A Switch-layout controller: A is 305, B 304
hid attach pad Pro Controller
wait 50
hid keys Pro Controller
key 305 0 1
keyup 305 0 1
wait 300
expect library.folder is Shelf
key 304 0 1
keyup 304 0 1
wait 300
expect library.folder is
shot 03-switch
