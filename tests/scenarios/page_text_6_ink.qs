# Ink and typed text on one page (issue #405): the text lies over all ink, drawn while the pen goes over it too; an
# eraser, white ink and the lasso leave it whole, and an eraser over text alone is no step of undo.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
pentap panel next
expect editor.page is 2
tool highlighter
pen line 230 560 1500 560 30 0.8 0.8
tool ballpoint
pagetext box 20 44 120 size=7 :: Low water at noon
wait 100
expect editor.live_matches_render is 1
# over it: the text is on top while the pen is still down
pen down 240 520 0.7
pen move 600 600 0.7
pen move 1000 540 0.7
wait 50
shot 01-pen-down
pen move 1400 600 0.7
pen up 1400 600
wait 900
expect editor.strokes is 2
expect editor.live_matches_render is 1
shot 02-over-and-under
# white ink through it, and the precise eraser: the ink goes, the words stay
action white
pen line 260 560 1300 560 30 0.9 0.9
wait 900
expect editor.strokes is 3
expect editor.pagetext.lines.1 is Low water at noon
expect editor.live_matches_render is 1
shot 03-white-ink
action white
pagetext box 20 120 120 size=7 :: Nothing under these words
wait 100
action white
pen line 260 1520 1000 1520 30 0.9 0.9
wait 900
expect editor.strokes is 3
expect editor.undo_kind is text
expect editor.live_matches_render is 1
action white
eraser line 260 560 1300 560 30 0.9 0.9
wait 900
expect editor.pagetext.boxes is 1,2
expect editor.live_matches_render is 1
shot 04-erased
action undo
action undo
action undo
wait 300
expect editor.live_matches_render is 1
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.page is 2
expect editor.live_matches_render is 1
shot 05-reopened
quit
