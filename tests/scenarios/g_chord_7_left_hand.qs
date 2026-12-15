# rust-only
# Fingers and pen (issue #535) for a left-handed writer (gestures.ini pen.Chord.side=right): the edge is the right
# one, and the pen must come to the fingers' left on the page.
# settings: status_mode=1
# settings: mirror_pdf=0
# copy: tests/fixtures/gestures-left .
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
pen line 400 800 700 800 20 0.6 0.6
pen line 400 860 700 860 20 0.6 0.6
pen leave
wait 1100
# two fingers at the right edge erase an area (below the panel, which runs down that edge to y 1954 here)
finger 1 down 1760 2050
frame 20
finger 2 down 1750 2380
frame 500
frame
expect touch.chord is edge
pen down 300 700
pen move 550 680
pen move 800 700
pen move 820 830
pen move 800 950
pen move 550 970
pen move 300 950
pen move 280 830
pen up 300 710
expect editor.strokes is 0
finger 1 up 1760 2050
finger 2 up 1750 2380
frame
action undo
expect editor.strokes is 2
pen leave
wait 1100
# on the page, the pen to the fingers' right (their side) ends the chord: ink
finger 1 down 1100 1200
frame 20
finger 2 down 1100 1554
frame 500
frame
expect touch.chord is page
pen hover 1500 2200
expect touch.chord is
expect touch.chord_end is near
pen line 1500 2200 1650 2200 20 0.6 0.6
expect editor.strokes is 3
finger 1 up 1100 1200
finger 2 up 1100 1554
frame
