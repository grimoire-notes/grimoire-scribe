# rust-only
# generate: tests/profile_fixture.py
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# env: GRIMOIRE_LEDGER_SLICE_MS=1
# The profile page (issue #659) of a made-up owner with a library of 1,212 pages: opened from Settings' first row, which
# has the name on it, by a tap; the page as it was arranged; the ink counted behind it, which comes to the numbers it was
# kept with, and nothing earned twice; Back is Settings again, the X the Library.
wait 100
tap library settings
wait 50
expect library.sheet is settings
shot 01-settings
tap library profile
wait 100
expect screen is profile
expect profile.blocks is masthead ledger stamps featured shelf note
expect profile.left_off is
expect profile.counting is 1
expect profile.ledger is Favorite tool: Fineliner | Strokes: 128,400 | Pages: 1,212 | Notebooks: 37 | Mostly: writing 61, drawing 22, pixel art 9 | Since: March 2025
shot 02-page
waitfor profile.counting is 0
expect profile.ledger is Favorite tool: Fineliner | Strokes: 128,400 | Pages: 1,212 | Notebooks: 37 | Mostly: writing 61, drawing 22, pixel art 9 | Since: March 2025
expect profile.stamps is first-notebook 2025-03, drawings 2025-04, pages-100 2025-06, pixel-art 2025-08, typed-note 2026-01, pages-1000 2026-09
shot 03-counted
expect profile.rect is 50 248 1760 2016
expect profile.at.100.140 is back
expect profile.at.1760.140 is close
expect profile.at.300.1300 is ledger
expect profile.at.1200.1400 is note
expect profile.at.20.1300 is
# sideways the page is whole and smaller, and each place on it where it is shown
rotate 1
wait 100
expect profile.rect is 580 248 1320 1512
expect profile.at.730.1010 is ledger
expect profile.at.1400.1060 is note
expect profile.at.300.1010 is
expect profile.at.2380.140 is close
rotate 0
wait 100
expect profile.rect is 50 248 1760 2016
expect profile.at.300.1300 is ledger
# Back: Settings, where it was
tap 100 140
wait 100
expect screen is library
expect library.sheet is settings
tap library profile
wait 50
expect screen is profile
# the X: all of Settings closed
tap 1760 140
wait 100
expect screen is library
expect library.sheet is none
