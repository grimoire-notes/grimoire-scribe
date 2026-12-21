# settings: status_mode=1
# settings: grimacs_keyboard=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): the start screen. Its five items (no agenda: DESIGN 8's fourth cut; the fourth opens the init file,
# C-c I, #548; the fifth the guide, C-h t, #592), the selection moved by the arrows, j and k, C-n and C-p, and Tab (round past either end); RET on
# "Recently opened files" opens recentf's minibuffer, C-g quits it; a tap on an item does it; g draws it again; q shows
# the last buffer (none: it stays); C-c d comes back to it; the feather says the version; plain keys type nothing on it.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.buffer is *dashboard*
expect grimacs.modeline has *dashboard*
expect grimacs.modeline has (Dashboard)
expect grimacs.dash.row.1 is Open project
expect grimacs.dash.row.2 is Jump to bookmark
expect grimacs.dash.row.3 is Recently opened files
expect grimacs.dash.row.4 is Open private configuration
expect grimacs.dash.row.5 is Guide and quickstart
expect grimacs.dash.row.6 is
expect grimacs.dash.sel is 0
key 108 0
keyup 108 0
expect grimacs.dash.sel is 1
key 36 0
keyup 36 0
expect grimacs.dash.sel is 2
key 37 0
keyup 37 0
expect grimacs.dash.sel is 1
key 49 1
keyup 49 1
expect grimacs.dash.sel is 2
key 25 1
keyup 25 1
expect grimacs.dash.sel is 1
key 103 0
keyup 103 0
expect grimacs.dash.sel is 5
key 15 0
keyup 15 0
expect grimacs.dash.sel is 1
key 15 0
keyup 15 0
key 15 0
keyup 15 0
expect grimacs.dash.sel is 3
wait 1000
# RET on Recently opened files: recentf's minibuffer (nothing visited yet), C-g quits it
key 28 0
keyup 28 0
wait 200
expect grimacs.mini has Open recent
expect grimacs.mini.count is 0/0
expect grimacs.mini.touch is 0
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is
expect grimacs.echo is Quit
# typing does nothing here
key 30 0
keyup 30 0
expect grimacs.buffer is *dashboard*
# a tap on Open project: the notebooks' minibuffer
tap grimacs dash.1
wait 200
expect grimacs.mini has Switch to project
expect grimacs.mini.touch is 1
tap grimacs chip.C-g
wait 200
expect grimacs.mini is
# Jump to bookmark with none
tap grimacs dash.2
wait 200
expect grimacs.echo is No bookmarks yet.
# C-h e: *Messages*; q back to the dashboard, which q leaves for the last buffer shown
key 35 1
keyup 35 1
key 18 0
keyup 18 0
wait 200
expect grimacs.buffer is *Messages*
key 16 0
keyup 16 0
wait 200
expect grimacs.buffer is *dashboard*
key 34 0
keyup 34 0
wait 200
expect grimacs.buffer is *dashboard*
key 16 0
keyup 16 0
wait 200
expect grimacs.buffer is *Messages*
key 46 1
keyup 46 1
key 32 0
keyup 32 0
wait 200
expect grimacs.buffer is *dashboard*
tap grimacs footer
wait 200
expect grimacs.echo has Grimoire
tap grimacs back
wait 300
expect screen is library
