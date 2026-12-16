# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1
# copy: tests/fixtures/grimacs/home .
# copy: tests/fixtures/grimacs/notes grimoire/notes
# Grimacs on a computer (#544): C-x C-f is "Find file: " at the home folder, its entries the rows, with Vertico's
# keys. Typing narrows by prefix; TAB on a folder goes into it, the prompt line selected; C-n and RET visit a file
# row (Org mode by its name); a name that is no row opens a new file; M-DEL climbs a folder; "~/" typed after a
# folder starts again at home, and a path into Notes is a note; RET on a folder row lists it in dread.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini has Find file:
expect grimacs.mini.input is ~/
key 32 2
keyup 32 2
key 24 0
keyup 24 0
key 46 0
keyup 46 0
wait 100
expect grimacs.mini.row.1 is Documents/
expect grimacs.mini.count is 1/1
key 15 0
keyup 15 0
wait 100
expect grimacs.mini.input is ~/Documents/
expect grimacs.mini.count is */2
expect grimacs.mini.row.1 is plan.txt
expect grimacs.mini.row.2 is planner.org
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
wait 100
expect grimacs.mini.count is 1/2
key 49 1
keyup 49 1
expect grimacs.mini.count is 2/2
key 28 0
keyup 28 0
wait 300
expect grimacs.mini is 
expect grimacs.buffer is planner.org
expect grimacs.mode is Org
expect grimacs.loc is file:~/Documents/planner.org
expect grimacs.line.0 has Planner
# a name that is no row: a new file, written at its first save
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini.input is ~/Documents/
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 30 0
keyup 30 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
wait 100
expect grimacs.mini.count is */0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is idea.txt
expect grimacs.mode is Text
expect grimacs.echo is (New file)
expect grimacs.loc is file:~/Documents/idea.txt
# M-DEL climbs a folder
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 14 4
keyup 14 4
wait 100
expect grimacs.mini.input is ~/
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
expect grimacs.buffer is notes.txt
expect grimacs.line.0 is Some notes.
# "~/" after a folder starts again at home; a path into Notes is a note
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
key 41 2
keyup 41 2
key 53 0
keyup 53 0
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
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 47 0
keyup 47 0
wait 100
expect grimacs.mini.row.1 is waves.org
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is waves.org
expect grimacs.loc is note:waves.org
# a folder row: dread lists it
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini.input is ~/grimoire/notes/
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
wait 100
expect grimacs.mini.row.1 is Documents/
key 28 0
keyup 28 0
wait 300
expect grimacs.mode is dread
expect grimacs.dread.dir is ~/Documents
expect grimacs.dread.entries is .., plan.txt, planner.org
