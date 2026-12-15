# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# copy: tests/fixtures/widgetruns .
# keynav_ed_widgets on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The widgets popup with the keys (issue #526): from the toolbar, Enter on its button opens it; the arrows walk the
# widgets and Manage widgets...; Esc closes it; Enter on a widget places it.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
pentap panel widgets
wait 300
expect focus.surface is editor.widgets
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
expect focus.unreachable is none
shot 01-widgets
key 1 0
keyup 1 0
wait 300
expect focus.kind is page
pentap panel widgets
wait 300
key 108 0
keyup 108 0
wait 150
key 28 0
keyup 28 0
wait 400
expect editor.modal is none
expect editor.widgets is 1 test.runs.loop
