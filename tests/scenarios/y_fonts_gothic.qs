# settings: status_mode=1
# settings: theme=gothic
# settings: font=noto-sans
# settings: files_card=1
# storage: 1
# env: GRIMOIRE_CHECK_FIT=1
# env: GRIMOIRE_IMPORT_STABLE=fast
# copy: tests/fixtures/fonts/good grimoire/fonts
# Settings > Font in Gothic (#618): each style keeps a font of its own, Gothic its own faces until one is chosen
# (settings.ini has no font_gothic= line for them, and Classic's font= is Classic's alone). The Font row shows in
# Gothic, "Font: Theme's own"; the sheet's first row is those faces, drawn in them. A tap on a family applies it to
# Gothic at once, saved as font_gothic=, Classic's font kept; the style switch applies each style's own choice at
# once. A font of the owner's own picked in Gothic draws Gothic's text (font_gothic=file:), and Files counts it in
# use while Classic shows: Delete says "Font in use.", and Rename takes Gothic's setting along. "Theme's own" takes
# the line away again. The run ends on Atkinson for Gothic: z_fonts_gothic_kept starts from it.
# rust-only
wait 100
expect settings.theme is gothic
expect settings.font is noto-sans
expect settings.font_gothic is
expect font is theme
tap library settings
wait 50
expect library.sheet is settings
tap library settings.cat.1
wait 50
expect library.ui_has.font is 1
shot 01-settings-gothic
rotate 1
wait 100
shot 02-settings-gothic-sideways
rotate 0
wait 100
tap library font
wait 50
expect library.sheet is font
expect library.font.pick is theme
expect library.ui_has.font.theme is 1
expect library.font.sample is family
shot 03-font-theme
# A family: Gothic's alone, applied and saved at the tap
expect display.presents not -1
tap library font.atkinson
wait 50
expect library.font.pick is atkinson
expect font is atkinson
expect settings.font_gothic is atkinson
expect settings.font is noto-sans
expect display.presents has full 0 0 1860 2480
shot 04-font-atkinson
rotate 1
wait 100
expect library.sheet is font
shot 05-font-atkinson-sideways
rotate 0
wait 100
tap library font.cancel
wait 50
expect library.sheet is settings
# The style switch: each style its own choice, at once
tap library theme
wait 100
expect settings.theme is classic
expect font is noto-sans
tap library font
wait 50
expect library.font.pick is noto-sans
expect library.ui_has.font.theme is 0
tap library font.cancel
wait 50
tap library theme
wait 100
expect settings.theme is retro
tap library theme
wait 100
expect settings.theme is gothic
expect font is atkinson
# A font of the owner's own for Gothic, once its check has passed
tap library font
wait 50
waitbg
waitfor library.font.state.GrimoireTest-Regular.ttf is ready
tap library font.file:GrimoireTest-Regular.ttf
wait 100
expect font is file:GrimoireTest-Regular.ttf
expect settings.font_gothic is file:GrimoireTest-Regular.ttf
expect settings.font is noto-sans
expect font.own.drawn is 1
shot 06-font-own
tap library font.cancel
wait 50
# Classic switched to draws its own choice; the file stays Gothic's, in use for Files
tap library theme
wait 100
expect settings.theme is classic
expect font is noto-sans
expect settings.font_gothic is file:GrimoireTest-Regular.ttf
tap library done
wait 50
expect library.sheet is none
tap library files-card
wait 300
tap library files.item.Fonts
wait 300
expect files.place is grimoire/fonts
tap library files.item.GrimoireTest-Regular.ttf
wait 300
expect files.card is font
tap library files.card.trash
wait 300
expect toast is Font in use.
expect storage.exists.grimoire/fonts/GrimoireTest-Regular.ttf is 1
# Rename takes Gothic's setting along (the keys are files_8_rename's: the digit 2, then Done)
tap library files.item.GrimoireTest-Regular.ttf
wait 300
tap library files.card.rename
wait 300
expect files.text is GrimoireTest-Regular.ttf
tap 310 1725
expect files.text is GrimoireTest-Regular2.ttf
tap 1685 2365
wait 300
expect storage.exists.grimoire/fonts/GrimoireTest-Regular2.ttf is 1
expect settings.font_gothic is file:GrimoireTest-Regular2.ttf
expect settings.font is noto-sans
expect font is noto-sans
tap library files.back
wait 300
tap library files.back
wait 300
expect files.open is 0
# Gothic again: the font renamed draws
tap library settings
wait 50
tap library settings.cat.1
wait 50
tap library theme
wait 100
expect settings.theme is retro
tap library theme
wait 100
expect settings.theme is gothic
waitfor font is file:GrimoireTest-Regular2.ttf
# Theme's own: the line goes, and the pixel faces draw
tap library font
wait 50
expect library.font.pick is file:GrimoireTest-Regular2.ttf
tap library font.theme
wait 50
expect library.font.pick is theme
expect font is theme
expect settings.font_gothic is
expect font.own.bytes is 0
# Atkinson for z_fonts_gothic_kept
tap library font.atkinson
wait 50
expect settings.font_gothic is atkinson
tap library font.done
wait 50
expect library.sheet is none
expect font is atkinson
quit
