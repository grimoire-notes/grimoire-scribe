# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): what Grimacs never writes. A note holding a form feed (a control character a save could not write
# back) opens read only with the echo saying why and %% in the mode line; typing changes nothing, and its bytes are
# the same after leaving. A link to a file outside Notes (file:../../x.org) says "Grimacs visits files in Notes
# only." and opens nothing, from C-c C-o and from RET.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 33 0
keyup 33 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is formfeed.org
expect grimacs.readonly is controls
expect grimacs.modeline has -:%%-  formfeed.org
expect grimacs.echo is formfeed.org opened read only: saving would change it.
expect grimacs.disk.bytes is 30
expect grimacs.text is #+title: Old page\n\nSome text\n
key 30 0
keyup 30 0
key 48 0
keyup 48 0
key 14 0
keyup 14 0
key 37 1
keyup 37 1
expect grimacs.dirty is 0
expect grimacs.text is #+title: Old page\n\nSome text\n
key 45 1
keyup 45 1
key 31 1
keyup 31 1
expect grimacs.saves is 0
tap grimacs back
wait 300
expect screen is library
action grimacs
wait 300
key 45 1
keyup 45 1
key 48 0
keyup 48 0
key 33 0
keyup 33 0
key 24 0
keyup 24 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is formfeed.org
expect grimacs.disk.bytes is 30
# a link out of Notes
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 46 0
keyup 46 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is escape.org
key 49 1
keyup 49 1
key 49 1
keyup 49 1
key 46 1
keyup 46 1
key 24 1
keyup 24 1
wait 200
expect grimacs.echo is Grimacs visits files in Notes only.
expect grimacs.buffer is escape.org
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is Grimacs visits files in Notes only.
expect grimacs.buffer is escape.org
expect grimacs.text is #+title: Escape\n\n[[file:../../x.org][outside]]\n
expect grimacs.dirty is 0
