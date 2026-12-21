# settings: status_mode=1
# settings: files_card=1
# storage: 1
# copy: tests/fixtures/textnotes/org/notes grimoire/notes
# Text notes in Org (#492): an .org file from Files opens as a text note read as Org. A drawer's lines, the title
# (#+title:) and other #+key: lines, headings with a TODO or DONE keyword and tags, a src block (its * line no
# heading), a table, a task, a partly done task, a comment and a rule each have their style; *bold*, _underline_
# and +strike+ their parts; a link shows its description, its target collapsed while the caret is away. An .org
# file a save would change (a form feed in it) opens read only, says so, and is left as it was.
# rust-only
wait 300
tap library files-card
wait 300
tap library files.item.Notes
wait 300
tap library files.item.Waves.org
wait 300
expect screen is text
expect textnote.name is Waves.org
expect textnote.readonly is 0
expect textnote.lines is 21
expect textnote.line.0.style is drawer
expect textnote.line.1.style is drawer
expect textnote.line.2.style is drawer
expect textnote.line.3.style is title
expect textnote.line.4.style is keyword
expect textnote.line.5.style is plain
expect textnote.line.6.style is h1
expect textnote.line.7.style is plain
expect textnote.line.7.bold is pressure
expect textnote.line.7.links is Pitch
expect textnote.line.7.shown is A *pressure* wave; see [[id:…][Pitch]].
expect textnote.line.8.style is h2
expect textnote.line.8.todo is TODO
expect textnote.line.9.style is fence
expect textnote.line.10.style is code
expect textnote.line.10.text is * not a heading
expect textnote.line.11.style is fence
expect textnote.line.12.style is table
expect textnote.line.13.style is table
expect textnote.line.14.text is | A4   | 440 |
expect textnote.line.15.style is task
expect textnote.line.16.style is comment
expect textnote.line.17.style is rule
expect textnote.line.18.style is partial
expect textnote.line.19.style is h2
expect textnote.line.19.todo is DONE
expect textnote.line.19.underline is Echo
expect textnote.line.19.strike is noise
expect textnote.links is 1
shot 01-org
tap text back
wait 300
expect screen is library
expect files.crumbs is Files > Notes
tap library files.item.Paged.org
wait 300
expect screen is text
expect textnote.readonly is 1
expect toast is Paged.org opened read only: saving would change it.
expect textnote.line.0.style is h1
key 30 0
keyup 30 0
wait 100
expect textnote.dirty is 0
shot 02-read-only
tap text back
wait 300
expect screen is library
expect storage.size.grimoire/notes/Paged.org is 24
expect textnote.file has * Page two\n
quit
