# settings: status_mode=1
# root: y_fonts_gothic
# storage: 1
# The font y_fonts_gothic picked for Gothic (Atkinson) is Gothic's when Grimoire starts again, applied before the
# first screen is drawn, and Classic's font (Noto Sans) is still Classic's at the switch (#618).
# rust-only
wait 100
expect settings.theme is gothic
expect settings.font_gothic is atkinson
expect settings.font is noto-sans
expect font is atkinson
shot 01-library-gothic-atkinson
tap library settings
wait 50
tap library settings.cat.1
wait 50
tap library theme
wait 100
expect settings.theme is classic
expect font is noto-sans
quit
