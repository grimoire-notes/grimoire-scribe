# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# The pairing card after wrong codes (2.4): five wrong codes typed on the computer lock the pairing for 30 s, as
# Share's codes do; the card says so with the seconds left (by tens), a new begin is refused meanwhile, no computer
# is paired, and Cancel closes it. Opened again while locked, it says so and nothing is announced.
wait 300
tap library settings
wait 300
tap library link.pair
wait 500
expect linkui.link.announcing is 1
link begin Guessing Laptop
wait 300
expect linkui.phase is code
link code wrong
link code wrong
link code wrong
link code wrong
wait 300
expect linkui.phase is code
link code wrong
wait 300
expect linkui.phase is locked
expect linkui.text is Too many wrong codes. Try again in 30 seconds.
expect linkui.code is
link begin Guessing Laptop
expect linkui.link.begins is ok|refused
expect linkui.link.peers is
expect linkui.link.announcing is 0
shot 01-locked
tap library linkui.cancel
wait 300
expect linkui.sheet is none
tap library link.pair
wait 500
expect linkui.phase is locked
expect linkui.link.announcing is 0
tap library linkui.cancel
wait 300
expect linkui.sheet is none
quit
