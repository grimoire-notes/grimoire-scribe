# settings: status_mode=1
# copy: tests/fixtures/scen-templates templates
# copy: tests/fixtures/scen-tpl-restore .
# env: GRIMOIRE_CHECK_FOCUS=1
# rust-only
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# keynav_lib_templates on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# The Templates sheet by the keys (issue #526): its tiles in a row (the two templates, From a file...,
# From a notebook...), From a notebook...'s notebooks and a notebook's pages; Esc goes back a step at a
# time (the pages to the notebooks, the notebooks to the sheet, the sheet to New notebook), the ring
# back where it was on each.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library paper.more
wait 200
expect library.sheet is templates
waitbg
wait 300
key 108 0
keyup 108 0
wait 100
expect focus.id is 1:0
shot 01-templates
key 106 0
keyup 106 0
wait 100
expect focus.id is 1:1
key 106 0
keyup 106 0
wait 100
expect focus.id is 5:0
key 106 0
keyup 106 0
wait 100
expect focus.id is 6:0
key 28 0
keyup 28 0
wait 300
expect library.picker is 1
expect focus.surface is elsewhere
expect focus.id is 4:0
expect focus.count is 2
shot 02-picker
key 28 0
keyup 28 0
wait 300
expect focus.id is 5:0
expect focus.count is 3
expect library.picker is 1
shot 03-pages
key 1 0
keyup 1 0
wait 300
expect library.picker is 1
expect focus.id is 4:0
key 1 0
keyup 1 0
wait 300
expect library.picker is 0
expect library.sheet is templates
expect focus.id is 6:0
key 1 0
keyup 1 0
wait 300
expect library.sheet is new
expect focus.surface is library.new
