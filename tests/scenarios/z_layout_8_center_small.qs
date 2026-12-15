# The Custom layout sheet's new parts on the smallest screen (#527), 1404 x 1872, in Spanish: upright (the stacked
# arrangement), then turned sideways. A centered page's Page tab, the background chooser, the Holds panel and Start
# from... with its Into the center chips; every text fits, nothing cut short.
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872
# env: GRIMOIRE_LANG=es
# env: GRIMOIRE_SIM_TODAY=2027-04-12
wait 300
tap library add
wait 200
tap library add.new-notebook
wait 200
tap library create
wait 500
expect screen is editor
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.modal is layout
expect editor.layout_mode is stacked
shot 01-open
pentap panel layout.tab.page
wait 100
pentap panel layout.param.area.centered
wait 200
expect editor.layout_frame is 80%
shot 02-page-tab
pentap panel layout.insp.next
wait 100
shot 03-page-tab-2
pentap panel layout.tab.block
wait 100
pentap panel layout.holds
wait 200
expect editor.layout_sub is holds
shot 04-holds
pentap panel layout.holds.back
wait 100
pentap panel layout.tab.page
wait 100
pentap panel layout.insp.next
wait 100
pentap panel layout.insp.next
wait 100
pentap panel layout.param.back
wait 300
expect editor.layout_sub is back
shot 05-backgrounds
pentap panel layout.back.10
wait 200
expect editor.layout_back is 10
pentap panel layout.start
wait 200
shot 06-start-into
pentap panel layout.sub.back
wait 100
rotate 1
wait 400
expect size is 1872x1404
expect editor.layout_mode is wide
shot 07-sideways
pentap panel layout.tab.page
wait 100
shot 08-sideways-page
pentap panel layout.start
wait 200
shot 09-sideways-start
pentap panel layout.sub.back
wait 100
pentap panel layout.tab.block
wait 100
pentap panel layout.holds
wait 200
shot 10-sideways-holds
