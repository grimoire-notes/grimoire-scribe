# Typed text on a Custom layout (issue #405): a box started in a region is that region's, as large as it and on its
# rules (a schedule's hours, a checklist's rows right of its boxes); with another layout on the page a box goes where
# its region went, or stays where it was once there is none. One undo step with the layout, both ways, and the same
# read back from the file.
# rust-only
# generate: tests/page_text_fixture.py
# env: GRIMOIRE_SIM_TODAY=2027-02-04
wait 300
tap library notebook.A
pentap panel next
expect editor.page is 2
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
pentap panel layout.start
wait 200
pentap panel layout.preset.daily
wait 200
pentap panel layout.done
wait 400
expect editor.paper is layout
pagetext new 38 40 :: Open the office\n\nWalk the north pier\nCall the chandler, about the **late** order
pagetext new 100 42 :: Tar for the ladder\nLetter to the ferry office\nTide tables, two copies
pagetext new 100 86 :: New bulbs for the hut\nKeys back to the office\nAsk about [the crane](grimoire:n:A:p1)\nGrease
pagetext new 38 185 :: # Board meeting\nThe crane is due in the spring; the *east* steps are closed until then.\n- lamps: `12 V`\n- ask about the gate
wait 100
expect editor.pagetext.boxes is 1,2,3,4
expect editor.pagetext.more.1 is 0
expect editor.pagetext.more.3 is 0
expect editor.live_matches_render is 1
shot 01-day
expect editor.pagetext.box.1 is 184,307,554,1586 49.6 atkinson left 1 4.0
expect editor.pagetext.box.2 is 893,401,890,399 49.6 atkinson left 1 7.0
expect editor.pagetext.box.3 is 831,894,952,999 49.6 atkinson left 1 9.0
expect editor.pagetext.box.4 is 77,1911,1706,492 49.6 atkinson left 0 10.0
# a layout with none of these regions: each stays where it was, as tall as its words from now on
pentap panel paper
wait 200
pentap panel paper.layout
wait 300
pentap panel layout.start
wait 200
pentap panel layout.preset.week
wait 200
pentap panel layout.done
wait 400
expect editor.modal is none
expect editor.undo_kind is paper
expect editor.live_matches_render is 1
expect editor.pagetext.box.1 is 184,307,554,335 49.6 atkinson left 1 0.0
expect editor.pagetext.box.2 is 893,401,890,219 49.6 atkinson left 1 0.0
expect editor.pagetext.box.3 is 831,894,952,273 49.6 atkinson left 1 0.0
expect editor.pagetext.box.4 is 77,1911,1706,308 49.6 atkinson left 0 0.0
shot 02-week
action undo
wait 300
expect editor.pagetext.box.1 is 184,307,554,1586 49.6 atkinson left 1 4.0
expect editor.pagetext.box.2 is 893,401,890,399 49.6 atkinson left 1 7.0
expect editor.pagetext.box.3 is 831,894,952,999 49.6 atkinson left 1 9.0
expect editor.pagetext.box.4 is 77,1911,1706,492 49.6 atkinson left 0 10.0
expect editor.live_matches_render is 1
action redo
wait 300
expect editor.pagetext.box.1 is 184,307,554,335 49.6 atkinson left 1 0.0
expect editor.live_matches_render is 1
action undo
wait 300
# and ruled paper has the words on its rules, in no region
pentap panel paper
wait 200
pentap panel paper.6
wait 300
expect editor.paper is 6
expect editor.pagetext.box.3 has  left 1 0.0
expect editor.live_matches_render is 1
shot 03-ruled
action undo
wait 300
expect editor.pagetext.box.1 is 184,307,554,1586 49.6 atkinson left 1 4.0
expect editor.pagetext.box.2 is 893,401,890,399 49.6 atkinson left 1 7.0
expect editor.pagetext.box.3 is 831,894,952,999 49.6 atkinson left 1 9.0
expect editor.pagetext.box.4 is 77,1911,1706,492 49.6 atkinson left 0 10.0
tap panel library
wait 300
tap library notebook.A
wait 300
expect editor.page is 2
expect editor.pagetext.box.1 is 184,307,554,1586 49.6 atkinson left 1 4.0
expect editor.pagetext.box.2 is 893,401,890,399 49.6 atkinson left 1 7.0
expect editor.pagetext.box.3 is 831,894,952,999 49.6 atkinson left 1 9.0
expect editor.pagetext.box.4 is 77,1911,1706,492 49.6 atkinson left 0 10.0
expect editor.live_matches_render is 1
shot 04-reopened
quit
