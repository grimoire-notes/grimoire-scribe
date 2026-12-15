# rust-only
# settings: status_mode=1
# settings: mirror_pdf=0
# settings: current_tool=0
# settings: draw_tool=0
# One-turn shapes record since issue #534, kept strict: a V for Undo and a check mark for Redo. In
# a notebook the V (upright, and turned 12 degrees) undoes and the check redoes; a swipe with a
# short hook at its end and an L fire nothing, and no finger stroke leaves ink.
clock 1700000000
wait 200
tap library settings
wait 100
tap library settings.cat.4
wait 100
tap library gestures
wait 100
tap library gestures.group.editing
wait 100
tap library gestures.row.1
wait 100
expect library.gestures.learning is undo
shape V 930 1150 45 600
expect library.record is shape 1
shape V 930 1150 45 600 0 2
shape V 930 1150 45 600 0 3
expect library.record is ready
expect library.record.line is Kept strict: a slip looks like it. Draw it much like this.
shot 01-v-kept-strict
tap library record.use
wait 100
expect library.record is 0
expect gestures.shape.undo is 3
tap library gestures.row.2
wait 100
expect library.gestures.learning is redo
shape check 930 1150 45 600
shape check 930 1150 45 600 0 2
shape check 930 1150 45 600 0 3
expect library.record is ready
expect library.record.line is Kept strict: a slip looks like it. Draw it much like this.
tap library record.use
wait 100
expect library.record is 0
expect gestures.shape.redo is 3
expect gestures.shape_count is 2
tap library done
wait 100
tap library settings.back
wait 100
tap library done
wait 100
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
# (the simulator's finger clock ran ahead of its main clock by the six shapes drawn on the card;
# let the main clock catch up before the pen, whose last contact the finger frames are timed against)
wait 5000
pen line 350 650 1250 680 12 0.6 0.6
pen leave
wait 1100
expect editor.strokes is 1
shape V 930 1150 45 600
expect fshape.fired is 1
expect fshape.last has fired undo
expect editor.strokes is 0
shape check 930 1150 45 600
expect fshape.fired is 1
expect fshape.last has fired redo
expect editor.strokes is 1
shape V 930 1150 45 600 12
expect fshape.fired is 1
expect fshape.last has fired undo
expect editor.strokes is 0
# a swipe down with a short hook at its end, and an L: not a V's turn, nor a check's
fpath 930 700 930 1500 970 1470 600
expect fshape.fired is 0
expect editor.strokes is 0
fpath 700 800 700 1500 1300 1500 600
expect fshape.fired is 0
expect editor.strokes is 0
quit
