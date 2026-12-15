# settings: status_mode=1
# generate: tests/keys_fixture.py --books 13
# rust-only
# Touch and the keys (issue #526): a finger's tap hides the ring, and the control tapped is where the next arrow
# shows it again; the ring's own taps (Enter) leave it shown.
wait 200
tap library folder.Shelf
wait 300
key 108 0
keyup 108 0
wait 100
expect focus on library card.1
expect focus.ring not
# a tap on Sort: its list opens, and the ring goes
tap library sort
wait 200
expect library.sheet not none
expect focus.shown is 0
expect focus.ring is
shot 01-tapped
key 1 0
keyup 1 0
wait 200
expect library.sheet is none
expect focus.shown is 0
# the next arrow shows the ring on the control tapped, and moves nothing
key 108 0
keyup 108 0
wait 100
expect focus.shown is 1
expect focus on library sort
shot 02-back-on-the-tapped
# Enter on it: the list opens with the ring shown on it
key 28 0
keyup 28 0
wait 200
expect library.sheet not none
expect focus.shown is 1
expect focus on library sort.name-az
shot 03-sort-by-keys
key 1 0
keyup 1 0
wait 200
expect focus on library sort
