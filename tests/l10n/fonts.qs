# make l10n-check runs this in every language, in Classic and in Retro (#638), the themes whose default font is one of
# the families, with each font of Settings > Font (Terminess, Atkinson Hyperlegible Next, Noto Sans, Literata, Cozette,
# creep2), with GRIMOIRE_CHECK_FIT=1: Settings' Display category with its Font row (the new Settings menu, #115), then
# the Font sheet with each family tapped (applied at once: the sample and the sheet are drawn in it), upright and
# sideways, and Back, which keeps the font tapped.
# (2.1, Rust only)
wait 100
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
tap library font.terminess
wait 50
tap library font.atkinson
wait 50
expect library.font.pick is atkinson
shot 04-font-atkinson-sideways
tap library font.noto-sans
wait 50
shot 05-font-noto-sans-sideways
tap library font.literata
wait 50
shot 06-font-literata-sideways
tap library font.cozette
wait 50
shot 07-font-cozette-sideways
tap library font.creep2
wait 50
expect library.font.pick is creep2
shot 08-font-creep2-sideways
rotate 0
wait 100
expect library.sheet is font
shot 09-font-creep2
tap library font.cozette
wait 50
expect library.font.pick is cozette
shot 10-font-cozette
tap library font.literata
wait 50
shot 11-font-literata
tap library font.noto-sans
wait 50
shot 12-font-noto-sans
tap library font.atkinson
wait 50
shot 13-font-atkinson
tap library font.terminess
wait 50
expect library.font.pick is terminess
shot 14-font-terminess
tap library font.cancel
wait 50
expect library.sheet is settings
quit
