# While text is typed on a page (issue #405) a link stands as its words, as when it is read; the one the caret is in shows
# where it goes. The caret steps over what is not shown, a selection takes such a link whole, and what is taken at its edge
# is a letter that is seen.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
hid attach key Desk Keys
tap library notebook.A
pentap panel next
expect editor.page is 2
pagetext box 15 30 130 size=4.2 :: Ask at [the pier](grimoire:n:B:p2), then read [Tides](grimoire:n:A:p2) before noon, and ring [Waves](id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9) **about** the boats.
action tool:text
pen leave
wait 1100
tap panel text.1.line.0
wait 300
key 102 1
keyup 102 1
expect editor.texttool.caret is 0
expect editor.texttool.lines is 2
expect editor.texttool.seen is Ask at the pier, then read Tides before noon, and ring Waves | **about** the boats.
wait 1200
shot 01-away
# into the first link: it alone shows where it goes, and the caret is at the letter
key 106 1
keyup 106 1
key 106 1
keyup 106 1
key 106 0
keyup 106 0
expect editor.texttool.caret is 7
key 106 0
keyup 106 0
expect editor.texttool.caret is 9
expect editor.texttool.seen has Ask at [the pier](grimoire:n:B:p2), then read Tides before
wait 1200
shot 02-in
# out of it: it stands as its words again; back over them a letter at a time
key 105 0
keyup 105 0
key 105 0
keyup 105 0
expect editor.texttool.caret is 7
expect editor.texttool.seen is Ask at the pier, then read Tides before noon, and ring Waves | **about** the boats.
# by words, over it and on
key 106 1
keyup 106 1
expect editor.texttool.caret is 11
key 107 0
keyup 107 0
expect editor.texttool.seen is Ask at the pier, then read Tides before noon, and ring Waves | **about** the boats.
# by lines: down and up again, past the third at the line's end; back into it, and down out of it
key 108 0
keyup 108 0
expect editor.texttool.seen has ring Waves | **about**
key 102 0
keyup 102 0
expect editor.texttool.caret is 142
key 103 0
keyup 103 0
expect editor.texttool.caret is 0
key 107 0
keyup 107 0
key 105 0
keyup 105 0
key 105 0
keyup 105 0
expect editor.texttool.seen has [Waves](id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9)
key 107 1
keyup 107 1
expect editor.texttool.seen has ring Waves | **about**
# a selection has the link whole: copied with where it goes
key 102 1
keyup 102 1
key 106 1
keyup 106 1
key 106 1
keyup 106 1
key 106 0
keyup 106 0
key 106 2
keyup 106 2
expect editor.texttool.selection is [the pier](grimoire:n:B:p2)
wait 1200
shot 03-selected
key 46 1
keyup 46 1
key 107 1
keyup 107 1
key 57 0
keyup 57 0
key 47 1
keyup 47 1
expect editor.texttool.text has the boats. [the pier](grimoire:n:B:p2)
expect editor.texttool.seen has the boats. the pier
expect editor.pagetext.links is 4/3
# Backspace behind it takes the last letter seen, and one before it Delete the first
key 14 0
keyup 14 0
expect editor.texttool.text has the boats. [the pie](grimoire:n:B:p2)
expect editor.texttool.seen has the boats. [the pie](grimoire:n:B:p2)
key 44 1
keyup 44 1
expect editor.texttool.text has the boats. [the pier](grimoire:n:B:p2)
key 14 1
keyup 14 1
expect editor.texttool.text has the boats. [the ](grimoire:n:B:p2)
key 14 1
keyup 14 1
expect editor.texttool.text has the boats. [](grimoire:n:B:p2)
key 14 0
keyup 14 0
expect editor.texttool.text is Ask at [the pier](grimoire:n:B:p2), then read [Tides](grimoire:n:A:p2) before noon, and ring [Waves](id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9) **about** the boats. 
key 102 1
keyup 102 1
key 106 1
keyup 106 1
key 106 1
keyup 106 1
key 106 0
keyup 106 0
key 111 0
keyup 111 0
expect editor.texttool.text has Ask at [he pier](grimoire:n:B:p2)
# a tap on its words puts the caret at the letter, with where it goes
tap panel text.1.link.1
wait 300
expect editor.texttool.seen has Ask at he pier, then read [Tides](grimoire:n:A:p2) before
# left, it is read as it stood
key 1 0
keyup 1 0
wait 300
expect editor.texttool.typing is
expect editor.live_matches_render is 1
expect editor.pagetext.links is 3/3
