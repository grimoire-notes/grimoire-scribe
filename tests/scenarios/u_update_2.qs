# settings: status_mode=1
# rust-only
# env: GRIMOIRE_UPDATE_SCRIPT=tests/fake_update.sh PATH=tests/update-curl:/usr/bin:/bin
# Settings > Updates when the check (as the page opens) cannot reach the channel's signed release
# (tests/update-curl answers curl's status for no network, 6): it says so, and its button asks again
# rather than updating; X closes Settings. (The check is two steps, update.sh's check and then the release's
# fetch, each with its stand-in's own wait: the failure is waited for, not timed.)
wait 150
tap library settings
wait 200
tap library settings.cat.0
wait 100
expect library.ui_at.1233.505 is updates
tap 1233 505
wait 100
expect library.update is checking
waitfor library.update is failed network
shot 01-no-network
tap library updates.now
wait 100
expect running is 1
tap library settings.close
wait 100
expect library.sheet is none
