# rust-only
# generate: tests/profile_fixture.py
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# The device turned and put to sleep while the profile page is arranged (issue #662): on the page with something picked, on
# every sheet and in every box, it is still there afterward, and what was written or typed so far with it.
wait 100
tap library profile
waitfor profile.counting is 0
tap profile arrange
wait 600
# turned with a block picked up: it is still, and goes where it is put on the page as it is now
tap profile grip.shelf
wait 200
rotate 1
wait 300
expect profile.state is arrange
expect profile.picked is shelf
shot 01-picked-sideways
tap profile page.1200.120
wait 300
expect profile.blocks is masthead ledger stamps shelf featured note
sleep
wait 200
wake
wait 300
expect profile.state is arrange
expect profile.undo is 1
tap profile undo
wait 300
expect profile.blocks is masthead ledger stamps featured shelf note
shot 02-arrange-sideways
# the sheets
tap profile layout
wait 200
expect profile.sheet is layout
shot 03-layout-sideways
tap profile startover
wait 600
rotate 0
wait 300
expect profile.over is question
shot 04-question-turned
tap profile question.keep
wait 200
tap profile sheet.done
wait 200
tap profile add
wait 200
rotate 1
wait 300
expect profile.sheet is add
shot 05-add-sideways
tap profile sheet.done
wait 200
tap profile featured
wait 200
shot 06-featured-sideways
tap profile work.1.change
wait 200
rotate 0
wait 300
expect profile.over is from
expect profile.sheet is featured
shot 07-from-turned
action back
wait 200
expect profile.over is none
tap profile sheet.done
wait 200
tap profile shelf
wait 200
tap profile book.next
wait 200
rotate 1
wait 300
expect profile.sheet is shelf
expect profile.ticked is Field notes|Sketchbook|Journal 2026|Maps
shot 08-shelf-sideways
tap profile sheet.done
wait 200
tap profile masthead
wait 200
expect profile.sheet is you
shot 09-you-sideways
# a word half typed
tap profile you.line
wait 200
tap profile kb.del
rotate 0
wait 300
expect profile.over is keyboard
expect profile.text is Notes, maps and small machines
tap profile kb.done
wait 200
expect profile.line is Notes, maps and small machines
# a stroke half drawn as the device sleeps is a stroke; turned, the box has it still
tap profile you.hand
wait 200
pentap profile ink.clear
pen down profile ink.10.40
pen move profile ink.30.70
pen move profile ink.60.40
sleep
wait 200
wake
wait 300
pen leave
expect profile.over is ink
expect profile.ink.strokes is 1
rotate 1
wait 300
expect profile.over is ink
expect profile.ink.strokes is 1
shot 10-line-sideways
pen down profile ink.65.40
pen move profile ink.80.60
pen up profile ink.90.40
wait 300
expect profile.ink.strokes is 2
rotate 0
wait 300
pentap profile ink.use
pen leave
wait 200
expect profile.over is none
expect profile.hand is ink 2
# and so does a picture half made
wait 1000
tap profile you.make
wait 200
expect profile.over is pixels
pentap profile pixel.cell.2.2
expect profile.pixel.undo is 1
# (cells under the pen as it sleeps are painted, and the pen has let go)
pen down profile pixel.cell.2.4
pen move profile pixel.cell.2.9
sleep
wait 200
wake
wait 300
pen leave
expect profile.pixel.undo is 2
rotate 1
wait 300
expect profile.over is pixels
expect profile.pixel.grid is 32x32
shot 11-pixels-sideways
sleep
wait 200
wake
wait 300
pentap profile pixel.use
pen leave
wait 200
expect profile.over is none
shot 12-you-after
rotate 0
wait 300
wait 1000
tap profile sheet.done
wait 200
tap profile stickers
wait 300
rotate 1
wait 300
expect profile.over is stickers
shot 13-stickers-sideways
action back
wait 200
tap profile sticker.2
wait 200
expect profile.picked is sticker.2
rotate 0
wait 300
expect profile.picked is sticker.2
shot 14-sticker-turned
action back
wait 200
expect profile.picked is none
action back
wait 600
expect profile.state is page
action back
wait 200
expect screen is library
