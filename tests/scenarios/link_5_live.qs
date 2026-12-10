# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20 GRIMOIRE_STATE={state}
# A paired computer asks to watch the screen (grimoire-link/2): every time, the Kindle asks "COMPUTER wants to watch
# this screen", watch only, with Allow and Don't allow, which take input about 1 s after it appears. Don't allow is
# taken once; Allow starts Live view, the computer takes its token, and the watching mark names it at the top of the
# screen until its Stop ends the watching. A question with no answer goes after 30 s.
wait 300
link peer Lucía’s MacBook
link live
expect linkui.link.state is {"ok":true,"state":"asking"}
waitfor linkui.sheet is live
expect linkui.ask is Lucía’s MacBook wants to watch this screen
expect linkui.ready is 0
shot 01-question
wait 1200
tap library linkui.live.no
wait 300
expect linkui.sheet is none
expect linkui.link.answers is live no
link live
expect linkui.link.state is {"ok":false,"error":"declined"}
link live
waitfor linkui.sheet is live
wait 1200
tap library linkui.allow
wait 300
expect linkui.sheet is none
expect linkui.link.answers is live no|live yes
link live
expect linkui.link.state is {"ok":true,"state":"starting"}
wait 500
link live
expect linkui.link.state is {"ok":true,"state":"on"}
wait 300
expect linkui.mark is Lucía’s MacBook
shot 02-watching
tap library linkui.stop
wait 300
expect linkui.mark is
# no answer: the question goes 30 s after it appeared
link live
waitfor linkui.sheet is live
wait 30500
expect linkui.sheet is none
link live
expect linkui.link.state is {"ok":false,"error":"expired"}
quit
