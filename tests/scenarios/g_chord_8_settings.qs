# rust-only
# Fingers and pen (issue #535) with Settings opened over the notebook while a chord is on: the toolbar's Widgets,
# then Manage (the package manager, Settings > Packages > Widgets), and the toolbar's Settings. The chord ends as
# Settings opens, the fingers' lift under Settings changes nothing, and back on the page the pen's loop is ink.
# settings: status_mode=1
# settings: mirror_pdf=0
wait 300
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 200
expect screen is editor
pen line 1100 800 1400 800 20 0.6 0.6
pen line 1100 860 1400 860 20 0.6 0.6
pen leave
wait 1100
expect editor.strokes is 2
# Widgets, then Manage
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 500
frame
expect touch.chord is page
expect editor.chord is select page
pen hover 1000 700
pentap panel widgets
wait 300
pentap panel widgets.manage
wait 400
expect editor.chord is
expect editor.chord_end is cancel
finger 1 up 465 1200
frame
finger 2 up 465 1554
frame
expect touch.chord is
expect touch.chord_end is lifted
tap panel packages.close
wait 400
expect screen is editor
expect editor.chord is
pen leave
wait 1100
pen down 1000 700
pen move 1250 680
pen move 1500 700
pen move 1520 830
pen move 1500 950
pen move 1250 970
pen move 1000 950
pen move 980 830
pen up 1000 710
expect editor.strokes is 3
expect editor.sel_tools is
action undo
expect editor.strokes is 2
pen leave
wait 1100
# the toolbar's Settings, the fingers held until it is closed
finger 1 down 465 1200
frame 20
finger 2 down 465 1554
frame 500
frame
expect touch.chord is page
expect editor.chord is select page
pen hover 1000 700
pentap panel settings
wait 300
expect editor.modal is settings
expect editor.chord is
pentap library settings.cat.2
wait 100
pentap library sleep-clock
wait 300
expect editor.settings.sheet is display
pentap library display.done
wait 300
expect editor.modal is none
expect screen is editor
finger 1 up 465 1200
frame
finger 2 up 465 1554
frame
pen leave
wait 1100
pen down 1000 700
pen move 1250 680
pen move 1500 700
pen move 1520 830
pen move 1500 950
pen move 1250 970
pen move 1000 950
pen move 980 830
pen up 1000 710
expect editor.strokes is 3
expect editor.sel_tools is
