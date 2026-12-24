# What the lasso, Find and Turn into text say in Spanish on a small screen (issue #405): no words cut, the lasso's bar of
# three rows and the strip of a reading on the screen.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_SIZE=1236x1648 GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1 GRIMOIRE_SIM_READS=Pregunta_por_el_barco GRIMOIRE_BG_DELAY_MS=2500
clock 1700000000
wait 300
tap library notebook.A
expect editor.page is 1
pen curve 200 500 20 160 0.5 9
wait 100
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
expect editor.sel_to_text is 1
tap panel select.to-text
wait 1000
expect editor.reading is 2
expect editor.sel_to_text is 0
expect editor.screen_composed is 1
shot 01-reading
wait 3000
expect editor.reading is 0
expect editor.pagetext.lines.1 is Pregunta por el barco
expect editor.screen_composed is 1
tap panel select.done
wait 200
action go-to-page
wait 300
key 48 0
keyup 48 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
wait 900
expect editor.find.1 has Pregunta por el barco
key 45 0
keyup 45 0
wait 900
expect editor.find.1 is Ningún nombre ni texto coincide.
shot 02-nothing
key 14 0
keyup 14 0
wait 900
key 28 0
keyup 28 0
wait 300
expect editor.found is 1 of 1
expect editor.screen_composed is 1
shot 03-found
quit
