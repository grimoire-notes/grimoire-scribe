# rust-only
# root: roam_page_1_link
# Grimacs end to end (#492): backlinks both ways. Harbour gets a link to Waves (C-c n i); Waves's C-c n l then shows
# *org-roam* with Harbour under Backlinks and the notebook page that links to Waves under Pages, each a link a tap
# follows. C-c n l again goes back to Waves.
wait 300
action grimacs
wait 300
expect screen is grimacs
waitfor roam.complete is 1
expect roam.pagelinks is 2
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 35 2
keyup 35 2
key 30 0
keyup 30 0
key 19 0
keyup 19 0
key 48 0
keyup 48 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer has -harbour.org
key 52 6
keyup 52 6
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 23 0
keyup 23 0
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 300
expect grimacs.text has A note.\n[[id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9][Waves]]
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 300
expect grimacs.dirty is 0
expect roam.backlinks.F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9 is 2
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 33 0
keyup 33 0
key 17 2
keyup 17 2
key 30 0
keyup 30 0
key 47 0
keyup 47 0
key 18 0
keyup 18 0
key 31 0
keyup 31 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer has -waves.org
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 38 0
keyup 38 0
wait 300
expect grimacs.buffer is *org-roam*
expect grimacs.modeline has (Org-Roam)
expect grimacs.text has Waves
expect grimacs.text has Backlinks (
expect grimacs.text has Harbour
expect grimacs.text has Pages (
expect grimacs.text has [[grimoire:n:A:p1][Field notes, page 1]]
shot 01-org-roam
key 46 1
keyup 46 1
key 49 0
keyup 49 0
key 38 0
keyup 38 0
wait 300
expect grimacs.buffer has -waves.org
