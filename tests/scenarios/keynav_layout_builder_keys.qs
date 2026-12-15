# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1860x2480
# rust-only
# The Custom layout sheet over a notebook's page by a keyboard (issue #526). With the ring hidden the arrows are the
# preview's own (#527: the nearest region selected); Tab shows the ring on the region selected, and while it shows the
# plain arrows walk it, over the regions (each selected as the ring goes onto it) and on to the controls, never past
# the sheet. Shift+arrows still move a divider, Esc still asks Discard this layout? (the ring on Keep editing), and
# Enter presses what the ring is on.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 500
expect screen is editor
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.modal is layout
pentap panel layout.start
wait 200
pentap panel layout.preset.cornell-plus
wait 200
expect editor.layout_sel is 1
# (the ring hidden: Right is the preview's, Topic to the date)
key 106 0
keyup 106 0
wait 200
expect focus.shown is 0
expect editor.layout_sel is 2
key 15 0
keyup 15 0
wait 200
expect focus.surface is editor.layout
expect focus.shown is 1
expect focus.id is 19538:4
shot 01-tab
key 108 0
keyup 108 0
wait 200
expect focus.id is 19538:7
expect editor.layout_sel is 4
key 105 0
keyup 105 0
wait 200
expect focus.id is 19538:6
expect editor.layout_sel is 3
key 105 0
keyup 105 0
wait 200
expect focus.id is 19538:6
expect editor.modal is layout
expect editor.page is 1
# Shift+Right: the Cues column's right edge a step on (one undo step), the ring where it was
expect editor.layout_undo is 1
key 106 2
keyup 106 2
wait 200
expect editor.layout_undo is 2
expect focus.id is 19538:6
key 1 0
keyup 1 0
wait 600
expect editor.layout_asking is discard
expect focus on panel layout.ask.no
shot 02-esc
key 28 0
keyup 28 0
wait 300
expect editor.layout_asking is 0
expect editor.modal is layout
expect focus.id is 19538:6
