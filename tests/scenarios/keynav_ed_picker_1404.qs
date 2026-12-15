# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_picker on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The tool picker and the Smart shapes menu with the keys (issue #526): from the toolbar, Enter on the picker's
# button opens it with the ring on the pen in use; the arrows walk its pens, inks and rows; Enter picks a pen (the
# picker closes, the ring back on the toolbar); Esc closes it with nothing picked. The shapes menu's sliders step
# with Left and Right; its Done is the way back.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
key 15 0
keyup 15 0
wait 200
expect focus on panel tool-picker
key 28 0
keyup 28 0
wait 300
expect editor.modal is tools
expect focus.surface is editor.picker
expect focus.kind is menu
expect focus on panel picker.tool:inkpen
expect focus.unreachable is none
shot 01-picker
key 108 0
keyup 108 0
wait 100
key 106 0
keyup 106 0
wait 100
expect focus.surface is editor.picker
expect focus.shown is 1
key 28 0
keyup 28 0
wait 300
expect editor.modal is none
expect focus.surface is editor.toolbar
expect focus.toolbar is 1
# Esc in the picker: closed, the pen as it was, the toolbar's ring where it was
expect focus on panel tool-picker
key 28 0
keyup 28 0
wait 300
expect editor.modal is tools
key 1 0
keyup 1 0
wait 300
expect editor.modal is none
expect focus.toolbar is 1
# The Smart shapes menu: its rows, its two sliders (Left and Right a step each), Done the way back
expect focus on panel tool-picker
key 108 0
keyup 108 0
wait 100
key 108 0
keyup 108 0
wait 100
expect focus on panel shapes
key 28 0
keyup 28 0
wait 300
expect focus.surface is editor.shapes
expect focus.unreachable is none
expect settings.shape_corner is 0
expect focus on panel shapes.on
shot 02-shapes
key 108 0
keyup 108 0
wait 100
key 108 0
keyup 108 0
wait 100
key 108 0
keyup 108 0
wait 100
key 108 0
keyup 108 0
wait 100
expect focus on panel shapes.corner
key 106 0
keyup 106 0
wait 150
key 106 0
keyup 106 0
wait 150
expect settings.shape_corner is 10
expect focus on panel shapes.corner
key 105 0
keyup 105 0
wait 150
expect settings.shape_corner is 5
shot 03-corner
key 1 0
keyup 1 0
wait 300
expect editor.modal is none
expect focus.toolbar is 1
expect focus on panel shapes
