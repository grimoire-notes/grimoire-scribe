# settings: status_mode=1
# rust-only
# generate: tests/roam_page_fixture.py
# A page links to a note of Grimacs's (#492, lane L4; DESIGN 3.2). After New link's lasso, Link to... has a Note...
# chip third, after Somewhere Else. It opens the node picker over the page: every note, newest first; then the notes
# what is typed finds, and a last row that makes one. Cancel goes back to Link to.... A note picked: links.ini holds
# link.<page id>=<seed>,id:<ID>, the notebook opened again reads it back, and the Links bar's row is the note's
# title. The root of roam_page_2_create and roam_page_3_open_from_grimacs.
wait 300
tap library card.1
wait 300
expect screen is editor
expect editor.page is 1
expect editor.links is 0 0
action add-link
expect editor.strip is new
pen line 1000 600 1500 800 30 0.6 0.6
expect editor.linkto is pick
expect editor.linkto.dock is bottom
expect editor.linkto.1 is new
expect editor.linkto.2 is elsewhere
expect editor.linkto.3 is note
expect editor.linkto.4 is p2
tap panel linkto.note
wait 100
expect editor.nodepick is 1
expect editor.find is pick
expect editor.modal is find
expect editor.keyboard is Link to a note
expect editor.kb_dock is bottom
expect editor.nodepick.rows is 2
expect editor.nodepick.1 is Harbour
expect editor.nodepick.2 is Waves
expect editor.nodepick.id.2 is F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
expect editor.link_area is 1000 600 500 200
expect editor.layers is ok
shot 01-node-picker
# Typing finds: "wa" finds Waves, and Create makes a note of what was typed
tap panel find.key.w
tap panel find.key.a
expect editor.nodepick.rows is 2
expect editor.nodepick.1 is Waves
expect editor.nodepick.2 has [Create]
expect editor.layers is ok
# Cancel: Link to... again, the area still waiting
tap panel find.key.cancel
wait 100
expect editor.nodepick is 0
expect editor.find is 0
expect editor.linkto is pick
expect editor.link_area is 1000 600 500 200
# Waves picked: the link is made, saved and one undo step
tap panel linkto.note
wait 100
expect editor.nodepick.rows is 2
tap panel nodepick.row.2
wait 100
expect editor.nodepick is 0
expect editor.find is 0
expect editor.linkto is 0
expect editor.links is 1 1
expect editor.link.1 is id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
expect editor.undo_kind is link
expect toast is Linked. Finger tap to go there; hold for more.
expect editor.links_ini has link.1=
expect editor.links_ini has ,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
# The Links bar: the row is the note's title
action links
wait 300
expect editor.bar is open
expect editor.bar.entries is 1
expect editor.bar.1 is note
expect editor.bar.note.1 is Waves
shot 02-bar
action links
wait 300
expect editor.bar is 0
# A second link to a note, picked by its title: its own toast
action add-link
pen line 1000 1200 1500 1400 30 0.6 0.6
tap panel linkto.note
wait 100
tap panel nodepick.row.1
wait 100
expect toast is Linked to Harbour.
expect editor.links is 2 2
# A page's links are in seed order, and a link's seed comes from the clock: the targets, not their order
expect editor.links_ini has ,id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3
expect editor.links_ini has ,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
# Undo takes it away; redo brings it back
tap panel undo
wait 100
expect editor.links is 1 1
tap panel redo
wait 100
expect editor.links is 2 2
# The notebook opened again: both read back from links.ini
tap panel library
wait 300
expect screen is library
tap library card.1
wait 300
expect editor.page is 1
expect editor.links is 2 2
expect editor.links_ini has ,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
expect editor.links_ini has ,id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3
expect editor.links_dirty is 0
