# rust-only
# Settings > Gestures > Fingers and pen (issue #535) on the small screen: the three places and the writing hand,
# each with its pick sheet. Picks are saved to gestures.ini, and the rows show them when the sheet opens again.
# env: GRIMOIRE_SIM_SIZE=1404x1872
# env: GRIMOIRE_CHECK_FIT=1
# settings: status_mode=1
# settings: mirror_pdf=0
wait 200
tap library settings
wait 100
tap library settings.cat.4
wait 100
tap library gestures
wait 100
expect library.sheet is gestures
tap library gestures.chords
wait 100
expect library.sheet is fingers-pen
expect library.chords.page is select
expect library.chords.edge is hold-area-eraser
expect library.chords.one is nothing
expect library.chords.hand is right
expect library.ui_has.chords.page is 1
expect library.ui_has.chords.edge is 1
expect library.ui_has.chords.one is 1
expect library.ui_has.chords.hand is 1
shot 01-fingers-pen
tap library chords.edge
wait 100
expect library.sheet is fingers-pen.edge
shot 02-edge-pick
tap library chord-pick.0
wait 100
expect library.sheet is fingers-pen
expect library.chords.edge is nothing
tap library chords.one
wait 100
expect library.sheet is fingers-pen.one
tap library chord-pick.1
wait 100
expect library.chords.one is select
tap library chords.page
wait 100
tap library chord-pick.5
wait 100
expect library.chords.page is tool:highlighter
tap library chords.hand
wait 100
expect library.sheet is fingers-pen.hand
shot 03-hand-pick
tap library chord-pick.1
wait 100
expect library.chords.hand is left
shot 04-left-hand
# the pick sheet's Back keeps what was chosen
tap library chords.page
wait 100
tap library chord-pick.back
wait 100
expect library.sheet is fingers-pen
expect library.chords.page is tool:highlighter
# back to Gestures, and in again: gestures.ini read again has it
tap library settings.back
wait 100
expect library.sheet is gestures
tap library settings.close
wait 100
tap library settings
wait 100
tap library settings.cat.4
wait 100
tap library gestures
wait 100
tap library gestures.chords
wait 100
expect library.chords.page is tool:highlighter
expect library.chords.edge is nothing
expect library.chords.one is select
expect library.chords.hand is left
