# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_ed_pages on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The Pages view with the keys (issue #526): the ring starts on the open page's tile; the arrows walk the tiles and
# the rows above and under them; past a row's last tile Right turns to the next screen, past its first Left to the
# previous one (landing on the screen's first tile, or where the ring last was on it); the Menu key holds a tile,
# whose card the ring walks (its Cancel the way back); Enter is a tap (a tick), twice a double tap (the page opens).
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
wait 200
expect editor.pages is 11
expect editor.page is 11
pentap panel pages
wait 400
expect editor.modal is pages
expect editor.pages.screen is 2
expect focus.surface is editor.pages
key 108 0
keyup 108 0
wait 150
expect focus on panel pages.page.11
expect focus.unreachable is none
shot 01-pages
key 105 0
keyup 105 0
wait 150
expect focus on panel pages.page.10
key 105 0
keyup 105 0
wait 400
expect editor.pages.screen is 1
expect focus on panel pages.page.1
key 106 0
keyup 106 0
wait 100
key 106 0
keyup 106 0
wait 100
expect focus on panel pages.page.3
shot 02-screen-1
key 106 0
keyup 106 0
wait 400
expect editor.pages.screen is 2
expect focus on panel pages.page.10
key 105 0
keyup 105 0
wait 400
expect editor.pages.screen is 1
expect focus on panel pages.page.3
# the Menu key holds a tile: its card, Esc closes it
key 139 0
keyup 139 0
wait 900
expect focus.surface is editor.pages.card
expect focus on panel pages.open
expect focus.unreachable is none
shot 03-card
key 1 0
keyup 1 0
wait 300
expect focus.surface is editor.pages
expect editor.modal is pages
expect focus on panel pages.page.3
# Enter is a tap: a tick; twice, a double tap, opens the page (the card's Open does too)
key 28 0
keyup 28 0
wait 600
expect editor.modal is pages
expect editor.pages.ticks is 3
expect focus.shown is 1
expect focus on panel pages.page.3
key 28 0
keyup 28 0
wait 600
expect editor.pages.ticks is
key 28 0
keyup 28 0
key 28 0
keyup 28 0
wait 400
expect editor.modal is none
expect editor.page is 3
