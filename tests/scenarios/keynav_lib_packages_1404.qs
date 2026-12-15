# settings: status_mode=1
# settings: gestures=0
# rust-only
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_CHECK_FOCUS=1
# copy: tests/fixtures/apppkg .
# copy: tests/fixtures/package-store .
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_packages on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The app package manager by the keys (issue #526): the ring starts on the list's first package (not
# Update all), a package's page starts on Settings..., Remove is reached by Down and its question never
# starts on an answer; Esc goes back a page at a time to the All apps page.
wait 300
tap library apps
wait 200
tap library apps.manage
wait 400
expect editor.packages.open is 1
expect focus.surface is packages
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus.id is 2:0
shot 01-list
key 103 0
keyup 103 0
wait 100
expect focus.id is 111:0
key 108 0
keyup 108 0
key 28 0
keyup 28 0
wait 300
expect focus.id is 116:0
shot 02-detail
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus.id is 102:0
key 28 0
keyup 28 0
wait 300
expect focus.id is 101:0
expect focus.count is 4
expect editor.package.com.example.fixture is 1.0.0
shot 03-remove-asks
# (Esc is the page's Back arrow: the question's back to the list, as the arrow goes)
key 1 0
keyup 1 0
wait 300
expect focus.id is 2:0
expect editor.package.com.example.fixture is 1.0.0
key 1 0
keyup 1 0
wait 300
expect editor.packages.open is 0
expect library.sheet is 301
expect library.ui_has.apps.manage is 1
expect editor.package.com.example.fixture is 1.0.0
