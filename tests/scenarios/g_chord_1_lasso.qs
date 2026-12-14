# rust-only
# Fingers and pen (issue #535). Two fingers held still on the page arm a chord, and the pen's loop is then a
# lasso (the built-in for two fingers on the page). The fingers lifted, the selection stays for the bar, as a held
# pen button's does; after a tap outside it the pen draws ink again.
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
expect editor.strokes is 2
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 500
frame
expect touch.class is chord
expect touch.chord is page
expect editor.chord is select page
pen hover 1000 700
expect touch.chord is page
pen down 1000 700
pen move 1250 680
pen move 1500 700
pen move 1520 830
pen move 1500 950
pen move 1250 970
pen move 1000 950
pen move 980 830
pen up 1000 710
expect editor.strokes is 2
expect editor.sel_tools not
expect editor.chord_strokes is 1
finger 1 up 465 1200
frame
expect touch.chord is
expect touch.chord_end is lifted
expect editor.chord is
expect editor.chord_end is lifted
finger 2 up 465 1554
frame
expect editor.sel_tools not
pentap 300 2000
pen leave
wait 1100
expect editor.sel_tools is
pen line 300 2100 600 2100 20 0.6 0.6
expect editor.strokes is 3
