# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_TODAY=2027-01-06
# env: GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# The New planner sheet by a keyboard (issue #526). The first Down puts the ring on Create planner; Up walks to
# Days' layout and Enter opens its list, the ring on Planner day. Page Down and Page Up (bound: the Library's page
# keys) turn the list's screens (three here) as its arrows, the ring on the new screen's first place; past the last
# screen they do nothing. Esc closes the list, the ring back on Days' layout, then the sheet.
wait 300
tap library add
tap library add.new-planner
wait 200
expect library.sheet is planner
key 108 0
keyup 108 0
wait 200
expect focus on library planner.create
key 103 0
keyup 103 0
wait 100
key 103 0
keyup 103 0
wait 100
key 103 0
keyup 103 0
wait 200
expect focus on library planner.kind.day.layout
key 28 0
keyup 28 0
wait 300
expect library.planner_chooser is day
expect focus on library planner.choice.1
key 109 0
keyup 109 0
wait 300
expect library.planner_chooser is day
expect focus.shown is 1
expect focus on library planner.choice.13
expect focus.unreachable is none
shot 01-page-down
key 109 0
keyup 109 0
wait 300
expect focus on library planner.choice.25
shot 02-last
# (the last screen: Page Down turns nothing)
key 109 0
keyup 109 0
wait 300
expect library.planner_chooser is day
expect focus on library planner.choice.25
key 104 0
keyup 104 0
wait 300
expect focus.shown is 1
expect focus.surface is library.planner
expect library.planner_chooser is day
expect focus on library planner.choice.13
key 1 0
keyup 1 0
wait 300
expect library.planner_chooser is 
expect focus on library planner.kind.day.layout
key 1 0
keyup 1 0
wait 300
expect library.sheet is none
