# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_quicksize on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Quick sizes with the keys (issue #526): on the toolbar, the Menu key (a controller's X) holds the pen's button,
# which opens its sizes card, the ring on the width in use; the arrows walk the widths; Enter picks one (the card
# closes); Esc closes it with the width as it was.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
key 15 0
keyup 15 0
wait 200
expect focus on panel tool-picker
key 139 0
keyup 139 0
wait 900
expect editor.quicksize is inkpen
expect focus.surface is editor.quicksize
expect focus.shown is 1
expect focus on panel quicksize.2
expect focus.unreachable is none
shot 01-card
key 106 0
keyup 106 0
wait 150
expect focus on panel quicksize.3
key 28 0
keyup 28 0
wait 300
expect editor.quicksize is 0
expect focus.toolbar is 1
# X on a controller, then B: closed, nothing picked
key 307 0 1
keyup 307 0 1
wait 900
expect editor.quicksize is inkpen
expect editor.quicksize.current is 3
expect focus on panel quicksize.3
key 305 0 1
keyup 305 0 1
wait 300
expect editor.quicksize is 0
expect editor.modal is none
