# settings: status_mode=1
# settings: files_card=1
# storage: 1
# copy: tests/fixtures/grimacs/notes grimoire/notes
# rust-only
# Grimacs end to end (#492): a text note opened from Files inside Notes; a finger's tap on its id: link opens Grimacs
# at that node, and Grimacs's Back returns to the text note, whose own Back goes to Files at its folder (#405).
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
# (sixteen notes: waves.org is on the second page)
tap library files.next
wait 300
tap library files.item.waves.org
wait 300
expect screen is text
expect textnote.links is 2
tap text link.1
wait 400
expect screen is grimacs
expect grimacs.from is note
expect grimacs.buffer is tide.org
expect grimacs.text has #+title: Tide tables
shot 01-node-from-a-text-note
tap grimacs back
wait 400
expect screen is text
expect textnote.name is waves.org
tap text back
wait 400
expect screen is library
expect files.open is 1
expect files.place is grimoire/notes
