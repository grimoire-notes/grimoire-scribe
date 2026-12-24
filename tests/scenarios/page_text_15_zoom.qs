# The Text tool on a page that is zoomed in, moved, sideways, or of another size than the screen (issue #405): the caret
# comes at the letter tapped, what is typed shows there, and the page is where it was when the box is left. A page that is
# read only takes no text and says why.
# rust-only
# generate: tests/page_text_newer_fixture.py
wait 300
hid attach key Desk Keys
tap library notebook.C
expect editor.page is 1
action tool:text
pen leave
wait 1100
tap 300 600
wait 300
key 20 2
keyup 20 2
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 48 0
keyup 48 0
key 24 0
keyup 24 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 31 0
keyup 31 0
key 57 0
keyup 57 0
key 34 0
keyup 34 0
key 24 0
keyup 24 0
key 57 0
keyup 57 0
key 24 0
keyup 24 0
key 22 0
keyup 22 0
key 20 0
keyup 20 0
key 57 0
keyup 57 0
key 48 0
keyup 48 0
key 18 0
keyup 18 0
key 33 0
keyup 33 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 31 0
keyup 31 0
key 23 0
keyup 23 0
key 45 0
keyup 45 0
key 57 0
keyup 57 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 32 0
keyup 32 0
key 57 0
keyup 57 0
key 46 0
keyup 46 0
key 24 0
keyup 24 0
key 50 0
keyup 50 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 48 0
keyup 48 0
key 30 0
keyup 30 0
key 46 0
keyup 46 0
key 37 0
keyup 37 0
key 57 0
keyup 57 0
key 17 0
keyup 17 0
key 23 0
keyup 23 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 57 0
keyup 57 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 20 0
keyup 20 0
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 52 0
keyup 52 0
wait 100
key 1 0
keyup 1 0
wait 300
expect editor.pagetext.boxes is 1
expect editor.live_matches_render is 1
action zoom-in
action zoom-in
wait 300
expect editor.zoom not 1.00
pen leave
wait 1100
tap panel text.1.line.0
wait 300
expect editor.texttool.typing is 1
key 107 0
keyup 107 0
key 57 0
keyup 57 0
key 49 2
keyup 49 2
key 24 0
keyup 24 0
key 17 0
keyup 17 0
wait 100
expect editor.texttool.text is The boats go out before six and come back with the tide. Now
wait 1200
shot 01-zoomed
key 102 0
keyup 102 0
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
key 52 0
keyup 52 0
key 57 0
keyup 57 0
wait 1200
shot 02-start
key 1 0
keyup 1 0
wait 300
expect editor.live_matches_render is 1
action fit-page
wait 300
expect editor.zoom is 1.00
# sideways
rotate 1
wait 400
pen leave
wait 1100
tap panel text.1.line.0
wait 300
expect editor.texttool.typing is 1
key 107 1
keyup 107 1
key 51 0
keyup 51 0
key 57 0
keyup 57 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
wait 1200
expect editor.texttool.text has tide. Now, then
shot 03-sideways
key 1 0
keyup 1 0
wait 300
rotate 0
wait 400
expect editor.live_matches_render is 1
# read only
pentap panel next
expect editor.page is 2
wait 300
pen leave
wait 1100
wait 2500
tap 300 600
wait 200
expect editor.texttool.typing is
expect toast has newer version
shot 04-read-only
pentap 300 900
wait 200
expect editor.texttool.typing is
drag pen 300 1300 1000 1310 8
wait 200
expect editor.texttool.typing is
expect editor.pagetext.boxes is
