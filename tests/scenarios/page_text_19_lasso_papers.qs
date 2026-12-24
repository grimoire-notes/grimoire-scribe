# Typed text the lasso moves (issue #405) lies on the paper's rules where there are any; scaled, its letters go with its
# width, so its lines break where they did; one that filled a layout's region fills it no more. A turn, Apply pen and
# Save sticker are the ink's alone: the text beside it stays as it is.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_TODAY=2027-02-04
clock 1700000000
wait 300
tap library notebook.A
expect editor.page is 1
# on the rules
pagetext new 30 60 :: Oats, **rye** and barley\nfor the mill
expect editor.pagetext.baselines.1 is 754,838
action select
wait 100
pen down 300 620
pen move 700 600
pen move 1150 620
pen move 1170 800
pen move 1150 980
pen move 700 990
pen move 300 980
pen up 295 640
wait 100
expect editor.sel_text is 1
pen down 600 760
pen move 640 860
pen move 700 1000
pen move 707 1090
pen up 707 1090
wait 200
expect editor.pagetext.baselines.1 is 1089,1173
expect editor.live_matches_render is 1
expect editor.screen_composed is 1
shot 01-rules
action undo
wait 200
expect editor.pagetext.baselines.1 is 754,838
expect editor.live_matches_render is 1
# larger, with the ink beside it
tap panel select.done
wait 100
pentap panel next
wait 200
expect editor.page is 2
pagetext box 30 60 60 size=5 :: What the tide leaves on the long beach
pen line 1100 760 1100 980 30 0.6
wait 100
expect editor.strokes is 1
action select
wait 100
expect editor.pagetext.lines.1 is What the tide leaves on | the long beach
pen down 300 640
pen move 700 620
pen move 1180 640
pen move 1190 800
pen move 1180 1080
pen move 700 1100
pen move 300 1080
pen up 295 660
wait 100
expect editor.selected is 1
expect editor.sel_text is 1
expect editor.sel_box is 354 718 755 268
shot 02-before
# a quarter turn: the ink's, in its own place
tap panel select.rotate-right
wait 200
expect editor.pagetext.box.1 has 354,709,709,
expect editor.sel_turn is right
expect editor.live_matches_render is 1
shot 03-turned
action undo
wait 200
expect editor.live_matches_render is 1
pen down 300 640
pen move 700 620
pen move 1180 640
pen move 1190 800
pen move 1180 1080
pen move 700 1100
pen move 300 1080
pen up 295 660
wait 100
pen down 1115 1000
pen move 1300 1100
pen move 1480 1200
pen up 1480 1200
wait 200
expect editor.pagetext.lines.1 is What the tide leaves on | the long beach
expect editor.pagetext.box.1 is 355,704,1083,244 90.2 atkinson left 0 0.0
expect editor.live_matches_render is 1
expect editor.screen_composed is 1
shot 04-larger
action undo
wait 200
expect editor.pagetext.box.1 has 354,709,709,
expect editor.live_matches_render is 1
# a layout's region: left for good
tap panel select.done
wait 100
pentap panel next
wait 200
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
pentap panel layout.start
wait 200
pentap panel layout.preset.daily
wait 200
pentap panel layout.done
wait 400
pagetext new 100 42 :: Tar for the ladder\nLetter to the ferry
action select
wait 100
expect editor.pagetext.box.1 has 7.0
pen down 850 380
pen move 1200 370
pen move 1600 380
pen move 1610 480
pen move 1600 640
pen move 1200 650
pen move 850 640
pen up 845 400
wait 100
expect editor.sel_text is 1
pen down 1000 460
pen move 900 560
pen move 760 700
pen move 700 800
pen up 700 800
wait 200
expect editor.pagetext.box.1 has 0.0
expect editor.live_matches_render is 1
expect editor.screen_composed is 1
shot 05-out
action undo
wait 200
expect editor.pagetext.box.1 has 7.0
expect editor.live_matches_render is 1
quit
