# settings: status_mode=1
# rust-only
# storage: 1
# env: GRIMOIRE_SIM_COMPUTER=1 GRIMOIRE_SIM_KEYBOARD_FIRST=1 GRIMOIRE_SIM_CLIPBOARD=from-a-browser
# copy: tests/fixtures/grimacs/home .
# Grimacs on a computer (#544): Command is `s-`, as in Emacs.app (s-s saves, s-a s-c copy, s-z undoes, s-v
# pastes), and C-h k says so; C-y pastes what another program put on the system clipboard, and a copy puts the text
# there; a click opens a prompt with no on-screen keyboard.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
wait 200
key 32 2
keyup 32 2
key 24 0
keyup 24 0
key 46 0
keyup 46 0
key 22 0
keyup 22 0
key 50 0
keyup 50 0
key 18 0
keyup 18 0
key 49 0
keyup 49 0
key 20 0
keyup 20 0
key 31 0
keyup 31 0
key 53 0
keyup 53 0
key 25 0
keyup 25 0
key 38 0
keyup 38 0
key 30 0
keyup 30 0
key 49 0
keyup 49 0
key 52 0
keyup 52 0
key 20 0
keyup 20 0
key 45 0
keyup 45 0
key 20 0
keyup 20 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is plan.txt
key 31 8
keyup 31 8
wait 200
expect grimacs.echo is (No changes need to be saved)
key 35 1
keyup 35 1
key 37 0
keyup 37 0
key 31 8
keyup 31 8
wait 200
expect grimacs.echo is s-s runs the command save-buffer
key 21 1
keyup 21 1
wait 200
expect grimacs.line.0 is from-a-browserA plan.
key 30 8
keyup 30 8
key 46 8
keyup 46 8
wait 200
expect clipboard.system has from-a-browserA plan.
key 44 8
keyup 44 8
wait 200
expect grimacs.line.0 is A plan.
key 47 8
keyup 47 8
wait 200
expect grimacs.line.0 is from-a-browserA plan.
tap grimacs find
wait 300
expect grimacs.mini has Node:
expect grimacs.mini.touch is 0
key 34 1
keyup 34 1
wait 200
expect grimacs.mini is 
