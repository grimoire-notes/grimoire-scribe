# rust-only
# generate: tests/profile_fixture.py --library
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# A first profile page made from nothing (issue #662), as its owner makes it: the lines of the page that ask for something
# answer a tap at once and are sheets over it; a picture in the pixel editor, a name on the keyboard, a line with the pen,
# four notebooks on the shelf; then Arrange, a note added and written, another paper. Everything is kept as it is made:
# the page is the same after a restart, and the home has the picture beside Search from then on.
wait 100
expect library.home.header is title search settings
tap library settings
wait 50
tap library profile
waitfor profile.counting is 0
wait 100
expect profile.state is page
expect profile.blocks is masthead ledger stamps shelf
shot 01-first
# the plate asks for a picture, "Your name" for a name: both are the sheet You; Back closes it again to the page
tap profile ask.masthead
wait 100
expect profile.sheet is you
shot 02-you
action back
wait 100
expect profile.sheet is none
expect profile.state is page
expect screen is profile
tap profile ask.masthead
wait 100
# the picture, in pixels: 16 cells each way, painted with the pen, and Use as picture
tap profile you.cells.16
wait 100
pentap profile you.make
wait 200
expect profile.over is pixels
expect profile.pixel.grid is 16x16
pentap profile pixel.cell.5.5
pentap profile pixel.cell.10.5
pentap profile pixel.cell.4.9
pentap profile pixel.cell.5.10
pentap profile pixel.cell.6.11
pentap profile pixel.cell.7.11
pentap profile pixel.cell.8.11
pentap profile pixel.cell.9.11
pentap profile pixel.cell.10.10
pentap profile pixel.cell.11.9
wait 100
expect profile.pixel.count is 10
shot 03-pixels
pentap profile pixel.use
pen leave
wait 200
expect profile.over is none
expect profile.sheet is you
expect profile.picture is pixels 16x16 10
# the name, at most 24 characters
tap profile you.name
wait 100
expect profile.over is keyboard
tap profile kb.shift
tap profile kb.w
tap profile kb.r
tap profile kb.e
tap profile kb.n
wait 50
expect profile.text is Wren
shot 04-name
tap profile kb.done
wait 100
expect profile.name is Wren
expect profile.over is none
expect profile.sheet is you
# the line by hand
tap profile you.hand
wait 200
expect profile.over is ink
expect profile.ink.open is 1
expect profile.ink.strokes is 0
pen down profile ink.5.70
pen move profile ink.15.30
pen move profile ink.20.70
pen up profile ink.20.70
pen down profile ink.30.50
pen move profile ink.45.55
pen move profile ink.60.45
pen up profile ink.75.55
wait 200
expect profile.ink.strokes is 2
shot 05-line
pentap profile ink.use
pen leave
wait 200
expect profile.over is none
expect profile.hand is ink 2
# the typed line, cancelled: nothing is changed by it
tap profile you.line
wait 100
tap profile kb.a
tap profile kb.cancel
wait 100
expect profile.line is
expect profile.sheet is you
shot 06-you-done
tap profile sheet.done
wait 200
expect profile.sheet is none
expect profile.state is page
# the shelf asks for notebooks (a finger's tap on the page, once the pen's hand is gone from it): four of them, in the
# order they were ticked, and no fifth
wait 1000
tap profile ask.shelf
wait 100
expect profile.sheet is shelf
tap profile book.3
wait 100
tap profile book.1
wait 100
tap profile book.2
wait 100
tap profile book.4
wait 100
expect profile.ticked is Notes 15|Notes 17|Notes 16|Notes 14
tap profile book.5
wait 100
expect toast is Four at most.
expect profile.ticked is Notes 15|Notes 17|Notes 16|Notes 14
shot 07-shelf
tap profile book.1
wait 100
expect profile.shelf is Notes 15|Notes 16|Notes 14
expect toast is Four at most.
# beside the sheet: it closes, what was said on it with it, and no more
tap 24 1200
wait 200
expect profile.sheet is none
expect toast is
shot 08-page
# Arrange: the note added, written, and the paper
tap profile arrange
wait 600
expect profile.state is arrange
expect profile.undo is 0
tap profile add
wait 200
tap profile add.note
wait 200
expect profile.blocks is masthead ledger stamps shelf note
tap profile sheet.done
wait 200
tap profile note
wait 200
expect profile.over is ink
pen down profile ink.10.20
pen move profile ink.40.25
pen up profile ink.80.20
pen down profile ink.10.40
pen move profile ink.40.45
pen up profile ink.60.40
wait 100
pentap profile ink.undo
wait 100
expect profile.ink.strokes is 1
shot 09-note
pentap profile ink.use
pen leave
wait 200
expect profile.note is ink 1
tap profile layout
wait 200
tap profile paper.dots
wait 200
expect profile.paper is dots
tap profile sheet.done
wait 200
shot 10-arrange
tap profile done
wait 600
expect profile.state is page
shot 11-finished
# the X: the home, with the picture beside Search; it opens the page, and Back is the home again
tap 1760 140
wait 200
expect screen is library
expect library.home.header is title profile search settings
shot 12-home
tap library profile
wait 200
expect screen is profile
expect profile.blocks is masthead ledger stamps shelf note
expect profile.picture is pixels 16x16 10
expect profile.shelf is Notes 15|Notes 16|Notes 14
tap profile back
wait 200
expect screen is library
expect library.sheet is none
