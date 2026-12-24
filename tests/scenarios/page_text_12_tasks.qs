# Task boxes in typed text (issue #405): a finger's tap checks one with any tool, the pen's with the Text tool, each one
# undo step; with a pen the pen writes there. A page that is read only says so.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
tap library notebook.A
expect editor.page is 1
pagetext new 14 60 :: # Before the storm\n- [ ] ropes\n- [ ] lamps, both\n- [x] sandbags
wait 100
expect editor.pagetext.tasks.1 is --x
pen leave
wait 1100
tap panel text.1.task.0
wait 200
expect editor.pagetext.tasks.1 is x-x
expect editor.undo_kind is text
expect editor.live_matches_render is 1
wait 1100
tap panel text.1.task.2
wait 200
expect editor.pagetext.tasks.1 is x--
expect editor.pagetext.text.1 is # Before the storm\n- [x] ropes\n- [ ] lamps, both\n- [ ] sandbags
action undo
wait 100
expect editor.pagetext.tasks.1 is x-x
action undo
wait 100
expect editor.pagetext.tasks.1 is --x
action redo
wait 100
# the pen with a pen writes there
pentap panel text.1.task.1
wait 300
expect editor.pagetext.tasks.1 is x-x
expect editor.undo_kind not text
action undo
wait 100
# with the Text tool it checks it, and types nowhere
action tool:text
pentap panel text.1.task.1
wait 300
expect editor.pagetext.tasks.1 is xxx
expect editor.texttool.typing is
expect editor.live_matches_render is 1
shot 01-done
