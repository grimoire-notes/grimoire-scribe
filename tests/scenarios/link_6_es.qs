# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_LANG=es GRIMOIRE_CHECK_FIT=1 GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# Link to Napture's sheets in Spanish (2.4), every text checked to fit (GRIMOIRE_CHECK_FIT): Settings' three rows, the
# pairing card waiting, with its code, locked and paired, Paired computers and Forget all's question, and the two
# questions a paired computer brings. The shots are the translators'.
wait 300
tap library settings
wait 300
shot 01-settings
tap library link.pair
wait 500
shot 02-waiting
link begin Portátil de Lucía
wait 300
shot 03-code
link code right
wait 300
expect linkui.phase is paired
shot 05-paired
tap library linkui.done
wait 300
tap library link.peers
wait 500
shot 06-peers
tap library linkui.forget-all
wait 500
shot 07-forget-all
tap library linkui.forget-all.no
wait 500
tap library linkui.done
wait 300
# (locked last: the lock holds 30 s, as Share's does, and a card opened meanwhile says so)
tap library link.pair
wait 500
link begin Portátil de Lucía
wait 300
link code wrong
link code wrong
link code wrong
link code wrong
link code wrong
wait 300
expect linkui.phase is locked
shot 04-locked
tap library linkui.cancel
wait 300
link pdf 4096 Planificador 2027.pdf
waitfor linkui.sheet is pdf
shot 08-pdf
wait 500
tap library linkui.pdf.no
wait 300
link live
waitfor linkui.sheet is live
shot 09-live
wait 500
tap library linkui.live.no
wait 300
quit
