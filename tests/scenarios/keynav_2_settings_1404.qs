# settings: status_mode=1
# env: GRIMOIRE_SIM_SIZE=1404x1872 GRIMOIRE_CHECK_FOCUS=1
# rust-only
# keynav_2_settings on the 1404x1872 screen, every shot checked by GRIMOIRE_CHECK_FOCUS (issue #526).
# Settings with the keys (issue #526): the ring starts on the first row of the category shown; Left and Right go
# between the sidebar and the rows; Enter on a category shows its rows, Enter on a row opens its sheet with the ring
# on the sheet's first row, and Esc comes back a level with the ring on the row that opened it. Move with the keys,
# turned off by Enter, leaves the keys to the shortcuts alone (here none: nothing moves), and a tap turns it on
# again. A pick sheet opens on its current choice. Settings over a notebook is the same front.
wait 200
tap library settings
wait 200
expect library.sheet is settings
expect focus.surface is library.settings
expect focus.unreachable is none
key 108 0
keyup 108 0
wait 100
expect focus on library language
shot 01-first-row
key 105 0
keyup 105 0
wait 100
expect focus on library settings.cat.1
key 108 0
keyup 108 0
key 108 0
keyup 108 0
key 108 0
keyup 108 0
wait 100
expect focus on library settings.cat.4
key 28 0
keyup 28 0
wait 200
expect focus on library settings.cat.4
key 106 0
keyup 106 0
wait 100
expect focus.shown is 1
# (Controls has four rows since On-screen keyboard in Grimacs, #563: Right comes to the last, three Ups to the first)
key 103 0
keyup 103 0
key 103 0
keyup 103 0
key 103 0
keyup 103 0
wait 100
expect focus on library shortcuts
shot 02-controls
key 28 0
keyup 28 0
wait 200
expect library.sheet is shortcuts
expect focus on library shortcuts.enable
key 108 0
keyup 108 0
wait 100
expect focus on library shortcuts.keynav
shot 03-shortcuts
# Enter turns Move with the keys off: the arrows then do nothing here (no shortcuts), and the ring goes
key 28 0
keyup 28 0
wait 200
expect settings.key_nav is 0
key 108 0
keyup 108 0
wait 100
expect focus.shown is 0
expect focus.ring is
tap library shortcuts.keynav
wait 200
expect settings.key_nav is 1
expect focus.shown is 0
key 108 0
keyup 108 0
wait 100
expect focus on library shortcuts.keynav
# Esc: back to Settings, the ring on the row that opened the sheet
key 1 0
keyup 1 0
wait 200
expect library.sheet is settings
expect focus on library shortcuts
# General > Language: its list opens on the language in use
key 105 0
keyup 105 0
wait 100
expect focus on library settings.cat.1
key 103 0
keyup 103 0
wait 100
expect focus on library settings.cat.0
key 28 0
keyup 28 0
wait 200
key 106 0
keyup 106 0
wait 100
expect focus on library language
key 28 0
keyup 28 0
wait 200
expect library.sheet is language
expect focus on library language.auto
key 106 0
keyup 106 0
wait 100
expect focus on library language.ja
shot 04-language
key 1 0
keyup 1 0
wait 200
expect library.sheet is settings
expect focus on library language
key 1 0
keyup 1 0
wait 200
expect library.sheet is none
# Over a notebook: the same sheets, the same keys
tap library add
tap library add.new-notebook
wait 100
tap library create
wait 300
expect screen is editor
tap panel settings
wait 300
expect editor.modal is settings
expect focus.surface is library.settings
key 108 0
keyup 108 0
wait 100
expect focus on library language
shot 05-over-a-notebook
key 1 0
keyup 1 0
wait 300
expect editor.modal is none
expect screen is editor
