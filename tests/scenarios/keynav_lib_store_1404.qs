# settings: status_mode=1
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_CHECK_FOCUS=1
# generate: tests/store_many_packages.py 20
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_store on the 1404x1872 screen (two columns, three rows a screen), every shot checked by
# GRIMOIRE_CHECK_FOCUS (issue #526).
# The Package Store with the keys (issue #526): the first arrow shows the ring on the list's first card; Down past the
# screen's last row turns to the next screen (the ring on its first row, in the same column) and Up past its first
# comes back; Enter opens a package, the ring on Install; Esc comes back to the list, the ring on the package's card,
# and Esc again leaves the Store. Every shot is checked by GRIMOIRE_CHECK_FOCUS.
wait 300
tap library app.store
waitfor library.store.view is list
expect focus.surface is store
expect library.store.page is 0
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus on library store.package.com.example.p00
shot 01-list
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus on library store.package.com.example.p04
key 108 0
keyup 108 0
wait 300
expect library.store.page is 1
expect focus on library store.package.com.example.p06
shot 02-next-screen
key 103 0
keyup 103 0
wait 300
expect library.store.page is 0
expect focus on library store.package.com.example.p04
key 28 0
keyup 28 0
wait 400
expect library.store.view is detail
expect focus on library store.install
shot 03-detail
key 1 0
keyup 1 0
wait 300
expect library.store.view is list
expect focus on library store.package.com.example.p04
key 1 0
keyup 1 0
wait 300
expect library.sheet is none
