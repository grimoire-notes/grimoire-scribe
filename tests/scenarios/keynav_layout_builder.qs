# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# The Custom layout sheet by a controller (issue #526), from New notebook's Custom layout tile on a 1860 x 2480
# screen. From Cornell+, the first d-pad press puts the ring on the selected region of the preview; the ring on a
# region selects it (the inspector follows), so the d-pad walks the regions as the preview's own arrows do and goes on
# to the inspector and the verbs at its edge. The sheet's edges are walls: Left at the preview's left stays on the
# sheet. A presses what the ring is on (Split into columns); B asks Discard this layout? with the ring on Keep editing,
# which A answers 450 ms or more after the question showed (a question lets go a contact that came sooner). Start
# from... covers the middle band with its presets, B closes it with the ring back on Start from..., and Use layout
# chooses the layout for New notebook.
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
# the first press: the ring on the selected region (Topic), selected
key 547 0 1
keyup 547 0 1
wait 200
expect focus.surface is library.layout
expect focus.shown is 1
expect focus.id is 19538:3
expect library.layout_sel is 1
expect library.layout_crumb is Page > Columns > Heading
shot 01-ring
key 547 0 1
keyup 547 0 1
wait 200
expect focus.id is 19538:4
expect library.layout_sel is 2
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 19538:7
expect library.layout_sel is 4
expect library.layout_crumb is Page > Columns > Paper
key 546 0 1
keyup 546 0 1
wait 200
expect focus.id is 19538:6
expect library.layout_sel is 3
# (the preview's left edge: the ring stays, the sheet with it)
key 546 0 1
keyup 546 0 1
wait 200
expect focus.id is 19538:6
expect library.sheet is layout
expect library.layout_sel is 3
shot 02-wall
key 545 0 1
keyup 545 0 1
wait 200
expect focus.id is 19538:8
expect library.layout_sel is 5
key 545 0 1
keyup 545 0 1
wait 200
expect focus on library layout.split.across
expect library.layout_sel is 5
shot 03-verbs
key 304 0 1
keyup 304 0 1
wait 300
expect library.layout is down[across[heading | heading] 14mm | across[paper:5 *1 | paper:5 *3] *4 | across[paper:5 *1 | paper:5 *1] *1]
expect focus on library layout.split.across
# B: Discard this layout?, the ring on Keep editing
key 305 0 1
keyup 305 0 1
wait 600
expect library.layout_asking is discard
expect focus on library layout.ask.no
shot 04-discard
key 304 0 1
keyup 304 0 1
wait 300
expect library.layout_asking is 0
expect library.sheet is layout
expect focus on library layout.split.across
key 545 0 1
keyup 545 0 1
wait 200
expect focus on library layout.undo
key 545 0 1
keyup 545 0 1
wait 200
expect focus on library layout.planner
key 546 0 1
keyup 546 0 1
wait 200
expect focus on library layout.start
# Start from...: its presets over the band, B closes them
key 304 0 1
keyup 304 0 1
wait 300
expect library.layout_sub is start
expect focus.surface is library.layout
expect focus.shown is 1
shot 05-start-from
key 305 0 1
keyup 305 0 1
wait 300
expect library.layout_sub is 
expect focus on library layout.start
key 547 0 1
keyup 547 0 1
wait 100
key 547 0 1
keyup 547 0 1
wait 100
key 547 0 1
keyup 547 0 1
wait 100
key 547 0 1
keyup 547 0 1
wait 200
expect focus on library layout.done
key 547 0 1
keyup 547 0 1
wait 200
expect focus on library layout.done
shot 06-use-layout
key 304 0 1
keyup 304 0 1
wait 300
expect library.sheet is new
expect library.paper is layout
