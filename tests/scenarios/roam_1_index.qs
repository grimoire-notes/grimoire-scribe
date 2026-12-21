# rust-only
# generate: tests/roam_fixture.py
# Grimacs's node index (#492, L2): opening Grimacs from the All apps page indexes the notes on quiet ticks, a step
# at a time, until it is complete: the nodes of tests/fixtures/roam/notes and the form-feed note (not the hidden,
# auto-save, too big, linked or colon-named ones), their titles and backlinks, and the notebook page linking to a
# node through its links.ini.
wait 300
tap library apps
wait 200
tap library app.grimacs
wait 300
expect screen is grimacs
waitfor roam.complete is 1
expect roam.files is 15
expect roam.nodes is 18
expect roam.pagelinks is 1
expect roam.title.0A1B2C3D-1111-4AAA-8AAA-00000000000A is Waves
expect roam.title.0A1B2C3D-1111-4AAA-8AAA-0000000000D1 is 見出し
expect roam.backlinks.0A1B2C3D-1111-4AAA-8AAA-00000000000A is 7
expect roam.backlinks.0A1B2C3D-1111-4AAA-8AAA-00000000000B is 5
expect roam.backlinks.0A1B2C3D-1111-4AAA-8AAA-0000000000F2 is 0
expect roam.skipped is 4
