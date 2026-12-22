# Live view's pairing card with the USB cable and no Wi-Fi (issue #644) on the smallest screen, run by make l10n-check in
# every language and style beside live-usb.qs: the card with no address at all, then with the cable's alone, each upright
# and sideways, with the Wi-Fi button every Kindle has. A text cut short to fit or a part of the card over another fails
# the run.
wait 300
tap library add
wait 100
tap library add.share
wait 300
expect screen is share
tap share live
# (the card looks at its addresses again after 2 s: the cable's own is not one of them while it is up)
wait 2400
expect live.usb is waiting
expect share.cable is
expect share.digits is 0
expect share.layout is 0
shot 01-no-address
rotate 1
wait 400
expect share.layout is 0
shot 02-no-address-sideways
tap share usb
wait 200
tap share usb
wait 400
expect live.usb is connected 192.168.15.244
expect share.cable is 192.168.15.244
expect share.digits is 6
expect share.layout is 0
shot 03-cable-only-sideways
rotate 0
wait 400
expect share.cable is 192.168.15.244
expect share.digits is 6
expect share.layout is 0
shot 04-cable-only
tap share stop
wait 200
expect live.usb is off
quit
