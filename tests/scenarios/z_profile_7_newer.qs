# rust-only
# generate: tests/profile_fixture.py --profile --newer
# env: GRIMOIRE_SIM_TODAY=2026-12-22
# A profile page that a later version of Grimoire wrote (issue #662): it is shown as far as this one knows it, and Arrange
# says why it stays as it is. Nothing of it is written, whatever is tapped.
wait 100
expect library.home.header is title profile search settings
tap library profile
waitfor profile.counting is 0
wait 100
expect profile.name is Wren Halloway
expect profile.blocks is masthead ledger stamps featured shelf note
tap profile arrange
wait 600
expect profile.state is page
expect toast is A newer version of Grimoire made this page, so it can't be changed here.
shot 01-newer
tap profile back
wait 200
expect screen is library
