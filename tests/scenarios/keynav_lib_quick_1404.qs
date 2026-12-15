# settings: status_mode=1
# settings: status_on=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_quick on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Quick settings by the keys (issue #526): the ring starts on its first button (Settings), Down goes to
# Brightness and then Warmth, Right and Left move them a step and the light follows; Esc closes the
# panel and leaves the screen under it as it was.
wait 3800
expect quick is 0
touch down 930 40
touch move 930 120
wait 150
touch up 930 120
wait 150
expect quick is 1
expect light.intensity is 12
expect light.warmth is 8
key 108 0
keyup 108 0
wait 100
expect focus.surface is quick
expect focus.id is 3:0
expect focus.count is 6
shot 01-quick
key 108 0
keyup 108 0
wait 100
expect focus.id is 1:0
key 106 0
keyup 106 0
wait 300
expect light.intensity is 13
key 108 0
keyup 108 0
wait 100
expect focus.id is 2:0
key 105 0
keyup 105 0
wait 300
expect light.warmth is 7
shot 02-moved
key 1 0
keyup 1 0
wait 300
expect quick is 0
expect screen is library
expect library.sheet is none
expect light.intensity is 13
