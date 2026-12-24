# rust-only
# generate: tests/profile_fixture.py
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# The calling card (docs/DESIGN.md, The calling card): the page folded, from the button beside Arrange; what is on it chosen
# over it, three facts and four stamps at the most, kept as it is tapped and there again the next time; the card turned and
# put to sleep; saved as a picture; and what is taken off the page is off the card.
wait 100
tap library profile
waitfor profile.counting is 0
expect profile.card.facts is tool strokes pages
expect profile.card.stamps is pages-100 pixel-art typed-note pages-1000
tap profile card
wait 300
expect profile.sheet is card
expect profile.state is page
expect profile.card.left_out is
shot 01-card
tap profile card.choose
wait 300
expect profile.sheet is choose
shot 02-choose
# a fourth fact and a fifth stamp: no
tap profile card.since
wait 200
expect toast is Three at most.
expect profile.card.facts is tool strokes pages
tap profile card.drawings
wait 200
expect toast is Four at most.
# one off, another on; they keep the page's order
pentap profile card.strokes
pen leave
wait 1100
tap profile card.since
wait 200
expect profile.card.facts is tool pages since
tap profile card.typed-note
wait 200
tap profile card.pages-100
wait 200
tap profile card.first-notebook
wait 200
expect profile.card.stamps is first-notebook pixel-art pages-1000
shot 03-chosen
# turned and asleep: still there
rotate 1
wait 300
expect profile.sheet is choose
shot 04-choose-sideways
sleep
wait 200
wake
wait 300
expect profile.sheet is choose
# Done and Back lead to the card, and then to the page
tap profile sheet.done
wait 200
expect profile.sheet is card
expect profile.card.left_out is
shot 05-card-sideways
rotate 0
wait 300
expect profile.sheet is card
tap profile card.choose
wait 200
action back
wait 200
expect profile.sheet is card
shot 06-card
tap profile card.save
wait 200
expect toast is Picture saved to z_profile_11_card/photos
action back
wait 200
expect profile.sheet is none
expect profile.state is page
# nothing of it is a step of the page's own Undo
tap profile arrange
wait 600
expect profile.undo is 0
# a line hidden on the page, and a block taken off it, are off the card; put back, the block's choice is there again
tap profile ledger
wait 200
tap profile ledger.pages
wait 200
tap profile sheet.done
wait 200
tap profile x.stamps
wait 200
expect profile.card.facts is tool since
expect profile.card.stamps is
tap profile done
wait 600
tap profile card
wait 200
shot 07-less
tap profile card.choose
wait 200
shot 08-choose-less
action back
action back
wait 200
tap profile arrange
wait 600
tap profile add
wait 200
tap profile add.stamps
wait 200
expect profile.card.stamps is first-notebook pixel-art pages-1000
tap profile sheet.done
wait 200
tap profile done
wait 600
# the page left and opened again: as it was chosen
tap profile back
wait 200
expect screen is library
tap library profile
waitfor profile.counting is 0
expect profile.card.facts is tool since
expect profile.card.stamps is first-notebook pixel-art pages-1000
tap profile card
wait 200
expect profile.sheet is card
