# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# Links of a text note to what is not there, and of a note that is only read (issue #405): the note stays, told in the
# words a page uses; the card of a read-only note has Open alone. And a page lists the notes that link to it, one with no
# ID by its file, which opens in Grimacs; Back is the page again.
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
key 26 0
keyup 26 0
key 24 0
keyup 24 0
key 49 0
keyup 49 0
key 18 0
keyup 18 0
key 27 0
keyup 27 0
key 10 2
keyup 10 2
key 34 0
keyup 34 0
key 19 0
keyup 19 0
key 23 0
keyup 23 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 23 0
keyup 23 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 39 2
keyup 39 2
key 49 0
keyup 49 0
key 39 2
keyup 39 2
key 48 2
keyup 48 2
key 39 2
keyup 39 2
key 25 0
keyup 25 0
key 10 0
keyup 10 0
key 11 2
keyup 11 2
wait 100
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 20 0
keyup 20 0
key 17 0
keyup 17 0
key 24 0
keyup 24 0
key 27 0
keyup 27 0
key 10 2
keyup 10 2
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 39 2
keyup 39 2
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 11 0
keyup 11 0
key 12 0
keyup 12 0
key 2 0
keyup 2 0
key 2 0
keyup 2 0
key 2 0
keyup 2 0
key 2 0
keyup 2 0
key 12 0
keyup 12 0
key 5 0
keyup 5 0
key 3 0
keyup 3 0
key 3 0
keyup 3 0
key 3 0
keyup 3 0
key 12 0
keyup 12 0
key 9 0
keyup 9 0
key 4 0
keyup 4 0
key 4 0
keyup 4 0
key 4 0
keyup 4 0
key 12 0
keyup 12 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 5 0
keyup 5 0
key 11 2
keyup 11 2
wait 100
key 28 0
keyup 28 0
wait 100
key 26 0
keyup 26 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 18 0
keyup 18 0
key 27 0
keyup 27 0
key 10 2
keyup 10 2
key 49 2
keyup 49 2
key 24 0
keyup 24 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 34 0
keyup 34 0
key 52 0
keyup 52 0
key 50 0
keyup 50 0
key 32 0
keyup 32 0
key 11 2
keyup 11 2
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
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 27 0
keyup 27 0
key 10 2
keyup 10 2
key 34 0
keyup 34 0
key 19 0
keyup 19 0
key 23 0
keyup 23 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 23 0
keyup 23 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 39 2
keyup 39 2
key 49 0
keyup 49 0
key 39 2
keyup 39 2
key 48 2
keyup 48 2
key 39 2
keyup 39 2
key 25 0
keyup 25 0
key 3 0
keyup 3 0
key 11 2
keyup 11 2
wait 100
key 28 0
keyup 28 0
wait 100
tap text link.1
wait 300
expect screen is text
expect toast is Notebook or page no longer exists.
tap text link.2
wait 300
expect screen is text
expect toast is Couldn't open that note.
tap text link.3
wait 300
expect screen is text
expect toast is Couldn't open that note.
expect textnote.name is Log.md
# followed: Log.md is among the page's links in
tap text link.4
wait 600
expect screen is editor
action links
wait 400
expect editor.bar.incoming is 2
expect editor.bar.from.1 is file:Days.md
expect editor.bar.from.2 is file:Log.md
shot 01-linked-from
tap panel bar.chip.1
wait 500
expect screen is grimacs
expect grimacs.buffer is Days.md
tap grimacs back
wait 400
expect screen is editor
action go-back
wait 400
expect screen is text
expect textnote.name is Log.md
tap text back
wait 300
tap library files.back
wait 300
tap library files.item.documents
wait 300
tap library files.item.Boats.md
wait 300
expect screen is text
expect textnote.readonly is 1
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 100
wait 200
expect textnote.nodepick is 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
key 106 0
keyup 106 0
wait 100
key 37 1
keyup 37 1
wait 100
wait 300
expect textnote.link_card is 1
expect textnote.link_card.rows is open -retarget -delete
shot 02-read-only
tap text card.open
wait 400
expect screen is grimacs
tap grimacs back
wait 400
expect screen is text
expect textnote.name is Boats.md
expect textnote.readonly is 1
quit
