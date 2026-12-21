# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492) evil mode with a paired keyboard: M-x evil-mode turns it on (normal state, <N> on the mode line, the
# state chip after C-g, no leader chip: #607); C-x C-f still visits a note; w and a count, $, 0, k; d w and u; c i w with typing
# and Esc, then w and . (one undo step); v e d; y y p; / and a search; :w, :2, gg and G; M-x evil-mode again off.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.evil is off
expect grimacs.chips is C-x C-c M-x C-g
key 45 4
keyup 45 4
wait 200
key 18 0
keyup 18 0
key 47 0
keyup 47 0
key 23 0
keyup 23 0
key 38 0
keyup 38 0
key 12 0
keyup 12 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is Evil mode enabled
expect grimacs.evil is normal
expect grimacs.chips is C-x C-c M-x C-g <N>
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
expect grimacs.modeline has <N> keys.md
expect grimacs.caret is 0
key 17 0
keyup 17 0
expect grimacs.caret is 6
key 3 0
keyup 3 0
expect grimacs.evil.keys is 2
key 17 0
keyup 17 0
expect grimacs.caret is 17
expect grimacs.evil.keys is
key 5 2
keyup 5 2
expect grimacs.caret is 29
key 11 0
keyup 11 0
expect grimacs.caret is 17
key 37 0
keyup 37 0
expect grimacs.caret is 0
# d w, then u
key 32 0
keyup 32 0
key 17 0
keyup 17 0
expect grimacs.text is beta gamma\ndelta epsilon\nzeta\n
expect grimacs.evil.reg has alpha
expect keyboard.clipboard has alpha
expect grimacs.dirty is 1
key 22 0
keyup 22 0
expect grimacs.text is alpha beta gamma\ndelta epsilon\nzeta\n
# c i w, typing, Esc; then w and . change the next word the same way; u takes the change back in one step
key 46 0
keyup 46 0
key 23 0
keyup 23 0
key 17 0
keyup 17 0
expect grimacs.evil is insert
expect grimacs.modeline has <I> keys.md
expect grimacs.chips is C-x C-c M-x C-g <I>
key 24 0
keyup 24 0
key 50 0
keyup 50 0
key 18 0
keyup 18 0
key 34 0
keyup 34 0
key 30 0
keyup 30 0
key 1 0
keyup 1 0
expect grimacs.evil is normal
expect grimacs.text is omega beta gamma\ndelta epsilon\nzeta\n
expect grimacs.caret is 4
key 17 0
keyup 17 0
key 52 0
keyup 52 0
expect grimacs.text is omega omega gamma\ndelta epsilon\nzeta\n
expect grimacs.caret is 10
key 22 0
keyup 22 0
expect grimacs.text is omega beta gamma\ndelta epsilon\nzeta\n
expect grimacs.caret is 6
# visual: v e selects the word, d deletes it
key 47 0
keyup 47 0
key 18 0
keyup 18 0
expect grimacs.evil is visual
expect grimacs.selection is beta
expect grimacs.modeline has <V> keys.md
key 32 0
keyup 32 0
expect grimacs.evil is normal
expect grimacs.text is omega  gamma\ndelta epsilon\nzeta\n
# y y p: the line below
key 21 0
keyup 21 0
key 21 0
keyup 21 0
key 25 0
keyup 25 0
expect grimacs.text is omega  gamma\nomega  gamma\ndelta epsilon\nzeta\n
expect grimacs.caret is 13
# / searches (the minibuffer), the cursor on the match
key 53 0
keyup 53 0
wait 200
expect grimacs.mini is /
key 44 0
keyup 44 0
key 18 0
keyup 18 0
key 20 0
keyup 20 0
key 30 0
keyup 30 0
key 28 0
keyup 28 0
wait 200
expect grimacs.mini is
expect grimacs.caret is 40
# :w writes; :2 goes to the second line; gg and G
key 39 2
keyup 39 2
wait 200
expect grimacs.mini is :
key 17 0
keyup 17 0
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is Wrote keys.md
expect grimacs.dirty is 0
expect grimacs.disk is omega  gamma\nomega  gamma\ndelta epsilon\nzeta\n
key 39 2
keyup 39 2
key 3 0
keyup 3 0
key 28 0
keyup 28 0
wait 200
expect grimacs.caret is 13
key 34 0
keyup 34 0
key 34 0
keyup 34 0
expect grimacs.caret is 0
key 34 2
keyup 34 2
expect grimacs.caret is 40
# off again: the keys type
key 45 4
keyup 45 4
wait 200
key 18 0
keyup 18 0
key 47 0
keyup 47 0
key 23 0
keyup 23 0
key 38 0
keyup 38 0
key 12 0
keyup 12 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is Evil mode disabled
expect grimacs.evil is off
expect grimacs.chips is C-x C-c M-x C-g
expect grimacs.modeline has -:---  keys.md
key 45 0
keyup 45 0
expect grimacs.text is omega  gamma\nomega  gamma\ndelta epsilon\nxzeta\n
