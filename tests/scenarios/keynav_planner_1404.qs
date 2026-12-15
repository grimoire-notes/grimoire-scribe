# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_TODAY=2027-01-06
# env: GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# keynav_planner at 1404 x 1872 (issue #526): the ring on Create planner, up to Days' layout, its list with the ring
# on the layout Days has, B back to the sheet.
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
expect focus on library planner.create
shot 01-ring
key 544 0 1
keyup 544 0 1
wait 100
key 544 0 1
keyup 544 0 1
wait 100
key 544 0 1
keyup 544 0 1
wait 200
expect focus on library planner.kind.day.layout
key 304 0 1
keyup 304 0 1
wait 300
expect library.planner_chooser is day
expect focus on library planner.choice.1
expect focus.count is 13
shot 02-chooser
key 305 0 1
keyup 305 0 1
wait 300
expect library.planner_chooser is 
expect focus on library planner.kind.day.layout
