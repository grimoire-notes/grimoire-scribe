# settings: status_mode=1
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_CHECK_FOCUS=1
# copy: tests/fixtures/apppkg .
# copy: tests/fixtures/pkg-kept .
# copy: tests/fixtures/package-store .
# rust-only
# env: GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1
# keynav_lib_store_remove in Spanish, with the fit check (issue #526).
# An installed package's page with the keys (issue #526): Uninstall is never where the ring starts; Enter on it asks
# what becomes of the saved data with the ring on Cancel, never on either Uninstall; Esc goes back to the package,
# nothing removed.
wait 300
tap library app.store
waitfor library.store.view is list
tap library store.package.com.example.fixture
waitfor library.store.view is detail
expect library.store.package.com.example.fixture is 1.0.0
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus on library store.qr
shot 01-detail
key 105 0
keyup 105 0
wait 100
expect focus on library store.uninstall
key 28 0
keyup 28 0
waitfor library.store.view is remove
wait 100
expect focus.id is 802:1
shot 02-remove-asks
key 1 0
keyup 1 0
waitfor library.store.view is detail
expect library.store.package.com.example.fixture is 1.0.0
expect focus on library store.uninstall
