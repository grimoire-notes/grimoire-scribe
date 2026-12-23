# Pages with typed text copied and deleted (issue #405): Copy page gives the copy the boxes and their links, each page's
# its own from then on; Copy to notebook sends a link between two pages copied together to the other copy; a page
# deleted leaves the words of a link to it, and the link shown as gone. The Pages view's pictures have the text.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.B
expect editor.notebook_id is B
expect editor.page is 1
pagetext box 20 40 120 size=6 :: To [the second page](grimoire:n:B:p2)\nand [out](grimoire:n:A:p2)
expect editor.links is 2 2
wait 100
tap panel pages
waitbg
wait 300
shot 01-pages
tap panel pages.page.1
wait 100
expect editor.ticked is 1
tap panel pages.copy
wait 300
expect editor.modal is none
expect editor.page is 2
expect editor.pages is 3
expect editor.pagetext.boxes is 1
expect editor.pagetext.links is 2/2
expect editor.live_matches_render is 1
pagetext set 1 :: Mine alone: [out](grimoire:n:A:p2)
expect editor.links is 1 1
pentap panel previous
expect editor.page is 1
expect editor.links is 2 2
expect editor.pagetext.lines.1 has To [the second page](grimoire:n:B:p2)
# pages 1 and 3 (ids 1 and 2) to Field notes, together
tap panel pages
waitbg
wait 200
tap panel pages.multi
tap panel pages.page.1
tap panel pages.page.3
wait 100
expect editor.ticked is 2
tap panel pages.copy-to-notebook
wait 200
tap panel elsewhere.book.A
wait 200
tap panel elsewhere.end
wait 400
tap panel pages.back
wait 200
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.pages is 12
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
pentap panel next
wait 200
expect editor.page is 11
expect editor.pagetext.lines.1 is To [the second page](grimoire:n:A:p12) | and [out](grimoire:n:A:p2)
expect editor.pagetext.links is 2/2
expect editor.links is 2 2
expect editor.live_matches_render is 1
shot 02-across
pen leave
wait 1100
tap panel text.1.link.0
wait 300
expect editor.page is 12
# the page a link goes to deleted (Shore trips' page id 2, its third): the words stay, and the link opens its card
tap panel library
wait 300
tap library notebook.B
wait 300
expect editor.page is 1
tap panel pages
waitbg
wait 200
touch down 1464 551
wait 700
touch up 1464 551
expect editor.pages.context is 3
tap panel pages.delete
wait 200
tap panel pages.back
wait 200
expect editor.pages is 2
expect editor.page is 1
expect editor.pagetext.lines.1 has To [the second page](grimoire:n:B:p2)
expect editor.links is 2 2
pen leave
wait 1100
tap panel text.1.link.0
wait 200
expect editor.page is 1
expect editor.link_card is 1
expect editor.link_card.rows is retarget delete
shot 03-gone
tap panel card.delete
wait 200
expect editor.pagetext.lines.1 is To the second page | and [out](grimoire:n:A:p2)
expect editor.links is 1 1
expect editor.live_matches_render is 1
quit
