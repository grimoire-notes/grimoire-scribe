# rust-only
# root: roam_page_1_link
# Grimacs end to end (#492): the Graph of all notebooks shows the notes a page links to as an island named Notes. A
# note's dot, Open: Grimacs at that node, and its Back shows the Graph again, the note still picked. From Grimacs,
# C-c n g opens the Graph with the node's dot picked, and the Graph's Back returns to Grimacs; so does its gesture
# (two fingers up).
wait 300
expect screen is library
swipe 2 930 900 0 400
expect library.map is graph
expect library.map.scope is all
waitfor library.map.notes is 2
expect library.map.visible.ids has _roam:
tap map-node note:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
expect library.map.selected.id is _roam
expect library.map.selected.note is F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
shot 01-notes-island
tap library map.open
wait 400
expect screen is grimacs
expect grimacs.from is graph
expect grimacs.buffer has -waves.org
tap grimacs back
wait 400
expect screen is library
expect library.map is graph
expect library.map.selected.note is F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
tap library map.back
wait 300
expect library.map is 0
# C-c n g from Grimacs, then the Graph's Back
action grimacs
wait 300
expect screen is grimacs
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 35 2
keyup 35 2
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 48 0
keyup 48 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer has -harbour.org
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 34 0
keyup 34 0
wait 400
expect screen is library
expect library.map is graph
expect library.map.selected.note is 0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3
tap library map.back
wait 400
expect screen is grimacs
expect grimacs.buffer has -harbour.org
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 34 0
keyup 34 0
wait 400
expect screen is library
expect library.map is graph
swipe 2 930 1300 0 -400
wait 400
expect screen is grimacs
expect grimacs.buffer has -harbour.org
tap grimacs back
wait 400
expect screen is library
expect library.map is 0
