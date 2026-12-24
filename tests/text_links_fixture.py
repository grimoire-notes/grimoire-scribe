"""Text notes to link from (text_1*_*.qs, issue #405), beside the notebooks and the two notes of page_text_fixture.py. Run on
the storage's root, Grimoire's folder in it. Log.md, Walks.txt and trips/Island map.md have no ID; Field.org and Reef.md have
one. Days.md is long enough to scroll. The note Harbour links to the page Tides, which has a drawn link to the note Waves.
documents/Boats.md, outside Grimoire's folders, is only read. Made up, all of it."""
from pathlib import Path
import os
import runpy
import sys

root = Path(sys.argv[1]) / 'grimoire'
root.mkdir(parents=True, exist_ok=True)
sys.argv = ['page_text_fixture.py', str(root)]
runpy.run_path(str(Path(__file__).with_name('page_text_fixture.py')))
notes = root / 'notes'
(notes / 'trips').mkdir(exist_ok=True)
days = ''.join(f'Day {k}: wind and shells.\n' for k in range(1, 61))
for name, text, mtime in [
    ('Log.md', '# Log\nThe pier was closed.\nLast line', 1764752400),
    ('Days.md', f'{days}See [the pier](grimoire:n:B:p2) and [Harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3).\n{days}', 1764752000),
    ('Walks.txt', 'Boots by the door.\n', 1764748800),
    ('trips/Island map.md', 'Paths and wells.\n\nBack to [the log](../Log.md).\n', 1764745200),
    ('Reef.md', '---\nid: 5B6C7D8E-9FA0-4B1C-8D2E-3F4A5B6C7D8E\ntitle: Reef\n---\nCoral.\n', 1764741600),
    ('Field.org', ':PROPERTIES:\n:ID:       7A1E0C44-3B9F-4D21-8E5A-C0D6F1A2B3C4\n:END:\n#+title: Field\n\nTents\n', 1764738000),
]:
    path = notes / name
    path.write_text(text)
    os.utime(path, (mtime, mtime))
harbour = notes / '20261202090000-harbour.org'
harbour.write_text(harbour.read_text() + 'High water in [[grimoire:n:A:p2][Tides]].\n')
os.utime(harbour, (1764666000, 1764666000))
(root / 'notebooks/A/links.ini').write_text('link.2=00000001,id:F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9\narea.2=00000001,300,500,400,200\n')
documents = root.parent / 'documents'
documents.mkdir(exist_ok=True)
(documents / 'Boats.md').write_text('Moored by [the harbour](id:0A1B2C3D-4E5F-4A6B-8C7D-8E9FA0B1C2D3).\nTwo of them.\n')
