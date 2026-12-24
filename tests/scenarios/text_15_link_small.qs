# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/text_links_fixture.py
# env: GRIMOIRE_SIM_SIZE=1236x1648 GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1
# The list and the card in a text note (issue #405) on a small screen in Spanish, upright and sideways: nothing cut.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Log.md
wait 300
key 107 1
keyup 107 1
wait 100
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 100
wait 300
expect textnote.nodepick.rows is 2
shot 01-list
key 31 0
keyup 31 0
key 35 0
keyup 35 0
key 24 0
keyup 24 0
wait 100
wait 300
shot 02-found
rotate 1
wait 500
expect textnote.nodepick is 1
shot 03-sideways
key 1 0
keyup 1 0
wait 100
wait 300
key 14 0
keyup 14 0
key 14 0
keyup 14 0
key 14 0
keyup 14 0
key 14 0
keyup 14 0
key 14 0
keyup 14 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 31 0
keyup 31 0
key 35 0
keyup 35 0
key 24 0
keyup 24 0
wait 100
wait 300
expect textnote.nodepick is 1
expect textnote.nodepick.rows is 1
expect textnote.nodepick.1 is Shore trips / The long pier
shot 04-sideways-list
key 28 0
keyup 28 0
wait 100
wait 300
key 105 0
keyup 105 0
wait 100
key 37 1
keyup 37 1
wait 100
wait 300
expect textnote.link_card is 1
shot 05-sideways-card
rotate 0
wait 500
shot 06-card
quit
