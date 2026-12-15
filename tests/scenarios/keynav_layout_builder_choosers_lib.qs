# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# New notebook's Custom layout sheet in the Library (issue #526), as keynav_layout_builder_choosers has it over a
# page: with Start from... up and the ring hidden, the arrows bring the ring onto its presets; Esc closes it, the ring
# staying up on the sheet.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library paper.layout
wait 300
expect library.sheet is layout
tap library layout.start
wait 300
expect library.layout_sub is start
expect focus.shown is 0
key 108 0
keyup 108 0
wait 200
expect focus.shown is 1
expect focus.surface is library.layout
expect focus.unreachable is none
shot 01-start
key 106 0
keyup 106 0
wait 200
expect focus.shown is 1
expect focus.surface is library.layout
key 1 0
keyup 1 0
wait 300
expect library.sheet is layout
expect library.layout_sub is
expect focus.shown is 1
expect focus.surface is library.layout
