# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# A keyboard whose platform knows its layout (issue #405, InType::Text): each key and what it types come beside each other,
# and the note has every character once, as the layout has it: with Shift and AltGr, after a dead key, from a key the US
# layout has none for. A key alone (a keyboard that sends keys only) types as before. The list [[ brings and the find line
# take such characters while they are up; Ctrl and the keys that edit stay keys; an undo takes a word.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.newtext
wait 300
expect screen is text
expect textnote.text is
# G (Shift), r, u-umlaut, sharp s, e
typed 34 2 G
keyup 34 2
typed 19 0 r
keyup 19 0
typed 26 0 ü
keyup 26 0
typed 12 0 ß
keyup 12 0
typed 18 0 e
keyup 18 0
expect textnote.text is Grüße
# keys alone, a space and an a
key 57 0
keyup 57 0
key 30 0
keyup 30 0
expect textnote.text is Grüße a
# AltGr+Q, and the key left of Y no US keyboard has
typed 16 4 @
keyup 16 4
typed 86 0 <
keyup 86 0
expect textnote.text is Grüße a@<
# a dead key types nothing by itself, the letter after it both
typed 13 0
keyup 13 0
expect textnote.text is Grüße a@<
typed 18 0 é
keyup 18 0
expect textnote.text is Grüße a@<é
# one that stays down: the platform sends its characters again
typed 45 0 x
text x
text x
keyup 45 0
wait 700
expect textnote.text is Grüße a@<éxxx
key 44 1
keyup 44 1
expect textnote.text is Grüße 
key 28 0
keyup 28 0
# the list for a link takes them, and Enter picks
typed 26 4 [
keyup 26 4
typed 26 4 [
keyup 26 4
wait 200
expect textnote.nodepick is 1
typed 35 2 H
keyup 35 2
typed 30 0 a
keyup 30 0
typed 19 0 r
keyup 19 0
wait 200
expect textnote.keyboard.text is Har
expect textnote.nodepick.1 is Harbour
key 28 0
keyup 28 0
wait 200
expect textnote.nodepick is 0
expect textnote.text is Grüße \n[Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
key 44 1
keyup 44 1
expect textnote.text is Grüße \n
# the find line has them while it is up
key 33 1
keyup 33 1
wait 200
typed 26 0 ü
keyup 26 0
text ße
wait 200
expect textnote.find is 1
expect textnote.selection is üße
expect textnote.text is Grüße \n
key 1 0
keyup 1 0
expect textnote.find is 0
# nothing is typed in once the note is left: the characters are nobody's
key 1 0
keyup 1 0
wait 300
expect screen is library
text lost
wait 100
expect screen is library
quit
