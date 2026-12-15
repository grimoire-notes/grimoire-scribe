# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20 GRIMOIRE_STATE={state} GRIMOIRE_CHECK_FOCUS=1
# A link sheet by a controller (issue #526): B is its Cancel (Don't allow, Not now) by its printed label in
# either layout, A and the d-pad do nothing (a button never says yes), and the ring stays off the sheet.
wait 200
hid attach pad Xbox Wireless Controller
wait 50
hid keys Xbox Wireless Controller
link peer Lucía’s MacBook
link live
waitfor linkui.sheet is live
wait 1200
key 304 0 1
keyup 304 0 1
wait 300
key 545 0 1
keyup 545 0 1
wait 300
key 315 0 1
keyup 315 0 1
wait 300
expect linkui.sheet is live
expect linkui.link.answers is
expect focus.shown is 0
shot 01-buttons-swallowed
key 305 0 1
keyup 305 0 1
wait 300
expect linkui.sheet is none
expect linkui.link.answers is live no
# a Switch-layout controller: its A (305) does nothing, its B (304) is Not now
hid attach pad Pro Controller
wait 50
hid keys Pro Controller
link pdf 4096 2027 Planner.pdf
waitfor linkui.sheet is pdf
wait 1200
key 305 0 1
keyup 305 0 1
wait 300
expect linkui.sheet is pdf
expect linkui.link.answers is live no
key 304 0 1
keyup 304 0 1
wait 300
expect linkui.sheet is none
expect toast is Not imported.
expect linkui.link.answers is live no|pdf no
quit
