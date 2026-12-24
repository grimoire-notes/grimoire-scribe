# Links typed in a page's text (issue #405) are links like the rest: links.ini has them with the text they come from, a
# finger's tap follows them, the Links bar and the backlinks show them, and one sent elsewhere or taken away there is
# changed in the text, an undo step that changes both back. A web address opens its card; a file of the
# notes and a title are looked up as in a text note, and a title that one note has is a link to that note.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.page is 1
pagetext new 14 40 :: Ask at [the pier](grimoire:n:B:p2), then read [Tides](grimoire:n:A:p2).\n- [[id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9][Waves]]\n- see [[Harbour]]\n- [the harbour office](https://example.com/office)
wait 100
expect editor.pagetext.links is 5/4
expect editor.links is 4 4
expect editor.links_ini is
action save
wait 200
expect editor.links_ini has ,n:B:p2
expect editor.links_ini has ,p2
expect editor.links_ini has ,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
expect editor.pagetext.ini has ,1,0
expect editor.pagetext.ini has ,1,1
expect editor.pagetext.ini has ,1,2
expect editor.pagetext.ini has ,1,3
shot 01-links
# a finger follows them, whatever the tool; the pen writes on them
pen leave
wait 1100
tap panel text.1.link.1
wait 300
expect editor.page is 2
key 48 0
wait 300
expect editor.page is 1
wait 1100
tap panel text.1.link.0
wait 400
expect editor.notebook_id is B
expect editor.page is 2
shot 02-followed
key 48 0
wait 400
expect editor.notebook_id is A
expect editor.page is 1
# a web address: its card
tap panel text.1.link.4
wait 200
expect editor.link_card is 1
expect editor.link_card.web is https://example.com/office
shot 03-web-card
tap panel card.close
wait 100
expect editor.link_card is 0
# the Links bar has them with the rest
action links
wait 300
expect editor.bar is open
expect editor.bar.entries is 4
shot 04-bar
action links
wait 200
expect editor.bar is 0
expect editor.live_matches_render is 1
# held, a typed link's card: no Redraw area (its area is its words'); Delete takes the link and leaves the words
expect editor.at.text.1.link.0 is 398 488
touch down 398 488
wait 800
touch up 398 488
expect editor.link_card is 1
expect editor.link_card.rows is retarget delete
shot 05-card
tap panel card.delete
wait 200
expect editor.link_card is 0
expect editor.pagetext.lines.1 has Ask at the pier, then read [Tides]
expect editor.undo_kind is text
expect editor.links is 3 3
expect editor.live_matches_render is 1
action undo
wait 200
expect editor.pagetext.lines.1 has Ask at [the pier](grimoire:n:B:p2), then
expect editor.links is 4 4
expect editor.live_matches_render is 1
# sent elsewhere from the card: the text says where it goes now
wait 1100
touch down 398 488
wait 800
touch up 398 488
tap panel card.retarget
wait 200
expect editor.linkto is pick
expect editor.linkto.4 is p2
tap panel linkto.chip.4
wait 200
expect editor.pagetext.lines.1 has Ask at [the pier](grimoire:n:A:p2), then
expect editor.links is 4 4
expect editor.undo_kind is text
action undo
wait 200
expect editor.pagetext.lines.1 has Ask at [the pier](grimoire:n:B:p2), then
# the other notebook knows it: Linked from
tap panel library
wait 300
tap library notebook.B
wait 300
expect editor.page is 2
wait 1100
action links
wait 300
waitfor editor.bar.incoming is 1
expect editor.bar.from.1 is n:A:p1
shot 06-linked-from
action links
# read back: the links are as they were
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.page is 1
expect editor.links is 4 4
expect editor.pagetext.links is 5/4
expect editor.live_matches_render is 1
quit
