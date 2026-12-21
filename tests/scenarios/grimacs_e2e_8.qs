# settings: status_mode=1
# storage: 1
# copy: tests/fixtures/grimacs/notes grimoire/notes
# copy: tests/fixtures/grimacs/swap grimoire/swap
# rust-only
# Grimacs end to end (#492): a buffer with edits whose file a computer replaces while the Kindle sleeps (the file
# moved out, another put in under its name). Across the sleep the file is not written over and the edits go to the
# auto-save file #other.org#; on the return Grimacs asks, and n keeps the computer's file with the edits still in
# #other.org#.
wait 300
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 24 0
keyup 24 0
key 20 0
keyup 20 0
key 35 0
keyup 35 0
key 18 0
keyup 18 0
key 19 0
keyup 19 0
key 52 0
keyup 52 0
key 24 0
keyup 24 0
key 19 0
keyup 19 0
key 34 0
keyup 34 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is other.org
key 44 2
keyup 44 2
expect grimacs.dirty is 1
expect grimacs.text is Z#+title: Other\n\nanother note\n
storage move grimoire/notes/other.org grimoire/swap/old_other.org
storage move grimoire/swap/other2.org grimoire/notes/other.org
sleep
wait 300
expect grimacs.disk is #+title: Other\n\nanother note, changed on the computer\n
expect grimacs.autosave is 1
expect storage.exists.grimoire/notes/#other.org# is 1
expect grimacs.conflict is 1
expect grimacs.dirty is 1
wake
wait 500
expect grimacs.mini has other.org changed on disk; save anyway? (y or n)
key 49 0
keyup 49 0
wait 300
expect grimacs.mini is
expect grimacs.echo is Your edits are in #other.org#
expect grimacs.text is #+title: Other\n\nanother note, changed on the computer\n
expect grimacs.disk is #+title: Other\n\nanother note, changed on the computer\n
expect grimacs.autosave is 1
expect storage.size.grimoire/notes/#other.org# is 30
expect grimacs.conflict is 0
expect grimacs.dirty is 0
