# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1
# copy: tests/fixtures/grimacs/home .
# Grimacs on a computer (#544): a new file in folders that are not there. C-x C-f opens it as a new file and says how
# its folders are made (Emacs's words); C-x C-s asks before making them, and n says "Canceled"; M-x make-directory
# RET RET makes them; the next C-x C-s writes the file without asking. make-directory on a folder that is there says
# so.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 49 0
keyup 49 0
key 18 0
keyup 18 0
key 17 0
keyup 17 0
key 53 0
keyup 53 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 18 0
keyup 18 0
key 25 0
keyup 25 0
key 53 0
keyup 53 0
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
expect grimacs.buffer is n.txt
expect grimacs.echo is Use M-x make-directory RET RET to create the directory and its parents
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.mini is Directory ~/new/deep/ does not exist; create? (y or n)
key 49 0
keyup 49 0
wait 200
expect grimacs.echo is Canceled
expect grimacs.dirty is 1
expect grimacs.disk is -
key 45 4
keyup 45 4
wait 200
key 50 0
keyup 50 0
key 30 0
keyup 30 0
key 37 0
keyup 37 0
key 18 0
keyup 18 0
key 12 0
keyup 12 0
key 32 0
keyup 32 0
key 23 0
keyup 23 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 46 0
keyup 46 0
key 20 0
keyup 20 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 21 0
keyup 21 0
key 28 0
keyup 28 0
wait 200
expect grimacs.mini is Make directory: 
expect grimacs.mini.input is ~/new/deep/
key 28 0
keyup 28 0
wait 200
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.echo is Wrote ~/new/deep/n.txt
expect grimacs.disk is note
expect grimacs.backup is -
key 45 4
keyup 45 4
wait 200
key 50 0
keyup 50 0
key 30 0
keyup 30 0
key 37 0
keyup 37 0
key 18 0
keyup 18 0
key 12 0
keyup 12 0
key 32 0
keyup 32 0
key 23 0
keyup 23 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 46 0
keyup 46 0
key 20 0
keyup 20 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 21 0
keyup 21 0
key 28 0
keyup 28 0
wait 200
key 28 0
keyup 28 0
wait 200
expect grimacs.echo is ~/new/deep/ exists.
