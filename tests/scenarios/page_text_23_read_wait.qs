# While handwriting is read for Turn into text (issue #405) the page is written on as ever, a strip says that it is read,
# and its Cancel ends it with nothing changed; so does leaving the page. Ink written meanwhile stays.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_READS=Ask_about_the_boat GRIMOIRE_BG_DELAY_MS=2500
clock 1700000000
wait 300
tap library notebook.A
expect editor.page is 1
pen curve 300 560 26 240 0.5 12
wait 100
action select
wait 100
pen down 220 480
pen move 800 470
pen move 1400 480
pen move 1400 640
pen move 800 650
pen move 220 640
pen up 215 500
wait 100
expect editor.sel_to_text is 1
tap panel select.to-text
wait 100
expect editor.reading is 1
expect editor.sel_to_text is 0
wait 900
expect editor.reading is 2
expect editor.screen_composed is 1
shot 01-reading
tap panel reading.cancel
wait 200
expect editor.reading is 0
expect editor.sel_to_text is 1
expect editor.strokes is 1
wait 3000
expect editor.strokes is 1
expect editor.pagetext.boxes is
expect editor.screen_composed is 1
shot 02-cancelled
# asked again, and the page written on meanwhile
tap panel select.to-text
wait 100
tap panel select.done
wait 100
expect editor.select is off
expect editor.reading is 1
pen curve 300 1200 26 240 0.5 12
wait 3400
expect editor.reading is 0
expect editor.strokes is 1
expect editor.pagetext.lines.1 is Ask about the boat
expect editor.select is off
expect editor.live_matches_render is 1
expect editor.screen_composed is 1
shot 03-written-meanwhile
# leaving the page ends one
action undo
wait 200
expect editor.strokes is 2
action select
wait 100
pen down 220 480
pen move 800 470
pen move 1400 480
pen move 1400 640
pen move 800 650
pen move 220 640
pen up 215 500
wait 100
tap panel select.to-text
wait 100
expect editor.reading is 1
action next-page
wait 300
expect editor.page is 2
expect editor.reading is 0
wait 3000
action previous-page
wait 300
expect editor.strokes is 2
expect editor.pagetext.boxes is
quit
