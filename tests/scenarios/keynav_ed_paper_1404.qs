# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_paper on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The Paper sheet with a controller (issue #526): the first press shows the ring on the page's paper; the D-pad
# walks the papers and the rows under them; A picks the paper the ring is on (the sheet closes); B closes it with
# the paper as it was. Its Cancel is never the ring's first place.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
expect editor.paper is 5
pentap panel paper
wait 200
expect editor.modal is paper
expect focus.surface is editor.paper
expect focus.shown is 0
key 545 0 1
keyup 545 0 1
wait 150
expect focus.shown is 1
expect focus on panel paper.5
expect focus.unreachable is none
shot 01-paper
key 547 0 1
keyup 547 0 1
wait 150
expect focus on panel paper.6
key 304 0 1
keyup 304 0 1
wait 300
expect editor.modal is none
expect editor.paper is 6
# B: closed, the paper as it was
pentap panel paper
wait 200
key 545 0 1
keyup 545 0 1
wait 150
expect focus on panel paper.6
key 545 0 1
keyup 545 0 1
wait 150
key 547 0 1
keyup 547 0 1
wait 150
shot 02-moved
key 305 0 1
keyup 305 0 1
wait 300
expect editor.modal is none
expect editor.paper is 6
