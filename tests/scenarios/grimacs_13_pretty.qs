# settings: status_mode=1
# rust-only
# copy: tests/fixtures/grimacs/notes notes
# Grimacs's org-pretty (#524), on by default: a heading's stars drawn as a flower (by level), #+title: as the title
# alone, a link as its description, a list's dash as a bullet; a link or emphasis the caret is inside shows its
# markup (#561), a #+title: line the caret is on too, and a heading keeps its flower (#550). M-x
# org-pretty turns it off (grimacs.ini keeps pretty=0) and on again.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.pretty is 1
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 17 0
keyup 17 0
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is waves.org
expect grimacs.caret is 0
expect grimacs.line.3 is #+title: Waves
expect grimacs.line.3.seen is Waves
expect grimacs.line.7.seen is ✿ Tides
expect grimacs.line.8.seen is See Tide tables and spring tides.
expect grimacs.line.9.seen has –
expect grimacs.line.9.seen has a task
# the caret on a heading: it keeps its flower (#550): C-n down to the heading
key 49 1
keyup 49 1
key 49 1
keyup 49 1
key 49 1
keyup 49 1
key 49 1
keyup 49 1
key 49 1
keyup 49 1
key 49 1
keyup 49 1
key 49 1
keyup 49 1
wait 200
expect grimacs.line.7.seen is ✿ Tides
expect grimacs.line.7 is * Tides
expect grimacs.line.3.seen is Waves
# M-x org-pretty: off, then on
key 45 4
keyup 45 4
wait 200
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 34 0
keyup 34 0
key 12 0
keyup 12 0
key 25 0
keyup 25 0
key 19 0
keyup 19 0
wait 200
expect grimacs.mini.row.1 is org-pretty
key 28 0
keyup 28 0
wait 300
expect grimacs.echo is Org-pretty mode disabled
expect grimacs.pretty is 0
expect grimacs.line.3.seen is #+title: Waves
expect grimacs.line.8.seen has [[id:
key 45 4
keyup 45 4
wait 200
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 34 0
keyup 34 0
key 12 0
keyup 12 0
key 25 0
keyup 25 0
key 19 0
keyup 19 0
wait 200
key 28 0
keyup 28 0
wait 300
expect grimacs.echo is Org-pretty mode enabled
expect grimacs.pretty is 1
expect grimacs.line.3.seen is Waves
