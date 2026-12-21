# settings: status_mode=1
# rust-only
# generate: tests/roam_page_fixture.py
# Grimacs end to end (#492): capture-note on a named page asks for a title (the page's name offered) and makes a new
# node whose body links back to the page; C-c C-c saves it, Back returns to the page, and the page's Links bar lists
# the new node under Linked from, a tap on which opens it in Grimacs again.
wait 300
tap library card.1
wait 300
expect screen is editor
tap panel next
wait 300
expect editor.page is 2
action capture-note
wait 300
expect screen is grimacs
expect grimacs.from is page
expect grimacs.mini has Capture note
key 57 0
keyup 57 0
key 38 0
keyup 38 0
key 24 0
keyup 24 0
key 34 0
keyup 34 0
expect grimacs.mini.input is Tides log
key 28 0
keyup 28 0
wait 300
expect grimacs.capture is 1
expect grimacs.file has -tides_log.org
expect grimacs.text has #+title: Tides log
expect grimacs.text has \nFrom [[grimoire:n:A:p2][Field notes / Tides]]\n
key 38 2
keyup 38 2
key 24 0
keyup 24 0
key 17 0
keyup 17 0
key 57 0
keyup 57 0
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
key 57 0
keyup 57 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 57 0
keyup 57 0
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 24 0
keyup 24 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 46 1
keyup 46 1
key 46 1
keyup 46 1
wait 300
expect grimacs.capture is 0
expect grimacs.dirty is 0
expect grimacs.disk has \nFrom [[grimoire:n:A:p2][Field notes / Tides]]\n\nLow water at noon.
tap grimacs back
wait 400
expect screen is editor
expect editor.page is 2
action links
wait 300
expect editor.bar is open
expect editor.bar.from.1 has id:
shot 01-linked-from-a-note
expect editor.bar.entries is 0
tap panel bar.chip.1
wait 400
expect screen is grimacs
expect grimacs.file has -tides_log.org
