# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#524): C-x C-c leaves as Emacs's save-buffers-kill-terminal does. With a buffer holding edits it asks
# "Save file keys.md? (y or n)"; n then asks "Modified buffers exist; exit anyway? (yes or no)", whose first row is
# no (RET alone stays, the edits kept); yes lets the edits go and leaves, the file as it was. y saves the buffer and
# leaves. C-g at the question stays. Esc with nothing pending quits, as C-g does, and stays.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 1 0
keyup 1 0
wait 200
expect screen is grimacs
expect grimacs.echo is Quit
# visit keys.md, type x
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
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
key 45 0
keyup 45 0
expect grimacs.dirty is 1
# C-x C-c: n, then RET (no): stays, the edits kept
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 200
expect grimacs.mini is Save file keys.md? (y or n)
key 49 0
keyup 49 0
wait 200
expect grimacs.mini has Modified buffers exist; exit anyway? (yes or no)
expect grimacs.mini.row.1 is no
expect grimacs.mini.row.2 is yes
key 28 0
keyup 28 0
wait 300
expect screen is grimacs
expect grimacs.mini is
expect grimacs.dirty is 1
expect grimacs.disk is alpha beta gamma\ndelta epsilon\nzeta\n
# C-g at the question stays
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 200
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect grimacs.echo is Quit
expect screen is grimacs
# n, then yes: the edits go, Grimacs is left, the file as it was
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 200
key 49 0
keyup 49 0
wait 200
key 21 0
keyup 21 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 400
expect screen is library
expect grimacs.open is 0
# again: x typed, C-x C-c, y: saved, then left
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 37 0
keyup 37 0
key 18 0
keyup 18 0
key 21 0
keyup 21 0
key 28 0
keyup 28 0
wait 300
expect grimacs.text is alpha beta gamma\ndelta epsilon\nzeta\n
expect grimacs.disk is alpha beta gamma\ndelta epsilon\nzeta\n
key 45 0
keyup 45 0
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 200
expect grimacs.mini is Save file keys.md? (y or n)
key 21 0
keyup 21 0
wait 400
expect screen is library
expect grimacs.disk is xalpha beta gamma\ndelta epsilon\nzeta\n
