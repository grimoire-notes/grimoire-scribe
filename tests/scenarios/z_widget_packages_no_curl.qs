# settings: status_mode=1
# rust-only
# settings: developer=1
# (Developer mode on: Install from repository... is offered only with it, issue #426)
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1 GRIMOIRE_SIM_DEVICE_NAME=Slate PATH=tests/no-curl:/usr/bin:/bin
# A repository install where no curl can be started, on a platform whose device has a name of its own
# (sys_device_name; i18n.rs, the device's name): the error view's text is looked up, so it names that device, and
# curl's exit status follows it as it is. (tests/no-curl/curl ends as a program that is not there does. A PATH with
# no curl at all would not do: the system's own is started by its absolute path then, #422.)
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 300
expect screen is editor
tap panel widgets
wait 300
tap panel widgets.manage
wait 400
expect editor.packages.open is 1
expect editor.packages.status is
tap panel packages.install
wait 400
# a/b on the keyboard: a, the symbols page, /, back to the letters, b, then Done installs.
tap 221 2045
wait 100
tap 570 2365
wait 100
tap 1549 2045
wait 100
tap 570 2365
wait 100
tap 1101 2205
wait 100
tap 1685 2365
waitfor editor.packages.status has curl
expect editor.packages.view is error
expect editor.packages.status is The Slate has no curl to fetch packages with. (curl exited 127).
shot 01-no-curl-on-a-slate
quit
