# Links typed with the Text tool (issue #405): the bar's Link takes the words selected, or the word at the caret, and
# opens Link to... with a web address, a file and what was copied besides; a link at the caret opens its card, Open, Change
# where it goes and Remove link. Typing [[ brings the list of notes. A finger's tap follows a link in any tool but
# Text; there a hold opens the card. Back comes back.
# rust-only
# generate: tests/page_text_fixture.py
wait 300
hid attach key Desk Keys
tap library notebook.A
expect editor.page is 1
action tool:text
pen leave
wait 1100
tap 250 700
wait 300
key 30 2
keyup 30 2
key 31 0
keyup 31 0
key 37 0
keyup 37 0
key 57 0
keyup 57 0
key 30 0
keyup 30 0
key 20 0
keyup 20 0
key 57 0
keyup 57 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 25 0
keyup 25 0
key 23 0
keyup 23 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
wait 100
# the word at the caret: a page of this notebook, from Link to...
tap panel texttool.bar.link
wait 300
expect editor.linkto is pick
expect editor.texttool.typing is
shot 01-link-to
tap panel linkto.cancel
wait 300
expect editor.linkto is 0
expect editor.texttool.typing is 1
expect editor.texttool.text is Ask at the pier
expect editor.texttool.caret is 15
key 37 1
keyup 37 1
wait 300
expect editor.linkto is pick
tap panel linkto.pages
wait 300
waitbg
wait 300
tap panel pages.page.2
wait 400
expect editor.texttool.typing is 1
expect editor.texttool.text is Ask at the [pier](grimoire:n:A:p2)
expect editor.texttool.bar.link is *link
wait 1200
shot 02-linked
# with the caret in it: its card
key 105 0
keyup 105 0
tap panel texttool.bar.link
wait 200
expect editor.link_card is 1
expect editor.link_card.rows is open retarget delete
shot 03-card
tap panel card.delete
wait 200
expect editor.link_card is 0
expect editor.texttool.text is Ask at the pier
expect editor.pagetext.links is 0/0
# selected words, to the web
key 102 0
keyup 102 0
key 106 3
keyup 106 3
tap panel texttool.bar.link
wait 300
tap panel linkto.web
wait 300
expect editor.linkto is pick
key 20 0
keyup 20 0
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 52 0
keyup 52 0
key 18 0
keyup 18 0
key 45 0
keyup 45 0
key 30 0
keyup 30 0
key 50 0
keyup 50 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
key 53 0
keyup 53 0
key 20 0
keyup 20 0
key 30 0
keyup 30 0
key 48 0
keyup 48 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
wait 100
shot 04-address
key 28 0
keyup 28 0
wait 300
expect editor.texttool.typing is 1
expect editor.texttool.text has [Ask](https://tides.example/table) at the pier
expect editor.pagetext.links is 1/0
# a note, from [[
key 107 1
keyup 107 1
key 51 0
keyup 51 0
key 57 0
keyup 57 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 57 0
keyup 57 0
key 31 0
keyup 31 0
key 18 0
keyup 18 0
key 18 0
keyup 18 0
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 300
expect editor.nodepick is 1
shot 05-notes
tap panel nodepick.row.1
wait 400
expect editor.texttool.typing is 1
expect editor.texttool.text has , or see [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3)
# called off: what was typed stays
key 57 0
keyup 57 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 32 0
keyup 32 0
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
wait 300
expect editor.nodepick is 1
key 25 0
keyup 25 0
key 23 0
keyup 23 0
wait 100
expect editor.nodepick.1 is Shore trips / The long pier
key 1 0
keyup 1 0
wait 100
wait 300
expect editor.texttool.typing is 1
expect editor.texttool.text has  and [[pi
key 14 0
keyup 14 0
key 14 0
keyup 14 0
wait 100
# a page by its name, and a web address, from the same list
key 14 0
keyup 14 0
key 14 0
keyup 14 0
wait 100
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 25 0
keyup 25 0
key 23 0
keyup 23 0
wait 100
wait 300
key 28 0
keyup 28 0
wait 100
wait 400
expect editor.texttool.text has  and [Shore trips / The long pier](grimoire:n:B:p2)
key 44 1
keyup 44 1
wait 100
key 57 0
keyup 57 0
key 26 0
keyup 26 0
key 26 0
keyup 26 0
key 20 0
keyup 20 0
key 23 0
keyup 23 0
key 32 0
keyup 32 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 52 0
keyup 52 0
key 18 0
keyup 18 0
key 45 0
keyup 45 0
key 30 0
keyup 30 0
key 50 0
keyup 50 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 18 0
keyup 18 0
wait 100
wait 300
expect editor.nodepick.rows is 2
expect editor.nodepick.1 is https://tides.example
shot 05-address
key 28 0
keyup 28 0
wait 100
wait 400
expect editor.texttool.text has https://tides.example
# the box left: a hold opens the card, whatever the tool
tap 1500 1900
wait 300
expect editor.texttool.typing is
# (the note's is in links.ini, the webs' are not)
expect editor.pagetext.links is 3/1
expect editor.live_matches_render is 1
shot 06-left
# with the Text tool a finger's tap on a link types there
wait 1100
tap panel text.1.link.0
wait 300
expect editor.page is 1
expect editor.texttool.typing is 1
action back
wait 300
action tool:text
wait 100
expect editor.texttool.on is 0
# with a pen it follows it, and Back comes back
wait 1100
tap panel text.1.link.0
wait 300
expect editor.link_card.web is https://tides.example/table
tap panel card.close
wait 200
expect editor.live_matches_render is 1
