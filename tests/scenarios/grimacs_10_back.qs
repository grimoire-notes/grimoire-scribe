# settings: status_mode=1
# settings: grimacs_keyboard=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs (#492): Back. From the All apps page Back returns there. From a page, capture-note opens Grimacs asking for
# the new note's title on the on-screen keyboard; the note is made from the page's template (a link back to the
# page), C-c C-c saves it, and Back returns to the page as it was.
wait 300
tap library apps
wait 200
tap library app.grimacs
wait 300
expect screen is grimacs
expect grimacs.from is apps
tap grimacs back
wait 300
expect screen is library
expect library.ui_has.app.grimacs is 1
tap library apps.close
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 300
expect screen is editor
pen line 300 700 1300 720 60 0.3 0.9
wait 300
expect editor.strokes is 1
action capture-note
wait 300
expect screen is grimacs
expect grimacs.from is page
expect grimacs.mini has Capture note
expect grimacs.mini.touch is 1
key 25 2
keyup 25 2
key 30 0
keyup 30 0
key 34 0
keyup 34 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 49 0
keyup 49 0
key 24 0
keyup 24 0
key 20 0
keyup 20 0
key 18 0
keyup 18 0
expect grimacs.mini.input is Page note
key 28 0
keyup 28 0
wait 300
expect grimacs.mini is
expect grimacs.capture is 1
expect grimacs.file has -page_note.org
expect grimacs.text has #+title: Page note
expect grimacs.text has \nFrom [[grimoire:n:
expect grimacs.disk has \nFrom [[grimoire:n:
key 35 2
keyup 35 2
key 23 0
keyup 23 0
key 46 1
keyup 46 1
key 46 1
keyup 46 1
wait 300
expect grimacs.capture is 0
expect grimacs.saves is 1
tap grimacs back
wait 400
expect screen is editor
expect editor.page is 1
expect editor.strokes is 1
expect editor.modal is none
