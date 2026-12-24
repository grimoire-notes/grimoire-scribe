# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# Links from the on-screen keyboard's line (issue #405): [[ at its end puts the line in the note and brings the list in
# the keyboard's place; a pick, or the list's Cancel, brings the line back, empty.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Log.md
wait 300
key 107 1
keyup 107 1
wait 100
key 28 0
keyup 28 0
wait 100
tap text keyboard
wait 300
tap 221 2045
tap 572 2365
wait 200
tap 390 2206
tap 390 2206
wait 300
expect textnote.nodepick is 1
expect textnote.keyboard.title is Add a link
expect textnote.keyboard.text is
expect textnote.line.3.text is a[[
shot 01-list
tap text nodepick.row.1
wait 300
expect textnote.nodepick is 0
expect textnote.keyboard is 1
expect textnote.keyboard.title is Line
expect textnote.keyboard.text is
expect textnote.line.3.text is a[Reef](id:5B6C7D8E-9FA0-4B1C-8D2E-3F4A5B6C7D8E)
shot 02-back
# one undo takes the link and the brackets, the next what was before them
key 44 1
keyup 44 1
wait 100
expect textnote.line.3.text is a
key 44 1
keyup 44 1
wait 100
expect textnote.line.3.text is 
# called off by the keyboard's Cancel: the brackets stay, and the line is up
tap 390 2206
tap 390 2206
wait 300
expect textnote.nodepick is 1
tap 172 2365
wait 300
expect textnote.nodepick is 0
expect textnote.keyboard is 1
expect textnote.line.3.text is [[
# by a finger outside it, which does nothing more; the pen the same
key 14 0
keyup 14 0
key 14 0
keyup 14 0
wait 100
tap 390 2206
tap 390 2206
wait 300
tap 900 700
wait 300
expect textnote.nodepick is 0
expect textnote.line.3.text is [[
expect textnote.caret is 39
# not at the line's end, or in code: only text
tap 572 2365
tap 221 2045
key 14 0
keyup 14 0
key 14 0
keyup 14 0
wait 100
quit
