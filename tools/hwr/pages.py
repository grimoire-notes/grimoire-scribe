"""Read the ink of Grimoire page files, with no build of the app (issue #404).

Only what docs/FORMAT.md fixes for every version is read: the 16-byte header, the stroke count and
the stroke records. Chunks after the strokes are not needed and not read. Nothing is written.
"""

import os
import struct

import numpy as np

ERASER, HIGHLIGHTER, MARKER = 3, 4, 7


def read_page(path):
    """(width, height, strokes): a stroke is (tool, ext, points), points an (n, 4) array of x, y,
    pressure 0..1 and t_ms."""
    b = open(path, "rb").read()
    if len(b) < 20 or b[:4] != b"QPG1":
        raise ValueError("%s: not a page file" % path)
    version, _, w, h = struct.unpack_from("<HHII", b, 4)
    if version == 1:
        at = 16
    elif version == 2:
        at = 20
    else:
        raise ValueError("%s: page version %d is not read here" % (path, version))
    n, at = struct.unpack_from("<I", b, at)[0], at + 4
    point = np.dtype([("x", "<f4"), ("y", "<f4"), ("p", "<u2"), ("tx", "<i2"), ("ty", "<i2"), ("t", "<u4")])
    assert point.itemsize == 18
    strokes = []
    for _ in range(n):
        if at + 64 > len(b):
            raise ValueError("%s: cut short" % path)
        tool, ext = b[at], bytes(b[at + 1:at + 4])
        npts = struct.unpack_from("<I", b, at + 60)[0]
        at += 64
        if at + 18 * npts > len(b):
            raise ValueError("%s: cut short" % path)
        raw = np.frombuffer(b, point, npts, at)
        at += 18 * npts
        pts = np.stack([raw["x"].astype(np.float64), raw["y"].astype(np.float64),
                        raw["p"] / 65535.0, raw["t"].astype(np.float64)], axis=1)
        pts[~np.isfinite(pts)] = 0.0
        strokes.append((tool, ext, pts))
    return w, h, strokes


def is_writing(tool, ext):
    """Ink a hand writes letters with: not an erase stroke or floor marker, not a highlighter, and
    of the marker's tips only the first two (its later tips spray)."""
    if tool in (ERASER, HIGHLIGHTER):
        return False
    if tool == MARKER and (ext[2] & 15) > 1:
        return False
    return True


def notebook_pages(folder):
    """The paths of a notebook folder's page files, in the notebook's page order."""
    ids = []
    for line in open(os.path.join(folder, "notebook.ini"), encoding="utf-8", errors="replace"):
        if line.startswith("pages="):
            ids = [v for v in line[6:].strip().split(",") if v]
    return [os.path.join(folder, "p%s.qpg" % i) for i in ids]
