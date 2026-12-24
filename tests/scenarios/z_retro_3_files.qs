# settings: status_mode=1
# settings: theme=retro
# settings: files_card=1
# storage: 1
# generate: tests/files_documents_tree.py
# copy: tests/fixtures/textnotes/notes grimoire/notes
# env: TZ=UTC
# rust-only
# Retro's ground in Files, a text note and Grimacs (#638), as z_retro_1_home does it for the Library: Files' list and
# its covers turned to the next page and back (their buttons stand on the desk under the panel), a card over the list,
# selecting, a task ticked in a note, the note's keyboard, and which-key's sheet in Grimacs.
clock 1700000000
wait 300
tap library files-card
wait 300
expect files.open is 1
expect screen.fresh is yes
shot 01-files
tap library files.item.documents
wait 300
expect screen.fresh is yes
tap library files.item.Shelf
wait 300
expect screen.fresh is yes
shot 02-shelf
tap library files.next
wait 300
expect files.page is 2
expect screen.fresh is yes
shot 03-shelf-page2
tap library files.prev
wait 300
expect files.page is 1
expect screen.fresh is yes
tap library files.sort
waitfor files.sorting is 0
wait 100
expect screen.fresh is yes
tap library files.more.1
wait 300
expect screen.fresh is yes
shot 05-card
tap library files.card.cancel
wait 300
expect screen.fresh is yes
tap library files.select
wait 300
expect screen.fresh is yes
tap library files.row.2
wait 300
expect screen.fresh is yes
shot 06-selecting
tap library files.sel.done
wait 300
expect screen.fresh is yes
tap library files.view
waitbg
wait 1500
expect files.view is covers
expect screen.fresh is yes
shot 07-covers
tap library files.next
waitbg
wait 1500
expect files.page is 2
expect screen.fresh is yes
tap library files.prev
waitbg
wait 1500
expect files.page is 1
expect screen.fresh is yes
tap library files.view
wait 300
expect files.view is list
expect screen.fresh is yes
tap library files.back
wait 300
tap library files.back
wait 300
expect files.place is root
expect screen.fresh is yes
tap library files.item.Notes
wait 300
tap library files.item.Shopping.md
wait 300
expect screen is text
expect screen.fresh is yes
shot 08-note
tap text box.1
wait 300
expect screen.fresh is yes
tap text keyboard
wait 400
expect screen.fresh is yes
shot 09-note-keyboard
tap text keyboard
wait 400
expect screen.fresh is yes
tap text back
wait 300
expect screen is library
expect screen.fresh is yes
tap library files.back
wait 300
tap library files.back
wait 300
expect files.open is 0
expect screen.fresh is yes
action grimacs
wait 500
expect screen is grimacs
shot 10-grimacs
key 46 1
keyup 46 1
wait 1200
expect grimacs.whichkey is C-c
expect screen.fresh is yes
shot 11-whichkey
key 34 1
keyup 34 1
wait 300
expect screen.fresh is yes
tap grimacs back
wait 400
expect screen.fresh is yes
shot 12-back
