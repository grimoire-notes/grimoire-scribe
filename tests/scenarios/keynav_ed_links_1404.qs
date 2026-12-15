# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# root: z_bar_0_make
# keynav_ed_links on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The Links bar and Link to... with the keys (issue #526): the bar's chips, its rows and its X (never the ring's
# first place); Enter on a chip looks at its page; Esc closes the bar. A link being made: its strip's Cancel is the
# ring's one place; the lasso drawn, Link to... with its chips and tool row, Esc makes no link.
clock 1700000000
wait 3700
tap library card.1
wait 300
expect editor.page is 1
expect editor.links is 3 3
swipe 2 930 1300 0 -400
wait 300
expect editor.bar is open
expect focus.surface is editor.links
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
expect focus on panel bar.chip.1
expect focus.unreachable is none
shot 01-bar
key 106 0
keyup 106 0
wait 150
expect focus on panel bar.chip.2
key 28 0
keyup 28 0
wait 400
expect editor.bar is peek
expect focus.surface is editor.links
shot 02-peek
key 1 0
keyup 1 0
wait 300
expect editor.bar is 0
expect editor.page is 1
# a link being made: the strip's Cancel
key 38 0
keyup 38 0
wait 300
expect editor.strip is new
expect focus.surface is editor.strip
key 108 0
keyup 108 0
wait 150
expect focus.id is 1:0
shot 03-strip
pen line 1000 600 1500 800 30 0.6 0.6
wait 300
expect editor.linkto is pick
expect focus.surface is editor.linkto
key 108 0
keyup 108 0
wait 150
expect focus.shown is 1
expect focus.unreachable is none
shot 04-linkto
key 1 0
keyup 1 0
wait 300
expect editor.linkto is 0
expect editor.links is 3 3
# Cancel on the strip with Enter
key 38 0
keyup 38 0
wait 300
expect editor.strip is new
key 108 0
keyup 108 0
wait 150
key 28 0
keyup 28 0
wait 300
expect editor.strip is 0
