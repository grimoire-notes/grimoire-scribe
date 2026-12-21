# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1
# copy: tests/fixtures/grimacs/home .
# copy: tests/fixtures/grimacs/notes grimoire/notes
# Grimacs on a computer (#544): a note reached by its path is a note (written two seconds after typing stops, no
# backup); a file: link in a note follows a path outside Notes (from home); a shell: link never runs.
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
key 49 0
keyup 49 0
key 37 0
keyup 37 0
key 31 0
keyup 31 0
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
expect grimacs.loc is note:links.org
expect grimacs.echo is (New file)
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 33 0
keyup 33 0
key 23 0
keyup 23 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
key 39 2
keyup 39 2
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
key 27 0
keyup 27 0
key 27 0
keyup 27 0
wait 2600
expect grimacs.disk has \n#+title: links\n#+date:
expect grimacs.disk has \n\n[[file:~/Documents/plan.txt]]
expect grimacs.backup is -
key 30 1
keyup 30 1
key 46 1
keyup 46 1
key 24 1
keyup 24 1
wait 300
expect grimacs.buffer is plan.txt
expect grimacs.loc is file:~/Documents/plan.txt
expect grimacs.line.0 is A plan.
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 14 4
keyup 14 4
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
key 49 0
keyup 49 0
key 37 0
keyup 37 0
key 31 0
keyup 31 0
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
expect grimacs.buffer is links.org
key 18 1
keyup 18 1
key 28 0
keyup 28 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 31 0
keyup 31 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 38 0
keyup 38 0
key 38 0
keyup 38 0
key 39 2
keyup 39 2
key 38 0
keyup 38 0
key 31 0
keyup 31 0
key 27 0
keyup 27 0
key 27 0
keyup 27 0
key 30 1
keyup 30 1
key 46 1
keyup 46 1
key 24 1
keyup 24 1
wait 300
expect grimacs.buffer is links.org
expect grimacs.echo is Grimacs never runs shell: or elisp: links.
