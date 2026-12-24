# A keyboard whose platform knows its layout, on a page (issue #405, InType::Text): into the box typed in each character
# goes once, and [[ brings the list. Where nothing is typed in the key is the shortcut it always was, and what it types is
# nobody's, not even the field's that it opens.
# settings: shortcuts_enabled=1
# copy: tests/fixtures/index-keys .
# rust-only
# generate: tests/page_text_fixture.py
wait 300
hid attach key Desk Keys
tap library notebook.A
expect editor.page is 1
# G opens Find, whose line starts without a g
typed 34 0 g
text g
keyup 34 0
wait 300
expect editor.modal is find
expect editor.text is
typed 18 0 é
keyup 18 0
typed 34 0 g
keyup 34 0
wait 100
expect editor.text is ég
key 1 0
keyup 1 0
wait 200
expect editor.modal is none
action tool:text
pen leave
wait 1100
tap 250 700
wait 300
expect editor.texttool.kb is 1
typed 21 0 z
keyup 21 0
expect editor.texttool.kb is 0
typed 26 0 ü
keyup 26 0
key 57 0
keyup 57 0
typed 3 2 "
keyup 3 2
expect editor.texttool.text is zü "
typed 26 4 [
keyup 26 4
typed 26 4 [
keyup 26 4
wait 300
expect editor.nodepick is 1
typed 17 2 W
keyup 17 2
text aves
wait 200
key 28 0
keyup 28 0
wait 300
expect editor.nodepick is 0
expect editor.texttool.text is zü "[Waves](id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9)
quit
