# rust-only
# settings: status_mode=1
# settings: link_on=1
# env: GRIMOIRE_SIM_ADDRS=en0=192.168.0.20
# A paired computer's PDF (2.4): it waits for the Kindle's question, which never comes up under a contact (a pen held
# on the screen) and only after a quiet moment: "Import "NAME" from COMPUTER?" with its size, Import and Not now.
# Import says yes to the link; Not now says no (the PDF is deleted) and the toast says it was not imported.
wait 300
link peer Lucía’s MacBook
pen down 900 1500 0.5
link pdf 4096 2027 Planner.pdf
wait 2500
expect linkui.sheet is none
pen up 900 1500
wait 300
expect linkui.sheet is none
waitfor linkui.sheet is pdf
expect linkui.ask is Import "2027 Planner.pdf" from Lucía’s MacBook?
shot 01-question
wait 500
tap library linkui.import
wait 300
expect linkui.sheet is none
expect linkui.link.answers is pdf yes
link pdf 900000 Big Atlas.pdf
waitfor linkui.sheet is pdf
wait 500
tap library linkui.pdf.no
wait 300
expect linkui.sheet is none
expect toast is Not imported.
expect linkui.link.answers is pdf yes|pdf no
quit
