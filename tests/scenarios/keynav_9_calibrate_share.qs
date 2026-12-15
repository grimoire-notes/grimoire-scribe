# settings: status_mode=1
# rust-only
# Calibration and Share with the keys (issue #526). Calibration: while the pen's targets are up, its one button,
# Cancel, has the ring; while touch's are, Skip is first (tapped with the pen, as that phase asks), then the check's
# Save first, never Cancel. Share: its buttons by the arrows, Esc back to the Library. Back (Esc, B) on calibration
# is its Cancel.
wait 200
tap library settings
wait 200
tap library settings.cat.3
wait 100
tap library calibrate
wait 300
expect screen is calib
expect focus.surface is calibrate
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus.id is 1:0
shot 01-calib-pen
pentap 223 298
pentap 1637 298
pentap 1637 2182
pentap 223 2182
pentap 930 1240
wait 200
expect focus.shown is 0
key 108 0
keyup 108 0
wait 100
expect focus.id is 2:0
shot 02-calib-touch
key 28 0
keyup 28 0
wait 300
expect screen is calib
expect focus.shown is 1
expect focus.id is 3:0
shot 03-calib-verify
key 28 0
keyup 28 0
wait 400
expect screen is library
expect settings.pen.valid is 1
expect library.sheet is settings
key 1 0
keyup 1 0
wait 200
expect library.sheet is none
# Share
tap library add
wait 200
tap library add.share
wait 400
expect screen is share
expect focus.surface is share
expect focus.unreachable is none
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus on share live
shot 04-share
key 108 0
keyup 108 0
wait 100
expect focus on share live
key 103 0
keyup 103 0
key 103 0
keyup 103 0
wait 100
expect focus on share done
key 1 0
keyup 1 0
wait 400
expect screen is library
# Back on calibration is its Cancel, the old calibration kept: Esc, and a controller's B
tap library settings
wait 200
tap library settings.cat.3
wait 100
tap library calibrate
wait 300
expect screen is calib
key 1 0
keyup 1 0
wait 300
expect screen is library
expect library.sheet is settings
expect settings.pen.valid is 1
hid attach pad Xbox Wireless Controller
wait 50
tap library settings.cat.3
wait 100
tap library calibrate
wait 300
expect screen is calib
key 305 0 1
keyup 305 0 1
wait 300
expect screen is library
expect settings.pen.valid is 1
