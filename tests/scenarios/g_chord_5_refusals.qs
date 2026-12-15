# rust-only
# Fingers and pen (issue #535): a pair that is not a chord arms nothing, and the pen draws ink: the second finger
# late, the fingers too far apart, a finger drifting before the arm, the pen hovering as they land.
# settings: status_mode=1
# settings: mirror_pdf=0
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
# late: the second finger 300 ms after the first
finger 1 down 465 1200
frame 300
finger 2 down 465 1554
frame 500
frame
expect touch.chord is
finger 1 up 465 1200
finger 2 up 465 1554
frame
# 70 mm apart
finger 1 down 465 900
frame 20
finger 2 down 465 1727
frame 500
frame
expect touch.chord is
finger 1 up 465 900
finger 2 up 465 1727
frame
# a drift of 5 mm before the arm
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 200
finger 2 move 524 1554
frame 300
frame
expect touch.chord is
finger 1 up 465 1200
finger 2 up 524 1554
frame
wait 300
pen line 1000 700 1300 700 20 0.6 0.6
expect editor.strokes is 1
expect editor.chord is
# The pen hovering as the fingers land (a pause in writing, the other hand set down): no chord, however far away the
# pen is, and the pen's loop is ink.
pen hover 1500 1500
finger 1 down 465 1200
frame 0
finger 2 down 465 1554
pen hover 1500 1501
frame 40
pen hover 1500 1502
frame 40
pen hover 1500 1503
frame 40
pen hover 1500 1504
frame 40
pen hover 1500 1505
frame 40
pen hover 1500 1506
frame 40
pen hover 1500 1507
frame 40
pen hover 1500 1508
frame 40
pen hover 1500 1509
frame 40
pen hover 1500 1510
frame 40
pen hover 1500 1511
frame 40
pen hover 1500 1512
frame 40
pen hover 1500 1513
frame 40
expect touch.chord is
expect editor.chord is
pen hover 1450 1400
pen down 1000 650
pen move 1250 630
pen move 1500 650
pen move 1520 780
pen move 1500 900
pen move 1250 920
pen move 1000 900
pen move 980 780
pen up 1000 660
expect editor.strokes is 2
expect editor.sel_tools is
finger 1 up 465 1200
finger 2 up 465 1554
frame
