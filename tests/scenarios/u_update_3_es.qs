# settings: status_mode=1
# settings: updates=preview
# (The preview channel pinned: on Automatic, a stable version such as 2.0.0 follows releases only.)
# rust-only
# env: GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1 GRIMOIRE_UPDATE_SCRIPT=tests/fake_update.sh PATH=tests/update-curl:/usr/bin:/bin
# generate: tests/update_feed.py signed
# Settings > Updates in Spanish (the longer language), upright and sideways, every text checked for
# fit: the version, a newer one with its Update row, releases only and the newest.
wait 150
tap library settings
wait 200
tap library settings.cat.0
wait 100
expect library.ui_at.1233.505 is updates
tap 1233 505
wait 200
shot 01-updates
waitfor library.update is newer 9.0.0-beta.9
shot 02-newer
tap library updates.channel
waitfor library.update is newest 1.2.0
shot 03-newest
rotate 1
wait 300
shot 04-newest-landscape
