# settings: status_mode=1
# settings: grimacs_keyboard=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): a capture aborted. C-c n f with a new title makes the note at once; C-c C-k deletes its file
# ("Capture aborted"), inserts nothing, and shows the buffer it came from; find-file no longer finds it. The
# header's Close does the same.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 37 0
keyup 37 0
key 18 0
keyup 18 0
key 21 0
keyup 21 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is keys.md
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 34 2
keyup 34 2
key 24 0
keyup 24 0
key 49 0
keyup 49 0
key 18 0
keyup 18 0
expect grimacs.mini.row.1 is [Create] Gone
key 28 0
keyup 28 0
wait 300
expect grimacs.capture is 1
expect grimacs.file has -gone.org
expect grimacs.disk.bytes not -
key 46 1
keyup 46 1
key 37 1
keyup 37 1
wait 300
expect grimacs.echo is Capture aborted
expect grimacs.buffer is keys.md
expect grimacs.text is alpha beta gamma\ndelta epsilon\nzeta\n
expect grimacs.buffer.list not gone
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 34 0
keyup 34 0
key 24 0
keyup 24 0
key 49 0
keyup 49 0
expect grimacs.mini.row.1 is [Create] gon
key 34 1
keyup 34 1
wait 200
# the header's Close: a capture made by tap, then Close
tap grimacs find
wait 300
expect grimacs.mini.touch is 1
key 34 2
keyup 34 2
key 24 0
keyup 24 0
key 49 0
keyup 49 0
key 18 0
keyup 18 0
expect grimacs.mini.input is Gone
key 28 0
keyup 28 0
wait 300
expect grimacs.capture is 1
expect grimacs.file has -gone.org
tap grimacs abort
wait 300
expect grimacs.echo is Capture aborted
expect grimacs.capture is 0
expect grimacs.buffer is keys.md
