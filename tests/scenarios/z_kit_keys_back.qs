# settings: status_mode=1
# settings: shortcuts_enabled=1
# rust-only
# env: GRIMOIRE_SIM_CLOCK=script TZ=UTC
# copy: tests/fixtures/kitbackkey .
# copy: tests/fixtures/home-keys .
# An app that asks for the back key gets it (issue #516), with Back key app of tests/fixtures/kitbackkey (Input app's
# module, z_kit_input_app.qs says what its status line counts: k its KEY events, a its app_key calls, h the hit
# region of its last touch plus one), whose manifest says `spec.back_key: app` and hides the status bar, and the
# shortcuts of tests/fixtures/home-keys (Escape back, F files, H home). Escape, bound to back, reaches the app as a key,
# pressed and let go, and the app stays open; H, bound to home, still leaves; so does the two-finger swipe.
clock 1700000000
wait 3600
tap library apps
wait 300
tap library app.test.kit.backkey
wait 400
expect library.app.open is 1
expect library.app.status is p001 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0
key 1
keyup 1
wait 300
expect library.app.open is 1
expect library.app.status is p002 n000 t00 r00 s00 m00 e00 c00 q000 k02 a02 g00 h0
key 1
keyup 1
wait 300
expect library.app.open is 1
expect library.app.status is p003 n000 t00 r00 s00 m00 e00 c00 q000 k04 a04 g00 h0
# H is bound to home: it leaves the app.
key 35
keyup 35
wait 300
expect library.app.open is 0
expect screen is library
# The two-finger swipe up from the bottom to the middle leaves it too.
tap library apps
wait 300
tap library app.test.kit.backkey
wait 400
expect library.app.open is 1
key 1
keyup 1
wait 300
expect library.app.open is 1
swipe 2 930 2200 0 -1000
wait 300
expect library.app.open is 0
quit
