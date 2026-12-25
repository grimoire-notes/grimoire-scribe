# rust-only
# settings: shortcuts_enabled=1
# env: GRIMOIRE_WIFI_SCRIPT=tests/fixtures/wifi/helper.sh
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# Live view pauses while a password is typed on the Kindle (issue #422): from the frame that shows a password
# keyboard to the one that takes it away, the viewers are told "paused" (live.state 4) and sent nothing of the
# screen. A keyboard that types no secret (Other...'s network name) pauses nothing. (Esc is a paired keyboard's
# key, as in z_keyboard_hw_2_wifi.qs: it is there once the first 3.6 s are over.)
wait 3600
expect screen is library
tap library add
tap library add.share
wait 300
expect screen is share
tap share live
wait 300
expect live.on is 1
expect live.state is 2
tap share done
wait 300
expect screen is library
expect live.state is 0
tap library settings
wait 100
tap library wifi
wait 300
expect library.sheet is wifi
tap library wifi.radio
waitfor wifi.state is connected
waitfor wifi.near is 5
expect live.state is 0
# Neighbor (WPA3, not saved): its masked password keyboard
tap library wifi.near.4
wait 100
expect library.sheet is keyboard
expect live.state is 4
wait 300
expect live.state is 4
shot 01-paused
key 1 0
wait 300
expect library.sheet is wifi
expect live.state is 0
# Other...: a network's name is no secret
tap library wifi.other
wait 100
expect library.sheet is keyboard
expect live.state is 0
key 1 0
wait 300
expect library.sheet is wifi
expect live.state is 0
quit
