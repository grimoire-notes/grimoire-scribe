# rust-only
# env: GRIMOIRE_USB_SCRIPT=tests/fixtures/usb/helper.sh
# env: GRIMOIRE_WIFI_SCRIPT=tests/fixtures/wifi/helper.sh
# env: FAKE_USB=waiting,connected
# env: GRIMOIRE_SIM_ADDRS=
# env: GRIMOIRE_CHECK_FIT=1
# env: TZ=UTC
# Live view over the USB cable without Wi-Fi (issue #644): until a computer is on the cable the card says there is no
# connection, as before; then it shows the cable's address in big type and the code a computer types.
clock 1795772460
wait 300
tap library add
tap library add.share
wait 300
tap share live
wait 100
expect live.on is 1
expect live.usb is waiting
wait 200
expect share.cable is
expect share.cable.note is Plug the Kindle into the computer.
expect share.layout is 0
shot 01-nothing-yet
tap share usb
wait 200
tap share usb
wait 600
expect share.cable is 192.168.15.244
expect share.layout is 0
shot 02-cable-only
rotate 1
wait 300
expect share.cable is 192.168.15.244
expect share.layout is 0
shot 03-cable-only-sideways
rotate 0
wait 300
tap share stop
wait 300
expect live.usb is off
quit
