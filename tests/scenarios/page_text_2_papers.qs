# Typed text on each kind of paper (issue #405): on ruled paper its lines lie on the rules, whatever the letters' size
# (large ones take two rules), and on blank paper, a dot grid and graph paper a box has its own. A change of paper puts
# it on the new one's rules, one undo step with the paper.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.page is 1
pagetext new 14 40 :: The boats go out before six\nand come back with the tide.\n\nThree of them are blue.
wait 100
expect editor.pagetext.box.1 has  left 1 
expect editor.live_matches_render is 1
shot 01-medium
pagetext new 14 100 size=8 :: Large letters\ntake two rules
wait 100
expect editor.live_matches_render is 1
shot 02-large
# another paper: the text goes to its rules, with one step of undo
pentap panel paper
wait 200
pentap panel paper.7
wait 300
expect editor.paper is 7
expect editor.undo_kind is paper
expect editor.live_matches_render is 1
shot 03-wide
action undo
wait 100
expect editor.paper is 6
expect editor.live_matches_render is 1
action redo
wait 100
expect editor.paper is 7
expect editor.live_matches_render is 1
pentap panel next
expect editor.page is 2
pagetext new 20 40 :: On blank paper\nthe lines keep their own distance.
wait 100
expect editor.pagetext.box.1 has  left 0 
expect editor.live_matches_render is 1
shot 04-blank
pentap panel next
expect editor.page is 3
pagetext new 40 40 :: Narrow rules, and a margin the text keeps clear of.\n- a list\n- on the rules
wait 100
expect editor.live_matches_render is 1
shot 05-narrow-margin
pentap panel next
pagetext new 20 40 :: On a dot grid
wait 100
expect editor.live_matches_render is 1
shot 06-dots
pentap panel next
expect editor.page is 5
pagetext new 70 50 :: Cornell notes\nwith the lines ruled
pagetext new 10 50 w=40 :: Cue
wait 100
expect editor.live_matches_render is 1
shot 07-cornell
pentap panel next
pagetext new 20 40 :: On graph paper
wait 100
expect editor.live_matches_render is 1
shot 08-graph
pentap panel next
pagetext new 40 40 :: Wide rules with a margin
wait 100
expect editor.live_matches_render is 1
shot 09-wide-margin
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.page is 7
expect editor.pagetext.text.1 is Wide rules with a margin
expect editor.live_matches_render is 1
quit
