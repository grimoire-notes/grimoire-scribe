# settings: status_mode=1
# rust-only
# Grimacs (2.5, #492; #524): its launcher is on the home row, after Files, Package Store and Share, and once on the
# All apps page. The page's opens it, and its Back (the header's) and C-x C-c (nothing unsaved: at once) return to
# the page; Esc with nothing pending quits, as C-g does, and stays. The home row's opens it too, and Back returns to
# the home. The grimacs action opens it from the Library, and from a page, whose Back returns to that page as it
# was; capture-note on a page opens Grimacs asking for the new note's title, and Esc (the question quit) then Back
# returns to the page as it was.
wait 300
expect screen is library
expect library.ui_has.app.grimacs is 1
tap library apps
wait 200
expect library.ui_has.app.grimacs is 1
tap library app.grimacs
wait 300
expect screen is grimacs
expect grimacs.open is 1
expect grimacs.from is apps
tap grimacs back
wait 300
expect screen is library
expect grimacs.open is 0
expect library.ui_has.app.grimacs is 1
expect library.ui_has.apps.close is 1
tap library app.grimacs
wait 300
expect screen is grimacs
key 1 0
keyup 1 0
wait 300
expect screen is grimacs
expect grimacs.echo is Quit
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 300
expect screen is library
expect library.ui_has.apps.close is 1
tap library apps.close
wait 300
expect library.ui_has.apps.close is 0
# the home row's launcher: Back returns to the home, no sheet over it
expect library.ui_has.app.grimacs is 1
tap library app.grimacs
wait 300
expect screen is grimacs
tap grimacs back
wait 300
expect screen is library
expect library.sheet is none
expect library.ui_has.apps.close is 0
# the action, from the Library: C-x C-c returns to the Library, no sheet over it
action grimacs
wait 300
expect screen is grimacs
expect grimacs.from is library
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 300
expect screen is library
expect library.sheet is none
expect library.ui_has.apps.close is 0
# a page: the action opens Grimacs from it and Back returns to it; so does capture-note, its question quit
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 300
expect screen is editor
pen line 300 700 1300 720 60 0.3 0.9
wait 300
expect editor.strokes is 1
action grimacs
wait 300
expect screen is grimacs
expect grimacs.from is page
tap grimacs back
wait 400
expect screen is editor
expect editor.page is 1
expect editor.strokes is 1
action capture-note
wait 300
expect screen is grimacs
expect grimacs.from is page
expect grimacs.mini has Capture note
key 1 0
keyup 1 0
wait 200
expect grimacs.mini is
tap grimacs back
wait 400
expect screen is editor
expect editor.page is 1
expect editor.strokes is 1
expect editor.modal is none
