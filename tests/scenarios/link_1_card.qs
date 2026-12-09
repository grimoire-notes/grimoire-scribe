# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20 GRIMOIRE_SIM_DEVICE_NAME=Slate
# Settings > Pair a computer (2.4, Link to Napture): a computer's begin is refused while no card is open; the card
# opens and waits; a begin then shows the code big on the card, and nowhere else (no toast); Cancel closes it, and a
# begin is refused again. A second card pairs: the card says which computer paired, Done closes it, and the
# computer is paired. The name the link announces is the device's own (sys_device_name), not a fixed one.
wait 300
expect linkui.link.name is Slate
link begin Early Laptop
expect linkui.link.begins is refused
tap library settings
wait 300
expect library.sheet is settings
tap library link.pair
wait 500
expect linkui.sheet is card
expect linkui.phase is waiting
expect linkui.code is
shot 01-waiting
link begin Lucía’s MacBook
wait 300
expect linkui.link.begins is refused|ok
expect linkui.phase is code
expect linkui.code not
expect toast is
shot 02-code
tap library linkui.cancel
wait 300
expect linkui.sheet is none
expect library.sheet is settings
link begin Late Laptop
expect linkui.link.begins is refused|ok|refused
# a pairing that goes through
tap library link.pair
wait 500
expect linkui.phase is waiting
link begin Lucía’s MacBook
wait 300
expect linkui.phase is code
link code right
wait 300
expect linkui.phase is paired
expect linkui.text is Paired with Lucía’s MacBook.
expect toast is
shot 03-paired
tap library linkui.done
wait 300
expect linkui.sheet is none
expect linkui.link.peers is Lucía’s MacBook
quit
