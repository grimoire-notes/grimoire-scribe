# settings: status_mode=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# generate: tests/keys_fixture.py --books 3
# rust-only
# keynav_3_dialogs on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Dialogs with the keys (issue #526). Delete opens with the ring's first place on Cancel, never on Delete: Right and
# Enter typed at once, before the dialog is drawn, keep the notebook. Exit Grimoire? moves its own highlight with the
# arrows, from the first one. New notebook: Enter on its name opens the keyboard, the keys type, Enter is Done, and
# the ring is back on the name; Enter on Create makes the notebook.
wait 200
tap library folder.Shelf
wait 300
expect library.items is 3
tap library card-menu.1
wait 200
expect library.sheet is more
tap library more.delete
wait 300
expect library.sheet is delete
expect focus.surface is library.delete
key 108 0
keyup 108 0
wait 100
expect focus on library done
shot 01-delete
key 1 0
keyup 1 0
wait 200
expect library.sheet is none
tap library card-menu.1
wait 200
tap library more.delete
wait 300
expect library.sheet is delete
key 106 0
keyup 106 0
key 28 0
keyup 28 0
wait 300
expect library.sheet is none
expect library.items is 3
# Exit Grimoire?: Down moves its highlight to No at once, Up back to Yes; Enter answers what is highlighted
key 1 0
keyup 1 0
wait 300
expect library.folder is
key 1 0
keyup 1 0
wait 200
expect library.sheet is exit
expect library.exit is yes
key 108 0
keyup 108 0
wait 100
expect library.exit is no
expect focus on library exit.no
shot 02-exit
key 103 0
keyup 103 0
wait 100
expect library.exit is yes
key 108 0
keyup 108 0
wait 100
key 28 0
keyup 28 0
wait 200
expect library.sheet is none
expect running is 1
# New notebook: the ring's first place is Create
tap library add
wait 200
tap library add.new-notebook
wait 300
expect library.sheet is new
key 108 0
keyup 108 0
wait 100
expect focus on library create
shot 03-new
key 103 0
keyup 103 0
key 103 0
keyup 103 0
wait 100
expect focus on library new.rename
key 28 0
keyup 28 0
wait 200
expect library.sheet is keyboard
expect focus.kind is text
key 30 1
keyup 30 1
key 37 2
keyup 37 2
key 49 0
keyup 49 0
key 28 0
keyup 28 0
wait 200
expect library.sheet is new
expect focus on library new.rename
shot 04-named
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus on library create
key 28 0
keyup 28 0
wait 500
expect screen is editor
key 1 0
keyup 1 0
wait 700
expect screen is library
expect library.items is 2
expect library.card.2.name is Kn
