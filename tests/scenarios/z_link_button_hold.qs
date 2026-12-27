# rust-only
# generate: tests/notebook_links_fixture.py
# settings: status_mode=0
# settings: shortcuts_enabled=1
# The toolbar's link button held 600 ms (HOLD_MS), by a finger or the nib, opens the Links bar, as a hold on a pen opens
# its sizes: where the bar had only a swipe and two keys, a person with neither finds it on the button that makes the
# links. A tap on the button adds a link, as it always has; a hold's lift is never also the tap; one that moves first
# is no hold; held again with the bar up it puts the bar away; and while a link is being made a hold does nothing.
# (the launch repaints the whole screen 1.2 s and 3.5 s after it starts: past both before counting)
clock 1700000000
wait 3600
tap library folder.Void
tap library notebook.A
wait 400
expect editor.page is 1
expect editor.at.links is 1768 1438
expect editor.bar is 0
expect editor.link_mode is 0
# a press of 300 ms is the tap: the strip of a new link, no bar
touch down 1768 1438
wait 300
touch up 1768 1438
wait 200
expect editor.link_mode is 1
expect editor.strip is new
expect editor.bar is 0
# held while that link is being made: nothing, neither then nor at its lift
touch down 1768 1438
wait 700
expect editor.bar is 0
expect editor.link_mode is 1
touch up 1768 1438
wait 200
expect editor.bar is 0
expect editor.link_mode is 1
# (a tap takes it back)
tap panel links
wait 200
expect editor.link_mode is 0
expect editor.bar is 0
# held with nothing under way: the bar, while the finger is still down, in one refresh after the button's own
expect display.presents not -1
touch down 1768 1438
wait 300
expect editor.bar is 0
expect editor.owner is panel finger
wait 400
expect editor.bar is open
expect editor.link_mode is 0
expect display.presents has fast 1718 1388 100 100, ui
shot 01-links-bar
# its lift does nothing more: no link begun, the bar as it was
touch up 1768 1438
wait 200
expect editor.bar is open
expect editor.link_mode is 0
expect editor.owner is none
expect editor.page is 1
# the bar's own way out, and nothing was done to the page
action close-menu
wait 200
expect editor.bar is 0
expect editor.strokes is 0
expect editor.undo_kind is
# held, but moved off first: no hold, and lifted beside the button no tap
touch down 1768 1438
touch move 1640 1438
wait 700
expect editor.bar is 0
touch up 1640 1438
wait 200
expect editor.bar is 0
expect editor.link_mode is 0
# the nib held on it: the same, and no ink
pen down 1768 1438 0.4
wait 700
expect editor.bar is open
pen up 1768 1438
wait 200
expect editor.bar is open
expect editor.link_mode is 0
expect editor.strokes is 0
# held again with the bar up: the bar is put away, and no link is begun
touch down 1768 1438
wait 700
touch up 1768 1438
wait 300
expect editor.bar is 0
expect editor.link_mode is 0
# (a hold there opens it once more)
touch down 1768 1438
wait 700
touch up 1768 1438
wait 200
expect editor.bar is open
# with the bar up the button is under it, or beside it as before: a tap there leaves the bar and adds a link
tap 1768 1438
wait 300
expect editor.bar is 0
expect editor.link_mode is 1
tap panel links
wait 200
expect editor.link_mode is 0
# (a sheet over the page: the button takes no press, held or not)
tap panel paper
wait 300
expect editor.modal is paper
touch down 1768 1438
wait 700
expect editor.bar is 0
touch up 1768 1438
wait 200
expect editor.bar is 0
expect editor.link_mode is 0
quit
