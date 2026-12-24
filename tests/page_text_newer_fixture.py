"""page_text_fixture.py's notebooks and notes, and "Newer" (C), 1986 x 2648: page 1 blank, page 2 with a critical chunk no
version knows, which makes it read only here (page_text_15_zoom.qs, issue #405). Made up, all of it."""
from pathlib import Path
import runpy
import struct
import sys

runpy.run_path(str(Path(__file__).with_name('page_text_fixture.py')))
book = Path(sys.argv[1]) / 'notebooks' / 'C'
book.mkdir(parents=True, exist_ok=True)
(book / 'notebook.ini').write_text('name=Newer\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\nnext_page_id=3\n'
                                   'page_w=1986\npage_h=2648\npages=1,2\n')
head = struct.pack('<4sHHIII', b'QPG1', 1, 4, 1986, 2648, 0)
(book / 'p1.qpg').write_bytes(head)
(book / 'p2.qpg').write_bytes(head + b'ZZZZ' + struct.pack('<I', 0))
