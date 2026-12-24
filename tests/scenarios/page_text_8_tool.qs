# The Text tool (issue #405): picked in the tool picker, a tap on the page starts a box there, on the rules, and the
# on-screen keyboard types in it; a tap in the text puts the caret at a letter, a tap beside it leaves the box, one undo
# step for all that was typed. A box in which nothing was typed is gone. The pen draws a box's width. The page is moved up
# where the keyboard would cover the caret, and back. A pen picked, the tool is let go. On a page that is read only nothing
# starts, and it is said.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.page is 1
pentap panel tool-picker
wait 200
shot 01-picker
pentap panel picker.text
wait 200
expect editor.modal is none
expect editor.tool_button is text
expect editor.texttool.on is 1
shot 02-tool
# a finger's tap starts a box; nothing is on the page before something is typed
pen leave
wait 1100
tap 300 700
wait 300
expect editor.texttool.typing is 0
expect editor.texttool.kb is 1
expect editor.pagetext.boxes is
expect editor.undo_kind is
shot 03-box
tap panel texttool.key.shift
tap panel texttool.key.t
tap panel texttool.key.h
tap panel texttool.key.e
tap panel texttool.key.space
tap panel texttool.key.t
tap panel texttool.key.i
tap panel texttool.key.d
tap panel texttool.key.e
wait 100
expect editor.texttool.text is The tide
expect editor.texttool.caret is 8
expect editor.texttool.typing is 1
expect editor.pagetext.boxes is 1
expect editor.pagetext.text.1 is The tide
wait 1200
expect editor.texttool.rest is 1
shot 04-typed
tap panel texttool.key.del
wait 50
expect editor.texttool.text is The tid
tap panel texttool.key.e
# Enter is a line
tap panel texttool.key.done
tap panel texttool.key.t
tap panel texttool.key.w
tap panel texttool.key.o
wait 100
expect editor.texttool.text is The tide\ntwo
expect editor.texttool.lines is 2
# a tap in the text: the caret at that letter
pentap panel text.1.line.1
wait 100
expect editor.texttool.typing is 1
expect editor.texttool.caret not 12
# beside it: the box is left, one undo step
pentap 900 1200
wait 300
expect editor.texttool.typing is
expect editor.texttool.kb is 0
expect editor.texttool.on is 1
expect editor.pagetext.boxes is 1
expect editor.undo_kind is text
expect editor.live_matches_render is 1
shot 05-left
action undo
wait 100
expect editor.pagetext.boxes is
action redo
wait 100
expect editor.pagetext.text.1 is The tide\ntwo
# a box with nothing typed in it leaves nothing
pentap 300 1250
wait 200
expect editor.texttool.typing is 0
action back
wait 200
expect editor.texttool.typing is
expect editor.pagetext.boxes is 1
expect editor.live_matches_render is 1
# the pen draws the width
drag pen 300 1300 1000 1310 8
wait 300
expect editor.texttool.typing is 0
tap panel texttool.key.w
tap panel texttool.key.i
tap panel texttool.key.d
tap panel texttool.key.t
tap panel texttool.key.h
wait 100
expect editor.pagetext.boxes is 1,2
expect editor.pagetext.box.2 has 300,
expect editor.pagetext.box.2 has ,700,
pentap 1500 900
wait 200
expect editor.texttool.typing is
# low on the page: it is moved up while the keyboard is there, and back
pentap 300 2250
wait 300
expect editor.texttool.typing is 0
shot 06-low
tap panel texttool.key.l
tap panel texttool.key.o
tap panel texttool.key.w
wait 100
expect editor.pagetext.boxes is 1,2,3
action back
wait 300
expect editor.texttool.typing is
expect editor.live_matches_render is 1
shot 07-back
# the box that is there is typed in again, from its end
pentap panel text.2.line.0
wait 200
key 107 0
keyup 107 0
expect editor.texttool.typing is 2
tap panel texttool.key.s
wait 50
expect editor.texttool.text is widths
# a page change leaves it
action next-page
wait 300
expect editor.page is 2
expect editor.texttool.typing is
expect editor.texttool.on is 1
action previous-page
wait 300
expect editor.pagetext.text.2 is widths
# a pen picked: the tool is let go
pentap panel tool-picker
wait 200
pentap panel picker.tool:calligraphy
wait 300
expect editor.texttool.on is 0
expect editor.tool_button is calligraphy
# the action, on and off; a tap then does what it did before
action tool:text
wait 100
expect editor.texttool.on is 1
action tool:text
wait 100
expect editor.texttool.on is 0
pen leave
wait 1100
tap 300 700
wait 100
expect editor.texttool.typing is
expect editor.live_matches_render is 1
