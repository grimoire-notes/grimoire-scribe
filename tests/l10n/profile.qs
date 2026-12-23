# rust-only
# generate: tests/profile_fixture.py --every
# The profile page (2.5, issue #659) in every language and style, each text checked for fit (GRIMOIRE_CHECK_FIT): its own
# words alone, the ledger's lines with the longest values, every mark's name and month, and the quiet line of each block
# that has nothing in it yet. scenario_runner.py's l10n() runs it, once in Two columns and once in Column; the count, which
# finds no notebooks here, is held back meanwhile.
wait 100
tap library settings
wait 50
tap library profile
wait 100
expect screen is profile
expect profile.counting is 1
expect profile.left_off is
shot 01-page
