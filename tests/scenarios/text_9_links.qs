# settings: status_mode=1
# settings: files_card=1
# storage: 1
# copy: tests/fixtures/textnotes/org/notes grimoire/notes
# copy: tests/fixtures/textnotes/org/docs documents
# Links in text notes (#492): a link's target is collapsed to its scheme and an ellipsis while the caret is away from
# its line, and shown whole while the caret is on it (reached by key or by a pen's tap). A finger's tap on a web link
# on the Kindle shows its card, the address and its code, as on a page (#405); a tap on an Org task's box writes [X], saved. A note outside
# Grimoire's notes folder opens no file through its links.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Links.org
wait 300
expect screen is text
expect textnote.caret is 0
expect textnote.line.2.shown is See [[id:…][Pitch]] here.
expect textnote.line.3.shown is Web: [[https:…][a web page]]
expect textnote.line.2.links is Pitch
expect textnote.links is 2
key 108 0
keyup 108 0
wait 100
expect textnote.line is 1
expect textnote.line.2.shown is See [[id:…][Pitch]] here.
key 108 0
keyup 108 0
wait 100
expect textnote.line is 2
expect textnote.line.2.shown is See [[id:7a1e0c44-3b9f-4d21-8e5a-c0d6f1a2b3c4][Pitch]] here.
expect textnote.line.3.shown is Web: [[https:…][a web page]]
shot 01-revealed
key 108 0
keyup 108 0
wait 100
expect textnote.line is 3
expect textnote.line.2.shown is See [[id:…][Pitch]] here.
expect textnote.line.3.shown is Web: [[https://example.com/waves][a web page]]
tap text link.2
wait 100
expect screen is text
expect textnote.link_card.web is https://example.com/waves
shot 03-web-card
tap text card.close
wait 200
expect textnote.link_card is 0
pentap text link.1
wait 100
expect screen is text
expect textnote.line is 2
expect textnote.line.2.shown is See [[id:7a1e0c44-3b9f-4d21-8e5a-c0d6f1a2b3c4][Pitch]] here.
expect textnote.dirty is 0
tap text box.1
wait 100
expect textnote.line.4.text is - [X] check the box
expect textnote.line.4.style is done
expect textnote.dirty is 1
wait 2100
expect textnote.dirty is 0
expect textnote.file has - [X] check the box\n
shot 02-checked
tap text back
wait 300
tap library files.back
wait 300
tap library files.item.documents
wait 300
tap library files.item.Elsewhere.md
wait 300
expect screen is text
expect textnote.readonly is 1
expect textnote.line.1.links is the other one
tap text link.1
wait 100
expect screen is text
expect toast is Couldn't open that note.
quit
