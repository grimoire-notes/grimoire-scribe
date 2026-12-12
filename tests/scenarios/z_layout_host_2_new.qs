# Custom layout (#493): New notebook's Custom layout... tile opens the builder over the sheet; Use layout chooses its
# layout for the new notebook (selected in New notebook, a paper picked after takes its place), and Create makes the
# notebook started on it. The home's + menu has a New planner row (after Import over Wi-Fi), which opens the New
# planner sheet; its Cancel closes it. The sheets here are L0's stubs.
# rust-only
wait 300
tap library add
wait 200
expect library.ui_has.add.new-planner is 1
tap library add.new-notebook
wait 200
expect library.sheet is new
expect library.paper not layout
tap library paper.layout
wait 300
expect library.sheet is layout
expect library.layout not
shot 01-builder
tap library layout.cancel
wait 200
expect library.sheet is new
expect library.paper not layout
tap library paper.layout
wait 300
tap library layout.done
wait 300
expect library.sheet is new
expect library.paper is layout
shot 02-chosen
tap library create
wait 500
expect screen is editor
expect editor.paper is layout
pentap panel library
wait 500
expect screen is library
tap library add
wait 200
tap library add.new-planner
wait 300
expect library.sheet is planner
shot 03-planner
tap library planner.cancel
wait 200
expect library.sheet is none
