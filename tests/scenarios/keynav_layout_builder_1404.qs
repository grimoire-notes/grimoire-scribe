# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# keynav_layout_builder at 1404 x 1872 (issue #526), the sheet's compact arrangement: the ring on the selected
# region, Down to the Summary region and on under the preview to the Holds row; A opens the Holds panel with the ring
# on what the region holds (Paper), B closes it with the ring back on the Holds row.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library paper.layout
wait 300
expect library.sheet is layout
tap library layout.start
wait 200
tap library layout.preset.cornell-plus
wait 200
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
key 547 0 1
keyup 547 0 1
wait 200
expect focus.surface is library.layout
expect focus.id is 19538:3
expect library.layout_sel is 1
shot 01-ring
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 19538:8
expect library.layout_sel is 5
# (the compact arrangement: the inspector under the preview) Down to the crumbs, the tabs, the Holds row
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 200
expect focus on library layout.holds
expect library.layout_sel is 5
shot 02-holds
key 304 0 1
keyup 304 0 1
wait 300
expect library.layout_sub is holds
expect focus.surface is library.layout
expect focus on library layout.block.paper
shot 03-holds-panel
key 305 0 1
keyup 305 0 1
wait 300
expect library.layout_sub is 
expect focus on library layout.holds
