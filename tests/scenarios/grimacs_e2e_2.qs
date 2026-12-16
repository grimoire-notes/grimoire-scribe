# rust-only
# root: roam_page_1_link
# Grimacs end to end (#492): a page's link to a node, tapped with a finger, saves the page and opens the node in
# Grimacs (from the page); Grimacs's Back returns to the page as it was left, and so does C-x C-c (#524).
wait 300
tap library card.1
wait 300
expect screen is editor
expect editor.page is 1
expect editor.links is 2 2
expect editor.links_ini has ,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
tap 1250 700
wait 400
expect screen is grimacs
expect grimacs.from is page
expect grimacs.buffer has -waves.org
expect grimacs.text has #+title: Waves
shot 01-node-from-a-page
tap grimacs back
wait 400
expect screen is editor
expect editor.page is 1
expect editor.modal is none
expect editor.links is 2 2
# the second link, to Harbour, the same way
tap 1250 1300
wait 400
expect screen is grimacs
expect grimacs.buffer has -harbour.org
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 400
expect screen is editor
expect editor.page is 1
