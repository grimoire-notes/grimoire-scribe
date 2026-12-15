# rust-only
# env: GRIMOIRE_WIFI_SCRIPT=tests/fixtures/wifi/helper.sh
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_wifi_scroll on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Settings > Wi-Fi's saved list by the keys (issue #526): fifteen saved networks (the scenario helper)
# are more than the page shows; Down walks the rows and the list scrolls to keep the ring's row in
# view, down to the last (Far away), and Up brings it back to the top; Right and Left never scroll it.
wait 200
tap library settings
wait 100
tap library wifi
wait 300
tap library wifi.radio
wait 800
expect wifi.saved is 15
tap library wifi.tab.saved
wait 300
expect library.wifi.scroll is 0
key 108 0
keyup 108 0
wait 100
expect focus.id is 181:2
shot 01-saved
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus.id is 182:2
expect library.wifi.scroll is 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus.id is 182:14
expect library.wifi.scroll is 887
shot 02-end
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
wait 100
expect focus.id is 182:0
expect library.wifi.scroll is 0
shot 03-top
# Right and Left at a row's edge never scroll the list (only Down and Up do)
key 106 0
keyup 106 0
key 105 0
keyup 105 0
key 106 0
keyup 106 0
wait 100
expect library.wifi.scroll is 0
expect focus.id is 182:0
