# Live view's pairing card with the USB cable (issue #644) on the smallest screen, run by make l10n-check in every
# language and style: the card with a computer on the cable, upright and sideways, then every note the switch's row can
# carry (tests/fixtures/usb/helper.sh gives them in turn as the switch goes off and on). A text cut short to fit or a
# part of the card over another fails the run.
wait 300
tap library add
wait 100
tap library add.share
wait 300
expect screen is share
tap share live
wait 400
expect live.usb is connected 192.168.15.244
expect share.cable is 192.168.15.244
expect share.layout is 0
shot 01-connected
rotate 1
wait 400
expect share.cable is 192.168.15.244
expect share.layout is 0
shot 02-connected-sideways
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is waiting
expect share.layout is 0
shot 03-waiting
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is connecting
expect share.layout is 0
shot 04-connecting
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is refused busy
expect share.layout is 0
shot 05-busy
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is refused usbnet
expect share.layout is 0
shot 06-usbnet
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is refused unsupported
expect share.layout is 0
shot 07-unsupported
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is refused failed
expect share.layout is 0
shot 08-failed
rotate 0
wait 300
expect share.layout is 0
shot 09-failed-upright
tap share stop
wait 200
expect live.usb is off
quit
