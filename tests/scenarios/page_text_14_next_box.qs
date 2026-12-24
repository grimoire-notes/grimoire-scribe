# The next box of typed text starts as the last one was set (issue #405): its size, its face and the side its lines are
# set at are in settings.ini. On a smaller screen the bar takes two rows, every button wide enough for a finger, and in
# Spanish its words fit.
# settings: theme=classic
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_SIZE=1236x1648 GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1
wait 300
hid attach key Desk Keys
tap library notebook.A
pentap panel next
expect editor.page is 2
action tool:text
pen leave
wait 1100
tap 200 500
wait 300
expect editor.texttool.typing is 0
expect editor.texttool.bar.rows is 2
expect editor.texttool.bar.size is 4.2 mm
shot 01-small
key 38 2
keyup 38 2
key 24 0
keyup 24 0
key 17 0
keyup 17 0
key 57 0
keyup 57 0
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
wait 100
tap panel texttool.bar.larger
wait 100
tap panel texttool.bar.face
wait 100
shot 02-faces
tap panel texttool.bar.face.5
wait 100
tap panel texttool.bar.align
wait 1300
expect editor.texttool.bar.size is 5 mm
expect editor.pagetext.box.1 has noto-sans center
shot 03-set
tap panel texttool.bar.done
wait 300
expect editor.live_matches_render is 1
tap 200 1200
wait 300
expect editor.texttool.typing is 0
expect editor.texttool.bar.size is 5 mm
expect editor.texttool.bar.align is center
key 35 2
keyup 35 2
key 23 0
keyup 23 0
key 34 0
keyup 34 0
key 35 0
keyup 35 0
key 57 0
keyup 57 0
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
wait 100
expect editor.pagetext.box.2 has noto-sans center
key 1 0
keyup 1 0
wait 300
expect editor.live_matches_render is 1
expect settings.text_size is 500
expect settings.text_face is 5
expect settings.text_align is 1
# with a selection, and the frame
tap panel text.1.line.0
wait 300
key 30 1
keyup 30 1
wait 1300
shot 04-selected
key 1 0
keyup 1 0
wait 300
