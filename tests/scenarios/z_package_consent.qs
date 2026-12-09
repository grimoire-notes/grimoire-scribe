# settings: status_mode=1
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_URL=https://store.test/index.json PATH=tests/store-curl:/usr/bin:/bin
# copy: tests/fixtures/widgetpkg .
# generate: tests/store_consent.py
# Package consent (issue #426): Timer 1.0.0 is installed from another source (example.org), with saved data, and
# the Store's signed catalog offers Timer 1.1.0. Update fetches its manifest, and the trust page says what the
# install changes before anything is installed: where it comes from and what it may do, that it replaces a package
# of the same id from another source, and that the saved data there is that source's and is deleted. Not now
# leaves the installed one as it was; Install then installs it, without the other source's data.
wait 600
tap library app.store
waitfor library.store.view is list
expect library.store.packages is 2
tap library store.package.com.example.timer
waitfor library.store.view is detail
tap library store.install
waitfor library.store.view is trust
expect library.store.consent has Source: store.test/packages/com.example.timer
expect library.store.consent has It may: draw in its frame over your notebook, keep its own saved data.
expect library.store.consent has It replaces a package of the same id from another source (example.org).
expect library.store.consent has The saved data already there is another source's: it is deleted.
shot 01-consent
tap library store.back
wait 300
expect library.store.package.com.example.timer is 1.0.0
expect library.store.package.com.example.timer.state is kept
tap library store.install
waitfor library.store.view is trust
tap library store.trust
waitfor library.store.package.com.example.timer is 1.1.0
expect library.store.package.com.example.timer.state is none
shot 02-installed
tap library store.close
wait 300
expect library.sheet is none
