# Typed text on a page with a paired keyboard (issue #405): every key does what it does in a text note. The first letter
# from it puts the on-screen keyboard away, and the next box opens without it. Undo in the box goes back a word at a time;
# once it is left the page's undo takes the visit back whole. Esc leaves the box.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
hid attach key Desk Keys
tap library notebook.A
pentap panel next
expect editor.page is 2
action tool:text
pen leave
wait 1100
tap 250 300
wait 300
expect editor.texttool.kb is 1
key 4 2
keyup 4 2
key 57 0
keyup 57 0
key 37 2
keyup 37 2
key 23 0
keyup 23 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
key 19 0
keyup 19 0
key 24 0
keyup 24 0
key 25 0
keyup 25 0
key 18 0
keyup 18 0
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
key 30 0
keyup 30 0
key 57 0
keyup 57 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 50 0
keyup 50 0
key 25 0
keyup 25 0
key 28 0
keyup 28 0
key 12 0
keyup 12 0
key 57 0
keyup 57 0
key 46 0
keyup 46 0
key 35 0
keyup 35 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 20 0
keyup 20 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
key 25 0
keyup 25 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 46 0
keyup 46 0
key 23 0
keyup 23 0
key 38 0
keyup 38 0
wait 200
expect editor.texttool.kb is 0
expect editor.texttool.text is # Kit\nrope and a lamp\n- charts\n- pencil
expect editor.texttool.lines is 4
shot 01-typed
# a list left with Enter on an empty item
key 28 0
keyup 28 0
expect editor.texttool.text has pencil\n- 
key 28 0
keyup 28 0
expect editor.texttool.text is # Kit\nrope and a lamp\n- charts\n- pencil\n
# words, lines, the start and the end; a selection
key 102 1
keyup 102 1
expect editor.texttool.caret is 0
key 108 0
keyup 108 0
key 107 0
keyup 107 0
expect editor.texttool.caret is 21
key 105 3
keyup 105 3
expect editor.texttool.selection is lamp
wait 1200
shot 02-selected
# bold and the slant on it, as Ctrl+B and Ctrl+I in a text note
key 48 1
keyup 48 1
expect editor.texttool.text has a **lamp**\n
key 48 1
keyup 48 1
expect editor.texttool.text has a lamp\n
key 23 1
keyup 23 1
expect editor.texttool.text has a *lamp*\n
# cut and paste
key 23 1
keyup 23 1
key 45 1
keyup 45 1
expect editor.texttool.text has and a \n
key 47 1
keyup 47 1
expect editor.texttool.text has and a lamp\n
# the text's own undo and redo
key 57 0
keyup 57 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 57 0
keyup 57 0
key 20 0
keyup 20 0
key 17 0
keyup 17 0
key 24 0
keyup 24 0
expect editor.texttool.text has lamp or two\n
key 44 1
keyup 44 1
expect editor.texttool.text not lamp or two
key 21 1
keyup 21 1
expect editor.texttool.text has lamp or two\n
wait 1200
expect editor.texttool.took not
shot 03-edited
key 1 0
keyup 1 0
wait 300
expect editor.texttool.typing is
expect editor.pagetext.boxes is 1
expect editor.live_matches_render is 1
shot 04-left
action undo
wait 100
expect editor.pagetext.boxes is
action redo
wait 100
expect editor.pagetext.boxes is 1
# the next box: no keyboard on the screen
tap 250 1500
wait 300
expect editor.texttool.typing is 0
expect editor.texttool.kb is 0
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
expect editor.pagetext.boxes is 1,2
# a held key goes on
key 14 0
wait 900
keyup 14 0
expect editor.texttool.text not Low water
expect editor.texttool.text not Low wate
key 1 0
keyup 1 0
wait 200
expect editor.live_matches_render is 1
# turned: typed in as well
rotate 1
wait 400
tap 900 1300
wait 300
key 31 2
keyup 31 2
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 21 0
keyup 21 0
key 31 0
keyup 31 0
wait 100
expect editor.texttool.text is Sideways
shot 05-sideways
# turned back: still typed in, the caret in sight
rotate 0
wait 400
expect editor.texttool.text is Sideways
key 1 0
keyup 1 0
wait 300
expect editor.texttool.typing is
expect editor.live_matches_render is 1
