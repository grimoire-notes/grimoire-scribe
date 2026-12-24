# settings: status_mode=1
# settings: updates=preview
# (The preview channel pinned: on Automatic, a stable version such as 2.0.0 follows releases only.)
# rust-only
# env: GRIMOIRE_UPDATE_SCRIPT=tests/fake_update.sh PATH=tests/update-curl:/usr/bin:/bin
# generate: tests/update_feed.py signed
# Settings > Updates, kindle/app/update.sh stood in for by tests/fake_update.sh and the channels' signed
# releases by tests/update-curl (tests/update_feed.py signed): the page checks as it opens (the new Settings
# menu, #115), and the preview channel offers a future-version beta; releases only (the switch checks again)
# finds nothing newer (1.2.0), and Update stays off; betas again, then Update: the package downloads, its
# SHA-256 is the signed release's, and Grimoire leaves (the request for the launcher: tests/test_update.c).
wait 150
tap library settings
wait 200
tap library settings.cat.0
wait 100
expect library.ui_at.1233.505 is updates
tap 1233 505
wait 100
expect library.sheet is updates
expect library.update is checking
shot 01-updates
waitfor library.update is newer 9.0.0-beta.9
shot 02-newer
tap library updates.channel
wait 100
expect settings.updates is 1
expect library.update is checking
waitfor library.update is newest 1.2.0
shot 03-newest
expect library.ui_at.930.301 is
tap 930 301
wait 100
expect running is 1
expect update.requested is
tap library updates.channel
wait 100
expect settings.updates is 2
waitfor library.update is newer 9.0.0-beta.9
tap library updates.now
wait 100
expect library.update is downloading
shot 04-downloading
waitfor running is 0
