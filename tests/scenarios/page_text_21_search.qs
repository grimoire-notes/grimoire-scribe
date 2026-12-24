# The Library's search finds a notebook by the words typed on its pages (issue #405), read from the pages as it is asked;
# a tap on it opens it where they are, framed, with the bar for the next.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.B
wait 300
pentap panel next
expect editor.page is 2
pagetext box 30 60 120 size=5 :: The ferry leaves at seven\nand the last ferry at ten
pentap panel previous
expect editor.page is 1
pentap panel library
wait 400
expect screen is library
expect library.items is 2
tap library search
wait 200
key 33 0
keyup 33 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
key 19 0
keyup 19 0
key 21 0
keyup 21 0
wait 1200
expect library.items is 1
shot 01-search
key 28 0
keyup 28 0
wait 300
tap library notebook.B
wait 400
expect screen is editor
expect editor.page is 2
expect editor.found is 1 of 2
expect editor.found.marks is 2
shot 02-opened
tap panel found.close
wait 200
expect editor.found is 0
quit
