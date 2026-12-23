# rust-only
# generate: tests/profile_fixture.py
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# settings: shortcuts_enabled=1
# What is under way on the profile page as something else comes (issue #662): Back and a controller that connects take nothing
# from the pen that writes in a box; a box left by the way of Quick settings has its ink when it is opened again; three
# fingers that type faster than they lift lose no letter; and a picture begun with another number of cells keeps its draft.
wait 100
tap library profile
waitfor profile.counting is 0
tap profile arrange
wait 600
tap profile note
wait 200
expect profile.ink.strokes is 62
pentap profile ink.clear
pen down profile ink.10.20
pen move profile ink.40.25
# Back on the reader's own key, and a pad that connects, with the pen on the glass
key 1 0
wait 100
expect profile.over is ink
expect profile.ink.live is 1
hid attach pad Test Pad
wait 100
expect toast is
expect profile.ink.live is 1
pen up profile ink.50.20
pen down profile ink.10.50
pen move profile ink.40.55
pen up profile ink.50.50
pen leave
wait 1000
expect profile.ink.strokes is 2
shot 01-box
# down from the top edge, and to Settings: the page is left with the box open
touch down 930 40
touch move 930 120
wait 150
touch up 930 120
wait 200
tap panel quick.settings
wait 400
expect screen is library
action back
wait 300
tap library profile
wait 300
expect profile.note is ink 62
tap profile arrange
wait 600
tap profile note
wait 200
expect profile.ink.strokes is 2
shot 02-box-again
# cancelled it is gone: the note is as it was
tap profile ink.cancel
wait 200
tap profile note
wait 200
expect profile.ink.strokes is 62
tap profile ink.cancel
wait 200
# each finger down before the one before it is up
tap profile masthead
wait 200
tap profile you.name
wait 300
finger 1 down 133 1722
frame 40
finger 2 down 310 1722
frame 40
finger 1 up 133 1722
frame 40
finger 3 down 487 1722
frame 40
finger 2 up 310 1722
frame 40
finger 3 up 487 1722
frame 40
wait 300
expect profile.text is Wren Halloway123
tap profile kb.cancel
wait 200
# two pictures begun, each with its own number of cells
tap profile you.cells.16
tap profile you.make
wait 200
expect profile.pixel.grid is 16x16
expect profile.pixel.count is 0
pentap profile pixel.cell.2.2
pentap profile pixel.cell.2.9
pentap profile pixel.close
pen leave
wait 1000
tap profile you.cells.64
wait 100
tap profile you.make
wait 200
expect profile.pixel.grid is 64x64
pentap profile pixel.cell.2.2
pentap profile pixel.close
pen leave
wait 1000
tap profile you.cells.16
wait 100
tap profile you.make
wait 200
expect profile.pixel.grid is 16x16
expect profile.pixel.count is 2
pentap profile pixel.close
pen leave
wait 200
expect profile.picture has pixels 32x32
