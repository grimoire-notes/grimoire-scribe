# A box of typed text moved, sized, copied and taken away with the Text tool (issue #405): a hold on a box shows its
# frame, and the contact that is still down drags it; a tap on the outline of the one typed in shows it too. The handle
# at the right is the width, the one at the foot the height, which two taps give back to the text. On ruled paper a box
# goes from line to line; in a Custom layout it leaves its region, or takes the one it is dropped in. One undo step a
# visit. Backspace takes a framed box away.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_TODAY=2027-02-04
wait 300
tap library notebook.A
expect editor.page is 1
pagetext new 20 60 w=90 :: # Low water\nThe flats are dry for an hour, and the carts go over.
wait 100
expect editor.pagetext.boxes is 1
action tool:text
wait 100
pen leave
wait 1100
# held: the frame, and nothing changed
touch down 500 760
wait 900
expect editor.texttool.frame has 1 
touch up 500 760
wait 200
expect editor.texttool.frame has 1 
expect editor.texttool.typing is
expect editor.undo_kind is text
shot 01-frame
# dragged: line to line on the rules
drag touch 500 760 620 1100 8
wait 200
expect editor.pagetext.box.1 has  left 1 
expect editor.texttool.frame has 1 
expect editor.live_matches_render is 1
shot 02-moved
# the width, from the right handle
tap panel texttool.frame.side
wait 50
expect editor.texttool.frame has 1 
# its foot: a height of its own, and two taps back
tap panel texttool.frame.foot
wait 50
tap panel texttool.frame.foot
wait 100
expect editor.texttool.frame has 1 
# a tap beside it ends the visit: one step
tap 1500 2200
wait 300
expect editor.texttool.frame is
expect editor.live_matches_render is 1
action undo
wait 200
expect editor.pagetext.box.1 has 236,
action redo
wait 200
# from the outline of the box typed in; Duplicate
tap panel text.1.line.1
wait 300
expect editor.texttool.typing is 1
tap panel texttool.outline
wait 300
expect editor.texttool.typing is
expect editor.texttool.kb is 0
expect editor.texttool.frame has 1 
tap panel texttool.frame.copy
wait 300
expect editor.pagetext.boxes is 1,2
expect editor.texttool.frame has 2 
expect editor.live_matches_render is 1
shot 03-copy
tap panel texttool.frame.delete
wait 300
expect editor.pagetext.boxes is 1
expect editor.texttool.frame is
expect editor.live_matches_render is 1
# a tap in the frame types there
touch down 600 1150
wait 900
touch up 600 1150
wait 100
expect editor.texttool.frame has 1 
tap panel texttool.frame.body
wait 300
expect editor.texttool.frame is
expect editor.texttool.typing is 1
action back
wait 300
# Backspace takes it away, one step
touch down 600 1150
wait 900
touch up 600 1150
wait 100
key 14 0
keyup 14 0
wait 300
expect editor.pagetext.boxes is
expect editor.live_matches_render is 1
action undo
wait 200
expect editor.pagetext.boxes is 1
# a Custom layout: out of its region, and into another
pentap panel next
expect editor.page is 2
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
pentap panel layout.start
wait 200
pentap panel layout.preset.daily
wait 200
pentap panel layout.done
wait 400
pen leave
wait 1100
tap 1350 600
wait 300
expect editor.texttool.typing is 0
tap panel texttool.key.t
tap panel texttool.key.a
tap panel texttool.key.r
wait 100
expect editor.pagetext.box.1 has  7.0
tap panel texttool.outline
wait 300
shot 04-region
drag touch 1340 600 1300 1500 10
wait 300
expect editor.pagetext.box.1 has  9.0
expect editor.live_matches_render is 1
drag touch 1300 1500 1300 90 10
wait 300
expect editor.pagetext.box.1 has  0.0
expect editor.live_matches_render is 1
shot 05-free
tap 300 2300
wait 300
expect editor.texttool.frame is
expect editor.live_matches_render is 1
action undo
wait 200
expect editor.pagetext.boxes is
