# rust-only
# generate: tests/profile_fixture.py --every
# The profile page (2.5, issue #659) in every language and style, each text checked for fit (GRIMOIRE_CHECK_FIT): its own
# words alone, the ledger's lines with the longest values, every mark's name and month, and the quiet line of each block
# that has nothing in it yet; and then Arrange, each of its sheets and boxes, and what it says in a toast (issue #662);
# and the card with what is chosen for it.
# scenario_runner.py's l10n() runs it, once in Two columns and once in Column; the count, which finds no notebooks here, is
# held back meanwhile.
wait 100
tap library settings
wait 50
tap library profile
wait 100
expect screen is profile
expect profile.counting is 1
expect profile.left_off is
shot 01-page
tap profile arrange
wait 600
expect profile.state is arrange
shot 02-arrange
tap profile stamps
wait 50
shot 03-stamps-toast
tap profile grip.stamps
wait 50
shot 04-picked-up
tap profile cancel
wait 50
tap profile masthead
wait 50
shot 05-you
tap profile you.draw
wait 50
shot 06-you-draw
tap profile you.make
wait 50
shot 07-picture-box
pen down profile ink.20.20
pen move profile ink.40.70
pen up profile ink.80.30
wait 50
pentap profile ink.use
pen leave
wait 1000
shot 08-you-drawn
tap profile you.pixels
wait 50
tap profile you.make
wait 50
pentap profile pixel.cell.4.4
pen leave
wait 1000
shot 09-pixels
tap profile pixel.use
wait 50
tap profile you.hand
wait 50
shot 10-line-box
action back
wait 50
tap profile you.line
wait 50
shot 11-line-typed
tap profile kb.a
tap profile kb.done
wait 50
tap profile you.name
wait 50
shot 12-name-typed
action back
wait 50
shot 13-you-filled
tap profile sheet.done
wait 50
tap profile layout
wait 50
shot 14-layout
tap profile startover
wait 600
shot 15-start-over
tap profile question.keep
wait 50
tap profile sheet.done
wait 50
tap profile x.stamps
wait 50
tap profile add
wait 50
shot 16-add
tap profile sheet.done
wait 50
tap profile featured
wait 50
shot 17-featured
tap profile work.add
wait 50
shot 18-from
tap profile from.page
wait 50
shot 19-pages
action back
wait 50
tap profile sheet.done
wait 50
tap profile shelf
wait 50
shot 20-shelf
tap profile sheet.done
wait 50
tap profile ledger
wait 50
shot 21-ledger
tap profile ledger.tool
tap profile ledger.strokes
tap profile ledger.pages
tap profile ledger.notebooks
tap profile ledger.mostly
tap profile ledger.since
wait 50
shot 22-ledger-toast
tap profile sheet.done
wait 50
tap profile stickers
wait 50
shot 23-stickers
tap profile stickers.tile.0
wait 50
shot 24-sticker
# (on the name: across from the picture in Column, under it in Two columns)
tap profile page.500.120
wait 50
tap profile page.120.540
wait 50
shot 25-sticker-toast
tap profile takeoff
wait 50
rotate 1
wait 100
shot 26-arrange-sideways
tap profile layout
wait 50
shot 27-layout-sideways
tap profile sheet.done
wait 50
tap profile masthead
wait 50
shot 28-you-sideways
tap profile sheet.done
wait 50
# (everything on the page again: the card has what the page has)
tap profile ledger
wait 50
tap profile ledger.tool
tap profile ledger.strokes
tap profile ledger.pages
tap profile ledger.notebooks
tap profile ledger.mostly
wait 50
tap profile sheet.done
wait 50
tap profile add
wait 50
tap profile add.stamps
wait 50
tap profile sheet.done
wait 50
tap profile done
wait 600
tap profile card
wait 50
shot 29-card-sideways
tap profile card.choose
wait 50
shot 30-choose-sideways
rotate 0
wait 100
shot 31-choose
tap profile card.first-notebook
wait 50
shot 32-choose-toast
tap profile sheet.done
wait 50
shot 33-card
tap profile card.save
wait 50
shot 34-card-saved
