# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# Links by a note's kind (issue #405): a .txt note writes them as Markdown, an .org one as Org; a note in a folder names one
# with no ID from there; a new note is of the same kind. What a link goes to may be gone: that is told, and the note stays.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Walks.txt
wait 300
key 107 1
keyup 107 1
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 35 0
keyup 35 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 48 0
keyup 48 0
wait 100
wait 200
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.line.1.text is [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
expect textnote.line.1.shown is [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
key 102 1
keyup 102 1
wait 100
expect textnote.line.1.shown is [Harbour](id:…)
tap text link.1
wait 400
expect screen is grimacs
expect grimacs.from is note
tap grimacs back
wait 400
expect screen is text
expect textnote.name is Walks.txt
tap text back
wait 300
# Org: a node, a page, a file, a new note
tap library files.item.Field.org
wait 300
key 107 1
keyup 107 1
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 35 0
keyup 35 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 48 0
keyup 48 0
wait 100
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has [[id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3][Harbour]]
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
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has [[grimoire:n:B:p2][Shore trips / The long pier]]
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
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has [[file:trips/Island map.md][Island map]]
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 37 2
keyup 37 2
key 18 0
keyup 18 0
key 38 0
keyup 38 0
key 25 0
keyup 25 0
wait 100
tap text nodepick.row.1
wait 300
expect textnote.text has [Kelp]]
expect roam.nodes is 5
shot 01-org
tap text back
wait 300
# from a folder
tap library files.item.trips
wait 300
tap library files.row.1
wait 300
key 107 1
keyup 107 1
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 100
wait 200
expect textnote.nodepick.rows is 5
key 38 0
keyup 38 0
key 24 0
keyup 24 0
key 34 0
keyup 34 0
wait 100
key 28 0
keyup 28 0
wait 100
wait 300
expect textnote.text has \n[Log](../Log.md)
key 102 1
keyup 102 1
wait 100
tap text link.1
wait 400
expect screen is grimacs
expect grimacs.buffer is Log.md
tap grimacs back
wait 400
expect screen is text
expect textnote.name is Island map.md
quit
