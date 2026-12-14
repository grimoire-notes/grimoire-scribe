# rust-only
# Fingers and pen (issue #535) where the system takes the fingers as the pen comes near (`finger cancel`, the
# tablet's touch cancel): the chord is kept for the pen's next stroke, which lassoes, and ends at that stroke's end.
# The next stroke is ink.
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
pen leave
wait 1100
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 500
frame
expect touch.chord is page
finger cancel
expect touch.chord is page loose
expect editor.chord is select page
pen down 1000 700
pen move 1250 680
pen move 1500 700
pen move 1520 830
pen move 1500 950
pen move 1250 970
pen move 1000 950
pen move 980 830
pen up 1000 710
expect touch.chord is
expect touch.chord_end is stroke
expect editor.chord is
expect editor.chord_end is stroke
expect editor.sel_tools not
expect editor.strokes is 2
pentap 300 2000
pen leave
wait 1100
pen line 300 2100 600 2100 20 0.6 0.6
expect editor.strokes is 3
