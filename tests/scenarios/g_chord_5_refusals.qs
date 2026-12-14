# rust-only
# Fingers and pen (issue #535): a pair that is not a chord arms nothing, and the pen draws ink: the second finger
# late, the fingers too far apart, a finger drifting before the arm.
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
