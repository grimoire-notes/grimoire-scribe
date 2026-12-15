# rust-only
# generate: tests/map_fixture.py --library 3x3
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_ed_graph on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Both Graphs with a controller (issue #526): a keyboard's arrows still pan it while the ring is hidden (with the
# shortcuts on, keynav_ed_graph_keys); a controller walks it as a menu, its tabs, View, the dots drawn and the selected page's card. A
# selects the dot the ring is on, A again opens its page; B clears the selection, then closes the Graph.
wait 300
key 50 0
wait 100
expect library.map is graph
wait 2500
expect library.map.books is 3
expect focus.kind is menu
expect focus.shown is 0
key 545 0 1
keyup 545 0 1
wait 200
expect focus.kind is menu
expect focus.surface is library.graph
expect focus.shown is 1
expect focus.unreachable is none
expect focus.id is 2:0
shot 01-library-graph
key 546 0 1
keyup 546 0 1
wait 200
key 546 0 1
keyup 546 0 1
wait 200
expect focus.shown is 1
expect focus.id not 2:0
expect focus.surface is library.graph
shot 02-library-moved
key 305 0 1
keyup 305 0 1
wait 300
expect library.map is 0
expect screen is library
# the editor's Graph: from a notebook's page
key 50 0
wait 100
wait 2500
pentap map-node lib000:1
wait 600
pentap map-node lib000:1
wait 300
expect screen is editor
expect editor.page is 1
key 50 0
wait 300
expect editor.map is graph
key 545 0 1
keyup 545 0 1
wait 200
expect focus.surface is editor.graph
expect focus on panel map.current
expect focus.unreachable is none
shot 03-editor-graph
key 304 0 1
keyup 304 0 1
wait 300
expect editor.map.selection is 1
expect editor.map is graph
expect focus on panel map.current
shot 04-selected
key 305 0 1
keyup 305 0 1
wait 300
expect editor.map.selection is 0
expect editor.map is graph
key 305 0 1
keyup 305 0 1
wait 300
expect editor.map is 0
expect screen is editor
