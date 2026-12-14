# settings: status_mode=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# settings: shortcuts_enabled=1
# rust-only
# keynav_6_page_toolbar on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The page and the toolbar with the keys (issue #526; the starter map's shortcuts on): on a page the keys stay the
# page's (Left and Right turn pages, a controller's A undoes); Tab, or Start, gives the arrows to the toolbar, the
# ring on the pen in use; Enter opens what the ring is on; Esc, Tab again, B or a pen stroke give the page back,
# in the notebook.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
expect focus.kind is page
pentap panel next
wait 120
expect editor.pages is 2
key 105 0
keyup 105 0
wait 120
expect editor.page is 1
key 106 0
keyup 106 0
wait 120
expect editor.page is 2
expect focus.shown is 0
pen line 300 700 600 720 8 0.6 0.7
wait 80
expect editor.strokes is 1
key 304 0 1
keyup 304 0 1
wait 80
expect editor.strokes is 0
# Tab: the toolbar, the ring on the pen in use
key 15 0
keyup 15 0
wait 200
expect focus.toolbar is 1
expect focus.shown is 1
expect focus.surface is editor.toolbar
expect editor.tool is inkpen
expect focus on panel tool-picker
expect focus.unreachable is none
shot 01-toolbar
# the arrows walk the toolbar; Left and Right at its edge still turn pages
key 108 0
keyup 108 0
wait 100
expect focus on panel eraser
key 105 0
keyup 105 0
wait 120
expect editor.page is 1
expect focus.toolbar is 1
# Esc gives the page back, still in the notebook
key 1 0
keyup 1 0
wait 200
expect focus.toolbar is 0
expect focus.shown is 0
expect screen is editor
expect focus.ring is
# Tab again: the ring is on the pen in use again; Tab once more gives the page back
key 15 0
keyup 15 0
wait 200
expect focus.toolbar is 1
expect focus on panel tool-picker
key 15 0
keyup 15 0
wait 200
expect focus.toolbar is 0
# Start: the toolbar; A on the eraser picks it, A on the pen's button picks the pen again; B gives the page back
key 315 0 1
keyup 315 0 1
wait 200
expect focus.toolbar is 1
key 545 0 1
keyup 545 0 1
wait 100
expect focus on panel eraser
key 304 0 1
keyup 304 0 1
wait 300
expect editor.tool is eraser
expect focus.toolbar is 1
shot 02-eraser
key 544 0 1
keyup 544 0 1
key 304 0 1
keyup 304 0 1
wait 300
expect editor.tool is inkpen
key 305 0 1
keyup 305 0 1
wait 300
expect focus.toolbar is 0
expect screen is editor
# a pen stroke leaves the toolbar too
key 15 0
keyup 15 0
wait 200
expect focus.toolbar is 1
pen line 300 900 600 920 8 0.6 0.7
wait 120
expect focus.toolbar is 0
expect editor.strokes is 1
