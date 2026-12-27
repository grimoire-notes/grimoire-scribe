# rust-only
# settings: status_mode=1
# settings: mirror_pdf=0
# settings: current_tool=0
# settings: draw_tool=0
# root: s_shape_15_second_try
# No second try after a pen stroke (issue #710): the question mark of s_shape_15_second_try is refused
# past its cap, a line is written, and the next draw (turned by a degree less, so its distance tells it
# from the first) is refused too, though it comes sooner than the second try there and is near enough to
# be one. Whoever writes on has given up the undo. The draw right after that one fires.
clock 1700000000
wait 200
expect gestures.shape.undo is 3
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
pen line 350 650 1250 680 12 0.6 0.6
pen leave
wait 1100
expect editor.strokes is 1
shape question 930 1150 45 600 33
expect fshape.last is reject Slip 64 70 131 56
expect editor.strokes is 1
# (the main clock catches up with the finger clock before the pen: docs/SIM.md)
wait 800
pen line 350 750 1250 780 12 0.6 0.6
pen leave
wait 1100
expect editor.strokes is 2
shape question 930 1150 45 600 32
expect fshape.last is reject Slip 59 70 131 56
expect fshape.fired is 0
expect editor.strokes is 2
wait 500
shape question 930 1150 45 600 32
expect fshape.last is fired undo 59 70 131 56
expect fshape.fired is 1
expect editor.strokes is 1
quit
