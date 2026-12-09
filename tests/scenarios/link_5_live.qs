# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# A paired computer asks to watch the screen (2.4): every time, the Kindle asks "Let COMPUTER watch this screen?",
# watch only, with Allow and Not now; each answer goes back to the link.
wait 300
link peer Lucía’s MacBook
link live
waitfor linkui.sheet is live
expect linkui.ask is Let Lucía’s MacBook watch this screen?
shot 01-question
wait 500
tap library linkui.allow
wait 300
expect linkui.sheet is none
expect linkui.link.answers is live yes
link live
waitfor linkui.sheet is live
wait 500
tap library linkui.live.no
wait 300
expect linkui.sheet is none
expect toast is
expect linkui.link.answers is live yes|live no
quit
