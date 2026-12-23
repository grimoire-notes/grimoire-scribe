# settings: status_mode=1
# settings: theme=retro
# settings: shortcuts_enabled=1
# generate: tests/drag_pages_fixture.py
# env: TZ=UTC
# rust-only
# Retro's ground in a notebook (#638), as z_retro_1_home does it for the Library: the toolbar on its strip of desk at
# each place it can stand and folded, the pen picker, Paper, Display, the Pages view with its card, its keyboard and its
# second screen, the Graph, the List, the Links bar and the sheet that asks where a link goes, the page it lets choose,
# Stickers, and a toast that comes and goes. (the notebook's page is on no desk: paper to the edges) Then held sideways,
# where the page has the desk left and right of it: the time in its well there, at a minute, with the toolbar beside it,
# and with the page zoomed under it, where it lies on the paper with no well.
clock 1700000000
wait 300
tap library folder.Void
wait 200
tap library notebook.A
wait 500
expect screen is editor
expect screen.fresh is yes
shot 01-notebook
clock 1700000060
wait 300
expect screen.fresh is yes
pen line 300 600 900 700 30 0.6 0.6
wait 1200
tap panel collapse
wait 300
expect screen.fresh is yes
shot 02-folded
tap panel expand
wait 300
expect screen.fresh is yes
drag touch 1737 260 133 1200 6
wait 500
expect screen.fresh is yes
shot 03-left
drag touch 133 760 1000 100 6
wait 500
expect screen.fresh is yes
shot 04-top
drag touch 1000 100 1000 2400 6
wait 500
expect screen.fresh is yes
shot 05-foot
drag touch 1000 760 1737 260 6
wait 500
expect screen.fresh is yes
pentap panel tool-picker
wait 300
expect editor.modal is tools
expect screen.fresh is yes
shot 06-picker
pentap editor picker.ink.1
wait 300
expect screen.fresh is yes
pentap editor picker.ink.0
wait 300
expect screen.fresh is yes
tap 300 1800
wait 300
expect editor.modal is none
expect screen.fresh is yes
action display
wait 300
expect screen.fresh is yes
shot 07-display
tap panel display.done
wait 300
expect screen.fresh is yes
pentap panel paper
wait 300
expect editor.modal is paper
expect screen.fresh is yes
shot 08-paper
tap panel paper.more
wait 300
expect editor.modal is templates
expect screen.fresh is yes
tap 300 1835
wait 300
expect screen.fresh is yes
tap 1562 2125
wait 300
expect editor.modal is none
expect screen.fresh is yes
action shapes
wait 300
expect screen.fresh is yes
shot 09-shapes
action shapes
wait 300
expect screen.fresh is yes
tap panel pages
waitbg
wait 300
expect editor.modal is pages
expect screen.fresh is yes
shot 10-pages
touch down 930 551
wait 700
touch up 930 551
wait 300
expect editor.pages.context is 2
expect screen.fresh is yes
shot 11-page-card
tap panel pages.cancel
wait 300
expect screen.fresh is yes
tap panel pages.goto
wait 300
expect screen.fresh is yes
shot 13-go-to
tap 217 2365
wait 300
expect screen.fresh is yes
key 109 0
waitbg
wait 400
expect editor.pages.screen is 2
expect screen.fresh is yes
shot 14-pages-turned
tap panel pages.multi
wait 200
expect screen.fresh is yes
tap panel pages.page.11
wait 200
expect screen.fresh is yes
tap panel pages.multi
wait 200
tap panel pages.graph
wait 500
expect editor.modal is map
expect screen.fresh is yes
shot 14-graph
clock 1700000120
wait 300
expect screen.fresh is yes
tap panel map.list
wait 300
expect screen.fresh is yes
shot 15-list
clock 1700000180
wait 300
expect screen.fresh is yes
tap panel map.back
wait 300
expect screen.fresh is yes
tap panel links
wait 300
expect screen.fresh is yes
shot 16-links
pen line 300 1000 900 1200 30 0.6 0.6
wait 400
expect editor.linkto is pick
expect screen.fresh is yes
shot 17-link-to
tap panel linkto.search
wait 300
expect screen.fresh is yes
shot 18-find
tap panel find.key.cancel
wait 300
expect screen.fresh is yes
tap panel linkto.pages
wait 300
expect screen.fresh is yes
shot 19-link-pages
tap panel pages.back
wait 300
expect screen.fresh is yes
tap panel linkto.chip.3
wait 300
expect toast has Linked
expect screen.fresh is yes
shot 20-toast
wait 7000
expect toast is 
expect screen.fresh is yes
action stickers
wait 300
expect screen.fresh is yes
shot 21-stickers
tap panel stickers.cancel
wait 300
expect editor.modal is none
expect screen.fresh is yes
rotate 1
wait 1200
expect size is 2480x1860
expect screen.fresh is yes
shot 22-sideways
clock 1700000240
wait 300
expect screen.fresh is yes
# (the toolbar put down on the clock: the clock's well steps aside to the toolbar's right, and leaves nothing of itself on
# the desk. A wake puts such a toolbar back beside the page, so this one is not compared with a whole drawing)
drag touch 1995 160 200 100 6
wait 600
expect display.desk.0.0.167.66 is 0
expect display.stale.0.0.620.80 is 0
shot 23-toolbar-by-the-clock
drag touch 200 100 1995 160 6
wait 600
expect screen.fresh is yes
clock 1700000300
wait 300
expect screen.fresh is yes
pinch 1240 930 300 900 6
wait 900
expect editor.zoomed is 1
expect screen.fresh is yes
shot 24-zoomed
clock 1700000360
wait 300
expect screen.fresh is yes
pinch 1240 930 900 300 6
wait 900
expect screen.fresh is yes
