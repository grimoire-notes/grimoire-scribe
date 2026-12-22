# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1
# copy: tests/fixtures/grimacs/home .
# copy: tests/fixtures/grimacs/home-init .
# copy: tests/fixtures/grimacs/notes grimoire/notes
# Grimacs's init file (#548) on a computer: ~/.grimacs.d/init.el is read at the first open (a setting, a key, evil
# mode on, default-directory under a condition), and ~/.config/grimacs/init.el is not, as ~/.grimacs.d/ is there;
# C-x C-f starts at default-directory; C-c I visits the init file from home, in Emacs-Lisp mode.
wait 300
action grimacs
wait 300
expect screen is grimacs
expect grimacs.init.files is init.el
expect grimacs.init.errors is 0
expect grimacs.init.binds is 1
expect grimacs.evil is normal
# C-c j is init.el's; C-c y (~/.config/grimacs's) is not bound
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 36 0
keyup 36 0
wait 200
expect grimacs.echo is C-c j runs the command org-roam-dailies-goto-today (init.el:4)
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 46 1
keyup 46 1
key 21 0
keyup 21 0
wait 200
expect grimacs.echo is C-c y is undefined
# C-x C-f on the start screen: default-directory
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
expect grimacs.mini has Find file:
expect grimacs.mini.input is ~/Documents/
key 34 1
keyup 34 1
wait 200
# C-c I
key 46 1
keyup 46 1
key 23 2
keyup 23 2
wait 300
expect grimacs.loc is file:~/.grimacs.d/init.el
expect grimacs.buffer is init.el
expect grimacs.mode is Emacs-Lisp
expect grimacs.dirty is 0
expect grimacs.line.0 is ;;; ~/.grimacs.d/init.el (grimacs_25_init_computer)
