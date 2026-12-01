# settings: status_mode=1
# settings: updates=preview
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_SIM_NO_SERVICES=updates GRIMOIRE_SIM_RELEASE_FEED=https://releases.test/old GRIMOIRE_SIM_OPENS_LINKS=1 PATH=tests/release-curl:/usr/bin:/bin
# Settings > Updates with a release feed whose newest versions are older than this one on both branches
# (rust/src/update.rs, the release feed): Grimoire is up to date, and since the answer is taken again for a day,
# the card keeps Check, which asks the feed now.
wait 150
tap library settings
wait 200
tap library settings.cat.0
wait 100
tap library updates
waitfor library.update is newest 2.3.0-beta.2
wait 100
expect library.update.qr is
shot 01-newest
tap library updates.channel
expect library.update is newest 2.2.0
wait 100
tap library updates.now
expect library.update is checking
waitfor library.update is newest 2.2.0
