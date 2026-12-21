# The Custom layout sheet keeps its work through a turn and a sleep (#493), on a 1860 x 2480 screen. Needs lane E's
# host (paper.layout, editor.modal "layout", editor.layout and editor.layout_* probes, the layout.* names through
# pentap panel) and lane A's presets; INT installs it. A split and a selection, then the Kindle turned sideways: the
# sheet lays itself out again (wide), the layout and the selection unchanged. The name's keyboard opened, a letter,
# turned upright again with the keyboard up, a letter more, Done. Then the sleep screen and back: the sheet is still
# open with all of it. Use layout.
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
pentap panel layout.start
wait 200
pentap panel layout.preset.dots
wait 200
pentap panel layout.split.down
wait 100
pentap panel layout.region.2
wait 100
expect editor.layout is down[paper:10 *1 | paper:10 *1]
expect editor.layout_sel is 2
rotate 1
wait 400
expect size is 2480x1860
expect editor.modal is layout
expect editor.layout is down[paper:10 *1 | paper:10 *1]
expect editor.layout_sel is 2
shot 01-sideways
pentap panel layout.name
wait 200
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.w
wait 100
rotate 0
wait 400
expect size is 1860x2480
expect editor.modal is layout
pentap panel layout.key.k
pentap panel layout.key.done
wait 200
expect editor.layout_name is wk
sleep
wait 300
wake
wait 400
expect editor.modal is layout
expect editor.layout is down[paper:10 *1 | paper:10 *1]
expect editor.layout_sel is 2
expect editor.layout_name is wk
expect editor.layout_dirty is 1
shot 02-after-sleep
pentap panel layout.done
wait 300
expect editor.paper is layout
expect editor.layout is down[paper:10 *1 | paper:10 *1]
