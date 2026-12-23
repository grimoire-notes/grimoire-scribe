# rust-only
# root: z_profile_3_first_page
# env: GRIMOIRE_SIM_TODAY=2026-12-23
# The first page (z_profile_3_first_page.qs) after Grimoire has started again (issue #662): all of it is there, with its
# picture on the Library's header, and there is nothing to take back.
wait 100
expect library.home.header is title profile search settings
shot 01-home
tap library profile
waitfor profile.counting is 0
wait 100
shot 02-page
tap profile arrange
wait 600
expect profile.undo is 0
expect profile.name is Wren
expect profile.blocks is masthead ledger stamps shelf note
expect profile.picture is pixels 16x16 10
expect profile.note is ink 1
expect profile.shelf is Notes 15|Notes 16|Notes 14
expect profile.layout is two
expect profile.paper is dots
