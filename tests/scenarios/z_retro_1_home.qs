# settings: status_mode=1
# settings: theme=retro
# generate: tests/home_fixture.py
# copy: tests/fixtures/update-failed .
# copy: tests/fixtures/package-store .
# env: TZ=UTC
# env: GRIMOIRE_PACKAGE_STORE_OFFLINE=1
# env: GRIMOIRE_SIM_ADDRS=wlan0=192.168.0.20
# rust-only
# Retro's ground under the Library's screens (#638): the desk of dots, the page's panel on it and the wells and seats on
# them are drawn by whatever draws a part of a screen. Each screen is drawn whole, then in the parts it draws by itself:
# a toast that goes, a menu that closes, the home's page turned, the status bar's next minute, the keyboard that comes
# and goes, a choice in a list, a question. After each, screen.fresh compares what the screen shows with the same
# screen drawn whole. (the folder with a photo shows it once the home is drawn after the worker made it: School is
# opened and left first)
clock 1795772460
wait 300
expect screen is library
expect library.pages is 2
expect toast is Last update failed. See grimoire.log.
tap library folder.School
wait 300
waitbg
tap library back
wait 300
expect screen.fresh is yes
shot 01-home-toast
tap library add
tap library add.new-folder
wait 300
expect screen.fresh is yes
shot 02-keyboard-toast
tap 217 2365
wait 300
expect library.sheet is none
wait 6500
expect toast is 
expect screen.fresh is yes
clock 1795772520
wait 300
expect screen.fresh is yes
shot 03-home
tap library next
wait 300
expect library.page is 2
expect screen.fresh is yes
tap library prev
wait 300
expect screen.fresh is yes
tap library sort
wait 200
expect screen.fresh is yes
shot 04-sort
tap library done
wait 200
expect screen.fresh is yes
tap library card-menu.5
wait 200
expect screen.fresh is yes
shot 05-card-menu
tap library more.rename
wait 400
expect screen.fresh is yes
shot 06-rename
tap 1800 2350
wait 400
expect screen.fresh is yes
tap library search
wait 400
expect screen.fresh is yes
shot 07-search
tap 160 1900
wait 400
expect screen.fresh is yes
shot 08-search-typed
tap 1679 2205
wait 300
expect screen.fresh is yes
tap 1643 2365
wait 400
expect screen.fresh is yes
shot 09-search-closed
tap library apps
wait 400
expect screen.fresh is yes
shot 10-apps
action back
wait 300
expect library.sheet is none
expect screen.fresh is yes
tap library app.store
wait 1200
expect screen.fresh is yes
shot 11-store
tap library store.filter.2
wait 300
expect screen.fresh is yes
shot 12-store-filter
clock 1795772640
wait 300
expect screen.fresh is yes
tap library store.close
wait 300
expect library.sheet is none
expect screen.fresh is yes
touch down 930 40
touch move 930 120
wait 150
touch up 930 120
wait 300
expect quick is 1
expect screen.fresh is yes
shot 14-quick
tap 900 2000
wait 300
expect quick is 0
expect screen.fresh is yes
tap library settings
wait 300
expect screen.fresh is yes
shot 15-settings
tap library settings.cat.1
wait 300
expect screen.fresh is yes
tap library display
wait 300
expect screen.fresh is yes
shot 16-display
tap library display.back
wait 300
tap library settings.cat.2
wait 200
tap library status-bar
wait 300
expect screen.fresh is yes
tap library display.size
wait 300
expect screen.fresh is yes
tap library display.back
wait 200
tap library settings.cat.3
wait 200
expect screen.fresh is yes
tap library pen-button
wait 200
expect screen.fresh is yes
shot 17-list
tap library pen-button.2
wait 200
expect screen.fresh is yes
tap library ink-edges
wait 200
expect screen.fresh is yes
tap library ink-edges.back
wait 200
expect screen.fresh is yes
tap library settings.cat.4
wait 200
tap library gestures
wait 200
expect screen.fresh is yes
tap library gestures.group.pens
wait 200
expect screen.fresh is yes
shot 18-gestures
tap library done
wait 200
tap library gestures.group.tools
wait 200
expect screen.fresh is yes
tap library settings.close
wait 300
expect library.sheet is none
expect screen.fresh is yes
tap library settings
wait 200
tap library settings.cat.0
wait 200
tap library language
wait 200
expect screen.fresh is yes
tap library language.back
wait 200
tap library updates
wait 300
expect screen.fresh is yes
tap library settings.close
wait 300
tap library settings
wait 200
tap library settings.cat.1
wait 200
tap library font
wait 400
expect screen.fresh is yes
shot 20-font
tap library font.creep2
wait 400
expect screen.fresh is yes
tap library font.cancel
wait 400
expect library.sheet is settings
expect screen.fresh is yes
tap library done
wait 300
expect library.sheet is none
expect screen.fresh is yes
tap library card-menu.2
wait 300
expect screen.fresh is yes
tap library fmore.look
wait 300
expect screen.fresh is yes
shot 21-folder-look
tap library folder-look.next
wait 300
expect screen.fresh is yes
tap library folder-look.done
wait 300
expect library.sheet is none
expect screen.fresh is yes
tap library add
wait 200
expect screen.fresh is yes
shot 21-add
tap library add.new-notebook
wait 300
expect screen.fresh is yes
tap library paper.custom
wait 300
expect library.sheet is music
expect screen.fresh is yes
tap library music.cancel
wait 300
expect screen.fresh is yes
tap library paper.layout
wait 400
expect library.sheet is layout
expect screen.fresh is yes
shot 22-layout
tap library layout.holds
wait 200
expect screen.fresh is yes
tap library layout.holds.back
wait 200
expect screen.fresh is yes
tap library layout.split.across
wait 300
expect screen.fresh is yes
shot 23-layout-split
tap library layout.planner
wait 300
expect library.sheet is planner
expect screen.fresh is yes
tap library planner.months.less
wait 200
expect screen.fresh is yes
tap library planner.cancel
wait 300
expect screen.fresh is yes
tap library layout.cancel
wait 600
expect screen.fresh is yes
shot 24-question
expect library.layout_asking is discard
tap library layout.ask.yes
wait 300
expect library.sheet is new
expect screen.fresh is yes
tap library done
wait 300
expect library.sheet is none
expect screen.fresh is yes
tap library settings
wait 200
tap library settings.cat.3
wait 200
tap library pen-feel
wait 300
expect screen is penset
expect screen.fresh is yes
shot 25-pen-feel
tap 484 289
wait 200
expect screen.fresh is yes
tap 125 95
wait 300
expect screen is library
expect screen.fresh is yes
tap library done
wait 300
tap library add
wait 200
tap library add.share
wait 400
expect screen is share
expect screen.fresh is yes
shot 26-share
tap share live
wait 400
expect screen.fresh is yes
shot 27-live
tap share stop
wait 300
expect screen is library
expect screen.fresh is yes
tap library apps
wait 300
tap library app.whats-new
wait 300
expect screen.fresh is yes
shot 28-whats-new
tap library about.close
wait 300
expect library.sheet is none
expect screen.fresh is yes
