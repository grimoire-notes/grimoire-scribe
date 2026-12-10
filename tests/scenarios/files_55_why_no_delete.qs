# settings: status_mode=1
# settings: files_card=1
# storage: 1
# generate: tests/files_place_tree.py
# Where a Files card has no Rename and Delete, it says why in one line above Cancel (issue #476): a folder or a file
# outside Grimoire's folders for your files (documents, and Grimoire's PDF copies) says "Files deletes only inside
# Grimoire's folders for your files.", and a folder Grimoire uses (its own folder, and its folders such as import and
# PDFs) "Files does not delete a folder Grimoire uses.". The rows are as before.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.documents
wait 300
expect files.row.1 is Sorted
tap library files.more.1
wait 300
expect files.card is folder
expect files.card.rows is Open|Import 1 picture as notebook|Set as home|Cancel
expect files.card.why is Files deletes only inside Grimoire's folders for your files.
shot 01-documents-folder
tap library files.card.cancel
wait 200
tap library files.item.Sorted
wait 300
tap library files.item.a.pdf
wait 300
expect files.card is pdf
expect files.card.rows is Import as notebook|Use as template|Cancel
expect files.card.why is Files deletes only inside Grimoire's folders for your files.
shot 02-documents-file
tap library files.card.cancel
wait 200
tap library files.crumb.1
wait 300
tap library files.item.All_storage
wait 300
expect files.row.4 is grimoire
tap library files.more.4
wait 300
expect files.card is folder
expect files.card.why is Files does not delete a folder Grimoire uses.
shot 03-grimoire
tap library files.card.cancel
wait 200
tap library files.item.grimoire
wait 300
expect files.row.1 is fonts
tap library files.more.2
wait 300
expect files.card.details is import
expect files.card.rows is Open|Set as home|Cancel
expect files.card.why is Files does not delete a folder Grimoire uses.
shot 04-import
tap library files.card.cancel
wait 200
tap library files.crumb.1
wait 300
tap library files.item.PDF_copies
wait 300
expect files.row.1 is School
tap library files.more.1
wait 300
expect files.card is folder
expect files.card.why is Files deletes only inside Grimoire's folders for your files.
shot 05-pdf-copies-folder
quit
