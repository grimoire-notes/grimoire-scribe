# settings: status_mode=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# generate: tests/keys_fixture.py --books 13
# rust-only
# keynav_1_library on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Moving with the keys in the Library (issue #526; shortcuts off: a keyboard's keys are read on every build but the
# Kindle's all the same). The first arrow shows the ring on the first card and moves nothing, presenting the ring's
# strips alone on the fast waveform; a move presents the old box and the new strips. The arrows walk the cards, the
# sort button, the apps bar and the top bar; Down past the last row turns the screen, Up past the first turns it
# back; Enter opens a notebook, Esc saves it and comes back, and the next arrow shows the ring on that card again.
# Tab visits a card's "..." after the card.
wait 200
expect focus.kind is menu
expect focus.surface is library
expect focus.shown is 0
expect focus.unreachable is none
tap library folder.Shelf
wait 300
expect library.folder is Shelf
expect library.pages is 2
expect display.presents not x
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus on library card.1
expect display.presents is fast 38 712 312 23, fast 38 977 312 23, fast 38 735 23 242, fast 327 735 23 242
expect focus.ring is 38 712 312 288
shot 01-first
key 106 0
keyup 106 0
wait 100
expect focus on library card.2
expect display.presents is ui 38 712 312 288, fast 376 712 312 23, fast 376 977 312 23, fast 376 735 23 242, fast 665 735 23 242
shot 02-moved
key 106 0
keyup 106 0
key 106 0
keyup 106 0
wait 100
expect focus on library card.4
# (Right at a row's end: nothing further right, and no shortcut: the screen stays)
key 106 0
keyup 106 0
wait 100
expect focus on library card.4
expect library.page is 1
# Up: the sort button above, then the apps bar's last tile, then the top bar's Settings
key 103 0
keyup 103 0
wait 100
expect focus on library sort
key 103 0
keyup 103 0
wait 100
expect focus on library apps
key 103 0
keyup 103 0
wait 100
expect focus on library settings
shot 03-top
# Down to the cards' last row, and past it: the next screen, the ring at its top, in the column it was in
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus on library card.8
key 108 0
keyup 108 0
wait 200
expect library.page is 2
expect focus on library card.12
shot 04-next-screen
# Up past the first row: back a screen, the ring at its foot
key 103 0
keyup 103 0
wait 200
expect library.page is 1
expect focus on library card.8
# Enter opens the notebook; Esc saves it and comes back; the next arrow shows the ring on its card
key 28 0
keyup 28 0
wait 300
expect screen is editor
expect focus.kind is page
key 1 0
keyup 1 0
wait 700
expect screen is library
expect focus.shown is 0
key 105 0
keyup 105 0
wait 100
expect focus.shown is 1
expect focus on library card.8
shot 05-back
# Tab: the card's "..." next; Shift+Tab: the card again
key 15 0
keyup 15 0
wait 100
expect focus on library card-menu.8
key 15 2
keyup 15 2
wait 100
expect focus on library card.8
# The context key opens the card's menu; Esc closes it and the ring is back on the card
key 127 0
keyup 127 0
wait 200
expect library.sheet is more
expect focus.surface is library.more
shot 06-card-menu
key 1 0
keyup 1 0
wait 200
expect library.sheet is none
expect focus on library card.8
