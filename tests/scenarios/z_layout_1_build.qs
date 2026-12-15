# The Custom layout sheet from the editor's Paper sheet on a 1860 x 2480 screen upright (#493). Needs lane E's host
# (the Paper sheet's Custom layout tile paper.layout at the left of Custom music, editor.modal "layout", editor.layout
# and the editor.layout_* probes, the layout.* names of the design's Appendix B through pentap panel) and lane A's
# presets; INT installs it. The sheet is in its wide arrangement: the preview at the left (the page's root region at
# 95,344, 933 x 1220), the verbs in two rows under it, the inspector at the right. From the Dot grid preset, a pen line
# across the middle of the preview cuts the page in two halves; the top becomes a heading (Large, centered), the
# bottom a checklist (one row more, numbered), each from the Contents tab's Holds picker (#527); the heading's region made Fixed (the 97 mm it had) and one 5 mm step
# shorter; Undo and Redo of that; Use layout. Gothic, at the medium status bar (the default).
# rust-only
# env: GRIMOIRE_SIM_SIZE=1860x2480
wait 300
expect size is 1860x2480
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
expect editor.layout is paper:10
expect editor.layout_sel is 1
shot 01-dots
pen line 120 954 1000 954 20 0.5 0.5
wait 200
expect editor.layout is down[paper:10 *1 | paper:10 *1]
expect editor.layout_sel is 1
pentap panel layout.region.1
wait 100
pentap panel layout.holds
wait 100
pentap panel layout.block.heading
wait 100
pentap panel layout.param.size.l
wait 100
pentap panel layout.param.align.center
wait 100
pentap panel layout.region.2
wait 100
expect editor.layout_sel is 2
pentap panel layout.holds
wait 100
pentap panel layout.block.checklist
wait 100
pentap panel layout.param.rows.more
wait 100
pentap panel layout.param.num
wait 100
expect editor.layout is down[heading *1 | checklist *1]
expect editor.layout_cramped is 0
shot 02-blocks
pentap panel layout.region.1
wait 100
pentap panel layout.tab.region
wait 100
expect editor.layout_tab is region
pentap panel layout.size.fixed
wait 100
expect editor.layout is down[heading 97mm | checklist *1]
pentap panel layout.size.less
wait 100
expect editor.layout is down[heading 95mm | checklist *1]
shot 03-fixed
pentap panel layout.undo
wait 100
expect editor.layout is down[heading 97mm | checklist *1]
pentap panel layout.redo
wait 100
expect editor.layout is down[heading 95mm | checklist *1]
expect editor.layout_dirty is 1
pentap panel layout.done
wait 300
expect editor.paper is layout
expect editor.layout is down[heading 95mm | checklist *1]
shot 04-page
