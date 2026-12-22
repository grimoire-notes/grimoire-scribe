# rust-only
# env: GRIMOIRE_USB_SCRIPT=tests/fixtures/usb/helper.sh
# env: FAKE_USB=connected,busy,woke,connecting
# env: GRIMOIRE_SIM_ADDRS=wlan0=192.168.0.20,usb1=192.168.15.244
# env: GRIMOIRE_CHECK_FIT=1
# env: TZ=UTC
# Live view over the USB cable (issue #644), over a stand-in helper whose computer is on the cable at the first start:
# the cable is up while Live view and its switch are on, its address is the card's first line, beside Wi-Fi's (never
# "Also: ...") and over the code, and it goes with the switch, with Stop, and in the Kindle's sleep. A port in use, or
# taken back by the Kindle, is said on the card and not asked for again until the switch or Live view has been off.
clock 1795772460
wait 300
tap library add
tap library add.share
wait 300
expect screen is share
# (Share itself has nothing of it)
expect live.usb is off
expect share.cable is
tap share live
wait 100
expect live.on is 1
expect live.usb is connected 192.168.15.244
wait 100
expect share.cable is 192.168.15.244
expect share.cable.note is The computer is connected.
# (the cable's address first, once; the big one, and the QR code, are Wi-Fi's)
expect share.text is By cable, on this computer: http://192.168.15.244/live | Scan with your phone, or open this in a browser: | http://192.168.0.20/live
expect share.digits is 6
expect share.help is Same Wi-Fi network, or this cable. The code works once. | The computer sees what this screen shows, not the code.
expect share.layout is 0
shot 01-connected
rotate 1
wait 300
expect share.cable is 192.168.15.244
expect share.text is By cable, on this computer: http://192.168.15.244/live | Scan with your phone, or open this in a browser: | http://192.168.0.20/live
expect share.digits is 6
expect share.help is Same Wi-Fi network, or this cable. The code works once. | The computer sees what this screen shows, not the code.
expect share.layout is 0
shot 02-connected-sideways
rotate 0
wait 300
# asleep the port is the Kindle's own again, once the page on the computer has heard of it; awake it comes back
sleep
wait 300
expect asleep is 1
expect live.usb is connected 192.168.15.244
wait 2000
expect live.on is 1
expect live.usb is off
wake
wait 1200
expect asleep is 0
expect live.on is 1
expect live.usb is refused busy
expect share.cable is
expect share.text is Scan with your phone, or open this in a browser: | http://192.168.0.20/live | Also: http://192.168.15.244/live (usb1)
expect share.cable.note is The USB port is in use.
expect share.digits is 6
expect share.help is Same Wi-Fi network only. The code works once. | The computer sees what this screen shows, not the code.
expect share.layout is 0
shot 03-busy
# the switch: off, and nothing is said; on, it starts again (here the Kindle takes the port back at once)
tap share usb
wait 300
expect live.usb is off
expect share.cable.note is
expect settings.live_usb is 0
expect live.on is 1
shot 04-off
tap share usb
wait 600
expect settings.live_usb is 1
expect live.usb is refused busy
tap share usb
wait 300
tap share usb
wait 600
expect live.usb is connecting
expect share.cable is
expect share.cable.note is Connecting to the computer…
shot 05-connecting
# it goes on without the card, and ends with Live view
tap share done
wait 300
expect live.on is 1
expect live.usb is connecting
tap library add
tap library add.share
wait 300
tap share stop
wait 300
expect live.on is 0
expect live.usb is off
quit
