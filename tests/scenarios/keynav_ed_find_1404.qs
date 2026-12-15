# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_find on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Find (Go to page) with the keys (issue #526): a keyboard types into it (its keys are the keyboard's own); a
# controller walks the pages it found, A goes to the one the ring is on, B closes it.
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
pentap panel next
wait 200
expect editor.pages is 5
key 33 1
keyup 33 1
wait 300
expect editor.find is go
expect focus.kind is text
key 4 0
keyup 4 0
wait 300
expect editor.find.1 not
key 545 0 1
keyup 545 0 1
wait 200
expect focus.kind is menu
expect focus.surface is editor.find
expect focus.shown is 1
expect focus.unreachable is none
shot 01-found
key 304 0 1
keyup 304 0 1
wait 400
expect editor.page is 3
expect editor.find is 0
# B closes it
key 33 1
keyup 33 1
wait 300
expect editor.find is go
key 305 0 1
keyup 305 0 1
wait 300
expect editor.find is 0
expect editor.page is 3
