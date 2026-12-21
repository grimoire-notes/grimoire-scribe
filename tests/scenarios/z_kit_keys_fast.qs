# settings: status_mode=1
# settings: status_size=1
# rust-only
# env: GRIMOIRE_SIM_CLOCK=script TZ=UTC
# copy: tests/fixtures/kitpanel .
# A key pressed while an app animates is refreshed fast, with the frames, and cleaned once with them (issue #515), with
# Gray run app of tests/fixtures/kitpanel (rust/tests/kitfix: `make kit-fixtures`), which fills a square 200 px a side
# about 200, 200 of its body, gray 160 on its odd passes and 96 on its even ones, asks in each of its first seven
# passes for another 100 ms later, and answers every key (app_key, and kit_event's KEY with 1): each press and each
# let-go owes a pass. Its passes back to back are fast; so are the passes of a key pressed and let go between them,
# none at full depth and none counted toward the whole-screen refresh. One clean after the last. Then, after a rest, a
# key's pass is at full depth, as before.
clock 1700000000
wait 3600
tap library apps
wait 300
tap library app.test.kit.grayrun
wait 50
expect library.app.open is 1
expect display.presents not -1
waitfor library.app.status has p003
expect display.presents is ui 100 178 200 200, fast 100 178 200 200
key 30
wait 10
expect library.app.status has p004
expect display.presents is fast 100 178 200 200
keyup 30
wait 10
expect library.app.status has p005
expect display.presents is fast 100 178 200 200
waitfor library.app.status has p008
wait 400
expect display.presents is fast 100 178 200 200, fast 100 178 200 200, fast 100 178 200 200, clean 100 178 200 200
expect display.stale.0.0.1860.2480 is 0
key 30
wait 20
expect library.app.status has p009
expect display.presents is ui 100 178 200 200
keyup 30
wait 3000
expect display.presents is ui 100 178 200 200
expect display.stale.0.0.1860.2480 is 0
swipe 2 930 2200 0 -1000
wait 300
expect library.app.open is 0
quit
