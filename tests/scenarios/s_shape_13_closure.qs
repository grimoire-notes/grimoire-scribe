# rust-only
# settings: status_mode=1
# settings: mirror_pdf=0
# settings: current_tool=0
# settings: draw_tool=0
# A circle for Undo and a C for Redo (issue #534): a closed shape and an open one are never
# compared, so the C is not too close to the circle. Each fires its own, and a nearly closed C
# never fires the C.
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
shape circle 930 1150 45 600
shape circle 930 1150 45 600 0 2
shape circle 930 1150 45 600 0 3
expect library.record is ready
expect library.record.line is
tap library record.use
wait 100
expect library.record is 0
tap library gestures.row.2
wait 100
expect library.gestures.learning is redo
shape C 930 1150 45 600
shape C 930 1150 45 600 0 2
shape C 930 1150 45 600 0 3
expect library.record is ready
expect library.record.line not Too close to the shape for Undo.
tap library record.use
wait 100
expect library.record is 0
expect gestures.shape.undo is 3
expect gestures.shape.redo is 3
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
shape circle 930 1150 45 600
expect fshape.fired is 1
expect fshape.last has fired undo
expect editor.strokes is 0
shape C 930 1150 45 600
expect fshape.fired is 1
expect fshape.last has fired redo
expect editor.strokes is 1
# A C drawn nearly closed (its ends 20 degrees apart, under a seventh of its diagonal) is a closed
# draw: compared with the circle alone (26 from it), never the C. It undoes.
fpath 1176 1107 1147 1025 1091 958 1016 915 930 900 844 915 769 958 713 1025 684 1107 684 1193 713 1275 769 1342 844 1385 930 1400 1016 1385 1091 1342 1147 1275 1176 1193 700
expect fshape.fired is 1
expect fshape.last is fired undo 26 70 131 70
expect editor.strokes is 0
quit
