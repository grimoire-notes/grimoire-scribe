# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs's dread (#524), a directory buffer as Emacs's dired, on C-x d: the prompt offers /notes/, RET lists it
# (folders first, `..` above), its mode line says dread. n and p move, RET opens a note; + makes a folder, R moves a
# note into it, C copies one, d flags one and x moves it to the trash after a yes-or-no; a finger's tap on a folder goes in, ^
# comes back up and up again to the data folder, where Grimoire's own folders and settings are not listed and
# nothing can be made; a path above the data folder is refused; q goes back to the buffer dread was opened from.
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
expect grimacs.mini.input is /notes/
key 28 0
keyup 28 0
wait 300
expect grimacs.mode is dread
expect grimacs.buffer is notes/
expect grimacs.modeline has (dread)
expect grimacs.dread.dir is /notes
expect grimacs.dread.entries is .., b1.md, b2.md, b3.md, b4.md, b5.md, b6.md, b7.md, b8.md, b9.md, change.org, escape.org, formfeed.org, keys.md, other.org, tide.org, waves.org
expect grimacs.dread.sel is b1.md
expect grimacs.line.0 is   /notes:
expect grimacs.line.2 has  b1.md
# n, p, RET opens a note
key 49 0
keyup 49 0
key 49 0
keyup 49 0
key 25 0
keyup 25 0
expect grimacs.dread.sel is b2.md
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is b2.md
expect grimacs.mode is Markdown
# + makes a folder, new
key 45 1
keyup 45 1
key 32 0
keyup 32 0
wait 200
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.sel is b2.md
key 13 2
keyup 13 2
wait 200
expect grimacs.mini has Create directory:
key 49 0
keyup 49 0
key 18 0
keyup 18 0
key 17 0
keyup 17 0
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.entries has .., new, b1.md, b2.md
expect grimacs.dread.sel is new
# R moves b1.md into new
key 49 0
keyup 49 0
expect grimacs.dread.sel is b1.md
key 19 2
keyup 19 2
wait 200
expect grimacs.mini has Rename b1.md to:
expect grimacs.mini.input is b1.md
key 30 1
keyup 30 1
key 37 1
keyup 37 1
key 49 0
keyup 49 0
key 18 0
keyup 18 0
key 17 0
keyup 17 0
key 53 0
keyup 53 0
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.entries has .., new, b2.md, b3.md
# C copies keys.md to copy.md
key 52 6
keyup 52 6
expect grimacs.dread.sel is waves.org
key 25 0
keyup 25 0
key 25 0
keyup 25 0
key 25 0
keyup 25 0
expect grimacs.dread.sel is keys.md
key 46 2
keyup 46 2
wait 200
expect grimacs.mini has Copy keys.md to:
key 30 1
keyup 30 1
key 37 1
keyup 37 1
key 46 0
keyup 46 0
key 24 0
keyup 24 0
key 25 0
keyup 25 0
key 21 0
keyup 21 0
key 52 0
keyup 52 0
key 50 0
keyup 50 0
key 32 0
keyup 32 0
key 28 0
keyup 28 0
wait 300
expect grimacs.dread.entries has change.org, copy.md, escape.org
expect grimacs.dread.sel is keys.md
# d flags copy.md, x moves it to the trash after yes
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
expect grimacs.dread.sel is copy.md
key 32 0
keyup 32 0
expect grimacs.dread.entries has , Dcopy.md,
expect grimacs.dread.sel is escape.org
key 45 0
keyup 45 0
wait 200
expect grimacs.mini has Move copy.md to the trash? (yes or no)
key 21 0
keyup 21 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 300
expect grimacs.echo has Moved to
expect grimacs.dread.entries is .., new, b2.md, b3.md, b4.md, b5.md, b6.md, b7.md, b8.md, b9.md, change.org, escape.org, formfeed.org, keys.md, other.org, tide.org, waves.org
# a finger's tap on new/ goes in; ^ comes back up, and up again to the data folder
key 51 6
keyup 51 6
key 49 0
keyup 49 0
expect grimacs.dread.sel is new
tap grimacs line.2
wait 300
expect grimacs.dread.dir is /notes/new
expect grimacs.dread.entries is .., b1.md
key 7 2
keyup 7 2
wait 300
expect grimacs.dread.dir is /notes
expect grimacs.dread.sel is new
key 7 2
keyup 7 2
wait 300
expect grimacs.dread.dir is /
expect grimacs.dread.sel is notes
expect grimacs.dread.entries has notes
expect grimacs.buffer is /
key 13 2
keyup 13 2
wait 200
key 47 0
keyup 47 0
key 28 0
keyup 28 0
wait 300
expect grimacs.echo is dread writes inside Notes only.
expect grimacs.dread.entries has notes
# a path above the data folder is refused
key 45 1
keyup 45 1
key 32 0
keyup 32 0
wait 200
key 30 1
keyup 30 1
key 37 1
keyup 37 1
key 53 0
keyup 53 0
key 52 0
keyup 52 0
key 52 0
keyup 52 0
key 28 0
keyup 28 0
wait 300
expect grimacs.echo is dread stays inside Grimoire's data folder.
# q: back to b2.md
key 16 0
keyup 16 0
wait 300
expect grimacs.buffer is b2.md
