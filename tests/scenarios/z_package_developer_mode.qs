# settings: status_mode=1
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1
# copy: tests/fixtures/package-store .
# copy: tests/fixtures/pkg-import .
# Developer mode (issue #426), off by default: installs from a repository address and from the packages/import
# folder need it. With it off, a package left in packages/import is not installed, and the Store says where to turn
# Developer mode on; Settings > System turns it on, and the Store then offers the package on its trust page, its
# source the import folder, and installs it only when Install is tapped.
wait 300
tap library app.store
wait 400
expect library.store.view is list
expect library.store.developer is 0
expect library.store.dev.queue is 0
expect library.store.dev.note has Turn on Developer mode
expect library.store.package.com.example.fixture is none
shot 01-developer-off
tap library store.close
wait 300
tap library settings
wait 200
tap library settings.cat.5
wait 200
tap library developer
wait 300
expect library.ui_has.developer is 1
tap library done
wait 300
expect library.sheet is none
tap library app.store
wait 400
expect library.store.developer is 1
expect library.store.view is trust
expect library.store.consent has Source: the packages/import folder on this Kindle (developer)
expect library.store.package.com.example.fixture is none
shot 02-import-offered
tap library store.trust
wait 500
expect library.store.package.com.example.fixture is 1.0.0
tap library store.close
wait 300
expect library.sheet is none
