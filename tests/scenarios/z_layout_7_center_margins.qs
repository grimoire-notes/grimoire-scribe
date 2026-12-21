# A centered page's margins (#527), 1860 x 2480 upright. Page > Centered, then the margin steppers: with Keep centered
# on, Top and bottom and Sides set a pair 5 mm a tap (the size then Custom); Keep centered off, each margin alone. The
# size chips set the center back to a share (70%) or a shape (Square), Keep centered on again. The preview's keys: Left from the center
# selects the left margin, Right comes back; Shift+Right moves the center's right edge 1 mm and, Keep centered on,
# the left edge with it, one undo step (Ctrl+Z). A finger drag of the center's left edge shows its readout and moves
# both margins.
# rust-only
# env: GRIMOIRE_SIM_SIZE=1860x2480
wait 300
tap library add
wait 200
tap library add.new-notebook
wait 200
tap library create
wait 500
expect screen is editor
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.modal is layout
pentap panel layout.tab.page
wait 100
pentap panel layout.param.area.centered
wait 200
expect editor.layout_frame is 80%
pentap panel layout.center.tb.more
wait 100
pentap panel layout.center.tb.more
wait 100
pentap panel layout.center.sides.less
wait 100
expect editor.layout_frame is custom
shot 01-pairs
pentap panel layout.center.keep
wait 100
expect editor.layout_keep is 0
pentap panel layout.center.top.more
wait 100
shot 02-four-margins
pentap panel layout.center.size.70
wait 100
expect editor.layout_frame is 70%
pentap panel layout.center.size.square
wait 100
expect editor.layout_frame is square
# (a size chip makes the margins even again: Keep centered back on)
expect editor.layout_keep is 1
shot 03-square
key 105 0
wait 100
expect editor.layout_crumb is Page > Left margin
key 106 0
wait 100
expect editor.layout_crumb is Page > Center
key 106 2
wait 100
expect editor.layout_frame is custom
expect editor.layout_undo is 8
key 44 1
wait 100
expect editor.layout_frame is square
shot 04-keys
# a finger drags the center's left edge (its handle at 165,963) 80 px right: the readout shows both sides in mm while
# it moves; Keep centered on, the right edge follows, one undo step
wait 800
touch down 165 963
wait 100
touch move 185 963
wait 100
touch move 215 963
wait 100
touch move 245 963
wait 100
shot 05-dragging
touch up 245 963
wait 300
expect editor.layout_frame is custom
expect editor.layout_undo is 8
shot 06-dragged
