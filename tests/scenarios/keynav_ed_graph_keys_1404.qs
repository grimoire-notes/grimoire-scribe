# rust-only
# generate: tests/map_fixture.py 40
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1404x1872
# The notebook's Graph on a keyboard with the shortcuts on (issue #526; the fixture's shortcuts.ini binds none of
# the Graph's actions, so its arrows pan it as z_map_keys has them): while the ring is hidden the plain arrows pan
# the view, as before. Tab brings the ring onto the open page's dot; the arrows then walk the dots, tabs and View;
# Enter selects the dot the ring is on and Enter again opens its page. A tap hides the ring and the arrows pan again.
# The List tab's rows take the ring too.
wait 300
tap library card.1
expect editor.page is 3
tap panel pages
tap panel pages.graph
expect editor.map is graph
expect focus.kind is menu
expect focus.surface is editor.graph
# (the ring hidden: Left pans, nothing else moves)
key 105 0
keyup 105 0
wait 150
expect editor.map is graph
expect editor.map.touched is 1
expect focus.shown is 0
expect editor.page is 3
# Tab: the ring on the open page's dot
key 15 0
keyup 15 0
wait 200
expect focus.shown is 1
expect focus.surface is editor.graph
expect focus on panel map.current
expect focus.unreachable is none
shot 01-tab
key 106 0
keyup 106 0
wait 200
expect focus.shown is 1
expect focus.surface is editor.graph
expect editor.map.touched is 1
# Enter on the open page's dot selects it; Enter again opens its page
key 105 0
keyup 105 0
wait 200
expect focus on panel map.current
key 28 0
keyup 28 0
wait 300
expect editor.map is graph
expect editor.map.selection is 1
expect focus on panel map.current
shot 02-selected
# a finger's tap hides the ring: the arrows pan again
tap panel map.view
wait 300
expect focus.shown is 0
expect editor.map.touched is 0
key 108 0
keyup 108 0
wait 150
expect focus.shown is 0
expect editor.map.touched is 1
# the List tab by the ring: its rows
key 15 0
keyup 15 0
wait 200
expect focus.shown is 1
tap panel map.list
wait 300
expect focus.shown is 0
key 15 0
keyup 15 0
wait 200
expect focus.shown is 1
expect focus.surface is editor.graph
expect focus.unreachable is none
shot 03-list
key 1 0
keyup 1 0
wait 300
expect editor.map is 0
