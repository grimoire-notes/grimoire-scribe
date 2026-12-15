# settings: status_mode=1
# rust-only
# Keys read with the shortcuts off (issue #526): this build is not the Kindle's, so a keyboard and a controller are
# read with Settings > Shortcuts off, and move the ring all the same (app.rs keys_read_rule; on the Kindle the
# shortcuts' switch still turns the reading on and off, a unit test). No shortcut acts: Ctrl+N opens nothing.
wait 200
expect settings.shortcuts_enabled is 0
key 49 1
keyup 49 1
wait 100
expect library.sheet is none
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
key 106 0
keyup 106 0
wait 100
expect focus.shown is 1
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
key 544 0 1
keyup 544 0 1
wait 100
expect focus.shown is 1
expect focus on library settings
# B: back, at the Library's top Exit Grimoire?; A there answers it (No, after a move)
key 305 0 1
keyup 305 0 1
wait 200
expect library.sheet is exit
key 545 0 1
keyup 545 0 1
wait 100
expect library.exit is no
key 304 0 1
keyup 304 0 1
wait 200
expect library.sheet is none
expect running is 1
# On a page, with no shortcut for Tab, Tab is the fixed way into the toolbar: held past the keys' repeat (400 ms) it
# gives the toolbar the focus once and keeps it there; Tab again gives the page back; Esc goes back to the Library.
tap library add
wait 100
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
key 15 0
wait 900
expect focus.toolbar is 1
keyup 15 0
wait 100
expect focus.toolbar is 1
key 15 0
keyup 15 0
wait 100
expect focus.toolbar is 0
key 1 0
keyup 1 0
wait 700
expect screen is library
