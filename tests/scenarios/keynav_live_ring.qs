# settings: status_mode=1
# settings: shortcuts_enabled=1
# generate: tests/keys_fixture.py --books 13
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# rust-only
# The focus ring in Live view (issue #545; the owner: "the new controller highlights don't show in the live
# view"): the ring a controller or the keys move is a layer of Live view's stream (live.ring: its box, the
# panel's focus.ring), which a browser draws over the tiles as the panel shows it (live.ring.stale 0: no pixel
# of its bands more than a unit of gray off; live.stale over its black band 0), the frame holding the screen under it
# (live.frame.stale 0). It moves with the ring's own presents, goes with a tap and comes with the next press,
# rides over the notebook's toolbar, follows a turn, and goes with the pairing card and with sleep.
wait 200
hid attach pad Xbox Wireless Controller
wait 50
tap library add
tap library add.share
wait 300
tap share live
wait 300
expect live.state is 2
tap share done
wait 300
expect screen is library
expect live.state is 0
expect live.ring is
expect live.ring.stale is none
hid keys Xbox Wireless Controller
tap library folder.Shelf
wait 300
key 545 0 1
keyup 545 0 1
wait 100
expect focus on library card.1
expect focus.ring is 38 712 426 560
expect live.ring is 38 712 426 560
expect live.ring.stale is 0
expect live.stale.98.715.306.6 is 0
expect live.frame.stale is 0
shot 01-ring
# the d-pad moves it (the ring's own presents): Live view's ring moves with it, nothing of it left behind
key 547 0 1
keyup 547 0 1
wait 100
expect focus on library card.2
expect focus.ring is 490 712 426 560
expect live.ring is 490 712 426 560
expect live.ring.stale is 0
expect live.stale.98.715.306.6 is 0
expect live.stale.550.715.306.6 is 0
expect live.frame.stale is 0
# a tap hides it, in Live view too; the next press shows it again
tap library sort
wait 200
expect library.sheet not none
expect focus.shown is 0
expect live.ring is
expect live.stale.550.715.306.6 is 0
key 305 0 1
keyup 305 0 1
wait 200
expect library.sheet is none
key 545 0 1
keyup 545 0 1
wait 100
expect focus.shown is 1
expect focus.ring is 1394 712 426 560
expect live.ring is 1394 712 426 560
expect live.ring.stale is 0
expect live.frame.stale is 0
# a notebook: A opens it; Start gives the ring the toolbar, over the panel's layer
key 545 0 1
keyup 545 0 1
wait 100
expect focus.ring not
expect live.ring.stale is 0
key 304 0 1
keyup 304 0 1
wait 300
expect screen is editor
key 315 0 1
keyup 315 0 1
wait 200
expect focus.toolbar is 1
expect focus.shown is 1
expect focus.ring is 1706 296 124 124
expect live.ring is 1706 296 124 124
expect live.ring.stale is 0
expect live.frame.stale is 0
shot 02-toolbar
key 545 0 1
keyup 545 0 1
wait 100
expect focus.ring is 1706 404 124 124
expect live.ring is 1706 404 124 124
expect live.ring.stale is 0
# sideways: the ring follows the turn, and Live view's with it
rotate 1
wait 400
expect rotation is 1
expect focus.ring is 1964 310 124 124
expect live.ring is 1964 310 124 124
expect live.ring.stale is 0
expect live.frame.stale is 0
shot 03-sideways
rotate 0
wait 400
expect focus.ring is 1706 404 124 124
expect live.ring is 1706 404 124 124
expect live.ring.stale is 0
# sleep takes it away (the wake gives the arrows back to the page: no ring until Start, in Live view too)
sleep
wait 300
expect live.state is 1
expect live.ring is
wake
wait 400
expect live.state is 0
expect focus.ring is
expect live.ring is
expect focus.toolbar is 0
key 315 0 1
keyup 315 0 1
wait 200
expect focus.toolbar is 1
expect focus.ring is 1706 296 124 124
expect live.ring is 1706 296 124 124
expect live.ring.stale is 0
# the pairing card: none while it is up
key 305 0 1
keyup 305 0 1
wait 200
expect focus.toolbar is 0
hid keys
key 1 0
keyup 1 0
wait 700
expect screen is library
hid keys Xbox Wireless Controller
key 545 0 1
keyup 545 0 1
wait 100
expect focus.ring not
expect live.ring not
tap library add
tap library add.share
wait 300
expect live.state is 2
expect live.ring is
tap share done
wait 300
expect live.state is 0
quit
