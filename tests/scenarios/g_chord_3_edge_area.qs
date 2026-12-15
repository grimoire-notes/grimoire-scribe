# rust-only
# Fingers and pen (issue #535): two fingers held still at the left edge (the built-in: Erase an area while held).
# The pen's loop erases what it encloses, in one undo step; the fingers lifted, the pen draws ink again.
# settings: status_mode=1
# settings: mirror_pdf=0
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
pen line 1100 800 1400 800 20 0.6 0.6
pen line 1100 860 1400 860 20 0.6 0.6
pen line 1100 1500 1400 1500 20 0.6 0.6
pen leave
wait 1100
expect editor.strokes is 3
finger 1 down 100 1200
frame 20
finger 2 down 110 1554
frame 500
frame
expect touch.chord is edge
expect editor.chord is hold-area-eraser edge
pen down 1000 700
pen move 1250 680
pen move 1500 700
pen move 1520 830
pen move 1500 950
pen move 1250 970
pen move 1000 950
pen move 980 830
pen up 1000 710
expect editor.strokes is 1
finger 1 up 100 1200
finger 2 up 110 1554
frame
expect touch.chord_end is lifted
expect editor.chord is
action undo
expect editor.strokes is 3
pen leave
wait 1100
pen line 300 2100 600 2100 20 0.6 0.6
expect editor.strokes is 4
