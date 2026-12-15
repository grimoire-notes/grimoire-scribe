# rust-only
# env: GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1 GRIMOIRE_SIM_SIZE=1404x1872
# s_shape_11_one_turn_es at 1404x1872, the smallest screen: the record card's new lines in Spanish,
# upright and sideways (issue #534).
wait 100
tap library settings
wait 50
tap library settings.cat.4
wait 50
tap library gestures
wait 50
tap library gestures.group.editing
wait 50
tap library gestures.row.1
wait 50
shot es-card
rotate 1
wait 100
shot es-card-sideways
rotate 0
wait 100
shape V 702 870 40 600
shape V 702 870 40 600 0 2
shape V 702 870 40 600 0 3
expect library.record is ready
expect library.record.line is Queda estricta: un roce se le parece. Dibújala muy parecida.
shot es-strict
rotate 1
wait 100
shot es-strict-sideways
rotate 0
wait 100
tap library record.retry
wait 50
shape Z 702 870 40 600
shape Z 702 870 40 600 0 2
shape circle 702 870 40 600
expect library.record is ready
expect library.record.line is No se parece a las dos primeras: otra vez, o Usar.
shot es-unlike
rotate 1
wait 100
shot es-unlike-sideways
rotate 0
wait 100
tap library record.retry
wait 50
fpath 702 650 702 1090 832 1090 600
expect library.record is wait
expect library.record.line has Demasiado fácil de hacer sin querer.
expect library.record.line has Alarga el trazo corto.
shot es-hook
rotate 1
wait 100
shot es-hook-sideways
rotate 0
wait 100
