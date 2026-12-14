# Date placeholders on a custom layout's page (#527, the owner's "none of the date placeholders work": a page made
# from a layout had no date, so {date}, {week}... printed nothing, and only the sheet's Text field showed them in
# braces). 1920 x 2560 upright, today 12 April 2027. A new notebook's page: the Custom layout sheet starts on its own
# paper, dated today; from Dot grid, a pen cut, the top a heading of "{date} {week}". Date this page None first: the
# page has no date and prints nothing for them (never the braces). Then the page given a date from its paper menu
# (the sheet again, Use layout: today); then a page added after it, dated the day it is added.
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
expect editor.layout is paper:5
expect editor.layout_vars has date=2027-04-12
pentap panel layout.start
wait 200
pentap panel layout.preset.dots
wait 200
pen line 120 900 1000 900 20 0.5 0.5
wait 200
pentap panel layout.region.1
wait 100
pentap panel layout.holds
wait 100
pentap panel layout.block.heading
wait 100
pentap panel layout.param.text
wait 200
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.token.date
pentap panel layout.key.space
pentap panel layout.token.week
expect editor.layout_text is {date} {week}
pentap panel layout.key.done
wait 200
expect editor.layout is down[heading *2153 | paper:10 *2847]
shot 01-sheet
# Date this page: None (as a page made before 2.5's dates)
pentap panel layout.tab.page
wait 100
pentap panel layout.param.date.none
wait 100
expect editor.layout_vars is
pentap panel layout.done
wait 400
expect editor.paper is layout
expect editor.page_vars is
expect editor.page_texts is
shot 02-undated
# the paper menu dates it: the sheet opens dated today, Use layout
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.layout_vars has date=2027-04-12
pentap panel layout.done
wait 400
expect editor.page_vars is date=2027-04-12
expect editor.page_texts is Monday 12 April 2027 15
shot 03-dated
# a page added after it: the day it is added
pentap panel next
wait 300
expect editor.pages is 2
expect editor.page_vars is date=2027-04-12
expect editor.page_texts is Monday 12 April 2027 15
pentap panel pages
wait 600
shot 04-pages
