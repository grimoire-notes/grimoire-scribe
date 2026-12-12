# rust-only
# generate: tests/map_fixture.py --library 3x3
# env: GRIMOIRE_CHECK_FIT=1 GRIMOIRE_SIM_ROAM_GRAPH=A1=Waves;B2=Tides;C3=Orbits;D4=Alone;A1>B2;B2>C3;lib001:3>A1;C3>lib002:3
# The notes in the Graph of all notebooks (Grimacs, 2.5, #492; the sim's node graph, GRIMOIRE_SIM_ROAM_GRAPH, in
# place of the index's): one more island, named Notes, its dots the notes that link or are linked (D4 links nowhere:
# no dot), each labelled with its title. A note's card names it as a note; its Open goes to Grimacs (the stub there
# takes nothing yet, so the Graph shows again, the note still picked) and nothing breaks. In each notebook page 1
# links to its page 2 and to the next notebook's page 2, and page 3 to its Index; here lib001's page 3 also links to
# the note A1, and the note C3 links to lib002's page 3.
wait 300
expect screen is library
swipe 2 930 900 0 400
expect library.map is graph
expect library.map.scope is all
# (the library index's first check runs on the Graph's quiet ticks)
wait 2500
expect library.map.books is 4
expect library.map.notes is 3
expect library.map.visible.ids has _roam:
expect library.map.islands is 4
expect library.map.captions.missing is
shot 01-notes-island
# A note's dot: its card, then Open.
tap map-node note:A1
expect library.map.selected.id is _roam
expect library.map.selected.note is A1
shot 02-note-card
tap library map.open
wait 300
expect screen is library
expect library.map is graph
expect grimacs.open is 0
expect library.map.selected.note is A1
# A second tap on the picked dot opens it too: the same.
tap map-node note:A1
wait 300
expect screen is library
expect library.map is graph
expect library.map.selected.note is A1
# A notebook's page still opens its notebook, and Back comes back to the Graph.
tap map-node lib001:3
expect library.map.selected.id is lib001
tap map-node lib001:3
expect screen is editor
expect editor.notebook_id is lib001
expect editor.page is 3
key 48 0
wait 100
expect screen is library
expect library.map is graph
expect library.map.notes is 3
# Back: the Library.
tap library map.back
wait 200
expect library.map is 0
expect screen is library
