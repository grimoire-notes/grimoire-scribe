# Turn into text on the lasso's bar (issue #405): the selected handwriting is read in the background and typed text stands
# in its place, one undo step; ink that is not writing stays. What the lines read as is given to the runner.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_READS=Ask_about_the_boat|then_ring_the_pier
clock 1700000000
wait 300
tap library notebook.A
expect editor.page is 1
# two written lines on the rules, and a long rule under them
pen curve 300 560 26 240 0.5 12
pen curve 300 660 26 200 0.5 9
pen line 280 780 1200 782 40 0.6
wait 100
expect editor.strokes is 3
action select
wait 100
pen down 220 480
pen move 800 470
pen move 1400 480
pen move 1420 700
pen move 1400 860
pen move 800 870
pen move 220 860
pen move 210 700
pen up 215 500
wait 100
expect editor.select is selected
expect editor.selected is 3
expect editor.sel_to_text is 1
shot 01-bar
tap panel select.to-text
wait 700
expect editor.reading is 0
expect editor.strokes is 1
expect editor.pagetext.boxes is 1
expect editor.pagetext.lines.1 is Ask about the boat | then ring the pier
expect editor.undo_kind is lasso
expect editor.live_matches_render is 1
# the selection is the text now
expect editor.select is selected
expect editor.sel_text is 1
expect editor.selected is 0
expect editor.sel_to_text is -
expect editor.screen_composed is 1
shot 02-text
action undo
wait 200
expect editor.strokes is 3
expect editor.pagetext.boxes is
expect editor.live_matches_render is 1
action redo
wait 200
expect editor.strokes is 1
expect editor.pagetext.boxes is 1
expect editor.live_matches_render is 1
quit
