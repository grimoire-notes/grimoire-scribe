# settings: status_mode=1
# settings: grimacs_keyboard=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): which-key. A prefix typed and a pause of 1 s shows its sheet (C-c-: its keys sorted, plain keys
# first, a prefix a +group); the next key acts and hides it; C-g hides it. The chips show it at once: C-c, then n
# (+roam), then f runs org-roam-node-find. C-h k says what a key runs. (That the sheet waits for the pause is the module
# test's, with its own clock: here a loaded machine's 300 ms can be over a second.)
wait 300
action grimacs
wait 300
expect screen is grimacs
key 46 1
keyup 46 1
expect grimacs.prefix is C-c
wait 1200
expect grimacs.whichkey is C-c
expect grimacs.whichkey.row.1 is ! → org-time-stamp-inactive
expect grimacs.whichkey.row.2 is # → org-update-statistics-cook…
expect grimacs.whichkey.row.3 is $ → org-archive-subtree
expect grimacs.whichkey.row.4 is & → org-mark-ring-goto
expect grimacs.whichkey.row.5 is - → org-ctrl-c-minus
expect grimacs.whichkey.row.6 is . → org-time-stamp
expect grimacs.whichkey.row.7 is a → org-agenda
expect grimacs.whichkey.row.8 is d → dashboard-open
expect grimacs.whichkey.row.9 is I → find-user-init-file
expect grimacs.whichkey.row.10 is n → +roam
key 34 1
keyup 34 1
wait 200
expect grimacs.whichkey is
expect grimacs.prefix is
# the next key acts and hides it
key 46 1
keyup 46 1
wait 1200
expect grimacs.whichkey is C-c
key 49 0
keyup 49 0
wait 200
expect grimacs.whichkey is C-c n
expect grimacs.whichkey.row.1 is c → grimacs-chord-chart
expect grimacs.whichkey.row.2 is d → +dailies
expect grimacs.whichkey.row.3 is f → org-roam-node-find
key 34 1
keyup 34 1
wait 200
# the chips: C-c at once, n, then f
tap grimacs chip.C-c
wait 200
expect grimacs.whichkey is C-c
tap grimacs wk.10
wait 200
expect grimacs.whichkey is C-c n
tap grimacs wk.3
wait 300
expect grimacs.whichkey is
expect grimacs.mini has Node:
expect grimacs.mini.touch is 1
tap grimacs chip.C-g
wait 200
expect grimacs.mini is
# C-x: its sheet from the chip
tap grimacs chip.C-x
wait 200
expect grimacs.whichkey is C-x
expect grimacs.whichkey.row.7 is b → switch-to-buffer
expect grimacs.whichkey.row.15 is r → +registers
tap grimacs chip.C-g
wait 200
expect grimacs.whichkey is
# C-h k, then C-x C-f: the echo area says what it runs (no *Help* buffer: DESIGN 8's first cut)
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.buffer is *dashboard*
expect grimacs.echo is C-x C-f runs the command find-file
