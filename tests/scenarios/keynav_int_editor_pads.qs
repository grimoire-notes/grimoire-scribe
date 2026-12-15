# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# A controller over the notebook's keyboards and pickers (issue #526, the K1 and K2 merge): Find's keyboard is
# walked by the d-pad and A types the key under the ring; Link to...'s notebook picker is a menu of its own.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
pentap panel next
pentap panel next
pentap panel next
wait 200
expect editor.pages is 4
hid attach pad Xbox Wireless Controller
wait 50
key 33 1
keyup 33 1
wait 300
expect editor.find is go
hid keys Xbox Wireless Controller
key 547 0 1
keyup 547 0 1
wait 200
expect focus.kind is menu
expect focus.surface is keyboard
expect focus.shown is 1
expect focus.unreachable is none
expect focus.id is 19266:49
shot 01-find-keyboard
key 547 0 1
keyup 547 0 1
wait 100
key 547 0 1
keyup 547 0 1
wait 100
expect focus.id is 19266:51
key 304 0 1
keyup 304 0 1
wait 300
expect editor.find.1 is Go to page 3
# with a page found the d-pad walks what Find found; A goes there
expect focus.surface is editor.find
key 545 0 1
keyup 545 0 1
wait 200
expect focus.shown is 1
key 304 0 1
keyup 304 0 1
wait 400
expect editor.page is 3
expect editor.find is 0
# Link to...'s notebook picker: a menu of its own, A opens the notebook under the ring, then picks its page
hid keys
tap panel links
wait 100
expect editor.strip is new
pen line 300 600 900 800 30 0.6 0.6
wait 300
expect editor.linkto is pick
tap panel linkto.elsewhere
wait 300
expect editor.destination is 1
hid keys Xbox Wireless Controller
key 545 0 1
keyup 545 0 1
wait 200
expect focus.kind is menu
expect focus.surface is elsewhere
expect focus.shown is 1
expect focus.unreachable is none
shot 02-notebooks
key 304 0 1
keyup 304 0 1
wait 400
expect focus.surface is elsewhere
key 545 0 1
keyup 545 0 1
wait 200
expect focus.shown is 1
expect focus.unreachable is none
shot 03-pages
# B closes the picker, as Esc does, back to Link to...; B again closes that, no link made
key 305 0 1
keyup 305 0 1
wait 300
expect editor.destination is 0
expect focus.surface is editor.linkto
key 305 0 1
keyup 305 0 1
wait 300
expect editor.linkto is 0
expect editor.link.1 is
