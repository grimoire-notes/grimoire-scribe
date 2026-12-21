# A custom layout's tabs on a page outside a planner (#527, the owner's "2026" notebook): from the Custom layout
# sheet on a new notebook's page (1920 x 2560 upright, today 12 April 2027), the Planner month preset; its Tabs
# region's Index tab renamed "plan" (Index tab word) and its Year tab hidden; Use layout. The page is dated today
# (its own date), so the heading prints April 2027. Each tab is a link slot: the Index tab opens the notebook's
# Index; the October tab, with no page to go to, opens Link to..., and Choose from the pages... > page 2 makes a
# hand-drawn link over it (links.ini, its area the tab's), which a tap then follows. The eye shows the open tabs
# as it shows document links, and the linked one as a link of the owner's.
# rust-only
# env: GRIMOIRE_SIM_SIZE=1920x2560
# env: GRIMOIRE_SIM_TODAY=2027-04-12
# settings: link_areas=1
# settings: shortcuts_enabled=1
# copy: tests/fixtures/link-keys .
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
# (the sheet starts on the page's own paper, dated today)
expect editor.layout is paper:5
expect editor.layout_vars has date=2027-04-12
pentap panel layout.start
wait 200
pentap panel layout.preset.planner-month
wait 200
expect editor.layout is across[down[heading 14mm | month *3 | paper:5 *1] *1 | tabs 12mm]
pentap panel layout.region.4
wait 100
expect editor.layout_sel is 4
pentap panel layout.param.index.text
wait 200
expect editor.layout_keyboard is 1
# (the keyboard starts from the word the tab prints, #527)
expect editor.layout_text is Index
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.bksp
pentap panel layout.key.p
pentap panel layout.key.l
pentap panel layout.key.a
pentap panel layout.key.n
pentap panel layout.key.done
wait 200
pentap panel layout.param.year
wait 100
shot 01-tab-words
pentap panel layout.done
wait 400
expect editor.paper is layout
expect editor.page_vars is date=2027-04-12
expect editor.page_texts has plan|Jan|Feb|Mar
expect editor.page_texts has April 2027
expect editor.layout_slots is 13 13
expect editor.layout_slot.1 is 1790 233 index plan
expect editor.layout_slot.11 is 1790 2048 month:2027-10 Oct
# a page added after it: the same layout, its own date
pentap panel next
wait 300
expect editor.pages is 2
expect editor.page_vars is date=2027-04-12
pentap panel previous
wait 300
expect editor.page is 1
pentap panel collapse
wait 200
expect editor.panel is collapsed
shot 02-page
# the Index tab: the notebook's Index
expect editor.panel_at.1730.300 is
tap 1730 300
wait 400
expect editor.map is graph
tap 95 165
wait 400
expect editor.map is 0
expect editor.page is 1
# the October tab: Link to..., then page 2
tap 1790 2050
wait 400
expect editor.linkto is pick
shot 03-link-to
tap panel linkto.pages
wait 300
expect editor.modal is pages
tap panel pages.page.2
wait 400
expect editor.modal is none
expect editor.links is 1 1
expect editor.link.1 is p2
expect editor.layout_slots is 13 12
shot 04-linked
tap 1790 2050
wait 400
expect editor.page is 2
# a box drawn by hand over part of the November tab: the tab is that link all over
tap panel expand
wait 200
pentap panel previous
wait 300
expect editor.page is 1
pentap panel collapse
wait 200
expect editor.layout_slot.12 is 1790 2229 month:2027-11 Nov
key 38 0
expect editor.strip is new
pen down 1740 2160
pen move 1800 2160
pen move 1800 2215
pen move 1740 2215
pen move 1742 2163
pen up 1742 2163
wait 400
expect editor.linkto is pick
tap panel linkto.pages
wait 300
expect editor.modal is pages
tap panel pages.page.2
wait 400
expect editor.modal is none
expect editor.links is 2 2
expect editor.layout_slots is 13 11
tap 1845 2300
wait 400
expect editor.modal is none
expect editor.page is 2
