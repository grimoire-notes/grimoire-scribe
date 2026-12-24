"""Two notebooks and two notes for typed text on pages (page_text_*.qs, issue #405). "Field notes" (A): pages 1 to 10 on
medium rules, blank paper (named Tides), narrow rules with a margin, a dot grid, Cornell notes, graph paper, wide rules
with a margin, narrow rules, wide rules and medium rules with a margin. "Shore trips" (B): two blank pages. The notes
Waves and Harbour are .org files with an ID each. Made up, all of it."""
from pathlib import Path
import os
import struct
import sys

root = Path(sys.argv[1])
for ident, name, papers in [('A', 'Field notes', [6, 4, 0, 10, 12, 11, 2, 5, 7, 1]), ('B', 'Shore trips', [4, 4])]:
    book = root / 'notebooks' / ident
    book.mkdir(parents=True, exist_ok=True)
    n = len(papers)
    (book / 'notebook.ini').write_text(f'name={name}\nfolder=\npaper={papers[0]}\ncreated=1\nmodified=1\nlast_page=0\n'
                                       f'next_page_id={n + 1}\npage_w=1860\npage_h=2480\n'
                                       'pages=' + ','.join(str(i + 1) for i in range(n)) + '\n')
    for i, paper in enumerate(papers):
        (book / f'p{i + 1}.qpg').write_bytes(struct.pack('<4sHHIII', b'QPG1', 1, paper, 1860, 2480, 0))
(root / 'notebooks/A/nav.ini').write_text('name.2=Tides\n')
(root / 'notebooks/B/nav.ini').write_text('name.2=The long pier\n')
notes = root / 'notes'
notes.mkdir(parents=True, exist_ok=True)
for name, ident, title, mtime in [
    ('20261201090000-waves.org', 'F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9', 'Waves', 1764579600),
    ('20261202090000-harbour.org', '0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3', 'Harbour', 1764666000),
]:
    path = notes / name
    path.write_text(f':PROPERTIES:\n:ID:       {ident}\n:END:\n#+title: {title}\n\nA note.\n')
    os.utime(path, (mtime, mtime))
with (root / 'shortcuts.ini').open('a') as f:
    f.write('key.b=go-back\n')
with (root / 'settings.ini').open('a') as f:
    f.write('\nshortcuts_enabled=1\nmirror_pdf=0\n')
