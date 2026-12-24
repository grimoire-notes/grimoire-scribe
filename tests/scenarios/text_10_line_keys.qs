# settings: status_mode=1
# settings: files_card=1
# storage: 1
# copy: tests/fixtures/textnotes/md grimoire/notes
# Text notes (issue #405): the keys that make lines what the bar's buttons make them on a notebook's page. Ctrl (or Cmd)
# with 1, 2 and 3 a heading, with 0 plain lines, with L a list and with Shift and L tasks, each again plain; every line
# the selection touches, one undo step, code left as it is.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Markdown.md
wait 300
expect screen is text
expect textnote.line.1.style is plain
tap text line.1.end
wait 100
key 3 1
keyup 3 1
expect textnote.line.1.style is h2
expect textnote.undo is 1
key 38 1
keyup 38 1
expect textnote.line.1.style is item
key 38 3
keyup 38 3
expect textnote.line.1.text has - [ ] Use
key 38 3
keyup 38 3
expect textnote.line.1.style is plain
key 2 8
keyup 2 8
expect textnote.line.1.style is h1
key 11 1
keyup 11 1
expect textnote.line.1.style is plain
expect textnote.undo is 6
# inside the fence nothing changes
tap text line.4.end
wait 100
key 38 1
keyup 38 1
expect textnote.line.4.style is code
expect textnote.undo is 6
quit
