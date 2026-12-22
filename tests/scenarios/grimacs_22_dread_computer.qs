# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1
# copy: tests/fixtures/grimacs/home .
# copy: tests/fixtures/grimacs/notes grimoire/notes
# Grimacs on a computer (#544): dread lists the computer's folders. C-x d asks with the path prompt at home; a folder
# is listed with `..`, dot names too; ^ climbs, point on the folder left; RET visits a file; dread writes nothing
# outside the data folder; inside it, dread is as on a reader.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 32 0
keyup 32 0
wait 200
expect grimacs.mini has Dread (directory):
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
key 28 0
keyup 28 0
wait 300
expect grimacs.mode is dread
expect grimacs.buffer is Documents/
expect grimacs.dread.dir is ~/Documents
expect grimacs.line.0 is   ~/Documents:
expect grimacs.dread.entries is .., plan.txt, planner.org
expect grimacs.dread.sel is plan.txt
key 7 2
keyup 7 2
wait 300
expect grimacs.dread.sel is Documents
expect grimacs.dread.entries has .dotfile
expect grimacs.dread.entries has notes.txt
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.dir is ~/Documents
key 49 0
keyup 49 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is planner.org
expect grimacs.loc is file:~/Documents/planner.org
key 45 1
keyup 45 1
key 32 0
keyup 32 0
wait 200
expect grimacs.mini.input is ~/Documents/
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.dir is ~/Documents
key 13 2
keyup 13 2
wait 200
expect grimacs.echo is dread writes inside Notes only.
expect grimacs.mini is 
key 45 1
keyup 45 1
key 32 0
keyup 32 0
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
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.dir is /notes
expect grimacs.line.0 is   /notes:
expect grimacs.dread.sel is b1.md
