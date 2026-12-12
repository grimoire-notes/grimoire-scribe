# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): buffers. Eight files at most: a ninth kills the one shown least recently that is saved ("Killed
# buffer %s to make room"); C-x b switches, and C-x C-b as it (no *Buffer List*: DESIGN 8's second cut); C-x k
# kills one (default the one in front).
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 2 0
keyup 2 0
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is b1.md
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 3 0
keyup 3 0
key 28 0
keyup 28 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 4 0
keyup 4 0
key 28 0
keyup 28 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 5 0
keyup 5 0
key 28 0
keyup 28 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 6 0
keyup 6 0
key 28 0
keyup 28 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 7 0
keyup 7 0
key 28 0
keyup 28 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 8 0
keyup 8 0
key 28 0
keyup 28 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 9 0
keyup 9 0
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is b8.md
expect grimacs.buffers is 8
# b1 again: shown, so b2 is the oldest now
key 45 1
keyup 45 1
key 48 0
keyup 48 0
key 48 0
keyup 48 0
key 2 0
keyup 2 0
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is b1.md
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 48 0
keyup 48 0
key 10 0
keyup 10 0
key 28 0
keyup 28 0
wait 200
expect grimacs.buffer is b9.md
expect grimacs.buffers is 8
expect grimacs.echo is Killed buffer b2.md to make room
expect grimacs.buffer.list not b2.md
expect grimacs.buffer.list has b1.md
# C-x C-b: the C-x b minibuffer
key 45 1
keyup 45 1
key 48 1
keyup 48 1
wait 200
expect grimacs.mini has Switch to buffer (default b1.md)
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect grimacs.buffer is b9.md
# C-x k with an empty answer: the buffer in front
key 45 1
keyup 45 1
key 37 0
keyup 37 0
wait 200
expect grimacs.mini has Kill buffer (default b9.md)
key 28 0
keyup 28 0
wait 200
expect grimacs.buffers is 7
expect grimacs.buffer.list not b9.md
expect grimacs.buffer not b9.md
