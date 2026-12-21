# rust-only
# root: roam_page_1_link
# Create from the node picker (#492, lane L4; DESIGN 3.2 and 3.6 item 3): a title no note has, typed, and its last
# row "[Create] %s" makes the note from the page. The new .org note has its ID drawer, its title, and a line that
# links back to the page (grimoire:, with the notebook's and the page's names). The area is linked to the new
# note and a toast says so; the page never leaves the screen.
wait 300
tap library card.1
wait 300
expect editor.page is 1
tap panel next
wait 300
expect editor.page is 2
expect editor.links is 0 0
action add-link
pen line 1000 600 1500 800 30 0.6 0.6
expect editor.linkto is pick
tap panel linkto.note
wait 100
expect editor.nodepick is 1
tap panel find.key.s
tap panel find.key.a
tap panel find.key.n
tap panel find.key.d
expect editor.nodepick.rows is 1
expect editor.nodepick.1 has [Create]
expect editor.nodepick.1 has and
shot 01-create-row
# Done takes the first row: Create
tap panel find.key.done
wait 100
expect screen is editor
expect editor.page is 2
expect editor.nodepick is 0
expect editor.find is 0
expect editor.linkto is 0
expect editor.links is 1 1
expect editor.link.1 has id:
expect toast has Linked to new note «
expect toast has and».
expect editor.nodepick.made has and.org
expect editor.nodepick.made.text has :PROPERTIES:\n:ID:
expect editor.nodepick.made.text has [[grimoire:n:A:p2][Field notes / Tides]]
expect editor.links_ini has link.2=
# The bar's row is the new note's title
action links
wait 300
expect editor.bar.1 is note
expect editor.bar.note.1 has and
action links
wait 300
# Nothing typed, the picker lists the new note too: three notes
action add-link
pen line 1000 1200 1500 1400 30 0.6 0.6
tap panel linkto.note
wait 100
expect editor.nodepick.rows is 3
tap panel find.key.cancel
wait 100
tap panel linkto.cancel
wait 100
expect editor.linkto is 0
expect editor.links is 1 1
