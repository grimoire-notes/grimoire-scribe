# settings: status_mode=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# New notebook's Custom music by the keys (issue #526): the ring starts on Use layout; the arrows
# reach the part buttons (Up from Cancel: Systems per page, then the parts), Enter adds one; Esc is its Cancel,
# back to New notebook with the layout as it was.
wait 300
tap library add
tap library add.new-notebook
wait 50
tap library paper.custom
wait 100
expect library.sheet is music
expect library.music is 3: treble bass tab6
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus.id is 8:0
shot 01-music
key 105 0
keyup 105 0
wait 100
expect focus.id is 7:0
key 103 0
keyup 103 0
wait 100
expect focus.id is 5:0
key 103 0
keyup 103 0
wait 100
expect focus.id is 4:10
key 103 0
keyup 103 0
wait 100
expect focus.id is 4:7
key 28 0
keyup 28 0
wait 200
expect library.music is 3: treble bass tab6 tab4
shot 02-added
key 1 0
keyup 1 0
wait 200
expect library.sheet is new
expect library.music is
