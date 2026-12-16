# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1 GRIMOIRE_SIM_ONLINE_ONLY=cloud.txt
# copy: tests/fixtures/grimacs/home .
# copy: tests/fixtures/grimacs/home2 .
# Grimacs on a computer (#544): what opens read only, and what does not open, says why. Grimoire's own files open read
# only; a file in Notes that is no note opens read only; a file whose bytes are not on the computer (online only), a
# file that is not text, and another user's folder (~name) do not open.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 34 0
keyup 34 0
key 19 0
keyup 19 0
key 23 0
keyup 23 0
key 50 0
keyup 50 0
key 24 0
keyup 24 0
key 23 0
keyup 23 0
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 53 0
keyup 53 0
key 31 0
keyup 31 0
key 18 0
keyup 18 0
key 20 0
keyup 20 0
key 20 0
keyup 20 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 34 0
keyup 34 0
key 31 0
keyup 31 0
key 52 0
keyup 52 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 23 0
keyup 23 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is settings.ini
expect grimacs.readonly is grimoire
expect grimacs.echo is Grimoire's own files open read only.
expect grimacs.modeline has %%
key 45 0
keyup 45 0
expect grimacs.dirty is 0
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 53 0
keyup 53 0
key 38 0
keyup 38 0
key 23 0
keyup 23 0
key 31 0
keyup 31 0
key 20 0
keyup 20 0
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
expect grimacs.buffer is list.txt
expect grimacs.readonly is notanote
expect grimacs.echo is Inside Grimoire's folder, Grimacs edits notes only.
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 41 2
keyup 41 2
key 53 0
keyup 53 0
key 46 0
keyup 46 0
key 38 0
keyup 38 0
key 24 0
keyup 24 0
key 22 0
keyup 22 0
key 32 0
keyup 32 0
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
expect grimacs.buffer is list.txt
expect grimacs.echo is ~/cloud.txt is online only: download it first.
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 41 2
keyup 41 2
key 53 0
keyup 53 0
key 48 0
keyup 48 0
key 23 0
keyup 23 0
key 49 0
keyup 49 0
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 21 0
keyup 21 0
key 52 0
keyup 52 0
key 32 0
keyup 32 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is list.txt
expect grimacs.echo is ~/binary.dat is not a text file.
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 14 4
keyup 14 4
key 14 4
keyup 14 4
key 14 4
keyup 14 4
key 41 2
keyup 41 2
key 19 0
keyup 19 0
key 24 0
keyup 24 0
key 24 0
keyup 24 0
key 20 0
keyup 20 0
key 53 0
keyup 53 0
key 45 0
keyup 45 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is list.txt
expect grimacs.echo is ~root: other users' folders are not opened.
