# The bar over a box typed in (issue #405): its buttons show what is true at the caret, and what they do is markdown in
# the text, or the box's own size, face and side. Bold with nothing selected takes the word. The keyboard is put away and
# brought back from it, and Done leaves the box.
# settings: theme=gothic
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
tap 250 700
wait 300
expect editor.texttool.bar.rows is 1
expect editor.texttool.bar.size is 4.2 mm
expect editor.texttool.bar.heading is H
expect editor.texttool.bar.bold is B
expect editor.texttool.bar.align is left
expect editor.texttool.bar.keys is *keys
shot 01-bar
key 35 2
keyup 35 2
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 48 0
keyup 48 0
key 24 0
keyup 24 0
key 22 0
keyup 22 0
key 19 0
keyup 19 0
key 57 0
keyup 57 0
key 32 0
keyup 32 0
key 30 0
keyup 30 0
key 21 0
keyup 21 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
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
wait 100
expect editor.texttool.kb is 0
expect editor.texttool.bar.keys is keys
# bold: the word at the caret, and again back
tap panel texttool.bar.bold
wait 100
expect editor.texttool.text has before **six**
expect editor.texttool.bar.bold is *B
tap panel texttool.bar.italic
wait 100
expect editor.texttool.bar.italic is *I
tap panel texttool.bar.italic
wait 100
tap panel texttool.bar.bold
wait 100
expect editor.texttool.text is Harbour days\nThe boats go out before six
expect editor.texttool.bar.bold is B
# headings, one after the other
key 103 0
keyup 103 0
tap panel texttool.bar.heading
wait 50
expect editor.texttool.text has # Harbour days\n
expect editor.texttool.bar.heading is *H1
tap panel texttool.bar.heading
wait 50
expect editor.texttool.bar.heading is *H2
tap panel texttool.bar.heading
wait 50
expect editor.texttool.bar.heading is *H3
expect editor.texttool.text has ### Harbour days\n
tap panel texttool.bar.heading
wait 50
expect editor.texttool.bar.heading is H
expect editor.texttool.text is Harbour days\nThe boats go out before six
# a list and tasks, of the lines selected
key 107 1
keyup 107 1
key 28 0
keyup 28 0
key 23 0
keyup 23 0
key 46 0
keyup 46 0
key 18 0
keyup 18 0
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
key 103 2
keyup 103 2
tap panel texttool.bar.list
wait 50
expect editor.texttool.text has \n- ice\n- rope
expect editor.texttool.bar.list is *list
tap panel texttool.bar.task
wait 50
expect editor.texttool.text has \n- [ ] ice\n- [ ] rope
expect editor.texttool.bar.task is *task
expect editor.texttool.bar.list is list
tap panel texttool.bar.task
wait 50
expect editor.texttool.text has \nice\nrope
# each is one step of the text's own undo
key 44 1
keyup 44 1
expect editor.texttool.text has \n- [ ] ice\n- [ ] rope
# the same from a paired keyboard
key 44 1
keyup 44 1
key 3 1
keyup 3 1
expect editor.texttool.text has ## ice
key 11 1
keyup 11 1
expect editor.texttool.text has \nice
key 38 1
keyup 38 1
expect editor.texttool.text has \n- ice
key 38 3
keyup 38 3
expect editor.texttool.text has \n- [ ] ice
key 38 3
keyup 38 3
expect editor.texttool.text has \nice
# the size: up and down, the box's own
tap panel texttool.bar.larger
wait 100
expect editor.texttool.bar.size is 5 mm
tap panel texttool.bar.larger
wait 100
expect editor.texttool.bar.size is 6 mm
tap panel texttool.bar.smaller
tap panel texttool.bar.smaller
tap panel texttool.bar.smaller
wait 100
expect editor.texttool.bar.size is 3.6 mm
tap panel texttool.bar.larger
wait 100
expect editor.texttool.bar.size is 4.2 mm
# the face: its list, a tap beside it closes it
tap panel texttool.bar.face
wait 100
expect editor.texttool.bar.faces is 1
shot 02-faces
tap 1500 2200
wait 100
expect editor.texttool.bar.faces is 0
expect editor.texttool.typing is 1
tap panel texttool.bar.face
wait 100
tap panel texttool.bar.face.1
wait 100
expect editor.texttool.bar.faces is 0
expect editor.pagetext.box.1 has literata
# the side the lines are set at
tap panel texttool.bar.align
wait 50
expect editor.pagetext.box.1 has literata center
tap panel texttool.bar.align
wait 50
expect editor.pagetext.box.1 has literata right
tap panel texttool.bar.align
wait 50
expect editor.pagetext.box.1 has literata left
# the keyboard back, and away
tap panel texttool.bar.keys
wait 100
expect editor.texttool.kb is 1
tap panel texttool.bar.keys
wait 100
expect editor.texttool.kb is 0
# with the clock's bar gone it is at the top of the screen, where a finger's tap is still its own
tap 900 30
wait 300
expect status.visible is 0
tap panel texttool.bar.bold
wait 100
expect editor.texttool.bar.bold is *B
tap panel texttool.bar.bold
wait 100
expect editor.texttool.bar.bold is B
expect status.visible is 0
tap 5 30
wait 300
tap panel texttool.bar.bold
wait 100
expect editor.texttool.bar.bold is *B
tap panel texttool.bar.bold
wait 1200
expect editor.texttool.rest is 1
shot 03-styled
tap panel texttool.bar.done
wait 300
expect editor.texttool.typing is
expect editor.live_matches_render is 1
expect editor.undo_kind is text
action undo
wait 100
expect editor.pagetext.boxes is
action redo
wait 100
expect editor.pagetext.boxes is 1
