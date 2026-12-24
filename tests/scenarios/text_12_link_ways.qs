# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# Links followed from a text note (issue #405): a finger's tap opens the page or the note, and Back comes back to the
# text note with the caret and the lines where they were, one step at a time through several. A link to what is gone
# says so and stays; a web address shows its card. A finger or the pen held on a link opens its card. The Library button
# forgets the way back.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Days.md
wait 300
# down past the links, the caret in the line under them
key 109 0
keyup 109 0
wait 100
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
wait 1200
expect textnote.dirty is 0
expect textnote.links is 2
expect textnote.line is 60
key 108 0
keyup 108 0
wait 100
expect textnote.line is 61
expect textnote.line.60.shown is See [the pier](grimoire:…) and [Harbour](id:…).
expect textnote.first is 33
expect textnote.caret is 1579
shot 01-before
# the notebook's page, and back
tap text link.1
wait 500
expect screen is editor
expect editor.from is note
expect editor.page is 2
shot 02-page
action go-back
wait 500
expect screen is text
expect textnote.name is Days.md
expect textnote.first is 33
expect textnote.caret is 1579
expect textnote.line.60.shown is See [the pier](grimoire:…) and [Harbour](id:…).
shot 03-back
# the note, from there a page, from there another note: back one at a time
tap text link.2
wait 500
expect screen is grimacs
expect grimacs.from is note
expect grimacs.buffer is 20261202090000-harbour.org
tap grimacs link.1
wait 500
expect screen is editor
expect editor.from is grimacs
expect editor.page is 2
tap 500 600
wait 300
wait 500
expect screen is grimacs
expect grimacs.from is page
expect grimacs.buffer is 20261201090000-waves.org
tap grimacs back
wait 500
expect screen is editor
expect editor.page is 2
expect editor.from is grimacs
action go-back
wait 500
expect screen is grimacs
expect grimacs.buffer is 20261202090000-harbour.org
expect grimacs.from is note
tap grimacs back
wait 500
expect screen is text
expect textnote.name is Days.md
expect textnote.first is 33
expect textnote.caret is 1579
# held: the card, by finger and by pen; a pen's tap puts the caret there
wait 300
touch down 227 1998
wait 800
expect textnote.link_card is 1
expect textnote.link_card.title is Shore trips / Page 2
touch up 227 1998
wait 200
expect screen is text
expect textnote.link_card is 1
shot 05-held
# (a tap outside closes it and does nothing more)
tap 1200 600
wait 200
expect textnote.link_card is 0
expect textnote.caret is 1579
pen down 227 1998
wait 800
pen up 227 1998
wait 200
expect textnote.link_card is 1
tap text card.open
wait 500
expect screen is editor
expect editor.from is note
# the Library button: the Library, and no way back to the note
tap panel library
wait 500
expect screen is library
tap library notebook.B
wait 500
expect screen is editor
expect editor.from is library
action go-back
wait 300
expect screen is editor
quit
