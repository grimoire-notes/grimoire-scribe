# Typed text on a page (issue #405), each kind of formatting in its box and as it is read: headings, bold, the slant,
# code, a list with a second line hung under its words, a numbered one, tasks, a rule and a link. Then the
# lines as they wrap in a narrow box, a box of a set height whose text goes on past it, and the ways a box's lines lie.
# Every page is what a fresh drawing of it is, before and after it is read back from its file.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.notebook_id is A
pentap panel next
expect editor.page is 2
expect editor.pagetext.boxes is
pagetext box 15 15 125 size=4.2 :: # Reading list\nBooks for the **winter**, _in no order_, and `one` more.\n\n- The lamp keeper\n- A field guide to seaweeds of the northern shore, with the plates in color and a long index\n1. Begin with the short ones\n2. Then the long\n- [ ] Return the atlas\n- [x] Ask about the map\n---\nSee [the pier](grimoire:n:B:p2) first.
wait 100
expect editor.pagetext.boxes is 1
expect editor.pagetext.lines.1 has # Reading list | Books for the **winter**, _in no order_, and `one` more. |  | - The lamp keeper | 
expect editor.pagetext.lines.1 has with the plates | in color and a long index | 1. Begin
expect editor.pagetext.tasks.1 is -x
expect editor.pagetext.links is 1/1
expect editor.live_matches_render is 1
expect editor.undo_kind is text
shot 01-formats
# a narrow box wraps the same words more often; its height is what its lines take
pagetext box 150 15 30 size=4.2 face=literata :: The tide turns twice a day, and so do we.
wait 100
expect editor.pagetext.boxes is 1,2
expect editor.pagetext.lines.2 has  | 
expect editor.pagetext.more.2 is 0
pagetext box 15 150 60 size=3.6 h=12 face=noto-sans align=center :: One line of it\nand a second\nand a third\nand a fourth\nand a fifth
wait 100
expect editor.pagetext.more.3 is 1
pagetext box 85 150 60 size=3.6 face=terminess align=right :: Right, in the fixed face\n`code`
pagetext box 15 175 60 size=5 face=cozette :: Pixels
pagetext box 85 175 60 size=5 face=creep2 :: Smaller pixels
wait 100
expect editor.pagetext.boxes is 1,2,3,4,5,6
expect editor.pagetext.box.4 has terminess right
expect editor.live_matches_render is 1
shot 02-faces
# as it is while it is typed in: the markers show, and nothing of that is in the file or in the kept drawing
pagetext edit 1
wait 100
expect editor.live_matches_render is 1
shot 03-editing
pagetext edit off
wait 100
expect editor.live_matches_render is 1
# blank text takes a box away
pagetext set 6 :: 
expect editor.pagetext.boxes is 1,2,3,4,5
# back from its file
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.page is 2
expect editor.pagetext.boxes is 1,2,3,4,5
expect editor.pagetext.text.4 is Right, in the fixed face\n`code`
expect editor.pagetext.lines.1 has - The lamp keeper
expect editor.pagetext.links is 1/1
expect editor.live_matches_render is 1
shot 04-reopened
quit
