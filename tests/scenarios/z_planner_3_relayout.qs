# rust-only
# env: GRIMOIRE_SIM_TODAY=2027-01-06
# settings: status_mode=1
# Changing a planner's day layout for all its days (#493): made from New planner as it opens (on 2027-01-06's day
# page, 11), Paper, Custom layout opens the page's layout; its first region (the date heading, with its arrows and
# its link to the week) becomes Blank; Use layout, All pages: every day page takes it, and the planner's links are
# made again for those pages only (planner_relink): a day page keeps its 14 tabs and loses its 3 heading links,
# 1,093 fewer in all (the 728 arrows and 365 week links of DESIGN 1.5: 8501 - 1093 = 7408). The next day's page shows the change. Needs lane E's host and lane C's
# builder; region 1 is the heading in reading order (INT confirms the n against editor.layout_sel).
wait 300
tap library add
tap library add.new-planner
wait 200
tap library planner.create
wait 3000
expect screen is editor
expect editor.page is 11
expect editor.doclinks is 17 8501
expect editor.layout has heading
pentap panel paper
wait 200
expect editor.modal is paper
pentap panel paper.layout
wait 300
expect editor.modal is layout
# (the builder draws with the page's own bindings: its date heading and arrows as on the page)
expect editor.layout_vars has unit=day
expect editor.layout_vars has date=2027-01-06
shot 01-builder
pentap panel layout.region.1
pentap panel layout.tab.block
pentap panel layout.holds
wait 100
pentap panel layout.block.blank
wait 100
expect editor.layout_dirty is 1
pentap panel layout.done
wait 600
pentap panel layout.apply.all
wait 3000
shot 02-applied
expect editor.modal is none
expect editor.page is 11
expect editor.doclinks is 14 7408
pentap panel next
wait 300
expect editor.page is 12
expect editor.layout has blank
expect editor.doclinks is 14 7408
# the week page before them keeps its layout and its links
pentap panel previous
pentap panel previous
pentap panel previous
pentap panel previous
wait 300
expect editor.page is 8
expect editor.layout has repeat
