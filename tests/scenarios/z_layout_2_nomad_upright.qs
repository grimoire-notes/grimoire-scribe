# The Custom layout sheet from the editor on a 1404 x 1872 screen upright (#493). Needs lane E's host (the Paper
# sheet's Custom layout tile paper.layout, editor.modal "layout", editor.layout and editor.layout_* probes, the
# layout.* names through pentap panel) and lane A's presets; INT installs it. The card is narrow, so the sheet is in
# its stacked arrangement: the preview at the top left (root region 83,314 423x551) with the verbs beside it, the tabs
# and the inspector under them. Every control is tapped with the pen: a pen line splits, a pen tap selects. Split
# across, a block (the Holds panel), the crumb line, Join, Undo, Redo, each tab, a name typed on the keyboard, Cancel
# asking before the changes go (Keep editing), then Use layout. Gothic, at the medium status bar (the default).
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872
wait 300
expect size is 1404x1872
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
# (Dot grid on the third page of presets: Centered on dots, Folio and Bordered page come after Daily, #527)
pentap panel layout.sub.next
wait 200
pentap panel layout.sub.next
wait 200
pentap panel layout.preset.dots
wait 200
expect editor.layout is paper:10
expect editor.layout_sel is 1
expect editor.layout_tab is block
expect editor.layout_dirty is 1
shot 01-stacked
pen line 100 590 490 590 20 0.5 0.5
wait 200
expect editor.layout is down[paper:10 *1 | paper:10 *1]
expect editor.layout_sel is 1
pentap panel layout.region.2
wait 100
expect editor.layout_sel is 2
pentap panel layout.split.across
wait 100
pentap panel layout.region.3
wait 100
pentap panel layout.holds
wait 100
pentap panel layout.block.checklist
wait 100
expect editor.layout is down[paper:10 *1 | across[paper:10 *1 | checklist *1] *1]
expect editor.layout_sel is 3
expect editor.layout_cramped is 0
# The crumb before the selection's (layout.parent, #527) selects the split around regions 2 and 3; Join with previous
# joins it with the region before it
pentap panel layout.parent
wait 100
expect editor.layout_sel is across:2-3
pentap panel layout.merge
wait 100
expect editor.layout is across[paper:10 *1 | checklist *1]
pentap panel layout.undo
wait 100
expect editor.layout is down[paper:10 *1 | across[paper:10 *1 | checklist *1] *1]
pentap panel layout.redo
wait 100
expect editor.layout is across[paper:10 *1 | checklist *1]
shot 02-merged
# the other two tabs (the inspector under the tabs, paged when taller than its room)
pentap panel layout.tab.region
wait 100
expect editor.layout_tab is region
shot 03-region-tab
pentap panel layout.tab.page
wait 100
expect editor.layout_tab is page
shot 04-page-tab
pentap panel layout.tab.block
wait 100
expect editor.layout_tab is block
# a name typed on the keyboard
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
pentap panel layout.key.d
pentap panel layout.key.a
pentap panel layout.key.y
pentap panel layout.key.done
wait 200
expect editor.layout_name is day
# Cancel asks before the changes go; Keep editing stays on the sheet
pentap panel layout.cancel
wait 600
shot 05-discard
pentap panel layout.ask.no
wait 200
expect editor.modal is layout
expect editor.layout is across[paper:10 *1 | checklist *1]
pentap panel layout.done
wait 300
expect editor.paper is layout
expect editor.layout is across[paper:10 *1 | checklist *1]
shot 06-page
