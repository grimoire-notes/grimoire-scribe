# rust-only
# env: GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1
# The record card's new lines in Spanish (issue #534), upright and sideways: the footer, the
# strict note, and a third sample unlike the first two with its dotted thumbnail.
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
shape V 930 1150 45 600
shape V 930 1150 45 600 0 2
shape V 930 1150 45 600 0 3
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
shape Z 930 1150 45 600
shape Z 930 1150 45 600 0 2
shape circle 930 1150 45 600
expect library.record is shape 2
expect library.record.line is No se parece a las dos primeras: otra vez.
shot es-unlike
rotate 1
wait 100
shot es-unlike-sideways
rotate 0
wait 100
