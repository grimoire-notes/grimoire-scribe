# rust-only
# The toolbar's strip on the desk (issue #430), sideways: an upright page shows whole at 0.75 (landscape_fit, the
# default) with the desk left and right of it (columns 0..542 and 1938..2480), and the toolbar in the desk to the
# right. Where the toolbar leaves the desk (folded, dragged), and where a pinch that zoomed in comes back out to the
# whole page, the desk a grays refresh gives back goes out again right after it as a Clean of its own, so all of the
# desk was last driven by the flashing waveform and shows one shade (display.waves). Live view is off, so the drag's
# steps are fast frames, and the release's grays refresh gives the desk back. The rects read keep clear of the
# toolbar and of the status bar's groups at the top left (50..239), which are not the desk.
clock 1700000000
wait 3600
tap library add
tap library add.new-notebook
wait 100
tap 1564 2254
wait 400
expect screen is editor
rotate 1
wait 1200
expect size is 2480x1860
expect editor.scale is 0.75
expect editor.panel_rect is 1962 126 128 1734
wait 300
expect display.presents not -1
expect display.waves.0.72.542.1788 is gc16 969096
expect display.waves.2090.0.390.1860 is gc16 725400
# 1. Folded: the desk the toolbar stood on, given back below the folded box (and the sliver left of it), flashed.
tap panel collapse
wait 600
expect editor.panel_rect is 1970 126 120 120
expect display.presents is fast 2016 128 74 76, ui 1962 126 128 1734, clean 1962 246 128 1614, clean 1962 145 8 101
expect display.waves.1962.246.128.1614 is gc16 206592
expect display.waves.1938.0.24.1860 is gc16 44640
expect display.stale.1962.246.128.1614 is 0
shot 01-folded
# unfolded: the toolbar covers the desk again, nothing given back
tap panel expand
wait 600
expect editor.panel_rect is 1962 126 128 1734
expect display.presents is ui 1962 126 128 1734
expect editor.layers is ok
# 2. Dragged up to the top and down again: fast frames, then the release's grays refresh and a flash of the desk
# it left, below it and then above it.
touch down 1995 166
wait 100
touch move 1995 100
wait 100
touch move 1995 40
wait 100
touch up 1995 40
wait 600
expect editor.panel_rect is 1962 0 128 1734
expect display.presents is fast 1962 60 128 1800, fast 1962 0 128 1794, ui 1962 0 128 1860, clean 1962 1734 128 126
expect display.waves.1962.1734.128.126 is gc16 16128
touch down 1995 40
wait 100
touch move 1995 166
wait 100
touch up 1995 166
wait 600
expect editor.panel_rect is 1962 126 128 1734
expect display.presents is fast 1962 0 128 1860, ui 1962 0 128 1860, clean 1962 0 128 126
expect display.waves.1962.0.128.126 is gc16 16128
expect display.waves.1938.0.24.1860 is gc16 44640
expect display.waves.2090.0.390.1860 is gc16 725400
expect display.stale.1938.0.542.126 is 0
expect editor.layers is ok
shot 02-dragged
# 3. Zoomed in and back out to the whole page: the pinch's frames draw the desk back by fast frames and its settle
# in grays; each piece of the desk then goes out as a Clean, the page settling without a flash as before.
pinch 1240 930 300 900 6
wait 600
expect editor.zoomed is 1
expect display.presents not -1
pinch 1240 930 900 300 6
wait 800
expect editor.zoomed is 0
expect editor.scale is 0.75
expect display.presents is ui 0 0 2480 1860, clean 0 72 542 1788, clean 0 0 50 72, clean 239 0 303 72, clean 1938 0 542 126, clean 1938 126 24 1734, clean 2090 126 390 1734
expect display.waves.0.72.542.1788 is gc16 969096
expect display.waves.2090.0.390.1860 is gc16 725400
expect display.waves.1938.0.24.1860 is gc16 44640
expect display.stale.0.72.542.1788 is 0
expect editor.layers is ok
shot 03-zoomed-back-out
