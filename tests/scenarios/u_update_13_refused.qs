# settings: status_mode=1
# settings: updates=preview
# rust-only
# env: GRIMOIRE_UPDATE_SCRIPT=tests/fake_update.sh PATH=tests/update-curl:/usr/bin:/bin
# generate: tests/update_feed.py refused
# Settings > Updates offers and installs only what Grimoire's maintainers signed (issue #426). The preview
# channel's release is signed, but the package served is other bytes than it gives: Update downloads it,
# refuses it, deletes it and stays (nothing is left for the launcher). The stable channel's release is
# signed by a key Grimoire does not list: it is not offered.
wait 150
tap library settings
wait 200
tap library settings.cat.0
wait 100
expect library.ui_at.1233.505 is updates
tap 1233 505
wait 100
expect library.update is checking
waitfor library.update is newer 9.0.0-beta.9
tap library updates.now
wait 100
expect library.update is downloading
waitfor library.update is failed mismatch
expect running is 1
expect update.requested is
expect update.local is
shot 01-mismatch
tap library updates.channel
wait 100
expect settings.updates is 1
waitfor library.update is failed unsigned
expect update.local is
shot 02-unsigned
tap library updates.now
wait 100
expect library.update is checking
waitfor library.update is failed unsigned
expect running is 1
