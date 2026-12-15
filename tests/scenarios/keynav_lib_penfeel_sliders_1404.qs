# settings: status_mode=1
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_penfeel_sliders on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Settings > Pen feel by the keys (issue #526): the ring starts on the open tool's tab; Down goes to
# the test pad's Clear and then down the sliders, Right and Left move the one under it a step and the
# setting follows (on the slider's own steps); End reaches Reset tool, never where the ring starts; Esc leaves.
wait 300
tap library settings
wait 200
tap library settings.cat.3
wait 100
tap library pen-feel
wait 300
expect screen is penset
expect penset.tab is inkpen
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus.id is 2:10
shot 01-penfeel
key 108 0
keyup 108 0
wait 100
expect focus.id is 4:0
key 108 0
keyup 108 0
wait 100
expect focus.id is 5:0
key 108 0
keyup 108 0
wait 100
expect focus.id is 5:1
expect settings.inkpen.size_max_mm is 0.5500
key 106 0
keyup 106 0
wait 300
expect settings.inkpen.size_max_mm is 0.5600
key 106 0
keyup 106 0
wait 300
expect settings.inkpen.size_max_mm is 0.5800
key 105 0
keyup 105 0
wait 300
expect settings.inkpen.size_max_mm is 0.5600
expect focus.id is 5:1
shot 02-wider
key 107 0
keyup 107 0
wait 100
expect focus.id is 3:0
expect settings.inkpen.size_max_mm is 0.5600
key 1 0
keyup 1 0
wait 300
expect screen is library
