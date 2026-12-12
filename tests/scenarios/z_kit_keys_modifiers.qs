# settings: status_mode=1
# settings: shortcuts_enabled=1
# settings: mirror_pdf=0
# rust-only
# env: GRIMOIRE_SIM_CLOCK=script TZ=UTC
# copy: tests/fixtures/kitinput .
# settings: status_size=1
# A modifier key alone, and a keyboard that goes while keys of it are held (issue #495). Grimoire's own screens are
# as before: in New notebook's name keyboard Shift alone types and draws nothing, and Shift with T types T. An open
# app gets Shift alone as a key of its own, pressed and let go; and a keyboard that goes with two keys held lets each
# of them go in the app after its going, before anything else; one that goes holding Shift takes Shift with it; one
# that goes while the Kindle sleeps lets its key go at the wake. Input app of tests/fixtures/kitinput
# (rust/tests/kitfix: `make kit-fixtures`) counts in its status line its drawing passes (p), the kit's KEY events (k)
# and the calls of app_key (a), among the rest (z_kit_input_app.qs). Keys by Linux evdev code: Shift 42, T 20, A 30,
# S 31, N 49, Esc 1; mods 1 is Ctrl, 2 Shift. App time is the script's (GRIMOIRE_SIM_CLOCK=script); the status bar's clock is held still.
clock 1700000000
wait 3600
# New notebook (Ctrl+N), and its name's keyboard
key 49 1
wait 100
expect library.sheet is new
tap library new.rename
wait 100
expect library.sheet is keyboard
expect display.presents not -1
# Shift alone: nothing typed, nothing drawn, no shortcut looked up
key 42 0
wait 100
expect display.presents is
expect shortcuts.code is 49
# Shift held, T: the capital, as before (the name it offered was selected: T replaces it)
key 20 0
expect library.caret is T|
keyup 20 0
keyup 42 0
wait 100
expect library.caret is T|
expect shortcuts.code is 49
# Esc twice: the keyboard's Cancel, then New notebook's
key 1 0
wait 100
key 1 0
wait 100
expect library.sheet is none
expect library.items is 0
# Input app
tap library apps
wait 300
tap library app.test.kit.input
wait 400
expect library.app.open is 1
expect library.app.status is p001 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0
# Shift alone, pressed and let go: a KEY and an app_key each way, and a pass for each
key 42 0
wait 100
expect library.app.status is p002 n000 t00 r00 s00 m00 e00 c00 q000 k01 a01 g00 h0
keyup 42 0
wait 100
expect library.app.status is p003 n000 t00 r00 s00 m00 e00 c00 q000 k02 a02 g00 h0
expect library.app.open is 1
# A keyboard comes; A and S held on it; it goes: a let-go for each, then nothing more
hid attach key Keyboard
wait 100
hid keys Keyboard
key 30 0
key 31 0
wait 100
expect library.app.status is p004 n000 t00 r00 s00 m00 e00 c00 q000 k04 a04 g00 h0
hid detach Keyboard
wait 100
expect library.app.status is p005 n000 t00 r00 s00 m00 e00 c00 q000 k06 a06 g00 h0
expect library.app.open is 1
wait 2000
expect library.app.status is p005 n000 t00 r00 s00 m00 e00 c00 q000 k06 a06 g00 h0
shot 01-app-after-detach
# Shift held on a keyboard that goes: let go in the app with it, and Shift was that keyboard's alone, so the script's
# own keyboard's keyup 42 after it is no second let-go
hid attach key Keyboard
wait 100
hid keys Keyboard
key 42 0
wait 100
expect library.app.status is p006 n000 t00 r00 s00 m00 e00 c00 q000 k07 a07 g00 h0
hid detach Keyboard
wait 100
expect library.app.status is p007 n000 t00 r00 s00 m00 e00 c00 q000 k08 a08 g00 h0
keyup 42 0
wait 100
expect library.app.status is p007 n000 t00 r00 s00 m00 e00 c00 q000 k08 a08 g00 h0
# A keyboard that goes while the Kindle sleeps: nothing then, its key's let-go at the wake
hid attach key Keyboard
wait 100
hid keys Keyboard
key 30 0
wait 100
expect library.app.status is p008 n000 t00 r00 s00 m00 e00 c00 q000 k09 a09 g00 h0
sleep
wait 300
hid detach Keyboard
wait 300
expect library.app.status is p008 n000 t00 r00 s00 m00 e00 c00 q000 k09 a09 g00 h0
wake
wait 300
expect library.app.status is p010 n000 t00 r00 s00 m00 e00 c00 q000 k10 a10 g00 h0
expect library.app.open is 1
swipe 2 930 2200 0 -1000
wait 300
expect library.app.open is 0
