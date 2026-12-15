# settings: status_mode=1
# settings: shortcuts_enabled=1
# env: GRIMOIRE_CHECK_FOCUS=1
# env: GRIMOIRE_SIM_SIZE=1860x2480
# rust-only
# The Custom layout sheet's choosers and questions by a keyboard with the ring hidden (issue #526): the preview's own
# arrows wait while one is up, so the arrows bring the ring onto its buttons, as Tab does. Start from... by the
# arrows: Down shows the ring, Enter picks the preset it is on. Discard this layout? after a pen's tap (which hid the
# ring): Down shows it on Keep editing, Enter keeps editing.
wait 300
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 500
expect screen is editor
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
expect editor.modal is layout
pentap panel layout.start
wait 300
expect editor.layout_sub is start
expect focus.shown is 0
key 108 0
keyup 108 0
wait 200
expect focus.shown is 1
expect focus.surface is editor.layout
expect focus.unreachable is none
expect editor.layout_sub is start
shot 01-start
key 108 0
keyup 108 0
wait 200
expect focus.shown is 1
key 28 0
keyup 28 0
wait 300
expect editor.modal is layout
expect focus.shown is 1
# (a preset picked: the chooser is gone, the ring stays up and its arrows are the ring's)
expect editor.layout_sub is
# a question with the ring hidden: a pen's tap hides it
pentap panel layout.split.down
wait 200
pentap panel layout.cancel
wait 600
expect editor.layout_asking is discard
expect focus.shown is 0
key 108 0
keyup 108 0
wait 200
expect focus.shown is 1
expect focus on panel layout.ask.no
shot 02-ask
key 28 0
keyup 28 0
wait 300
expect editor.layout_asking is 0
expect editor.modal is layout
expect focus.shown is 1
expect focus.surface is editor.layout
