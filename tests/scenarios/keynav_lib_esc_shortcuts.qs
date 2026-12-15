# settings: status_mode=1
# settings: gestures=0
# settings: shortcuts_enabled=1
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1
# generate: tests/store_many_packages.py 20
# copy: tests/fixtures/apppkg .
# Esc with Settings > Shortcuts on (issue #526): the keyboard's Esc then reaches the Library's own dialog keys
# (library_modal_key) before the scheme's back, and is still Back as a controller's B is: a package's page in the
# Store steps back to the list, not out of the Store; the package manager over All apps closes before the page
# under it.
wait 300
tap library app.store
waitfor library.store.view is list
key 108 0
keyup 108 0
wait 100
key 28 0
keyup 28 0
wait 400
expect library.store.view is detail
key 1 0
keyup 1 0
wait 300
expect library.store.view is list
expect library.sheet is store
key 1 0
keyup 1 0
wait 300
expect library.sheet is none
tap library apps
wait 200
tap library apps.manage
wait 400
expect editor.packages.open is 1
expect library.sheet is 301
key 1 0
keyup 1 0
wait 300
expect editor.packages.open is 0
expect library.sheet is 301
key 1 0
keyup 1 0
wait 300
expect library.sheet is none
