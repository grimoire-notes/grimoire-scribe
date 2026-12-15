# Date this page > Pick a date (#527, addendum B), 1920 x 2560 upright, today 12 April 2027. From Dot grid, a pen cut
# and a heading: the sheet's Text field shows the heading's words with the date in them, never braces. Page > Date
# this page > Pick a date: a day on twice and a month on, 14 May 2027; Use layout dates the page so. The paper menu's
# sheet then opens on that date (Pick a date), and None takes it away.
# rust-only
# env: GRIMOIRE_SIM_SIZE=1920x2560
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
expect editor.layout_date is 2027-04-12
pentap panel layout.start
wait 200
pentap panel layout.preset.dots
wait 200
pen line 120 900 1000 900 20 0.5 0.5
wait 200
pentap panel layout.region.1
wait 100
pentap panel layout.holds
wait 200
pentap panel layout.block.heading
wait 200
shot 01-heading
pentap panel layout.tab.page
wait 100
pentap panel layout.param.date.pick
wait 100
pentap panel layout.date.day.more
wait 100
pentap panel layout.date.day.more
wait 100
pentap panel layout.date.month.more
wait 100
expect editor.layout_date is 2027-05-14
expect editor.layout_vars has date=2027-05-14
shot 02-picked
pentap panel layout.done
wait 400
expect editor.paper is layout
expect editor.page_vars is date=2027-05-14
shot 03-page
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.layout_date is 2027-05-14
pentap panel layout.tab.page
wait 100
shot 04-reopened
pentap panel layout.param.date.none
wait 100
expect editor.layout_date is
pentap panel layout.done
wait 400
expect editor.page_vars is
