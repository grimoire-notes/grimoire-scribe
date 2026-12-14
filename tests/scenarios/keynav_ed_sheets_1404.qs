# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_sheets on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The paper sheet's own sheets with the keys (issue #526): Templates (More...), the Custom music builder and the
# Display sheet each get the ring on the first press, every place on them in reach, and Esc closes each (back
# to the paper sheet from the first two).
clock 1700000000
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
pentap panel paper
wait 200
pentap panel paper.more
wait 300
expect editor.modal is templates
expect focus.surface is editor.templates
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
expect focus.unreachable is none
shot 01-templates
key 1 0
keyup 1 0
wait 300
expect editor.modal is paper
pentap panel paper.custom
wait 300
expect editor.modal is music
expect focus.surface is editor.music
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
expect focus.unreachable is none
shot 02-music
key 1 0
keyup 1 0
wait 300
expect editor.modal is none
action display
wait 300
expect editor.modal is display
expect focus.surface is editor.display
key 545 0 1
keyup 545 0 1
wait 150
expect focus.shown is 1
expect focus.unreachable is none
shot 03-display
key 305 0 1
keyup 305 0 1
wait 300
expect editor.modal is none
