# rust-only
# root: roam_page_1_link
# Grimacs from a page and back (#492, lane L4): the grimacs action on page 2 opens Grimacs from that page, and its
# Back (the header's), then C-x C-c (#524), return to the same page as it was left, the editor still holding the
# notebook and its links.
wait 300
tap library card.1
wait 300
expect editor.page is 1
expect editor.links is 2 2
tap panel next
wait 300
expect editor.page is 2
action grimacs
wait 300
expect screen is grimacs
expect grimacs.from is page
tap grimacs back
wait 400
expect screen is editor
expect editor.page is 2
expect editor.modal is none
expect editor.links is 0 0
action grimacs
wait 300
expect screen is grimacs
key 45 1
key 46 1
keyup 46 1
keyup 45 1
wait 400
expect screen is editor
expect editor.page is 2
tap panel previous
wait 300
expect editor.page is 1
expect editor.links is 2 2
expect editor.links_ini has ,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9
