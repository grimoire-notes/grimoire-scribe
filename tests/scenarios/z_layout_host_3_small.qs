# Custom layout (#493): on a 1404 x 1872 screen held sideways the Paper sheet's tiles are three rows of six too,
# Custom layout... the fifth of the last row and Custom music... the sixth, and the builder opens from its tile.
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
expect editor.modal is paper
# row 3: Custom layout... in column 5, Custom music... in column 6 (206 px a column from the first tile, 296 a row)
expect editor.at.paper.0 is 420 405
expect editor.at.paper.layout is 1244 997
expect editor.at.paper.custom is 1450 997
shot 01-paper-sideways
# (a raw tap there)
tap 1244 997
wait 300
expect editor.modal is layout
shot 02-builder-sideways
tap panel layout.cancel
wait 300
expect editor.modal not layout
