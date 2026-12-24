# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# The list and the card in a text note sideways (issue #405): three rows, the line it is for in sight over them; the card
# beside its link, and over it where there is no room under it. A turn keeps both.
# rust-only
rotate 1
wait 500
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Days.md
wait 300
key 107 1
keyup 107 1
wait 100
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
wait 100
key 107 0
keyup 107 0
wait 100
expect textnote.first is 98
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 100
wait 300
expect textnote.nodepick is 1
expect textnote.nodepick.rows is 3
shot 01-list
key 35 0
keyup 35 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
wait 100
key 28 0
keyup 28 0
wait 100
wait 300
# the lines the list pushed up are back
expect textnote.first is 98
key 105 0
keyup 105 0
wait 100
key 37 1
keyup 37 1
wait 100
wait 300
expect textnote.link_card is 1
shot 02-card
rotate 0
wait 500
expect textnote.link_card is 1
shot 03-upright
quit
