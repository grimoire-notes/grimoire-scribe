# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_TODAY=2027-01-06
# rust-only
# The New planner sheet by a controller (issue #526), on a 1860 x 2480 screen. The first d-pad press puts the ring on
# Create planner; Up walks the sheet's rows (Notes pages' +, the kinds' layouts). A on a kind's layout opens its list,
# the ring on the layout the kind has; Down past a screen's last row turns to the next screen, Up past its first turns
# back. A chooses a layout: the list closes with the ring back on the kind's row, and the summary counts the new
# links. B closes the list, then the sheet.
wait 300
tap library add
tap library add.new-planner
wait 200
expect library.sheet is planner
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
key 547 0 1
keyup 547 0 1
wait 200
expect focus.surface is library.planner
expect focus.count is 20
expect focus on library planner.create
shot 01-ring
key 544 0 1
keyup 544 0 1
wait 200
expect focus on library planner.notes.more
key 544 0 1
keyup 544 0 1
wait 200
expect focus on library planner.kind.notes.layout
key 544 0 1
keyup 544 0 1
wait 200
expect focus on library planner.kind.day.layout
shot 02-day-layout
# Days' layouts: the ring on Planner day, the one it has
key 304 0 1
keyup 304 0 1
wait 300
expect library.planner_chooser is day
expect focus.surface is library.planner
expect focus.count is 14
expect focus on library planner.choice.1
shot 03-chooser
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 100
key 545 0 1
keyup 545 0 1
wait 200
expect focus on library planner.choice.13
# (past Habits, the screen's last row: the next screen, the ring on its first row, Project)
key 545 0 1
keyup 545 0 1
wait 300
expect focus on library planner.choice.14
shot 04-screen-two
key 544 0 1
keyup 544 0 1
wait 300
expect focus on library planner.choice.13
key 545 0 1
keyup 545 0 1
wait 300
expect focus on library planner.choice.14
# A: Project for the days, the list closed, the ring back on Days' layout
key 304 0 1
keyup 304 0 1
wait 300
expect library.planner_chooser is 
expect focus on library planner.kind.day.layout
expect library.planner is 2027-01 12 mon index,year,month,week,day,notes 433 2298
shot 05-chosen
key 304 0 1
keyup 304 0 1
wait 300
expect library.planner_chooser is day
expect focus on library planner.choice.14
key 305 0 1
keyup 305 0 1
wait 300
expect library.planner_chooser is 
expect focus on library planner.kind.day.layout
key 305 0 1
keyup 305 0 1
wait 300
expect library.sheet is none
