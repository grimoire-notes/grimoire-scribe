# settings: status_mode=1
# env: GRIMOIRE_SIM_CLOCK=script
# settings: ink_edges=solid
# settings: gray_ink=smooth
# settings: panel_tools=marker
# settings: current_tool=7
# settings: draw_tool=7
# The marker's felt tip (2.4, the owner's ruling of 2026-12-08; brush.rs TIP_MARKER_INK, MARKER_*), with Gray ink
# at Smooth: its quick sizes run 0.5 to 3.5 mm, 1.2 mm in the middle and in use (its default). A line is a dark
# core in a soft haze: along its middle every pixel dark, and beside the core a band of light gray that
# display.inked counts and display.dark does not. Held still a second it blooms a little, darker and a little
# wider than the line; held three seconds the bloom is no bigger. New strokes take real ink's variant 1, the one
# 2.4.0-beta.1 drew with, which draws as the felt tip since. Through 2.4.0-beta.1 its sizes ran 0.45 to 1.8 mm
# (0.9 the default), its line was a gray of random dots, and a held pen pooled half again as wide for as long as
# it stood. (With Gray ink at Dots its haze is sparse dots on the stroke's own screen, which follows its seed and
# so the pen's time: test_gray_ink and test_real_ink.)
# rust-only
wait 3600
clock 1700000000
tap library add
tap library add.new-notebook
wait 100
tap library paper.1
wait 100
tap 1564 2254
wait 400
expect screen is editor
expect editor.tool is marker
expect settings.marker.size_min_mm is 0.9000
expect settings.marker.size_max_mm is 1.2000
touch down 1768 466
wait 700
touch up 1768 466
wait 200
expect editor.quicksize is marker
expect editor.quicksize.chip.0 is 0.5 mm
expect editor.quicksize.chip.1 is 0.8 mm
expect editor.quicksize.chip.2 is 1.2 mm
expect editor.quicksize.chip.3 is 2 mm
expect editor.quicksize.chip.4 is 3.5 mm
expect editor.quicksize.current is 2
shot 01-marker-sizes
tap panel quicksize.2
wait 200
expect editor.quicksize is 0
pen line 300 700 1300 700 100 0.55 0.55
pen leave
wait 2000
expect editor.stroke_tip is 1
expect display.dark.500.698.600.5 is 3000
expect display.dark.500.680.600.40 is 4200
expect display.inked.500.680.600.40 is 6600
pen line 500 1100 500 1100 200 0.55 0.55
pen leave
wait 2000
expect display.dark.470.1070.60.60 is 188
expect display.inked.470.1070.60.60 is 240
pen line 1100 1100 1100 1100 600 0.55 0.55
pen leave
wait 2000
expect display.dark.1070.1070.60.60 is 188
expect display.inked.1070.1070.60.60 is 240
expect editor.live_matches_render is 1
shot 02-line-and-taps
