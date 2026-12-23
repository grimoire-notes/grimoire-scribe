# rust-only
# generate: tests/profile_fixture.py --library
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# env: GRIMOIRE_LEDGER_SLICE_MS=1
# The profile page (issue #659) of someone who never set one up: Settings' first row is Profile and no more; the first page,
# which says Counting... until the ink is counted, and then the numbers; the marks already true then have no month, but
# for the first notebook's; and with all of it kept, a second look has the numbers at once.
wait 100
tap library settings
wait 50
shot 01-settings
tap library profile
wait 50
expect screen is profile
expect profile.blocks is masthead ledger stamps shelf
expect profile.counting is 1
expect profile.ledger is Favorite tool: Counting... | Strokes: Counting... | Pages: Counting... | Notebooks: 37 | Mostly: Counting... | Since: March 2025
expect profile.stamps is first-notebook 2025-03
shot 02-counting
waitfor profile.counting is 0
expect profile.ledger is Favorite tool: Fineliner | Strokes: 128,400 | Pages: 1,212 | Notebooks: 37 | Mostly: writing 61, drawing 22, pixel art 9 | Since: March 2025
expect profile.stamps is first-notebook 2025-03, pages-100, pages-1000, drawings, pixel-art, typed-note
shot 03-counted
tap 100 140
wait 100
expect library.sheet is settings
tap library profile
wait 50
expect profile.ledger has Strokes: 128,400
expect profile.stamps is first-notebook 2025-03, pages-100, pages-1000, drawings, pixel-art, typed-note
