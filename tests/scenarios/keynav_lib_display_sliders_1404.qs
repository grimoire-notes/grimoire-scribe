# settings: status_mode=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_display_sliders on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Settings > Display by the keys (issue #526): the ring starts on Brightness, Right and Left move the
# slider under it a step (the light follows at once), Down goes to Warmth; Esc is the sheet's Back.
wait 300
tap library settings
wait 100
tap library settings.cat.1
wait 50
tap library display
wait 100
expect library.sheet is display
expect light.intensity is 12
expect light.warmth is 8
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus.id is 1:0
shot 01-display
key 106 0
keyup 106 0
wait 300
expect light.intensity is 13
expect focus.id is 1:0
key 106 0
keyup 106 0
wait 300
expect light.intensity is 14
key 105 0
keyup 105 0
wait 300
expect light.intensity is 13
shot 02-brighter
key 108 0
keyup 108 0
wait 100
expect focus.id is 2:0
key 105 0
keyup 105 0
wait 300
expect light.warmth is 7
expect light.intensity is 13
key 1 0
keyup 1 0
wait 200
expect library.sheet is settings
