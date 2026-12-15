# A centered page from the Custom layout sheet (#527), 1920 x 2560 upright. The sheet opens on the new notebook's own
# paper, nothing changed (the empty preview says how to begin). Page > Layout area > Centered: the page becomes a
# center at 80% of it with a margin on each side, the center selected (the crumb line says Page > Center). Page >
# Background opens the background chooser; Quatrefoils, Strong. Start from... on a centered page offers Into the center
# (on) or Whole page: Daily goes into the center, the margins, background and frame kept. A margin's Size tab says
# what sets it (Center: 80%) and goes to the Page tab. Use layout: the page has it.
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
expect editor.layout_crumb is Page
expect editor.layout_dirty is 0
shot 01-open
pentap panel layout.tab.page
wait 100
pentap panel layout.param.area.centered
wait 200
expect editor.layout_frame is 80%
expect editor.layout_keep is 1
expect editor.layout_crumb is Page > Center
shot 02-centered
pentap panel layout.param.back
wait 300
expect editor.layout_sub is back
shot 03-backgrounds
pentap panel layout.back.quatrefoil
wait 300
expect editor.layout_back is quatrefoil
expect editor.layout_sub is
pentap panel layout.param.back.weight.strong
wait 200
shot 04-quatrefoil
pentap panel layout.start
wait 200
expect editor.layout_sub is start
shot 05-start-into-center
pentap panel layout.preset.daily
wait 300
expect editor.layout_frame is 80%
expect editor.layout_back is quatrefoil
expect editor.layout_crumb has Page > Center
shot 06-daily-in-center
pentap panel layout.region.1
wait 100
expect editor.layout_crumb is Page > Top margin
pentap panel layout.tab.region
wait 100
shot 07-margin-size
pentap panel layout.size.center
wait 100
expect editor.layout_tab is page
pentap panel layout.done
wait 400
expect editor.paper is layout
shot 08-page
