# rust-only
# settings: status_mode=1
# settings: mirror_pdf=0
# settings: current_tool=0
# settings: draw_tool=0
# A second try (issue #710): a question mark for Undo, which a slip of the finger comes near, so it
# fires within its cap (56) and not its threshold (70). Drawn turned by 32 degrees it is past the cap
# (59) and refused; the same draw right after it fires, and so does the next one, a repeat. Six
# seconds later it is refused again. s_shape_16_pen_between starts from here.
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
shape question 930 1150 45 600
shape question 930 1150 45 600 0 2
shape question 930 1150 45 600 0 3
expect library.record is ready
expect library.record.line is Kept strict: a slip looks like it. Draw it much like this.
tap library record.use
wait 100
expect library.record is 0
expect gestures.shape.undo is 3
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
# (the simulator's finger clock ran ahead of its main clock by the three shapes drawn on the card;
# let the main clock catch up before the pen, whose last contact the finger frames are timed against)
wait 5000
pen line 350 650 1250 680 12 0.6 0.6
pen line 350 750 1250 780 12 0.6 0.6
pen leave
wait 1100
expect editor.strokes is 2
shape question 930 1150 45 600 32
expect fshape.last is reject Slip 59 70 131 56
expect fshape.fired is 0
expect editor.strokes is 2
# (longer than the pen takes in s_shape_16_pen_between)
wait 2500
shape question 930 1150 45 600 32
expect fshape.last is fired undo 59 70 131 56
expect fshape.fired is 1
expect editor.strokes is 1
wait 1000
shape question 930 1150 45 600 32
expect fshape.last is fired undo 59 70 131 56
expect fshape.fired is 1
expect editor.strokes is 0
wait 6000
shape question 930 1150 45 600 32
expect fshape.last is reject Slip 59 70 131 56
expect fshape.fired is 0
quit
