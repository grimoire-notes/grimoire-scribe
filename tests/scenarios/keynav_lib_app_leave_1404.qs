# settings: status_mode=1
# settings: gestures=0
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_CHECK_FOCUS=1
# copy: tests/fixtures/apppkg .
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_app_leave on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# An app opened by a controller and left by it (issue #526): A on its tile in the home row opens it, the
# controller's Mode button leaves it (with the shortcuts off too, so a controller is never kept in an
# app), and the ring is back on the app's tile, shown, ready for the next press.
wait 300
expect library.apps is com.example.fixture
waitfor library.apps.icons is 1
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
key 545 0 1
keyup 545 0 1
wait 100
expect focus.shown is 1
key 545 0 1
keyup 545 0 1
wait 100
expect focus on library apps
key 546 0 1
keyup 546 0 1
wait 100
expect focus on library app.com.example.fixture
expect focus.id is 278:30000
shot 01-on-the-tile
key 304 0 1
keyup 304 0 1
wait 400
expect library.app.open is 1
expect library.app.id is com.example.fixture
shot 02-app
key 316 0 1
keyup 316 0 1
wait 400
expect library.app.open is 0
expect screen is library
expect focus.shown is 1
expect focus.id is 278:30000
shot 03-back-on-the-tile
