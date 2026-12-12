# settings: status_mode=1
# rust-only
# generate: tests/roam_page_fixture.py
# Grimacs end to end (#492): a node links to a notebook's page and back. C-c n i in a node lists the notebooks' named
# pages after the nodes; a page picked puts its grimoire: link in at the caret. RET on the link saves the buffer and
# opens the notebook at that page; the editor's Back returns to Grimacs, the same buffer at the same caret.
wait 300
# (the notebook opened once: the library index learns its page names on the editor's quiet ticks)
tap library card.1
wait 2500
expect screen is editor
tap panel library
wait 300
expect screen is library
action grimacs
wait 300
expect screen is grimacs
expect grimacs.from is library
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
expect grimacs.mini.row.1 is Waves
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer has -waves.org
key 52 6
keyup 52 6
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 23 0
keyup 23 0
key 20 2
keyup 20 2
key 23 0
keyup 23 0
key 32 0
keyup 32 0
expect grimacs.mini.row.1 has Field notes / Tides
key 28 0
keyup 28 0
wait 300
expect grimacs.mini is
expect grimacs.text has A note.\n[[grimoire:n:A:p2][Field notes / Tides]]
expect grimacs.dirty is 1
key 48 1
keyup 48 1
expect grimacs.caret is 130
key 28 0
keyup 28 0
wait 400
expect screen is editor
expect editor.page is 2
expect grimacs.dirty is 0
expect grimacs.disk has [[grimoire:n:A:p2][Field notes / Tides]]
shot 01-page-from-a-node
action back
wait 400
expect screen is grimacs
expect grimacs.buffer has -waves.org
expect grimacs.caret is 130
expect grimacs.text has [[grimoire:n:A:p2][Field notes / Tides]]
