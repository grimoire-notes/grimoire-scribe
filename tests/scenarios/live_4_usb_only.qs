# rust-only
# env: GRIMOIRE_USB_SCRIPT=tests/fixtures/usb/helper.sh
# env: GRIMOIRE_WIFI_SCRIPT=tests/fixtures/wifi/helper.sh
# env: FAKE_USB=waiting,connected
# env: GRIMOIRE_SIM_ADDRS=usb1=192.168.15.244
# env: GRIMOIRE_CHECK_FIT=1
# env: TZ=UTC
# Live view over the USB cable without Wi-Fi (issue #644): until a computer is on the cable the card says there is no
# connection, as before; then it shows the cable's address in big type and the code a computer types (its digits are
# counted, never shown here), with the help that names the cable.
# (The Kindle lists the cable's interface among its own addresses, as here: the card never shows it twice. Here it is
# there before the cable is up, so the card's first drawing has it as another network's, until it looks again after 2 s.)
clock 1795772460
wait 300
tap library add
tap library add.share
wait 300
tap share live
wait 100
expect live.on is 1
expect live.usb is waiting
wait 2400
expect share.cable is
expect share.text is
expect share.digits is 0
expect share.cable.note is Plug the Kindle into the computer.
expect share.layout is 0
shot 01-nothing-yet
tap share usb
wait 200
tap share usb
wait 600
expect share.cable is 192.168.15.244
expect share.text is By cable, on this computer: | http://192.168.15.244/live
expect share.digits is 6
expect share.help is Same Wi-Fi network, or this cable. The code works once. | The computer sees what this screen shows, not the code.
expect share.layout is 0
shot 02-cable-only
rotate 1
wait 300
expect share.cable is 192.168.15.244
expect share.text is By cable, on this computer: | http://192.168.15.244/live
expect share.digits is 6
expect share.help is Same Wi-Fi network, or this cable. The code works once. | The computer sees what this screen shows, not the code.
expect share.layout is 0
shot 03-cable-only-sideways
rotate 0
wait 300
tap share stop
wait 300
expect live.usb is off
quit
