# rust-only
# generate: tests/roam_page_fixture.py
# Grimacs (2.5, issue #492) in every language and style, each text checked for fit (GRIMOIRE_CHECK_FIT): the
# editor's node picker (Link to... > Note...), then Grimacs's start screen, which-key's sheet, the minibuffer with
# its rows, a buffer, *org-roam* with its Backlinks and Pages, a capture buffer's header line and its question, and
# the Graph's card of a note. scenario_runner.py's l10n() runs it.
wait 300
tap library card.1
wait 300
expect screen is editor
action add-link
pen line 1000 600 1500 800 30 0.6 0.6
pen leave
tap panel linkto.note
wait 100
expect editor.nodepick is 1
shot 01-node-picker
tap panel nodepick.row.2
wait 100
expect editor.links is 1 1
tap panel library
wait 300
expect screen is library
action index-map
expect library.map is graph
waitfor library.map.notes is 1
tap map-node note:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
expect library.map.selected.note is F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
shot 02-note-card
tap library map.back
wait 300
expect library.map is 0
action grimacs
wait 300
expect screen is grimacs
expect grimacs.buffer is *dashboard*
shot 03-dashboard
tap grimacs chip.C-c
wait 300
expect grimacs.whichkey is C-c
shot 04-which-key
key 34 1
keyup 34 1
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
wait 300
expect grimacs.mini.row.1 is Harbour
shot 05-minibuffer
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer has -waves.org
shot 06-buffer
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 38 0
keyup 38 0
wait 300
expect grimacs.buffer is *org-roam*
expect grimacs.text has [[grimoire:n:A:p1]
shot 07-org-roam
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 38 0
keyup 38 0
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 31 2
keyup 31 2
key 18 0
keyup 18 0
key 30 0
keyup 30 0
key 28 0
keyup 28 0
wait 300
expect grimacs.capture is 1
shot 08-capture
key 46 1
keyup 46 1
key 37 1
keyup 37 1
wait 300
expect grimacs.capture is 0
key 45 1
keyup 45 1
key 46 1
keyup 46 1
wait 400
expect screen is library
