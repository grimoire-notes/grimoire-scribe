# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): a paired keyboard's keys on a note. C-x C-f visits a fixture; C-f, C-n, C-e, C-a and M-f move;
# C-k kills to the line's end and C-y yanks it back; C-/ undoes; C-x C-s writes it ("Wrote %s", the saves count);
# C-SPC makes moves select and M-w copies; an unbound Ctrl key is undefined; C-x 1 and C-x C-e say their lines.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.keys is 1
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini has Find file
key 37 0
keyup 37 0
key 18 0
keyup 18 0
key 21 0
keyup 21 0
expect grimacs.mini.input is key
expect grimacs.mini.row.1 is keys.md
key 28 0
keyup 28 0
wait 300
expect grimacs.mini is
expect grimacs.buffer is keys.md
expect grimacs.file is keys.md
expect grimacs.modeline has -:---  keys.md
expect grimacs.modeline has (Markdown)
expect grimacs.caret is 0
key 33 1
keyup 33 1
expect grimacs.caret is 1
key 49 1
keyup 49 1
expect grimacs.caret is 18
key 18 1
keyup 18 1
expect grimacs.caret is 30
expect grimacs.modeline has L2
key 30 1
keyup 30 1
expect grimacs.caret is 17
key 33 4
keyup 33 4
expect grimacs.caret is 22
# C-k, then C-y
key 37 1
keyup 37 1
expect keyboard.clipboard has epsilon
expect grimacs.text is alpha beta gamma\ndelta\nzeta\n
expect grimacs.dirty is 1
expect grimacs.modeline has -:**-
key 21 1
keyup 21 1
expect grimacs.text is alpha beta gamma\ndelta epsilon\nzeta\n
# C-/ takes the yank back
key 53 1
keyup 53 1
expect grimacs.text is alpha beta gamma\ndelta\nzeta\n
# typing, then C-x C-s
key 30 2
keyup 30 2
expect grimacs.text is alpha beta gamma\ndeltaA\nzeta\n
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.echo is Wrote keys.md
expect grimacs.saves is 1
expect grimacs.dirty is 0
expect grimacs.disk is alpha beta gamma\ndeltaA\nzeta\n
expect grimacs.modeline has -:---
# the mark: C-SPC, then C-e selects; M-w copies and lets the mark go
key 30 1
keyup 30 1
key 57 1
keyup 57 1
expect grimacs.echo is Mark set
expect grimacs.mark is 1
key 18 1
keyup 18 1
expect grimacs.selection is deltaA
key 17 4
keyup 17 4
expect keyboard.clipboard is deltaA
expect grimacs.mark is 0
expect grimacs.selection is
# an unbound key, the window keys, eval
key 16 1
keyup 16 1
expect grimacs.echo is C-q is undefined
key 45 1
keyup 45 1
key 2 0
keyup 2 0
expect grimacs.echo is One window: this is paper.
key 45 1
keyup 45 1
key 18 1
keyup 18 1
expect grimacs.echo is Grimacs has no Lisp. Try the pen.
# C-g with nothing pending: Quit; so is Esc (#524: it no longer leaves); C-x C-c, nothing unsaved, leaves at once
key 34 1
keyup 34 1
expect grimacs.echo is Quit
key 1 0
keyup 1 0
wait 300
expect screen is grimacs
expect grimacs.echo is Quit
expect grimacs.dirty is 0
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 300
expect screen is library
