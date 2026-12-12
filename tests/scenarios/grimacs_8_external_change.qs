# settings: status_mode=1
# storage: 1
# copy: tests/fixtures/grimacs/notes grimoire/notes
# copy: tests/fixtures/grimacs/swap grimoire/swap
# Grimacs (#492): a note changed on disk behind its buffer (a writer over USB: the file moved away, another put in
# under its name). A clean buffer is read again ("Reverted buffer from file"). One with edits is asked about: n keeps
# the edits in the auto-save file #name# and reads the file again, M-x recover-this-file brings them back (one undo
# step), a save removes #name#. Across sleep, the file is never written over: the edits go to #name#, and Grimacs
# asks on its return; y writes them over the file.
# rust-only
wait 3600
action grimacs
wait 300
expect screen is grimacs
key 45 1
keyup 45 1
key 33 1
keyup 33 1
key 46 0
keyup 46 0
key 35 0
keyup 35 0
key 30 0
keyup 30 0
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is change.org
expect grimacs.text is #+title: Change\n\nfirst version\n
# clean: read again on the return from sleep
storage move grimoire/notes/change.org grimoire/swap/old1.org
storage move grimoire/swap/change2.org grimoire/notes/change.org
sleep
wait 300
wake
wait 500
expect grimacs.text is #+title: Change\n\nsecond version from the computer\n
expect grimacs.echo is Reverted buffer from file
expect grimacs.dirty is 0
# with edits: C-x C-s asks; n keeps the edits in #change.org#
key 45 2
keyup 45 2
expect grimacs.dirty is 1
storage move grimoire/notes/change.org grimoire/swap/old2.org
storage move grimoire/swap/change3.org grimoire/notes/change.org
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 300
expect grimacs.conflict is 1
expect grimacs.mini has change.org changed on disk; save anyway? (y or n)
key 49 0
keyup 49 0
wait 300
expect grimacs.mini is
expect grimacs.echo is Your edits are in #change.org#
expect grimacs.text is #+title: Change\n\nthird version from the computer\n
expect grimacs.disk is #+title: Change\n\nthird version from the computer\n
expect grimacs.autosave is 1
expect grimacs.conflict is 0
expect grimacs.dirty is 0
# M-x recover-this-file: the edits back, one undo step
key 45 4
keyup 45 4
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 46 0
keyup 46 0
key 24 0
keyup 24 0
expect grimacs.mini.row.1 is recover-this-file
key 28 0
keyup 28 0
wait 300
expect grimacs.text is X#+title: Change\n\nsecond version from the computer\n
expect grimacs.dirty is 1
key 53 1
keyup 53 1
expect grimacs.text is #+title: Change\n\nthird version from the computer\n
key 45 1
keyup 45 1
key 31 1
keyup 31 1
expect grimacs.dirty is 0
expect grimacs.autosave is 1
key 45 4
keyup 45 4
key 19 0
keyup 19 0
key 18 0
keyup 18 0
key 46 0
keyup 46 0
key 24 0
keyup 24 0
key 28 0
keyup 28 0
wait 300
key 45 1
keyup 45 1
key 31 1
keyup 31 1
wait 300
expect grimacs.echo is Wrote change.org
expect grimacs.autosave is 0
expect grimacs.disk is X#+title: Change\n\nsecond version from the computer\n
# across sleep: the edits to #other.org#, the file as the computer left it; asked on the return, y writes them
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
key 28 0
keyup 28 0
wait 300
expect grimacs.buffer is other.org
key 21 2
keyup 21 2
expect grimacs.dirty is 1
storage move grimoire/notes/other.org grimoire/swap/old_other.org
storage move grimoire/swap/other2.org grimoire/notes/other.org
sleep
wait 300
expect grimacs.autosave is 1
expect grimacs.conflict is 1
expect grimacs.dirty is 1
expect grimacs.disk is #+title: Other\n\nanother note, changed on the computer\n
wake
wait 500
expect grimacs.mini has other.org changed on disk; save anyway? (y or n)
key 21 0
keyup 21 0
wait 300
expect grimacs.mini is
expect grimacs.conflict is 0
expect grimacs.dirty is 0
expect grimacs.autosave is 0
expect grimacs.disk is Y#+title: Other\n\nanother note\n
