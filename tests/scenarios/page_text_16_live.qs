# Live view while text is typed on a page (issue #405): what a browser is sent is what the screen shows, as for ink: with
# the box, its bar and the keyboard up, after typed letters, when the box is left, with a box's frame up, and
# with the box deleted.
# rust-only
# generate: tests/page_text_fixture.py
# settings: status_mode=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
clock 1700000000
wait 3600
tap library add
tap library add.share
wait 300
tap share live
wait 300
expect live.on is 1
tap share done
wait 300
tap library notebook.A
wait 400
expect screen is editor
expect live.frame.stale is 0
pentap panel tool-picker
wait 200
pentap panel picker.text
wait 200
expect editor.texttool.on is 1
pen leave
wait 1100
tap 300 700
wait 400
expect editor.texttool.kb is 1
expect live.frame.stale is 0
expect live.stale.0.90.1860.2300 is 0
tap panel texttool.key.t
tap panel texttool.key.i
tap panel texttool.key.d
tap panel texttool.key.e
wait 50
expect editor.texttool.text is tide
expect live.frame.stale is 0
# a button of the bar, then the pause: its refresh and the lines' are not joined, so the clean leaves nothing of either
tap panel texttool.bar.bold
wait 1200
expect editor.texttool.rest is 1
expect editor.texttool.text is **tide**
expect live.frame.stale is 0
expect live.stale.0.90.1860.2300 is 0
tap panel texttool.bar.done
wait 1200
expect editor.pagetext.text.1 is **tide**
expect live.frame.stale is 0
# (beside Live view's own chip, which only the screen shows)
expect live.chip is 1654 239 42 42
expect live.stale.0.90.1650.2300 is 0
touch down 330 700
wait 900
touch up 330 700
wait 400
expect editor.texttool.frame has 1 
expect live.frame.stale is 0
expect live.stale.0.90.1860.2300 is 0
shot 01-frame
tap panel texttool.frame.delete
wait 1200
expect editor.pagetext.boxes is
expect live.frame.stale is 0
expect live.stale.0.90.1650.2300 is 0
