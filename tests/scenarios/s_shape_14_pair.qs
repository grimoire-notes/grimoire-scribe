# rust-only
# settings: status_mode=1
# settings: mirror_pdf=0
# settings: current_tool=0
# settings: draw_tool=0
# A spiral for Undo and its mirror image for Redo (issue #602). Their clouds are near (the card
# once answered "That is the shape for Undo"), but they turn opposite ways, so the card keeps the
# mirror as the spiral's pair and says so. Each fires drawn its own way, and the spiral drawn
# backward, from the outside in (which turns the mirror's way, its cloud still the spiral's),
# fires neither.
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
shape spiral 930 1150 45 600
shape spiral 930 1150 45 600 0 2
shape spiral 930 1150 45 600 0 3
expect library.record is ready
expect library.record.line is
tap library record.use
wait 100
expect library.record is 0
tap library gestures.row.2
wait 100
expect library.gestures.learning is redo
shape spiral 930 1150 45 600 0 1 mirror
shape spiral 930 1150 45 600 0 2 mirror
shape spiral 930 1150 45 600 0 3 mirror
expect library.record is ready
expect library.record.line is Kept apart from Undo by the way it turns. Draw each the way you drew it here.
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
shape spiral 930 1150 45 600 0 4
expect fshape.fired is 1
expect fshape.last has fired undo
expect editor.strokes is 0
shape spiral 930 1150 45 600 0 4 mirror
expect fshape.fired is 1
expect fshape.last has fired redo
expect editor.strokes is 1
shape spiral 930 1150 45 600 0 4 rev
expect fshape.fired is 0
expect fshape.last is refused OtherWay 51 70 131 70
expect editor.strokes is 1
shape spiral 930 1150 45 600 0 4 mirror-rev
expect fshape.fired is 0
expect fshape.last is refused OtherWay 51 70 131 70
expect editor.strokes is 1
quit
