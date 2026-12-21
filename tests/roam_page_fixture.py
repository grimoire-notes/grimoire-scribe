"""A notebook of three pages (page 2 named Tides) and two notes of Grimacs's at the top of notes, each an .org file
with its own ID drawer: the roam_page_*.qs scenarios (#492, links from pages to notes)."""
from pathlib import Path
import os
import struct
import sys

root = Path(sys.argv[1])
book = root / 'notebooks' / 'A'
book.mkdir(parents=True, exist_ok=True)
(book / 'notebook.ini').write_text('name=Field notes\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\n'
                                   'next_page_id=4\npage_w=1860\npage_h=2480\npages=1,2,3\n')
for i in range(1, 4):
    (book / f'p{i}.qpg').write_bytes(struct.pack('<4sHHIII', b'QPG1', 1, 4, 1860, 2480, 0))
(book / 'nav.ini').write_text('name.2=Tides\n')
notes = root / 'notes'
notes.mkdir(parents=True, exist_ok=True)
for name, ident, title, mtime in [
    ('20261201090000-waves.org', 'F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9', 'Waves', 1764579600),
    ('20261202090000-harbour.org', '0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3', 'Harbour', 1764666000),
]:
    path = notes / name
    path.write_text(f':PROPERTIES:\n:ID:       {ident}\n:END:\n#+title: {title}\n\nA note.\n')
    os.utime(path, (mtime, mtime))
with (root / 'settings.ini').open('a') as f:
    f.write('\nmirror_pdf=0\n')
