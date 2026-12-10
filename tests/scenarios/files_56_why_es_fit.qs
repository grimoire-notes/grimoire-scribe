# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/files_place_tree.py
# env: GRIMOIRE_LANG=es
# env: GRIMOIRE_CHECK_FIT=1
# The line a Files card says where it has no Rename and Delete (issue #476) in Spanish, checked for fit, upright and
# sideways: a folder of documents ("Archivos solo borra dentro de las carpetas de Grimoire para tus archivos.") and
# Grimoire's own folder ("Archivos no borra una carpeta que usa Grimoire."). The taps are files_55_why_no_delete's.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.documents
wait 300
tap library files.more.1
wait 300
expect files.card is folder
expect files.card.why is Archivos solo borra dentro de las carpetas de Grimoire para tus archivos.
shot 01-documents-folder
tap library files.card.cancel
wait 200
tap library files.crumb.1
wait 300
tap library files.item.All_storage
wait 300
expect files.row.4 is grimoire
tap library files.more.4
wait 300
expect files.card.why is Archivos no borra una carpeta que usa Grimoire.
shot 02-grimoire
tap library files.card.cancel
wait 200
rotate 1
wait 400
tap library files.more.4
wait 300
expect files.card is folder
expect files.card.why is Archivos no borra una carpeta que usa Grimoire.
shot 03-grimoire-sideways
tap library files.card.cancel
wait 200
tap library files.crumb.1
wait 300
tap library files.item.documents
wait 300
tap library files.more.1
wait 300
expect files.card.why is Archivos solo borra dentro de las carpetas de Grimoire para tus archivos.
shot 04-documents-folder-sideways
quit
