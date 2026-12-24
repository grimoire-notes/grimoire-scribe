# settings: updates=preview
# env: GRIMOIRE_UPDATE_SCRIPT=tests/fake_update.sh PATH=tests/update-curl:/usr/bin:/bin
# generate: tests/update_feed.py refused
# make l10n-check runs this in every language and style with GRIMOIRE_CHECK_FIT=1: Settings > Updates while it checks,
# while it downloads and after a failure, so with every label its button has in turn (Checking..., Update,
# Downloading..., Retry), and Retry beside why the Package Store could not be read. The preview channel's package is
# other bytes than its release gives, the stable channel's release is signed by a stranger, and the Store does not
# answer (tests/update_feed.py, tests/update-curl).
wait 150
tap library settings
wait 100
tap library settings.cat.0
wait 100
tap library updates
wait 100
expect library.sheet is updates
expect library.update is checking
shot 01-checking
waitfor library.update is newer 9.0.0-beta.9
waitfor library.ui_has.updates.pkg.refresh is 1
shot 02-newer
tap library updates.now
wait 100
expect library.update is downloading
shot 03-downloading
waitfor library.update is failed mismatch
shot 04-mismatch
rotate 1
wait 200
shot 05-mismatch-sideways
rotate 0
wait 200
tap library updates.channel
waitfor library.update is failed unsigned
shot 06-unsigned
quit
