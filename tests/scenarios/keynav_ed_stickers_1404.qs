# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_stickers on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The Stickers sheet and the pixel editor with the keys (issue #526): the sheet's ring starts on its first sticker;
# the arrows walk the stickers, the header and the bottom row (Cancel never first); Esc closes it. New pixel art:
# the pixel editor's ring starts on the tool in use, its greyed Undo, Redo and Clear passed by; Esc closes it.
clock 1700000000
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
pentap panel tool-picker
wait 200
pentap panel picker.stickers
wait 200
expect stickers.sheet is 1
waitfor stickers.ready is 5
expect focus.surface is editor.stickers
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
expect focus on panel stickers.tile.0
expect focus.unreachable is none
shot 01-stickers
key 106 0
keyup 106 0
wait 150
expect focus on panel stickers.tile.1
key 1 0
keyup 1 0
wait 300
expect stickers.sheet is 0
expect editor.modal is none
# New pixel art, from the sheet's header
pentap panel tool-picker
wait 200
pentap panel picker.stickers
wait 200
waitfor stickers.ready is 5
key 108 0
keyup 108 0
wait 150
key 103 0
keyup 103 0
wait 150
expect focus on panel stickers.pixel
key 28 0
keyup 28 0
wait 300
expect pixel.open is 1
expect focus.surface is editor.pixel
expect focus on panel pixel.tool.pencil
expect focus.unreachable is none
shot 02-pixel
key 108 0
keyup 108 0
wait 150
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
shot 03-pixel-moved
key 1 0
keyup 1 0
wait 300
expect pixel.open is 0
