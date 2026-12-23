# Undo and redo of typed text (issue #405): a visit to a box is one step, with ink steps between; Clear page takes the
# text with the ink; a page left and come back to undoes as ink does; and what is on screen is a fresh drawing's each
# time. The links go back and forth with their words.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.page is 1
pagetext new 14 40 :: Milk and [Tides](grimoire:n:A:p2)
expect editor.undo_kind is text
expect editor.links is 1 1
pen line 300 900 1200 1000 30 0.6 0.6
wait 100
expect editor.strokes is 1
pagetext set 1 :: Milk, bread and nothing else
expect editor.links is 0 0
expect editor.pagetext.lines.1 is Milk, bread and nothing else
action undo
wait 100
expect editor.pagetext.lines.1 is Milk and [Tides](grimoire:n:A:p2)
expect editor.links is 1 1
expect editor.strokes is 1
expect editor.live_matches_render is 1
action undo
wait 100
expect editor.strokes is 0
expect editor.pagetext.boxes is 1
expect editor.live_matches_render is 1
action undo
wait 100
expect editor.pagetext.boxes is
expect editor.links is 0 0
expect editor.live_matches_render is 1
action redo
action redo
action redo
wait 100
expect editor.pagetext.lines.1 is Milk, bread and nothing else
expect editor.strokes is 1
expect editor.links is 0 0
expect editor.live_matches_render is 1
action undo
wait 100
expect editor.links is 1 1
# a page left and come back to
pentap panel next
pagetext new 20 40 :: Another page
pentap panel previous
wait 200
expect editor.page is 1
expect editor.live_matches_render is 1
action redo
wait 100
expect editor.pagetext.lines.1 is Milk, bread and nothing else
action undo
wait 100
# clear page: the text, the ink and the links, one step
action clear-page
wait 200
expect editor.pagetext.boxes is
expect editor.strokes is 0
expect editor.links is 0 0
expect editor.live_matches_render is 1
action undo
wait 200
expect editor.pagetext.lines.1 is Milk and [Tides](grimoire:n:A:p2)
expect editor.strokes is 1
expect editor.links is 1 1
expect editor.live_matches_render is 1
shot 01-back
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.page is 1
expect editor.pagetext.lines.1 is Milk and [Tides](grimoire:n:A:p2)
expect editor.links is 1 1
expect editor.pagetext.ini has text.1=
expect editor.live_matches_render is 1
quit
