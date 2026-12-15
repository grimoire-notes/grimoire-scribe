# rust-only
# settings: status_mode=1
# settings: mirror_pdf=0
# settings: current_tool=0
# settings: draw_tool=0
# copy: tests/fixtures/gestures/format2 .
# gestures.ini's format 2 (issue #534): a V for Undo with its slip distance, a Z for Redo in format
# 1, and a format 2 line whose SLIP is out of range (refused). Both shapes fire their actions.
clock 1700000000
wait 200
expect gestures.shape_count is 2
expect gestures.shape.undo is 3
expect gestures.shape.redo is 3
expect gestures.refused is 1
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
shape V 930 1150 45 600
expect fshape.fired is 1
expect fshape.last has fired undo
expect editor.strokes is 0
shape Z 930 1150 45 600
expect fshape.fired is 1
expect fshape.last has fired redo
expect editor.strokes is 1
quit
