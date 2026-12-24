# The lasso takes typed text with ink (issue #405): a box is taken by its words, never by what is empty of its frame; ink
# and boxes move, grow, are copied, cut, pasted and deleted together, one undo step each, and the links in the text go
# along. The page drawn live equals a fresh drawing after every step.
# rust-only
# generate: tests/page_text_fixture.py
clock 1700000000
wait 300
tap library notebook.A
pentap panel next
expect editor.page is 2
pagetext box 30 60 110 size=5 :: The [long pier](grimoire:n:B:p2) at noon\nand the boats
pagetext box 30 150 110 size=5 :: Left where it is
pen line 400 1000 700 1000 30 0.6
wait 100
expect editor.strokes is 1
expect editor.pagetext.box.1 has 354,709,1300,
expect editor.pagetext.links is 1/1
action select
wait 100
expect editor.select is armed
# round the empty right side of its frame: nothing
pen down 1300 660
pen move 1500 650
pen move 1700 660
pen move 1710 780
pen move 1700 920
pen move 1500 930
pen move 1300 920
pen up 1300 670
wait 100
expect editor.select is armed
expect toast has Nothing to select
# its words and the line under them: each shows what the lasso would take before the lift
pen down 300 640
pen move 700 620
pen move 1050 640
pen move 1070 800
pen move 1050 1080
pen move 700 1100
pen move 300 1080
pen move 290 900
wait 200
expect editor.sel_text is 1
shot 01-lasso
pen up 295 660
wait 100
expect editor.select is selected
expect editor.selected is 1
expect editor.sel_text is 1
shot 02-selected
# moved: one step for all of it
pen down 600 960
pen move 650 1060
pen move 700 1160
pen move 700 1360
pen up 700 1360
wait 200
expect editor.undo_kind is lasso
expect editor.pagetext.box.1 has 454,1109,1300,
expect editor.pagetext.links is 1/1
expect editor.live_matches_render is 1
expect editor.select is selected
expect editor.screen_composed is 1
shot 03-moved
action undo
wait 200
expect editor.pagetext.box.1 has 354,709,1300,
expect editor.live_matches_render is 1
action redo
wait 200
expect editor.pagetext.box.1 has 454,1109,1300,
expect editor.live_matches_render is 1
action undo
wait 200
# text alone: no second row in its bar
pen down 300 640
pen move 700 620
pen move 1050 640
pen move 1070 800
pen move 1050 920
pen move 700 930
pen move 300 920
pen up 295 660
wait 100
expect editor.selected is 0
expect editor.sel_text is 1
expect editor.sel_turns is
shot 04-text-alone
tap panel select.copy
wait 100
tap panel select.paste
wait 200
expect editor.pagetext.boxes is 1,2,3
expect editor.sel_text is 3
expect editor.pagetext.box.3 has 389,744,1300,
expect editor.pagetext.links is 2/2
expect editor.live_matches_render is 1
expect editor.screen_composed is 1
shot 05-pasted
tap panel select.delete
wait 200
expect editor.pagetext.boxes is 1,2
expect editor.pagetext.links is 1/1
expect editor.live_matches_render is 1
action undo
wait 200
expect editor.pagetext.boxes is 1,2,3
expect editor.pagetext.links is 2/2
action undo
wait 200
expect editor.pagetext.boxes is 1,2
expect editor.live_matches_render is 1
# cut with the ink, and pasted into another notebook
pen down 300 640
pen move 700 620
pen move 1050 640
pen move 1070 800
pen move 1050 1080
pen move 700 1100
pen move 300 1080
pen move 290 900
pen up 295 660
wait 100
tap panel select.cut
wait 200
expect editor.strokes is 0
expect editor.pagetext.boxes is 2
expect editor.live_matches_render is 1
tap panel library
wait 300
tap library notebook.B
wait 300
expect editor.page is 1
action select
wait 100
tap panel select.paste
wait 200
expect editor.strokes is 1
expect editor.pagetext.boxes is 1
expect editor.pagetext.box.1 has 354,709,1300,
expect editor.pagetext.lines.1 is The [long pier](grimoire:n:B:p2) at noon | and the boats
expect editor.pagetext.links is 1/1
expect editor.live_matches_render is 1
shot 06-elsewhere
quit
