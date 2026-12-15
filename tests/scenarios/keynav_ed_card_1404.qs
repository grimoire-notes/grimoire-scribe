# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# root: z_bar_0_make
# keynav_ed_card on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# A link's long-press card with the keys (issue #526): on a Links bar chip, the Menu key (a controller's X) holds
# it, which opens its card; the ring walks its rows, first on Rename, never first on Delete; Esc (B) closes the
# card, the bar still up; Enter on Delete deletes the entry's links.
clock 1700000000
wait 3700
tap library card.1
wait 300
expect editor.links is 3 3
swipe 2 930 1300 0 -400
wait 300
expect editor.bar is open
key 545 0 1
keyup 545 0 1
wait 150
expect focus on panel bar.chip.1
key 307 0 1
keyup 307 0 1
wait 1000
expect editor.link_card is 1
expect editor.link_card.rows is rename retarget delete
expect focus.surface is editor.card
expect focus on panel card.rename
expect focus.unreachable is none
shot 01-card
key 305 0 1
keyup 305 0 1
wait 300
expect editor.link_card is 0
expect editor.bar is open
expect focus.surface is editor.links
expect focus on panel bar.chip.1
key 307 0 1
keyup 307 0 1
wait 1000
expect editor.link_card is 1
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
expect focus on panel card.delete
key 304 0 1
keyup 304 0 1
wait 300
expect editor.links is 1 1
expect editor.link_card is 0
