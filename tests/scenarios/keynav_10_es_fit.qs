# settings: status_mode=1
# env: GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1 GRIMOIRE_CHECK_FOCUS=1 GRIMOIRE_SIM_SIZE=1404x1872
# rust-only
# The words of moving with the keys in Spanish on the narrower screen, every one fitting (GRIMOIRE_CHECK_FIT: a text
# cut short fails the run), issue #526: Settings > Shortcuts' Move with the keys and the line under it, and the
# Buttons sheet's Open the toolbar (in Menus, last). The ring on each, checked by GRIMOIRE_CHECK_FOCUS.
wait 300
tap library settings
wait 200
tap library settings.cat.4
wait 100
tap library shortcuts
wait 200
expect library.sheet is shortcuts
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus on library shortcuts.keynav
shot 01-shortcuts
tap library shortcuts.enable
wait 100
tap library buttons
wait 200
tap library buttons.group.menus
wait 100
expect library.buttons_group is menus
key 107 0
keyup 107 0
wait 100
expect focus.shown is 1
shot 02-buttons-menus
