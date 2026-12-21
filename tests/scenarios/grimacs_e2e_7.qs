# settings: status_mode=1
# settings: files_card=1
# storage: 1
# copy: tests/fixtures/grimacs/notes grimoire/notes
# copy: tests/fixtures/grimacs/e2e/documents documents
# copy: tests/fixtures/grimacs/e2e/data grimoire
# rust-only
# Grimacs end to end (#492): paths that leave Notes. A text note outside Notes links to Grimoire's settings.ini by a
# relative path and to /etc/passwd by an Org file link: each tap says it could not open the note, and nothing opens
# or is written. A grimacs.ini holding a recent file outside Notes, a buffer at /etc/passwd and a bookmark above
# Notes loads without them, and its next write leaves them out.
wait 300
tap library files-card
wait 300
tap library files.item.documents
wait 300
tap library files.item.Paths.md
wait 300
expect screen is text
expect textnote.readonly is 1
expect textnote.links is 2
tap text link.1
wait 300
expect screen is text
expect toast is Couldn't open that note.
expect grimacs.open is 0
tap text link.2
wait 300
expect screen is text
expect toast is Couldn't open that note.
expect grimacs.open is 0
expect textnote.saves is 0
expect textnote.dirty is 0
expect storage.exists.grimoire/notes/settings.ini is 0
tap text back
wait 300
tap library files.back
wait 300
tap library files.back
wait 300
# grimacs.ini: only tide.org is left of what it held
action grimacs
wait 300
expect screen is grimacs
expect grimacs.buffers is 0
expect storage.size.grimoire/grimacs.ini is 173
key 45 4
keyup 45 4
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 46 0
keyup 46 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 20 0
keyup 20 0
key 33 0
keyup 33 0
key 28 0
keyup 28 0
wait 300
expect grimacs.mini has Open recent:
expect grimacs.mini.count is 1/1
expect grimacs.mini.row.1 is tide.org
key 34 1
keyup 34 1
key 45 1
keyup 45 1
key 19 0
keyup 19 0
key 48 0
keyup 48 0
wait 300
expect grimacs.echo is No bookmarks yet.
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is waves.org
tap grimacs back
wait 400
expect screen is library
expect storage.size.grimoire/grimacs.ini is 137
