# settings: status_mode=1
# settings: files_card=1
# storage: 1
# env: GRIMOIRE_CHECK_FOCUS=1
# generate: tests/files_place_tree.py
# copy: tests/fixtures/pdf/planner documents/Covers
# copy: tests/fixtures/pdf/junk documents/Covers
# copy: tests/fixtures/photos documents/Covers
# copy: tests/fixtures/fonts/good documents/Covers
# copy: tests/fixtures/pictures documents/Covers
# copy: tests/fixtures/files/documents/Scans documents/Covers
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_files on the 1404x1872 screen (eight rows a screen), every shot checked by GRIMOIRE_CHECK_FOCUS (issue
# #526).
# Files with the keys (issue #526): the first arrow shows the ring on the first row; Down walks the rows and, past
# the screen's last, turns to the next screen with the ring on its first row (Up past the first comes back, on the
# last); Enter opens a folder, the ring on its first row, and Esc comes back up with the ring on the folder's row.
# The context key opens a row's card (its "..."), the ring on the card's first action; its Delete asks, the ring on
# Cancel (Delete is never where it starts), and Esc closes the question and then the card. Every shot is checked by
# GRIMOIRE_CHECK_FOCUS.
wait 300
tap library files-card
wait 300
tap library files.item.documents
wait 300
expect files.open is 1
expect focus.surface is files
expect focus.kind is menu
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus on library files.item.Covers
shot 01-files-first-row
key 108 0
keyup 108 0
wait 100
expect focus on library files.item.Sorted
key 28 0
keyup 28 0
wait 300
expect files.place has Sorted
expect focus on library files.row.1
key 1 0
keyup 1 0
wait 300
expect files.place is documents
expect focus on library files.item.Sorted
# a folder of 24, two screens of 12: Down past the screen's last row turns to the next screen's first; Up past its
# first comes back to the last
key 103 0
keyup 103 0
key 28 0
keyup 28 0
wait 300
expect files.place has Covers
expect files.rows is 24
expect files.per_page is 8
expect focus on library files.row.1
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
expect focus on library files.row.8
shot 02-files-last-on-screen
key 108 0
keyup 108 0
wait 300
expect files.page is 2
expect focus on library files.row.1
shot 03-files-next-screen
key 103 0
keyup 103 0
wait 300
expect files.page is 1
expect focus on library files.row.8
# the context key: the row's card, its first action ringed; its Delete asks, ringed on Cancel
key 127 0
keyup 127 0
wait 300
expect files.card is picture
expect focus.surface is files.card
expect focus.shown is 1
shot 04-files-card
# (a picture's card on this screen's last row: its first action ringed, End its Cancel, Up twice its Delete)
expect focus on library files.card.template
key 107 0
keyup 107 0
wait 100
expect focus.id is 10:0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
wait 100
expect focus on library files.card.trash
key 28 0
keyup 28 0
wait 300
expect files.card is delete
expect focus on library files.card.cancel
shot 05-files-delete-asks
# Esc: no question, no card, the ring back on the row; nothing was deleted
key 1 0
keyup 1 0
wait 300
expect files.card is
expect files.rows is 24
expect focus on library files.row.8
# Esc again: up to documents, the ring on Covers
key 1 0
keyup 1 0
wait 300
expect files.place is documents
expect focus on library files.item.Covers
shot 06-files-up
