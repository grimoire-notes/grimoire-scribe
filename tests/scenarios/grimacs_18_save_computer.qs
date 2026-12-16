# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1
# copy: tests/fixtures/grimacs/home .
# generate: tests/grimacs_link_fixture.py
# Grimacs on a computer (#544): a file outside Notes is written only when a save is asked for. Typing and a pause
# write nothing; C-x C-s writes it ("Wrote" and its path) and keeps its text from before as plan.txt~, once a run; a
# clean buffer's C-x C-s says there is nothing to save; C-x s asks about it; Back leaves it modified with its edits in
# its auto-save copy, and coming back says so; C-x C-c asks, n then no stays. With evil mode, :q leaves the edits in
# the auto-save copy and :wq writes the file before leaving. C-x k asks before it kills a file with edits; the prompt
# of a file visited through a linked folder starts at the link.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 32 2
keyup 32 2
key 24 0
keyup 24 0
key 46 0
keyup 46 0
key 22 0
keyup 22 0
key 50 0
keyup 50 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 20 0
keyup 20 0
key 31 0
keyup 31 0
key 53 0
keyup 53 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
expect grimacs.loc is file:~/Documents/plan.txt
key 45 0
keyup 45 0
wait 2600
expect grimacs.dirty is 1
expect grimacs.disk is A plan.\n
expect grimacs.autosave is 0
expect grimacs.modeline has **-
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.echo is Wrote ~/Documents/plan.txt
expect grimacs.disk is xA plan.\n
expect grimacs.backup is A plan.\n
expect grimacs.dirty is 0
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.echo is (No changes need to be saved)
key 21 0
keyup 21 0
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.disk is xyA plan.\n
expect grimacs.backup is A plan.\n
key 44 0
keyup 44 0
key 45 1
keyup 45 1
key 31 0
keyup 31 0
wait 200
expect grimacs.mini is Save file ~/Documents/plan.txt? (y or n)
key 21 0
keyup 21 0
wait 200
expect grimacs.echo is Saved 1 buffer
expect grimacs.disk is xyzA plan.\n
key 17 0
keyup 17 0
tap grimacs back
wait 300
expect screen is library
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
expect grimacs.dirty is 1
expect grimacs.autosave is 1
expect grimacs.disk is xyzA plan.\n
# C-x C-c: asked about the file; n, then no to the yes-or-no: Grimacs stays, the edits kept
key 45 1
keyup 45 1
key 46 1
keyup 46 1
wait 200
expect grimacs.mini is Save file ~/Documents/plan.txt? (y or n)
key 49 0
keyup 49 0
wait 200
expect grimacs.mini has Modified buffers exist; exit anyway? (yes or no)
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 28 0
keyup 28 0
wait 300
expect screen is grimacs
expect grimacs.dirty is 1
# then y: written, and Grimacs left
key 45 1
keyup 45 1
key 46 1
keyup 46 1
wait 200
key 21 0
keyup 21 0
wait 300
expect screen is library
# evil's :q leaves a computer file's edits in its auto-save copy, the file as it was; :wq writes it, then leaves
action grimacs
wait 300
expect screen is grimacs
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
expect grimacs.evil is normal
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
expect grimacs.disk is xyzwA plan.\n
key 23 0
keyup 23 0
key 22 0
keyup 22 0
key 1 0
keyup 1 0
wait 100
key 39 2
keyup 39 2
key 16 0
keyup 16 0
key 28 0
keyup 28 0
wait 300
expect screen is library
action grimacs
wait 300
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.dirty is 1
expect grimacs.autosave is 1
expect grimacs.disk is xyzwA plan.\n
key 39 2
keyup 39 2
key 17 0
keyup 17 0
key 16 0
keyup 16 0
key 28 0
keyup 28 0
wait 300
expect screen is library
expect grimacs.disk is xyzwuA plan.\n
expect grimacs.dirty is 0
# C-x k on a computer file with edits asks first (Emacs's question): no keeps the buffer; yes kills it, its edits
# left in the auto-save copy, which visiting the file again mentions
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 48 0
keyup 48 0
wait 200
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
key 23 0
keyup 23 0
key 47 0
keyup 47 0
key 1 0
keyup 1 0
wait 100
expect grimacs.dirty is 1
key 45 1
keyup 45 1
key 37 0
keyup 37 0
wait 200
key 28 0
keyup 28 0
wait 200
expect grimacs.mini has Buffer plan.txt modified; kill anyway? (yes or no)
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
expect grimacs.dirty is 1
key 45 1
keyup 45 1
key 37 0
keyup 37 0
wait 200
key 28 0
keyup 28 0
wait 200
key 21 0
keyup 21 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer.list not plan.txt
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini.input is ~/
key 32 2
keyup 32 2
key 24 0
keyup 24 0
key 46 0
keyup 46 0
key 22 0
keyup 22 0
key 50 0
keyup 50 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 20 0
keyup 20 0
key 31 0
keyup 31 0
key 53 0
keyup 53 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
expect grimacs.dirty is 0
expect grimacs.autosave is 1
expect grimacs.echo has has auto save data
expect grimacs.disk is xyzwuA plan.\n
# a file visited through a linked folder (Docs, a link to Documents): the prompt starts at the folder as typed,
# as Emacs's default-directory
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini.input is ~/Documents/
key 41 2
keyup 41 2
key 53 0
keyup 53 0
key 32 2
keyup 32 2
key 24 0
keyup 24 0
key 46 0
keyup 46 0
key 31 0
keyup 31 0
key 53 0
keyup 53 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 49 0
keyup 49 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
key 52 0
keyup 52 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 34 0
keyup 34 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is planner.org
expect grimacs.loc is file:~/Docs/planner.org
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini.input is ~/Docs/
key 34 1
keyup 34 1
wait 200
