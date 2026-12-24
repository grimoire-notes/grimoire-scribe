# make l10n-check runs this in every language, in Gothic with its own faces and with each font of Settings > Font
# chosen for it (Terminess, Atkinson Hyperlegible Next, Noto Sans, Literata, Cozette, creep2), with
# GRIMOIRE_CHECK_FIT=1: Settings' Display category with its Font row, then the Font sheet with "Theme's own" first
# and each family tapped (applied at once: the sample and the sheet are drawn in it, the titles in Gothic's
# blackletter), upright and sideways, and Back, which keeps the font tapped. (#618, Rust only)
wait 100
expect settings.theme is gothic
tap library settings
wait 50
expect library.sheet is settings
tap library settings.cat.1
wait 50
expect library.ui_has.font is 1
shot 01-settings
rotate 1
wait 100
shot 02-settings-sideways
tap library font
wait 50
expect library.sheet is font
shot 03-font-sideways
tap library font.theme
wait 50
expect library.font.pick is theme
shot 04-font-theme-sideways
tap library font.atkinson
wait 50
expect library.font.pick is atkinson
shot 05-font-atkinson-sideways
tap library font.noto-sans
wait 50
shot 06-font-noto-sans-sideways
tap library font.literata
wait 50
shot 07-font-literata-sideways
tap library font.cozette
wait 50
shot 08-font-cozette-sideways
tap library font.creep2
wait 50
expect library.font.pick is creep2
shot 09-font-creep2-sideways
tap library font.terminess
wait 50
shot 10-font-terminess-sideways
rotate 0
wait 100
expect library.sheet is font
shot 11-font-terminess
tap library font.creep2
wait 50
shot 12-font-creep2
tap library font.cozette
wait 50
expect library.font.pick is cozette
shot 13-font-cozette
tap library font.literata
wait 50
shot 14-font-literata
tap library font.noto-sans
wait 50
shot 15-font-noto-sans
tap library font.atkinson
wait 50
shot 16-font-atkinson
tap library font.theme
wait 50
expect library.font.pick is theme
shot 17-font-theme
tap library font.cancel
wait 50
expect library.sheet is settings
shot 18-settings-theme
quit
