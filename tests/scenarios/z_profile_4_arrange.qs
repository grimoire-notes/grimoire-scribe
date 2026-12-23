# rust-only
# generate: tests/profile_fixture.py
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# Arranging a full profile page (issue #662): a block moved by two taps and by dragging its grip, put down where it was,
# taken off and brought back; the layouts, one of them without the room for every block; Undo, one step at a time; Start
# over; and at each depth Back, a turn and a sleep, which leave everything where it is.
wait 100
tap library profile
waitfor profile.counting is 0
wait 100
expect profile.state is page
expect profile.blocks is masthead ledger stamps featured shelf note
# on the page as it is seen nothing is changed by a tap
tap profile page.300.1200
wait 100
expect profile.sheet is none
expect profile.at.300.1300 is ledger
tap profile arrange
# (a second tap at the same place, before Add stands there to be seen, is none on it)
wait 100
tap 930 2390
wait 600
expect profile.state is arrange
expect profile.sheet is none
expect profile.undo is 0
shot 01-arrange
# two taps: the grip, and where it goes
tap profile grip.note
wait 200
expect profile.picked is note
shot 02-picked
tap profile page.300.1200
wait 200
expect profile.picked is none
expect profile.blocks is masthead note ledger stamps featured shelf
expect profile.undo is 1
# (the cup stood on the note's corner, and there is no room for it by the note now: that is said)
expect toast is No room for a sticker.
shot 03-moved
# Cancel, a tap on the block itself, and one on the masthead leave it there; so does one beside the page
tap profile grip.note
wait 200
tap profile cancel
wait 200
expect profile.picked is none
tap profile grip.note
wait 200
tap profile page.300.1100
wait 200
expect profile.picked is none
tap profile grip.note
wait 200
tap profile page.300.300
wait 200
expect profile.picked is none
expect profile.blocks is masthead note ledger stamps featured shelf
# by dragging: an outline goes with the finger, and nothing else moves until the lift
touch down profile grip.shelf
touch move 900 1500
wait 200
touch move 600 1300
wait 200
expect profile.blocks is masthead note ledger stamps featured shelf
shot 04-dragging
touch move profile page.300.1100
wait 200
touch up profile page.300.1100
wait 300
expect profile.blocks is masthead shelf note ledger stamps featured
expect display.stale.0.0.1860.2100 is 0
shot 05-dropped
# the pen drags too
pen down profile grip.shelf
pen move 700 1700
wait 200
pen move 1200 1900
wait 200
pen up profile page.1200.1700
pen leave
wait 1200
expect profile.blocks is masthead note ledger stamps featured shelf
# a drag that is broken off by the power button puts everything back
touch down profile grip.ledger
touch move 900 700
wait 200
sleep
wait 200
wake
wait 500
expect profile.state is arrange
expect profile.blocks is masthead note ledger stamps featured shelf
expect profile.picked is none
touch up 900 700
wait 200
# taken off, and brought back at the end
tap profile x.stamps
wait 200
expect profile.blocks is masthead note ledger featured shelf
tap profile add
wait 200
expect profile.sheet is add
tap profile add.stamps
wait 200
expect profile.sheet is add
expect profile.blocks is masthead note ledger featured shelf stamps
shot 06-add
action back
wait 200
expect profile.sheet is none
expect profile.state is arrange
# Stamps has nothing to be chosen
tap profile stamps
wait 200
expect profile.sheet is none
expect toast is Stamps come by themselves.
# the ledger's lines, of which one stays
tap profile ledger
wait 200
expect profile.sheet is ledger
tap profile ledger.tool
wait 100
tap profile ledger.strokes
wait 100
tap profile ledger.pages
wait 100
tap profile ledger.notebooks
wait 100
tap profile ledger.mostly
wait 100
expect profile.ledger is Since: March 2025
tap profile ledger.since
wait 100
expect toast is At least one line stays.
expect profile.ledger is Since: March 2025
shot 07-ledger
# a turn of the screen with the sheet open, and Back
rotate 1
wait 300
expect profile.sheet is ledger
shot 08-ledger-sideways
action back
wait 200
expect profile.sheet is none
shot 09-sideways
tap profile grip.note
wait 200
rotate 0
wait 300
expect profile.picked is note
action back
wait 200
expect profile.picked is none
expect profile.state is arrange
# each step back is one change
tap profile undo
wait 100
expect profile.ledger is Mostly: writing 61, drawing 22, pixel art 9 | Since: March 2025
tap profile undo
wait 100
tap profile undo
wait 100
tap profile undo
wait 100
tap profile undo
wait 100
expect profile.ledger has Favorite tool: Fineliner | Strokes: 128,400
tap profile undo
wait 100
expect profile.blocks is masthead note ledger featured shelf
tap profile undo
wait 100
expect profile.blocks is masthead note ledger stamps featured shelf
# the layouts: Column has no room for all of this page, which it says before it is chosen
tap profile layout
wait 200
expect profile.layout is two
shot 10-layout
tap profile layout.board
wait 200
expect profile.layout is board
expect profile.left_off is
tap profile layout.column
wait 200
expect profile.layout is column
expect profile.left_off is shelf
shot 11-column
tap profile paper.graph
wait 200
expect profile.paper is graph
tap profile startover
wait 600
expect profile.over is question
shot 12-question
tap profile question.keep
wait 200
expect profile.over is none
expect profile.sheet is layout
expect profile.layout is column
tap profile startover
wait 600
action back
wait 200
expect profile.over is none
expect profile.sheet is layout
tap profile startover
wait 600
tap profile question.start
wait 200
expect profile.layout is two
expect profile.paper is blank
expect profile.blocks is masthead ledger stamps shelf
# what was made is there still
expect profile.name is Wren Halloway
expect profile.works is Moth study|Harbour|The garden, mapped
expect profile.shelf is Field notes|Sketchbook|Journal 2026|Maps
expect profile.note has ink
tap profile sheet.done
wait 200
shot 13-started-over
tap profile undo
wait 200
expect profile.layout is column
expect profile.paper is graph
expect profile.left_off is shelf
expect profile.blocks is masthead note ledger stamps featured
# Back from Arrange is the page, and from that Settings' home
action back
wait 600
expect profile.state is page
expect screen is profile
action back
wait 200
expect screen is library
