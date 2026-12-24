# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# Links typed in a text note (issue #405): [[ brings the list typed text on a page has, with what is typed next finding
# notes, notes with no ID by their files, the named pages of notebooks and a web address; the pick is written as the
# note's kind has it, and one undo takes it back with the [[. Esc gives back what was typed. Ctrl+K does the same for the
# words selected or the word at the caret, and on a link opens its card: Open, Change where it goes, Remove link.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Log.md
wait 300
expect screen is text
key 107 1
keyup 107 1
wait 100
key 28 0
keyup 28 0
wait 100
key 31 2
keyup 31 2
key 18 0
keyup 18 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 100
wait 300
expect textnote.nodepick is 1
expect textnote.keyboard is 1
expect textnote.nodepick.rows is 5
shot 01-list
key 35 2
keyup 35 2
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 48 0
keyup 48 0
wait 100
expect textnote.nodepick.1 is Harbour
expect textnote.nodepick.id.1 is 0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3
expect textnote.nodepick.2 is [Create] Harb
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.nodepick is 0
expect textnote.keyboard is 0
expect textnote.text has Last line\nSee [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
expect textnote.undo is 3
shot 02-linked
# one undo: the link and the brackets
key 44 1
keyup 44 1
wait 100
expect textnote.line.3.text is See 
key 44 3
keyup 44 3
wait 100
expect textnote.text has See [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
# called off: what was typed stays, in the list too
key 51 0
keyup 51 0
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 20 2
keyup 20 2
key 23 0
keyup 23 0
key 32 0
keyup 32 0
wait 100
wait 300
expect textnote.nodepick.1 is Field notes / Tides
expect textnote.keyboard.text is Tid
key 1 0
keyup 1 0
wait 100
wait 300
expect textnote.nodepick is 0
expect textnote.text has D3), [[Tid
key 44 1
keyup 44 1
wait 100
expect textnote.line.3.text is See [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3), 
key 14 0
keyup 14 0
key 14 0
keyup 14 0
wait 100
# a note with no ID, by its path; a page; a web address
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 23 0
keyup 23 0
key 31 0
keyup 31 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 32 0
keyup 32 0
wait 100
wait 300
expect textnote.nodepick.1 is trips/Island map.md
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has [Island map](trips/Island%20map.md)
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 25 0
keyup 25 0
key 23 0
keyup 23 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
wait 100
wait 300
expect textnote.nodepick.1 is Shore trips / The long pier
tap text nodepick.row.1
wait 300
expect textnote.text has \n[Shore trips / The long pier](grimoire:n:B:p2)
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 20 0
keyup 20 0
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 52 0
keyup 52 0
key 18 0
keyup 18 0
key 45 0
keyup 45 0
key 30 0
keyup 30 0
key 50 0
keyup 50 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
key 53 0
keyup 53 0
key 20 0
keyup 20 0
key 30 0
keyup 30 0
key 48 0
keyup 48 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
wait 100
wait 300
expect textnote.nodepick.rows is 2
expect textnote.nodepick.1 is https://tides.example/table
expect textnote.nodepick.2 is [Create] tides.example/table
shot 03-address
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has \nhttps://tides.example/table
key 28 0
keyup 28 0
wait 100
wait 100
shot 04-links
# the word at the caret, by Ctrl+K
key 102 1
keyup 102 1
wait 100
key 108 0
keyup 108 0
wait 100
key 106 1
keyup 106 1
key 106 1
keyup 106 1
wait 100
key 105 0
keyup 105 0
wait 100
expect textnote.selection is
key 37 1
keyup 37 1
wait 100
wait 300
expect textnote.nodepick is 1
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
wait 100
expect textnote.nodepick.1 is Waves
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has # Log\nThe [pier](id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9) was closed.
# its card
key 105 0
keyup 105 0
wait 100
key 37 1
keyup 37 1
wait 100
wait 200
expect textnote.link_card is 1
expect textnote.link_card.title is Waves
expect textnote.link_card.rows is open retarget delete
shot 05-card
key 1 0
keyup 1 0
wait 100
wait 200
expect textnote.link_card is 0
expect screen is text
key 37 1
keyup 37 1
wait 100
wait 200
tap text card.retarget
wait 300
expect textnote.nodepick is 1
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 18 0
keyup 18 0
key 33 0
keyup 33 0
wait 100
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has The [pier](id:5B6C7D8E-9FA0-4B1C-8D2E-3F4A5B6C7D8E) was closed.
key 105 0
keyup 105 0
wait 100
key 37 1
keyup 37 1
wait 100
wait 200
tap text card.delete
wait 200
expect textnote.text has The pier was closed.
# a new note
key 102 0
keyup 102 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 50 2
keyup 50 2
key 24 0
keyup 24 0
key 24 0
keyup 24 0
key 49 0
keyup 49 0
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
wait 100
wait 300
expect textnote.nodepick.rows is 1
expect textnote.nodepick.1 is [Create] Moon chart
tap text nodepick.row.1
wait 300
expect textnote.text has [Moon chart](id:
expect toast is Linked to new note «Moon chart».
# not in code
key 28 0
keyup 28 0
wait 100
key 41 0
keyup 41 0
key 41 0
keyup 41 0
key 41 0
keyup 41 0
wait 100
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 100
wait 200
expect textnote.nodepick is 0
quit
