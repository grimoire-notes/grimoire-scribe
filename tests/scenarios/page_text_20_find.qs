# Find finds what is typed on the pages (issue #405): the rows go by names first, then by pages in order, each with the
# line that has the words; accents and capitals are ignored. A row goes to the page, where the words are framed, and the
# bar has the next and the one before, across the pages, until it is closed; the page is written on meanwhile.
# rust-only
# generate: tests/page_text_fixture.py
clock 1700000000
wait 300
tap library notebook.A
pentap panel next
expect editor.page is 2
pagetext box 30 30 120 size=5 :: The boats at the pier\nare painted in May, and every boat\nis **bo**ated over.
pagetext box 30 120 120 size=5 :: Nothing of it here
pentap panel next
pentap panel next
expect editor.page is 4
pagetext box 40 40 90 size=5 :: # A BOÁT of our own\n- see [the long pier](grimoire:n:B:p2)
pen leave
wait 200
action go-to-page
wait 300
expect editor.find is go
key 48 0
keyup 48 0
key 24 0
keyup 24 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
wait 900
expect editor.text is boat
expect editor.find.rows is 2
expect editor.find.1 has The boats at the pier
expect editor.find.2 has A BOÁT of our own
shot 01-rows
# the first row: page 2, its first place of three on that page and one on page 4
key 28 0
keyup 28 0
wait 300
expect editor.find is 0
expect editor.page is 2
expect editor.found is 1 of 4
expect editor.found.words is boat
expect editor.found.marks is 3
expect editor.back is 1 4
expect editor.screen_composed is 1
shot 02-first
tap panel found.next
wait 200
expect editor.found is 2 of 4
expect editor.page is 2
key 28 0
keyup 28 0
wait 200
expect editor.found is 3 of 4
expect editor.screen_composed is 1
shot 03-third
# the next is on another page: it turns there, and the back list has only the first jump
tap panel found.next
wait 300
expect editor.page is 4
expect editor.found is 4 of 4
expect editor.found.marks is 1
expect editor.back is 1 4
expect editor.screen_composed is 1
shot 04-other-page
# round to the first again, and back by one
tap panel found.next
wait 300
expect editor.page is 2
expect editor.found is 1 of 4
tap panel found.prev
wait 300
expect editor.page is 4
expect editor.found is 4 of 4
# the pen writes under it, and a page is turned as ever
pen line 400 1400 900 1420 20 0.6
wait 200
expect editor.strokes is 1
expect editor.found is 4 of 4
expect editor.live_matches_render is 1
pen leave
# Back (Esc, as the keys come) puts it away
action back
wait 200
expect editor.found is 0
expect editor.page is 4
expect editor.screen_composed is 1
shot 05-closed
# letters no page has
action go-to-page
wait 300
key 45 0
keyup 45 0
key 45 0
keyup 45 0
wait 900
expect editor.find.rows is 1
expect editor.find.1 is No page names or text match.
key 1 0
keyup 1 0
wait 200
expect editor.find is 0
quit
