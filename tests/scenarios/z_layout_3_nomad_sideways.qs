# The Custom layout sheet from the editor on a 1404 x 1872 screen turned sideways (1872 x 1404, #493). Needs lane E's
# host (paper.layout, editor.modal "layout", editor.layout and editor.layout_* probes, the layout.* names through
# pentap panel) and lane A's presets; INT installs it. The page stays upright, so the sheet is in its wide
# arrangement: the preview at the left (root region 93,339 643x835), the verbs in a column beside it, the inspector at
# the right. Split down with the verb, then a finger drags the divider (at 415,757) 200 px down: the top region takes
# three shares to the bottom's one, in one undo step. The bottom region's paper is set to Graph paper from the paper
# grid; the Page tab's Margins, then Mirror on its second page (#527); Use layout; turned upright again, the page
# keeps it. The finger waits 800 ms after the pen: within 700 ms it would be the palm.
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872
wait 300
tap library add
wait 200
tap library add.new-notebook
wait 200
tap library create
wait 500
expect screen is editor
rotate 1
wait 400
expect size is 1872x1404
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.modal is layout
pentap panel layout.start
wait 200
pentap panel layout.sub.next
wait 200
pentap panel layout.sub.next
wait 200
pentap panel layout.preset.dots
wait 200
expect editor.layout is paper:10
pentap panel layout.split.down
wait 800
expect editor.layout is down[paper:10 *1 | paper:10 *1]
drag touch 415 757 415 957 10
wait 300
expect editor.layout is down[paper:10 *3 | paper:10 *1]
shot 01-dragged
pentap panel layout.region.2
wait 100
expect editor.layout_sel is 2
pentap panel layout.param.kind
wait 200
shot 02-papers
pentap panel layout.paper.11
wait 200
expect editor.layout is down[paper:10 *3 | paper:11 *1]
pentap panel layout.tab.page
wait 100
expect editor.layout_tab is page
pentap panel layout.param.margins.more
wait 100
shot 03-page-tab
pentap panel layout.insp.next
wait 100
pentap panel layout.param.mirror
wait 100
expect editor.layout_dirty is 1
pentap panel layout.done
wait 300
expect editor.paper is layout
expect editor.layout is down[paper:10 *3 | paper:11 *1]
rotate 0
wait 400
expect size is 1404x1872
expect editor.paper is layout
expect editor.layout is down[paper:10 *3 | paper:11 *1]
shot 04-upright
