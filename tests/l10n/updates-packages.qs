# settings: updates=preview
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_UPDATE_SCRIPT=tests/fake_update.sh PATH=tests/update-curl:/usr/bin:/bin
# generate: tests/update_feed.py signed
# copy: tests/fixtures/package-updates .
# make l10n-check runs this in every language and style with GRIMOIRE_CHECK_FIT=1: Settings > Updates with an app's and
# a widget's update in its list, while one of them is fetched (Updating... on its button) and after it failed.
wait 150
tap library settings
wait 100
tap library settings.cat.0
wait 100
tap library updates
waitfor library.update is newer 9.0.0-beta.9
expect library.ui_has.updates.pkg.0 is 1
expect library.ui_has.updates.pkg.1 is 1
shot 01-packages
tap library updates.pkg.1
wait 100
expect library.update.pkg.status is installing
shot 02-updating
waitfor library.update.pkg.status is failed
shot 03-failed
quit
