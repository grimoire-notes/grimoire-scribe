# settings: status_mode=1
# storage: 1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# env: GRIMOIRE_UPLOAD_QUIET_MS=0
# env: GRIMOIRE_CHECK_FIT=1
# copy: tests/fixtures/pdf/planner grimoire/send
# Share asks each browser for a pairing code once (issue #422): the Share screen shows the code and a QR code that
# pairs a phone at once. A browser that never paired is refused (and the Kindle asks nothing); the one that pairs
# (with the QR code's token, as a phone's camera would) sends, and the screen shows a new code for the next.
# Settings > General > Share over Wi-Fi lists the paired browser and forgets it; its Trusted network switch turns
# pairing off, and the Share screen shows no code.
# rust-only
wait 300
expect screen is library
tap library add
tap library add.share
wait 300
expect screen is share
expect share.pairing is 1
expect share.paired is 0
shot 01-code
upload unpaired send/2027 Planner.pdf
waitfor upload.reply.1 is 401 pair first
expect share.upload is none
expect share.ask is
upload send send/2027 Planner.pdf
waitfor share.ask is Import "2027 Planner.pdf" (4 KB)?
expect share.paired is 1
wait 500
tap share ask.cancel
waitfor upload.reply.2 is 200 declined on the Kindle
wait 300
expect share.pairing is 1
shot 02-new-code
tap share done
wait 300
expect screen is library
tap library settings
wait 100
tap library share-menu
wait 300
expect library.sheet is share-menu
shot 03-paired
tap library share.forget
wait 300
expect share.paired is 0
expect toast is Paired browsers forgotten.
shot 04-forgotten
tap library share.trusted
wait 300
expect library.sheet is share-menu
shot 05-trusted
tap library settings.back
wait 100
expect library.sheet is settings
tap library done
wait 300
expect library.sheet is none
tap library add
tap library add.share
wait 300
expect screen is share
expect share.pairing is 0
shot 06-share-trusted
quit
