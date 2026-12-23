# rust-only
# generate: tests/profile_fixture.py --broken
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# env: GRIMOIRE_BG_DELAY_MS=1500
# The profile page when something is wrong (issue #662): a picture and a note that do not read, and a work whose file is
# gone, are places to be filled; the count that ends while a sheet is open shows behind it, and waits while the pen has a
# box; with the storage full nothing is lost and nothing is changed; a notebook of the shelf deleted meanwhile is off it.
wait 100
tap library profile
wait 100
expect profile.counting is 1
expect profile.picture is none
expect profile.note is none
expect profile.works is Moth study|The garden, mapped
shot 01-broken
tap profile arrange
wait 600
# the box over a count that ends: what is written stays, and the numbers come once it is closed
tap profile note
wait 200
expect profile.over is ink
pen down profile ink.10.20
pen move profile ink.40.25
waitbg
wait 400
expect profile.counting is 1
expect profile.ink.live is 1
pen up profile ink.80.20
wait 300
expect profile.ink.strokes is 1
pentap profile ink.use
pen leave
wait 200
expect profile.counting is 0
expect profile.note is ink 1
wait 1000
# a full storage: a move is refused and said, and the page is as it was
storage full
tap profile grip.note
wait 200
tap profile page.300.1200
wait 200
expect toast is Couldn't save page. Is the storage full?
expect profile.blocks is masthead ledger stamps featured shelf note
expect profile.undo is 0
tap profile x.shelf
wait 200
expect profile.blocks is masthead ledger stamps featured shelf note
shot 02-full
# a line written stays in its box (with what it had before), a name on its keyboard
tap profile masthead
wait 200
tap profile you.name
wait 200
tap profile kb.s
tap profile kb.done
wait 200
expect profile.over is keyboard
expect profile.text is Wren Halloways
expect profile.name is Wren Halloway
shot 03-name-not-kept
storage ok
tap profile kb.done
wait 200
expect profile.over is none
expect profile.name is Wren Halloways
storage full
tap profile you.hand
wait 200
pen down profile ink.10.30
pen move profile ink.40.60
pen up profile ink.60.30
wait 300
pentap profile ink.use
pen leave
wait 200
expect profile.over is ink
expect profile.ink.strokes is 28
storage ok
pentap profile ink.use
pen leave
wait 200
expect profile.over is none
expect profile.hand is ink 28
storage full
tap profile sheet.done
wait 1000
tap profile shelf
wait 200
expect profile.ticked is Field notes|Sketchbook|Journal 2026|Maps
tap profile book.2
wait 200
expect profile.ticked is Field notes|Sketchbook|Journal 2026|Maps
expect profile.shelf is Field notes|Sketchbook|Journal 2026|Maps
storage ok
tap profile sheet.done
wait 200
# the notebook deleted in the Library: its place on the shelf is empty, and the list has the others ticked
tap profile done
wait 600
tap profile back
wait 200
expect screen is library
tap library notebook-menu.20250312-090000-a3f1
wait 200
tap library more.delete
wait 600
tap library delete.yes
wait 400
tap library profile
wait 200
expect screen is profile
expect profile.shelf is Sketchbook|Journal 2026|Maps
shot 04-deleted
tap profile arrange
wait 600
tap profile shelf
wait 200
expect profile.ticked is Sketchbook|Journal 2026|Maps
tap profile book.4
wait 200
expect profile.ticked is Sketchbook|Journal 2026|Maps|Notes 17
expect profile.shelf is Sketchbook|Journal 2026|Maps|Notes 17
shot 05-shelf
