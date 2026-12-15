# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# copy: tests/fixtures/widgetruns .
# A widget's frame on the page by a controller alone (issue #526): the widgets popup from the toolbar places one;
# with the toolbar's focus the d-pad reaches the frame's close and minimize, left of the toolbar's top.
# A on minimize leaves the frame's bar, which A brings back; A on close takes the frame away.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
key 315 0 1
keyup 315 0 1
wait 200
expect focus.toolbar is 1
# the widgets popup: the toolbar's Widgets, A, the first widget, A
expect focus on panel tool-picker
key 545 0 1
keyup 545 0 1
wait 80
key 545 0 1
keyup 545 0 1
wait 80
key 545 0 1
keyup 545 0 1
wait 80
key 545 0 1
keyup 545 0 1
wait 80
key 545 0 1
keyup 545 0 1
wait 80
key 545 0 1
keyup 545 0 1
wait 80
key 545 0 1
keyup 545 0 1
wait 80
expect focus on panel widgets
key 304 0 1
keyup 304 0 1
wait 300
expect focus.surface is editor.widgets
key 304 0 1
keyup 304 0 1
wait 400
expect editor.widgets is 1 test.runs.loop
expect focus.toolbar is 1
expect focus.surface is editor.toolbar
# up the toolbar to its top, then Left: the frame's close beside it; Left again: its minimize
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
key 544 0 1
keyup 544 0 1
wait 80
expect focus.id is 9:0
key 546 0 1
keyup 546 0 1
wait 150
expect focus.id is 92:0
expect focus.unreachable is none
shot 01-close
key 546 0 1
keyup 546 0 1
wait 150
expect focus.id is 93:0
# minimize: the frame's bar, the ring on it; A brings the frame back
key 304 0 1
keyup 304 0 1
wait 400
expect editor.widgets is 1 test.runs.loop
expect focus.id is 94:0
shot 02-minimized
key 304 0 1
keyup 304 0 1
wait 400
expect focus.toolbar is 1
expect focus.surface is editor.toolbar
expect focus.id is 93:0
key 547 0 1
keyup 547 0 1
wait 150
expect focus.id is 92:0
# close: the frame goes, the ring back on the toolbar
key 304 0 1
keyup 304 0 1
wait 400
expect editor.widgets is 0
expect focus.toolbar is 1
expect focus.surface is editor.toolbar
expect focus.shown is 1
shot 03-closed
