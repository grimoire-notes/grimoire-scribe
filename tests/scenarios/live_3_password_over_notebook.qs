# rust-only
# settings: shortcuts_enabled=1
# env: GRIMOIRE_WIFI_SCRIPT=tests/fixtures/wifi/helper.sh
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# Live view pauses while a password is typed over a notebook too (issue #422): Settings over a notebook is the
# Library's front, and its Wi-Fi sheet's password keyboard pauses Live view (live.state 4) as the Library's does
# (live_2_password_paused.qs). The focus ring a controller walks over that keyboard's keys is never in Live view's
# ring layer (issue #545: live.ring empty), and once the keyboard is gone the ring is told again where it is.
wait 3600
hid attach pad Xbox Wireless Controller
wait 50
expect screen is library
tap library add
tap library add.share
wait 300
tap share live
wait 300
expect live.on is 1
expect live.state is 2
tap share done
wait 300
expect screen is library
expect live.state is 0
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
tap panel settings
wait 300
expect editor.modal is settings
tap library wifi
wait 300
expect library.sheet is wifi
tap library wifi.radio
wait 800
expect wifi.state is connected
expect live.state is 0
# Neighbor (WPA3, not saved): its masked password keyboard, over the notebook
tap library wifi.near.4
wait 100
expect library.sheet is keyboard
expect screen is editor
expect live.state is 4
# the controller's d-pad walks the ring over the keyboard's keys: on the Kindle, not in Live view
hid keys Xbox Wireless Controller
key 547 0 1
keyup 547 0 1
wait 100
expect focus.surface is keyboard
expect focus.ring not
expect live.ring is
key 545 0 1
keyup 545 0 1
wait 100
expect focus.ring not
expect live.ring is
expect live.state is 4
shot 01-paused-over-a-notebook
# B: Cancel, back to the Wi-Fi sheet, and Live view goes on
key 305 0 1
keyup 305 0 1
wait 300
expect library.sheet is wifi
expect live.state is 0
# the keyboard gone: the ring is told again where it is
key 545 0 1
keyup 545 0 1
wait 100
expect focus.shown is 1
expect focus.ring is 1222 338 600 154
expect live.ring is 1222 338 600 154
expect live.ring.stale is 0
shot 02-going-on
quit
