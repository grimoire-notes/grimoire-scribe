# On a small screen the lasso's bar is wider than the room beside the toolbar and lies over it: a tap on its Done is
# Done's, not the toolbar's Undo under it.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_SIZE=1236x1648
clock 1700000000
wait 300
tap library notebook.A
expect editor.page is 1
pen curve 200 500 20 160 0.5 9
wait 100
expect editor.strokes is 1
action select
wait 100
pen down 140 440
pen move 600 430
pen move 1000 440
pen move 1010 540
pen move 1000 620
pen move 600 630
pen move 140 620
pen up 136 460
wait 100
expect editor.select is selected
shot 01-bar
tap panel select.done
wait 200
expect editor.select is off
expect editor.strokes is 1
expect editor.screen_composed is 1
quit
