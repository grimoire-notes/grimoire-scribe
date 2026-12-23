# rust-only
# generate: tests/profile_fixture.py
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# What is chosen for the profile page (issue #662): Featured with a work from Stickers and one from a notebook's page, their
# titles, one changed and one taken off; a sticker put on the page, dragged, refused over words and over another one, sized,
# put by a tap, taken off, and never more than eight; and all of it taken back, a step at a time.
wait 100
tap library profile
waitfor profile.counting is 0
wait 100
tap profile arrange
wait 600
expect profile.works is Moth study|Harbour|The garden, mapped
tap profile featured
wait 200
expect profile.sheet is featured
shot 01-featured
# one off: the two others stay, and there is room for one more
tap profile work.2.off
wait 200
expect profile.works is Moth study|The garden, mapped
tap profile work.add
wait 200
expect profile.over is from
shot 02-from
# beside the choice: it closes, and the sheet is as it was
tap 24 1700
wait 200
expect profile.over is none
expect profile.sheet is featured
tap profile work.add
wait 200
tap profile from.stickers
wait 200
expect profile.over is stickers
shot 03-stickers
tap profile stickers.tile.0
wait 300
expect profile.over is none
expect profile.sheet is featured
expect profile.works has Moth study|
expect profile.works has |The garden, mapped
shot 04-work
# its title
tap profile work.2.title
wait 200
expect profile.over is keyboard
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.del
tap profile kb.o
tap profile kb.w
tap profile kb.l
tap profile kb.done
wait 200
expect profile.works is Moth study|owl|The garden, mapped
# another in its place, from a page of a notebook: the list of them, Back to the sheet, and in again
tap profile work.2.change
wait 200
tap profile from.page
wait 300
expect profile.over is pages
shot 05-notebooks
action back
wait 200
expect profile.over is none
expect profile.sheet is featured
tap profile work.2.change
wait 200
tap profile from.page
wait 300
tap profile pages.book.20250312-090036-a4ed
wait 500
shot 06-pages
tap profile pages.page.2
wait 400
expect profile.over is none
expect profile.sheet is featured
shot 07-from-page
tap profile sheet.done
wait 200
shot 08-page
# a sticker: at a free place by the outer edge, picked
expect profile.picked is none
tap profile stickers
wait 200
expect profile.over is stickers
tap profile stickers.cancel
wait 200
expect profile.over is none
expect profile.sheet is none
tap profile stickers
wait 200
tap profile stickers.tile.1
wait 300
expect profile.picked is sticker.5
shot 09-added
# (larger it would lie on the page's words there)
tap profile larger
wait 200
expect toast is Not over words.
shot 10-larger
# dragged on words: it goes back to where it was
touch down profile sticker.5
touch move profile page.500.900
wait 200
touch move profile page.300.1200
wait 200
shot 11-dragging
touch up profile page.300.1200
wait 300
expect toast is Not over words.
expect profile.picked is sticker.5
# and to a free place
touch down profile sticker.5
touch move profile page.1000.1700
wait 200
touch up profile page.1000.1800
wait 300
shot 12-moved
# a tap where it goes
tap profile page.1300.1800
wait 200
tap profile larger
wait 200
tap profile larger
wait 200
shot 13-tapped
tap profile smaller
wait 200
# on another sticker: refused too
touch down profile sticker.5
touch move profile page.1500.1850
wait 200
touch up profile sticker.4
wait 300
expect toast is Not over another sticker.
expect profile.picked is sticker.5
tap profile takeoff
wait 200
expect profile.picked is none
expect profile.stickers has 1:
expect profile.undo is 1
tap profile undo
wait 200
expect profile.stickers has 5:
# a tap on a sticker picks it, a second one lets go of it; so does Back
tap profile sticker.1
wait 200
expect profile.picked is sticker.1
tap profile sticker.1
wait 200
expect profile.picked is none
tap profile sticker.1
wait 200
action back
wait 200
expect profile.picked is none
expect profile.state is arrange
# up to eight
tap profile stickers
wait 200
tap profile stickers.tile.0
wait 200
tap profile cancel
wait 200
tap profile stickers
wait 200
tap profile stickers.tile.2
wait 200
tap profile cancel
wait 200
tap profile stickers
wait 200
tap profile stickers.tile.3
wait 200
tap profile cancel
wait 200
expect profile.stickers has 8:
shot 14-eight
tap profile stickers
wait 200
expect profile.over is none
expect toast is Eight at most.
tap profile done
wait 600
shot 15-page
