# settings: status_mode=1
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1
# copy: tests/fixtures/apppkg .
# copy: tests/fixtures/pkg-kept .
# copy: tests/fixtures/package-store .
# Uninstall asks what becomes of the saved data (issue #426): Fixture App is installed with saved data. Uninstall
# offers "Uninstall and delete its data" first, "Uninstall, keep its data" and Cancel. Keep removes the app and
# leaves its data, which only a later install from the same source takes back; nothing is left behind unchosen.
wait 300
tap library app.store
waitfor library.store.view is list
tap library store.package.com.example.fixture
waitfor library.store.view is detail
expect library.store.package.com.example.fixture is 1.0.0
expect library.store.package.com.example.fixture.state is kept
tap library store.uninstall
waitfor library.store.view is remove
wait 100
shot 01-uninstall-choice
tap library store.back
waitfor library.store.view is detail
expect library.store.package.com.example.fixture is 1.0.0
tap library store.uninstall
waitfor library.store.view is remove
tap library store.uninstall-keep
waitfor library.store.package.com.example.fixture is none
expect library.store.package.com.example.fixture.state is kept
wait 100
shot 02-kept
tap library store.close
wait 300
expect library.sheet is none
