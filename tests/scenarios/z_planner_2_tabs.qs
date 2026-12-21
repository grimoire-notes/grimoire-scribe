# rust-only
# env: GRIMOIRE_SIM_TODAY=2027-01-06
# settings: status_mode=1
# settings: panel_x=20
# settings: panel_y=320
# A planner's tabs are links a finger follows (#493): made from New planner as it opens, the planner opens on
# 2027-01-06's day page (11); a finger tap on the March tab goes to March 2027's month page (73), whose own tab is
# no link (its document links: 13 other tabs, 2 arrows, 31 day cells, 5 week numbers); the Index tab goes to page 1.
# The tabs are the 12 mm column at the right edge of 1860 x 2480 (x 1659 to 1801), under the 12 mm top band (from
# y 142), Index, Year, then January to December, each 163 px tall (editor.doclink.<n> gives each link's target page
# and area). The floating panel is moved to the left edge first: at its default place it covers the tab column.
wait 300
tap library add
tap library add.new-planner
wait 200
expect library.planner is 2027-01 12 mon index,year,month,week,day,notes 433 8501
tap library planner.create
wait 3000
expect screen is editor
expect editor.page is 11
# the March tab (the 5th from the top)
tap 1730 875
wait 400
shot 01-march
expect editor.page is 73
expect editor.doclinks is 51 8501
# the Index tab (the 1st)
tap 1730 223
wait 400
expect editor.page is 1
# the Index page's own tab is no link: 13 tabs and 14 rows
expect editor.doclinks is 27 8501
