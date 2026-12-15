# rust-only
# Fingers and pen (issue #535) on, as built in: what two fingers did before is unchanged. A two-finger tap, a
# two-finger swipe, and a still pair that lifts before the arm arm no chord; a still pair with no pen for 3 s
# ends by itself (the wait is longer: the script's frames ran the frame clock ahead of the app's by about 900 ms).
# settings: status_mode=1
# settings: mirror_pdf=0
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
tapn 2 930 1100
expect touch.chord is
expect touch.chord_end is
wait 1700
swipe 2 1300 1200 -400 0
expect touch.gesture is 2.left
expect editor.pages is 2
expect editor.page is 2
expect touch.chord is
wait 1700
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 300
finger 1 up 465 1200
finger 2 up 465 1554
frame
expect touch.chord is
expect touch.chord_end is
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 500
frame
expect touch.chord is page
wait 4500
expect touch.chord is
expect touch.chord_end is expired
expect editor.chord is
finger 1 up 465 1200
finger 2 up 465 1554
frame
