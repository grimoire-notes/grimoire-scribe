# The list [[ brings on a page, from the on-screen keyboard and sideways (issue #405): in the keyboard's place, five rows
# upright and three sideways; a tap picks one and the box is typed in again.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.page is 1
action tool:text
pen leave
wait 1100
tap 250 700
wait 500
expect editor.texttool.typing is 0
tap 221 2045
tap 572 2365
wait 200
tap 390 2206
tap 390 2206
wait 400
expect editor.nodepick is 1
shot 01-list
tap panel nodepick.row.1
wait 400
expect editor.nodepick is 0
expect editor.texttool.typing is 1
expect editor.texttool.text is a[Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
shot 02-back
rotate 1
wait 600
shot 03-sideways
quit
