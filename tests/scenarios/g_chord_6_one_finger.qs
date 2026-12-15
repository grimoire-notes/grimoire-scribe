# rust-only
# Fingers and pen (issue #535): one finger held still, then the pen far from it on the writing side, lassoes for one
# stroke (gestures.ini pen.Chord1.page=select; the slot is off as built in). The pen too close to the finger is ink,
# as it always was. A ready finger the system takes keeps the chord for the pen, judged where it comes.
# settings: status_mode=1
# settings: mirror_pdf=0
# copy: tests/fixtures/gestures-chord1 .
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
finger 1 down 465 1300
frame
wait 700
pen hover 1000 700
expect touch.chord is one
expect editor.chord is select one
pen down 1000 700
pen move 1250 680
pen move 1500 700
pen move 1520 830
pen move 1500 950
pen move 1250 970
pen move 1000 950
pen move 980 830
pen up 1000 710
expect touch.chord_end is stroke
expect editor.chord is
expect editor.sel_tools not
expect editor.strokes is 2
finger 1 up 465 1300
frame
pentap 300 2000
pen leave
wait 1100
# the pen close to the finger: ink
finger 1 down 465 1300
frame
wait 700
pen hover 600 1300
expect touch.chord is
pen line 600 1300 800 1300 20 0.6 0.6
expect editor.strokes is 3
finger 1 up 465 1300
frame
pen leave
wait 1100
# The system takes the ready finger (`finger cancel`): the chord begins at the pen's first place, by the same rule,
# and lasts that stroke.
finger 1 down 465 1300
frame
wait 700
finger cancel
expect touch.chord is one loose
expect editor.chord is
pen hover 1000 700
expect editor.chord is select one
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
expect editor.sel_tools not
expect editor.strokes is 3
pentap 300 2000
pen leave
wait 1100
# ... and the pen close to where the finger was: ink, and nothing waits
finger 1 down 465 1300
frame
wait 700
finger cancel
pen hover 600 1300
expect touch.chord is
expect editor.chord is
pen line 600 1300 800 1300 20 0.6 0.6
expect editor.strokes is 4
pen leave
wait 1100
finger 2 down 900 1900
frame
expect touch.suppressed is 0
finger 2 up 900 1900
frame
