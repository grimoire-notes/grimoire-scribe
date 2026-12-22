# rust-only
# env: GRIMOIRE_SIM_TODAY=2027-01-06
# settings: status_mode=1
# New planner (#493): the Home's + menu, New planner; the sheet opens on the simulator's month with every kind on
# (its summary: the span, the week's first day, the kinds, pages and links); fewer months, Sunday weeks and Notes
# off change the counts; Cancel closes it; opened again and created as it opens, the planner is a notebook open on
# today's page (2027-01-06: page 11) with 433 pages and the toast. Needs lane E's host (the Add menu's
# add.new-planner row, the library.planner probes, the sheet's planner.* names through library_control_point).
# The full-year link count, 8501, is DESIGN 1.5's with the real presets and lyt_links (lanes A and B).
wait 300
expect screen is library
tap library add
tap library add.new-planner
wait 200
shot 01-new-planner
expect library.sheet is planner
expect library.planner is 2027-01 12 mon index,year,month,week,day,notes 433 8501
expect library.planner_making is 0
# ten months, weeks from Sunday, no Notes: 1 + 1 + 10 + 45 + 304 = 361 pages (only the page count is fixed here:
# the links are the presets')
tap library planner.months.less
tap library planner.months.less
tap library planner.week.sun
tap library planner.kind.notes
wait 100
expect library.planner has 2027-01 10 sun index,year,month,week,day 361 
shot 02-ten-months
# a month on: February 2027 to November 2027
tap library planner.start.next
wait 100
expect library.planner has 2027-02 10 sun index,year,month,week,day 
tap library planner.cancel
wait 200
expect library.sheet is none
# again, as it opens: a year from January, everything on
tap library add
tap library add.new-planner
wait 200
expect library.planner is 2027-01 12 mon index,year,month,week,day,notes 433 8501
tap library planner.create
wait 3000
shot 03-planner-open
expect screen is editor
expect editor.pages is 433
expect editor.page is 11
expect editor.paper is layout
expect editor.doclinks is 17 8501
