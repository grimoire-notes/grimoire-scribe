# Mix and match (#493): one page made of other layouts, on a 1860 x 2480 screen, from New notebook. Needs lane E's
# host (the Custom layout tile paper.layout, library.sheet "layout", library.layout, the layout.* names through tap
# library), lane A's presets and My layouts; INT installs it. The page split across with a month calendar at the left,
# saved to My layouts as "cal"; the Week preset put into the right region (the block chooser's Layout...); the saved
# "cal" put into the left region the same way (from My layouts); a region inside the week set to Graph paper (region
# 5 in reading order: cal's month and paper, the week's heading, a day's heading, a day's paper); the week starting on
# Sunday; Save... on it (a saved layout now, so it asks: Save as new..., "mix"); Start from... > My layouts takes
# "mix" back (layout.mine.2 with My layouts listed by name, cal then mix: INT sets the number to lane A's order); Use
# layout; the notebook made on it. The preset's sizes are lane A's to tune, so the checks on the week's part are
# "has".
# rust-only
# env: GRIMOIRE_SIM_SIZE=1860x2480
wait 300
tap library add
wait 200
tap library add.new-notebook
wait 200
expect library.sheet is new
tap library paper.layout
wait 300
expect library.sheet is layout
tap library layout.start
wait 200
tap library layout.preset.dots
wait 200
tap library layout.split.across
wait 100
expect library.layout is across[paper:10 *1 | paper:10 *1]
tap library layout.region.1
wait 100
tap library layout.holds
wait 100
tap library layout.block.month
wait 100
expect library.layout is across[month *1 | paper:10 *1]
# Save... names a new layout on the keyboard
tap library layout.save
wait 200
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.c
tap library layout.key.a
tap library layout.key.l
tap library layout.key.done
wait 300
# the Week preset into the right region
tap library layout.region.2
wait 100
tap library layout.holds
wait 100
tap library layout.graft
wait 200
shot 01-layout-chooser
tap library layout.preset.week
wait 300
expect library.layout has across[month *1 | down[heading
expect library.layout has repeat(7 day)
# the saved "cal" into the left region
tap library layout.region.1
wait 100
tap library layout.holds
wait 100
tap library layout.graft
wait 200
tap library layout.sub.mine
wait 200
shot 02-my-layouts
tap library layout.mine.1
wait 300
expect library.layout has across[across[month *1 | paper:10 *1] *1 | down[heading
expect library.layout has repeat(7 day)
shot 03-mixed
# inside the week: the first day's paper to Graph paper
tap library layout.region.5
wait 100
tap library layout.param.kind
wait 200
tap library layout.paper.11
wait 200
expect library.layout has paper:11
tap library layout.tab.page
wait 100
tap library layout.param.weekstart.6
wait 100
# a saved layout now ("cal" was saved from this sheet): Save... asks, Save as new... names it
tap library layout.save
wait 600
shot 04-save-ask
tap library layout.save.new
wait 200
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.bksp
tap library layout.key.m
tap library layout.key.i
tap library layout.key.x
tap library layout.key.done
wait 300
# taken back from Start from...
tap library layout.start
wait 200
tap library layout.sub.mine
wait 200
tap library layout.mine.2
wait 300
expect library.layout has across[across[month *1 | paper:10 *1] *1 | down[heading
expect library.layout has paper:11
tap library layout.done
wait 300
expect library.sheet is new
expect library.paper is layout
tap library create
wait 500
expect screen is editor
expect editor.paper is layout
expect editor.layout has across[across[month *1 | paper:10 *1] *1 | down[heading
expect editor.layout has repeat(7 day)
shot 05-page
