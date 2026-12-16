"""Grimacs's node index (#492): tests/fixtures/roam/notes copied into the root's notes folder, then what a fixture
folder cannot hold made in it: a note over 256 KiB (left out: too big), a link to a note (left out: not a regular
file), a name holding ':' (left out: its name), a note with a form feed (indexed; it opens read only), and a notebook
"RoamBook" (Field notes) whose links.ini links its page 1 (named Sketch) to the node Standing waves, the `id:` line
after the notebook's own link and areas, its seed in capitals, as an older version carries it back."""
from pathlib import Path
import shutil
import struct
import sys
root = Path(sys.argv[-1])
notes = root / 'notes'
shutil.copytree(Path(__file__).with_name('fixtures') / 'roam' / 'notes', notes, symlinks=True, dirs_exist_ok=True)
P = '0A1B2C3D-1111-4AAA-8AAA-'
big = ':PROPERTIES:\n:ID:       ' + P + '0000000000B1\n:END:\n#+title: Too big\n\n' + ('A line of a note far too long to index.\n' * 7000)
(notes / '20261201130000-too_big.org').write_text(big)
link = notes / '20261201131500-a_link.org'
if not link.is_symlink():
    link.symlink_to('20261201090000-waves.org')
(notes / 'posts' / '20261201140000-a:b.org').write_text(':PROPERTIES:\n:ID:       ' + P + '0000000000C1\n:END:\n#+title: Colon\n')
(notes / '20261201141500-form_feed.org').write_bytes((':PROPERTIES:\n:ID:       ' + P + '0000000000FF\n:END:\n#+title: Form feed\n\nA page break:\n\x0c\nafter it.\n').encode())
book = root / 'notebooks' / 'RoamBook'
book.mkdir(parents=True, exist_ok=True)
(book / 'notebook.ini').write_text('name=Field notes\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\nnext_page_id=3\npage_w=1860\npage_h=2480\npages=1,2\n')
for i in (1, 2):
    (book / f'p{i}.qpg').write_bytes(struct.pack('<4sHHIII', b'QPG1', 1, 4, 1860, 2480, 0))
(book / 'nav.ini').write_text('name.1=Sketch\n')
(book / 'links.ini').write_text('link.1=00000001,p2\narea.1=00000001,300,500,400,200\n'
                                'link.1=0000000A,id:' + P + '00000000000B\narea.1=0000000A,300,900,400,200\n')
