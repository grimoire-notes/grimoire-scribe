# settings: status_mode=1
# rust-only
# The store is full (the simulator's "storage full") and a page with new ink is left for Pen feel, which comes in front
# as ever. From there the quick settings lead to the Library, where the notebook would be closed by Exit or by opening
# another one: each brings the page up again with its ink, and says why. Once there is room, it is saved.
wait 200
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 300
expect screen is editor
pen line 300 900 1300 950 40 0.6 0.6
pentap panel library
wait 400
expect screen is library
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 300
expect screen is editor
expect editor.strokes is 0
pen line 300 900 1300 950 40 0.6 0.6
wait 2600
expect editor.unsaved is 0
storage full
pen line 300 1200 1300 1250 40 0.6 0.6
pentap panel pen-feel
wait 400
pen leave
expect screen is penset
expect toast has Couldn't save page
# the pull from the top, and its Settings button: the Library, with the page still open behind it
touch down 930 40
touch move 930 140
wait 150
touch up 930 140
wait 150
expect quick is 1
tap panel quick.settings
wait 400
expect screen is library
expect library.sheet is settings
# Exit
tap library settings.exit
wait 400
expect running is 1
expect screen is editor
expect editor.strokes is 2
expect editor.unsaved is 1
expect toast is Couldn't save page. Is the storage full?
shot 01-in-front-again
# another notebook: the one made first
pentap panel pen-feel
wait 400
pen leave
touch down 930 40
touch move 930 140
wait 150
touch up 930 140
wait 150
tap panel quick.settings
wait 400
tap library done
wait 300
expect screen is library
expect library.sheet is none
tap library card.1
wait 500
expect screen is editor
expect editor.strokes is 2
expect editor.unsaved is 1
expect toast is Couldn't save page. Is the storage full?
# room again: saved, and the other notebook opens
storage ok
wait 2600
expect editor.unsaved is 0
pentap panel library
wait 400
expect screen is library
tap library card.1
wait 500
expect editor.strokes is 1
pentap panel library
wait 400
tap library card.2
wait 500
expect editor.strokes is 2
