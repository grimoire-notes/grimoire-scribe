# settings: status_mode=1
# rust-only
# Grimacs (#544) on a data folder with no notes folder yet (a new one: nothing is copied in): entering Grimacs makes
# it, so C-x C-f foo.org RET opens a new note ("(New file)"), typing and C-x C-s write it ("Wrote %s"). Before it,
# what Notes reach refuses says why: a path out of Notes, a file that is not a note, a hidden name, a path too deep.
wait 300
action grimacs
wait 300
expect screen is grimacs
# a path out of Notes
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
key 53 0
keyup 53 0
key 45 0
keyup 45 0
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
wait 200
expect grimacs.mini is
expect grimacs.echo is Grimacs visits files in Notes only.
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
key 52 0
keyup 52 0
key 52 0
keyup 52 0
key 53 0
keyup 53 0
key 45 0
keyup 45 0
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
wait 200
expect grimacs.mini is
expect grimacs.echo is Grimacs visits files in Notes only.
# not a note
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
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
wait 200
expect grimacs.mini is
expect grimacs.echo is Notes holds .org and .md notes only.
# a hidden name
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
key 52 0
keyup 52 0
key 35 0
keyup 35 0
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 53 0
keyup 53 0
key 45 0
keyup 45 0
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
wait 200
expect grimacs.mini is
expect grimacs.echo is A name in Notes can't start with . or #.
# nine folders deep
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
key 30 0
keyup 30 0
key 53 0
keyup 53 0
key 48 0
keyup 48 0
key 53 0
keyup 53 0
key 46 0
keyup 46 0
key 53 0
keyup 53 0
key 32 0
keyup 32 0
key 53 0
keyup 53 0
key 18 0
keyup 18 0
key 53 0
keyup 53 0
key 33 0
keyup 33 0
key 53 0
keyup 53 0
key 34 0
keyup 34 0
key 53 0
keyup 53 0
key 35 0
keyup 35 0
key 53 0
keyup 53 0
key 23 0
keyup 23 0
key 53 0
keyup 53 0
key 45 0
keyup 45 0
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
wait 200
expect grimacs.mini is
expect grimacs.echo is Notes go at most 8 folders deep.
expect grimacs.buffer is *dashboard*
# a new note, typed into and saved
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini is Find file: ~/
key 33 0
keyup 33 0
key 24 0
keyup 24 0
key 24 0
keyup 24 0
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
wait 200
expect grimacs.mini is
expect grimacs.buffer is foo.org
expect grimacs.file is foo.org
expect grimacs.echo is (New file)
expect grimacs.disk is -
key 35 0
keyup 35 0
key 23 0
keyup 23 0
expect grimacs.dirty is 1
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 200
expect grimacs.echo is Wrote foo.org
expect grimacs.saves is 1
expect grimacs.dirty is 0
expect grimacs.disk has \n#+title: foo\n#+date:
expect grimacs.disk has \n\nhi
