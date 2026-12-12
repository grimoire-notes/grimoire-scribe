# Custom layout (#493): the editor's Paper sheet has 18 tiles, three rows of six, as the owner asked. Custom layout...
# is the fifth of the last row and Custom music... the sixth. Tapping Custom layout... opens the builder in the
# sheet's place. Use layout puts the builder's layout on the page as one undo step, and undo and redo take it back
# and put it back. Back closes the builder and changes nothing. The builder here is L0's stub (Cancel and Use layout).
# rust-only
wait 300
tap library add
wait 200
tap library add.new-notebook
wait 200
tap library create
wait 500
expect screen is editor
expect editor.layout is
pentap panel paper
wait 200
expect editor.modal is paper
# row 3: Custom layout... in column 5, Custom music... in column 6 (279 px a column from the first tile, 432 a row)
expect editor.at.paper.0 is 232 648
expect editor.at.paper.layout is 1348 1512
expect editor.at.paper.custom is 1627 1512
shot 01-paper
# (a raw tap there)
tap 1348 1512
wait 300
expect editor.modal is layout
expect editor.layout not
shot 02-builder
tap panel layout.done
wait 300
expect editor.paper is layout
shot 03-on-the-page
action undo
wait 200
expect editor.paper not layout
action redo
wait 200
expect editor.paper is layout
# Back closes the builder, the page as it was
pentap panel paper
wait 200
tap panel paper.layout
wait 300
expect editor.modal is layout
action back
wait 300
expect editor.paper is layout
expect editor.modal not layout
