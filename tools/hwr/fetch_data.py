"""Fetch what the synthetic ink is made from, into a data folder outside the repository (issue #404).

    fetch_data.py --data DIR [--unipen]

DIR/fonts/  single-line SVG fonts, from a pinned commit of a public collection. Each file names its
            own license in its metadata: the SIL Open Font License for the EMS faces (1.1; the
            license text is fetched beside them) and for Twin Sans (derived from Hershey Sans),
            and the two Hershey faces' own permissive notice.
DIR/text/   books in the public domain in the United States, as running English text.
DIR/uji/    the UJI Pen Characters set, version 2 (CC BY 4.0): separately written characters as
            pen paths, by 60 writers. Used by uji.py.
DIR/unipen/ with --unipen only: UNIPEN train_r01_v07, online handwriting of characters, words and
            lines of text (about 156 MB, 570 MB unpacked), and TERMS.txt, its conditions of use
            as the release states them. The training of a recognizer that is sold is allowed; the
            data itself may not be sold or passed on, and the UNIPEN logo goes in the
            documentation of such a product. Used by unipen.py.
DIR/words/  SCOWL 2020.12.07, English word lists under permissive notices (its Copyright file is
            kept beside them). Used by lm.py for the reading's word list.

Nothing fetched here is part of Grimoire or goes into its repository. A font file is checked
against its pinned SHA-256 and refused when it differs. So is a book (BOOKS), so that every
rebuild of the language model and every training run reads the same text: a book whose bytes
changed at its source is not written, and the run stops, naming it and saying how it differs (its
size and SHA-256, and whether its own text changed or only the header or license around it). The
books in DATA/text are checked on every run, a file there that is not a pinned book included, and
whatever reads them checks them first: lm.py, and data.py for the training sources and the test
sets that write them (data.pinned_books), so a book changed or added after a fetch stops train.py,
evaluate.py and lm.py alike. The SCOWL archive is checked by its SHA-256, unpacked into
a folder that takes its name only when complete, and the unpacked lists are checked against their
own pin (SCOWL_FILES) on every run, as lm.py does before it reads them.
"""

import argparse
import hashlib
import io
import os
import re
import shutil
import sys
import tarfile
import time
import urllib.request
import zipfile

FONTS_COMMIT = "8c71f2d9e1a5292047bb88e5595a766241b82cc6"
FONTS_URL = "https://gitlab.com/oskay/svg-fonts/-/raw/" + FONTS_COMMIT + "/fonts/"
BOOK_URL = "https://www.gutenberg.org/cache/epub/%d/pg%d.txt"
UJI_URL = "https://archive.ics.uci.edu/static/public/177/uji+pen+characters+version+2.zip"
UJI_ZIP = "0881b522911b99d9922820289441b50fd3d307f71cd7f9cc70e86872424a5f90"
UJI_TXT = "cc56f72f8477e763dd06a44746ba05a679e9232468aac93b3a7aad46a0300d61"
# Zenodo record 1195803 (DOI 10.5281/zenodo.1195803); Zenodo lists its MD5 as 1f9037c57b92592a79caa2c34ab82fdc.
UNIPEN_URL = "https://zenodo.org/api/records/1195803/files/unipen-CDROM-train_r01_v07.tgz/content"
UNIPEN_TGZ = "unipen-CDROM-train_r01_v07.tgz"
UNIPEN_SHA = "7be855532b981c73973764e2fec196ffd0b910c0fb672144d8976e8ba9c0c22a"
SCOWL_URL = "https://downloads.sourceforge.net/project/wordlist/SCOWL/2020.12.07/scowl-2020.12.07.tar.gz"
SCOWL_TGZ = "5587667caa20c4891390c2d42dbb4d5c4c3f41bee77af1457ece3ba23fb859cc"
SCOWL_DIR = "scowl-2020.12.07"
# What is kept of the archive (Copyright and final/), as files_digest measures it.
SCOWL_FILES = "44cc0007abd24befec065fdfee0bb71e04a7a2194ba548f321f889550db8a4f2"

FONTS = [
    ("EMS/EMSAllure.svg", "EMSAllure.svg", "d9ef1032a2059d3b90189b9cacc26124812962503d6e7bdfe8b09b09904ce379"),
    ("EMS/EMSBird.svg", "EMSBird.svg", "2090f97581033fccc736941f4b5ceeaea706ecf2082a3602c720bcd53545d5d2"),
    ("EMS/EMSBirdSwashCaps.svg", "EMSBirdSwashCaps.svg", "24bde6f838d7303c0209b3f6a60a208a2fe81a62baf4fd4032cd9121f72bebd4"),
    ("EMS/EMSBrush.svg", "EMSBrush.svg", "77738f622b5c448a47a4b61ccb4c7680a65cfc77667fa8bc360e389211a9fa59"),
    ("EMS/EMSCapitol.svg", "EMSCapitol.svg", "3ba810c9fe9263db03c9552269042a8e7ee265db3266432f1de23d02d51bcfc5"),
    ("EMS/EMSCasualHand.svg", "EMSCasualHand.svg", "e8c64afb9739ff78b3cd0ae1bfb95d21fb1077eda569e0eef5d262b64da38041"),
    ("EMS/EMSDecorousScript.svg", "EMSDecorousScript.svg", "131fc9b7cead71f7a907aa793b7a862be2acef041209e7a2dedc233a2d53ebfc"),
    ("EMS/EMSDelight.svg", "EMSDelight.svg", "c872917c15d9ac4a54a13eba4ce30cc134f50f4a11fbff1945a7de755b39b488"),
    ("EMS/EMSDelightSwashCaps.svg", "EMSDelightSwashCaps.svg", "a838a54a5d0e861686ac723594c50b55f8ece8cdabc215658f66ce2f16ff82fe"),
    ("EMS/EMSElfin.svg", "EMSElfin.svg", "ba925a941a1f329fbb194b5bfd435fb1cf5aa342e44f06579ec04105b6a30a22"),
    ("EMS/EMSFelix.svg", "EMSFelix.svg", "6bfa39a9d89ebd015b4319cff0b2aedaba40a5271fb4734c8295555c460de005"),
    ("EMS/EMSHerculean.svg", "EMSHerculean.svg", "61f138ab57323291e5414a92d8804ae5842b990563ff915253144cd35fd0bbbf"),
    ("EMS/EMSInvite.svg", "EMSInvite.svg", "e99ca4e993eec003df11a67423b379376ef16372fb3fa2c74c8c737d5eba5f6d"),
    ("EMS/EMSLeague.svg", "EMSLeague.svg", "e7f473eeea1a6cea5b760d22ac87db49f4ebe13914c4214f7f0b23a57bcf2e01"),
    ("EMS/EMSLittlePrincess.svg", "EMSLittlePrincess.svg", "9162c49dc6ff71c2c98c93e1a864c76744f6ed5ae993fce81c45b97773912310"),
    ("EMS/EMSNeato.svg", "EMSNeato.svg", "5a92022a654b5795cc884b803d167dc30af18f2ec83a5cb4839fd93e30b268a9"),
    ("EMS/EMSNixish.svg", "EMSNixish.svg", "418b9986220ebce947396af4f918d20266cd42d22d4d141fdd52c8ea20980ec6"),
    ("EMS/EMSNixishItalic.svg", "EMSNixishItalic.svg", "52c7b1d7c8dbafa95ebf867f4973c8ffaa991b626adbcc9c3d31f4ca663c115a"),
    ("EMS/EMSOsmotron.svg", "EMSOsmotron.svg", "f123a79e1aeac310be89b511ab2f224d1f2866ca0074018494c7a0b188f346fd"),
    ("EMS/EMSPancakes.svg", "EMSPancakes.svg", "89801412f013128c27179bc1bc0eb686ab3bdb8825280e53ecda55a55ad46c02"),
    ("EMS/EMSPepita.svg", "EMSPepita.svg", "bd0898beee64a296202e12a4772c364c633644e31ef87abde30d51e8b993cfa5"),
    ("EMS/EMSQwandry.svg", "EMSQwandry.svg", "d493463e522d39926da760123494516dc05d419c919b9b9dfea8ff9f41532b2f"),
    ("EMS/EMSReadability.svg", "EMSReadability.svg", "f922afa80fdab77ddc8f960d8ce32ebba907aa483c3d8c661676fe0bed942094"),
    ("EMS/EMSReadabilityItalic.svg", "EMSReadabilityItalic.svg", "359ba4fbc35a6ea709b2e4b46f2060bd4a024227d9988dfc3dc180178d582028"),
    ("EMS/EMSSociety.svg", "EMSSociety.svg", "191f6a4f7aedfd02d98e2dadcad1518bb2fefb2b91e658b596230c8bdf35568c"),
    ("EMS/EMSSwiss.svg", "EMSSwiss.svg", "e899a4b7bca4c9321d0b3da76e5e399ae9c404a16024f671d65d13d6bf1eb417"),
    ("EMS/EMSTech.svg", "EMSTech.svg", "6da30b0e44022a07043204f6936ba929a3cf756609921a48ce1a7309a5270775"),
    ("Hershey/HersheySans1.svg", "HersheySans1.svg", "998705d56cf5148e5b6ef8149801edda3e594ff778f65c84e97977e809db5ed3"),
    ("Hershey/HersheyScript1.svg", "HersheyScript1.svg", "26854b00c2147c2a0a27dba488d7a696db581603ff43f4b85f07b435246d473f"),
    ("Hershey/TwinSans.svg", "TwinSans.svg", "38374ea44743db322e67e4afda8bc7d6417e567d5737b7d8260531f7d62609c5"),
    ("EMS/OFL.txt", "OFL-EMS.txt", "ca122f3bda0154f692817450168cb650a7fc59ef96c93582acd2e7a744d464d3"),
]

# The books, pinned: a book whose bytes differ from its pin is refused, never kept. Each is its
# Project Gutenberg number and title, the file's size in bytes and SHA-256, and the SHA-256 of the
# book's own text (book_text: the bytes between its start and end lines, the part text.py reads),
# which only says how a refused file differs. The pins are the copies every model so far was
# trained on (fetched on 2026-12-11; Project Gutenberg served the same bytes on 2026-12-15).
BOOKS = [
    (11, "Alice's Adventures in Wonderland", 174311,
     "01b38ea4c710a84bc18d0bd41271a5a1a92b94e97b2812f4dece97d4a694725e",
     "5a620f40069384b5ac670a00a675102d43b16b37b5ebbdb4d089b050e90c3a2b"),
    (35, "The Time Machine", 204384,
     "2892e919000e17c83e1dac51b30f4675db50536b644d7579fe8a89bb399a9bdc",
     "38b515d1ba52feda95ee304b4af6cb9b681efeffaf9c5f23a6b5b3240c1b6f3a"),
    (36, "The War of the Worlds", 366624,
     "8417469e3ab664749f7b36ebb85799075818207b0380b54c27d07d592a44117d",
     "31dacbf62835bc5c4b427682867b926633983ab6062390c64fc23aa69ff1f2b9"),
    (43, "The Strange Case of Dr Jekyll and Mr Hyde", 163495,
     "b43448a88391591f9cf82b25553df00faf47a2752a873185fcdd1156eebdb990",
     "34a2535045b5ed603b20e1e771c6454e9cf454eecf65ffc832371511c8b8d6c5"),
    (74, "The Adventures of Tom Sawyer", 434357,
     "74d77384b123a6360db9ab58463cff8b38df8525fbdc6000c81ee388e1f3cf10",
     "dad5c125394c966477a4ad71839d83841f94b46442d0e3cd0fb3ec2f181c71b3"),
    (76, "Adventures of Huckleberry Finn", 622460,
     "d617a37aa7ae1e1a93dcde2634db2bccb86824e31e29a55230bdbf77d6872d59",
     "dcb535c1e2652a8a4a941e58129848b30b0d1ef2810956e589703be52d9d5cf0"),
    (84, "Frankenstein", 448885,
     "2b97b7f8aad508649481d8dd4f6b54f9b965ddb3ba634e9151c815f537b49e42",
     "cc490544fc45a8f1b11fd609f6a8ad54a390b5c313e931ccea7bac73bd2af657"),
    (98, "A Tale of Two Cities", 807197,
     "d54c2b80d40a40b982cd88852c6180bb944d95acdb028af3d0e01a1750681784",
     "06373c2779c849a6a989e38876886f518089e9d0b328208d37664ac9adcce78f"),
    (120, "Treasure Island", 399873,
     "5bc08275eacea8640b1aa185c645283bb8c564d7b23df6b03437d229b4fc6ebd",
     "cb70004380e7ca90dd0a7e18054ad19c601a9c9c21da29c52f838b8c9707686b"),
    (174, "The Picture of Dorian Gray", 465814,
     "38f36b510417177aa87a6a24c968e3ec63a447b7df36a9c1a7c5a3f2d9e51547",
     "a7e923becd866af13ac357761f033049317556b244efe2b4e7b41fdba6bd30d2"),
    (205, "Walden", 667957,
     "2d9a76a2e3e8195c69430516ebd33c4d0757a53ad432ff6186b7b794e6fe99f9",
     "063c203d1d1ffa12627b092c69e4372edc7531ad01514ebf029b8efe62c81573"),
    (219, "Heart of Darkness", 237074,
     "1bcdf0a1ac611dd6b70a20d100a07085754da4e90a949d6031717b86cd6d020a",
     "b3047746301542f46749472e483e11a41aaac18f1ececa14e058687ea5c3424b"),
    (345, "Dracula", 890348,
     "96cd16eacdbfebae8fdda5591f66e0cc8ee76be18e0cd1aca02bc00615782d28",
     "be50c0bd3279407780aa8fcbf2a4fddae69bc39164395dd70ddda0b83b38f16c"),
    (768, "Wuthering Heights", 693819,
     "e533fe750589f0421d5d744576315f5c2b9b0d69e981179ea0551bbf134c5e02",
     "808077b29a36d9d61d45c7882570a8f518ecdafeb1a71c641d34721190035a6a"),
    (1228, "On the Origin of Species", 970611,
     "362142cb7c6f90850477520cfe2a62fe423ae92ea8eb6d9cd8b30ddb39de60b9",
     "fbc9910e9aab84d1dd0e905c296e3d668ad490de0daadf7b81686481aa67b929"),
    (1260, "Jane Eyre", 1084803,
     "13414dee2951c3ee731d76d2ffd822016b2479c892162760c5d0eb2aa5fa7631",
     "f59602ca52458df43fae4787b0a6d8ee885f59ef62416de89dedd390d17f6b22"),
    (1342, "Pride and Prejudice", 772386,
     "3f6bb9d6f78e0293b56acd4714dd68cb7d6d1d293402031ce9d5a216bcaf9d75",
     "c2004a637fe07d0a26a3a9fe36d63122cc0fff9386a35462989e8897ec51cbe1"),
    (1400, "Great Expectations", 1058204,
     "9a637118af8e953e9764ec603d9b0a032883384d465acac2e27966a80cf1c6f8",
     "8f5b310f280e38c1702fc258715c7426a2587bb290c17785eb544a0803ec4779"),
    (1661, "The Adventures of Sherlock Holmes", 607606,
     "922e2a12ccb43a4c9544c260b2166c6ad2097aeb5957faeee113f173bb857cd0",
     "c2baed9d523cc3dd541bdd34564e06ff27caeb8e2330e1513f74466b177eb80b"),
    (2701, "Moby Dick", 1276315,
     "b5e88b71a1cda068e9ab1d94344c9d932338ba6da1a66def97a1aecd9cfcc87d",
     "f7a552a7159d3ce557d5c03b2ac56d15971ed95e4b1f00996287b860d14ade9a"),
    (64317, "The Great Gatsby", 306553,
     "ce760ec377accd352b41bb8f64504a72d7aa18ab3afb42ded2b56cecacf29e35",
     "20b7e308df51243454bc7f40cb722d417dbb63e17e6c8a6e70238978e3be32d5"),
]


def get(url):
    req = urllib.request.Request(url, headers={"User-Agent": "fetch_data.py (a data fetch script)"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return r.read()


_START = re.compile(rb"^\*\*\* ?START OF.*$", re.M)       # text.py's start and end lines, on bytes
_END = re.compile(rb"^\*\*\* ?END OF.*$", re.M)


def book_text(body):
    """A book file's own text, as bytes: what lies between the publisher's start and end lines, the
    span text.read_book reads, or the whole file when either line is missing."""
    a, b = _START.search(body), _END.search(body)
    return body[a.end():b.start()] if a and b else body


def book_change(pin, body):
    """None when body is the pinned book's file (pin: a BOOKS entry), else how it differs, in words."""
    _, title, size, sha, own = pin
    got = hashlib.sha256(body).hexdigest()
    if got == sha:
        return None
    said = "%s: %d bytes, SHA-256 %s; pinned: %d bytes, SHA-256 %s. Its own text (between the start and " \
        "end lines) " % (title, len(body), got, size, sha)
    if hashlib.sha256(book_text(body)).hexdigest() == own:
        said += "is the pinned text: only the header or license around it differs."
    else:
        said += "differs."
    m = re.search(rb"Most recently updated: *([^\r\n]*)", body)
    if m and m.group(1).strip():
        said += " The file says it was most recently updated %s." % m.group(1).strip().decode("ascii", "replace")
    return said


def check_books(folder):
    """{file name: what is wrong} for the books in folder: a pinned book that is missing or is not
    its pinned file, and a .txt file that is not a pinned book. Empty when every book is its pin."""
    wrong = {}
    for pin in BOOKS:
        name = "pg%d.txt" % pin[0]
        path = os.path.join(folder, name)
        if not os.path.exists(path):
            wrong[name] = "%s: missing; run fetch_data.py" % path
            continue
        with open(path, "rb") as f:
            change = book_change(pin, f.read())
        if change:
            wrong[name] = "%s is not the pinned book; remove it and run fetch_data.py again. %s" % (path, change)
    pinned = {"pg%d.txt" % b[0] for b in BOOKS}
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if name.endswith(".txt") and name not in pinned:
            wrong[name] = "%s is not a pinned book (fetch_data.BOOKS); remove it" % os.path.join(folder, name)
    return wrong


def fetch_books(folder, fetch=get, pause=1.0):
    """The pinned books into folder. A book not there is fetched and written only when it is its
    pinned file; then every book there is checked. Stops (SystemExit) naming each book that is not
    its pin and how it differs, after fetching the others."""
    os.makedirs(folder, exist_ok=True)
    refused = {}
    for pin in BOOKS:
        num = pin[0]
        path = os.path.join(folder, "pg%d.txt" % num)
        if os.path.exists(path):
            continue
        body = fetch(BOOK_URL % (num, num))
        time.sleep(pause)
        change = book_change(pin, body)
        if change:
            refused["pg%d.txt" % num] = ("pg%d.txt refused, not written: the copy at %s is not the pinned book. %s"
                                         % (num, BOOK_URL % (num, num), change))
            continue
        with open(path + ".part", "wb") as f:
            f.write(body)
        os.replace(path + ".part", path)
    wrong = check_books(folder)
    wrong.update(refused)
    if wrong:
        sys.exit("\n".join(wrong.values()) + "\n%d of the books are not as pinned. A book is pinned so that every "
                 "rebuild reads the same text; to take a changed one, check what changed and pin its new size and "
                 "digests in fetch_data.BOOKS." % len(wrong))


def files_digest(files):
    """A SHA-256 over (relative path, bytes) pairs: each path and its bytes' SHA-256, by path."""
    h = hashlib.sha256()
    for rel, body in sorted(files):
        h.update(("%s %s\n" % (rel, hashlib.sha256(body).hexdigest())).encode())
    return h.hexdigest()


def scowl_kept(name):
    """The path under SCOWL_DIR of an archive member that is kept (Copyright, final/*), or None."""
    parts = name.split("/")
    if parts[0] == SCOWL_DIR and (parts[1:] == ["Copyright"] or (len(parts) == 3 and parts[1] == "final")):
        return "/".join(parts[1:])
    return None


def scowl_digest(folder):
    """files_digest of every file under the unpacked lists' folder (DATA/words/SCOWL_DIR)."""
    files = []
    for d, _, names in os.walk(folder):
        for n in names:
            p = os.path.join(d, n)
            files.append((os.path.relpath(p, folder).replace(os.sep, "/"), open(p, "rb").read()))
    return files_digest(files)


def fetch_scowl(data):
    """SCOWL's Copyright and lists, unpacked into DATA/words/SCOWL_DIR and checked against the pin."""
    folder = os.path.join(data, "words", SCOWL_DIR)
    if not os.path.isdir(folder):
        body = get(SCOWL_URL)
        if hashlib.sha256(body).hexdigest() != SCOWL_TGZ:
            sys.exit("the SCOWL archive is not the pinned file, refused")
        part = folder + ".part"
        shutil.rmtree(part, ignore_errors=True)
        with tarfile.open(fileobj=io.BytesIO(body), mode="r:gz") as tar:
            for m in tar.getmembers():
                rel = scowl_kept(m.name) if m.isfile() else None
                if rel:
                    path = os.path.join(part, *rel.split("/"))
                    os.makedirs(os.path.dirname(path), exist_ok=True)
                    with open(path, "wb") as f:
                        f.write(tar.extractfile(m).read())
        os.replace(part, folder)
    if scowl_digest(folder) != SCOWL_FILES:
        sys.exit("%s: not the pinned word lists; remove it and run again" % folder)


def fetch_unipen(data):
    """The UNIPEN release, unpacked into DATA/unipen/unipen/, and TERMS.txt beside it."""
    import re
    import tarfile
    folder = os.path.join(data, "unipen")
    os.makedirs(folder, exist_ok=True)
    tgz = os.path.join(folder, UNIPEN_TGZ)
    if not os.path.exists(tgz):
        body = get(UNIPEN_URL)
        if hashlib.sha256(body).hexdigest() != UNIPEN_SHA:
            sys.exit("the UNIPEN archive is not the pinned file, refused")
        with open(tgz, "wb") as f:
            f.write(body)
    h = hashlib.sha256()
    with open(tgz, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    if h.hexdigest() != UNIPEN_SHA:
        sys.exit("%s: not the pinned file; remove it and run again" % tgz)
    cdrom = os.path.join(folder, "unipen", "CDROM")
    if not os.path.isdir(os.path.join(cdrom, "train_r01_v07")):
        with tarfile.open(tgz) as t:
            t.extractall(folder, filter="data")
    readme = open(os.path.join(cdrom, "CDROM-README"), encoding="latin-1").read()
    conditions = open(os.path.join(cdrom, "unipen-conditions-of-use.html"), encoding="latin-1").read()
    conditions = re.sub(r"<[^>]+>", "", conditions)
    conditions = re.sub(r"\n[ \t]*\n(?:[ \t]*\n)+", "\n\n", conditions).strip()
    with open(os.path.join(folder, "TERMS.txt"), "w") as f:
        f.write("UNIPEN train_r01_v07, the International Unipen Foundation, December 1999.\n"
                "Fetched from %s\n(Zenodo record 1195803, DOI 10.5281/zenodo.1195803. The record's license "
                "field reads cc-by-4.0; the release carries its own notice and conditions of use, below.)\n"
                "SHA-256 of the archive: %s\n\n"
                "== The release's notice (unipen/CDROM/CDROM-README) ==\n\n%s\n\n"
                "== The release's conditions of use (unipen/CDROM/unipen-conditions-of-use.html) ==\n\n%s\n"
                % (UNIPEN_URL, UNIPEN_SHA, readme.split("Contents of the CDROM")[0].strip(), conditions))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--data", required=True)
    ap.add_argument("--unipen", action="store_true", help="also UNIPEN train_r01_v07 (about 156 MB)")
    a = ap.parse_args()
    fonts = os.path.join(a.data, "fonts")
    os.makedirs(fonts, exist_ok=True)
    for src, name, sha in FONTS:
        path = os.path.join(fonts, name)
        if not os.path.exists(path):
            body = get(FONTS_URL + src)
            if hashlib.sha256(body).hexdigest() != sha:
                sys.exit("%s: not the pinned file, refused" % name)
            with open(path, "wb") as f:
                f.write(body)
        elif hashlib.sha256(open(path, "rb").read()).hexdigest() != sha:
            sys.exit("%s: not the pinned file; remove it and run again" % path)
    fetch_books(os.path.join(a.data, "text"))
    uji = os.path.join(a.data, "uji")
    os.makedirs(uji, exist_ok=True)
    path = os.path.join(uji, "ujipenchars2.txt")
    if not os.path.exists(path):
        body = get(UJI_URL)
        if hashlib.sha256(body).hexdigest() != UJI_ZIP:
            sys.exit("the UJI archive is not the pinned file, refused")
        with open(path, "wb") as f:
            f.write(zipfile.ZipFile(io.BytesIO(body)).read("ujipenchars2.txt"))
    if hashlib.sha256(open(path, "rb").read()).hexdigest() != UJI_TXT:
        sys.exit("%s: not the pinned file; remove it and run again" % path)
    fetch_scowl(a.data)
    print("fonts: %d files, books: %d files, UJI characters: 1 file, SCOWL word lists"
          % (len(FONTS), len(BOOKS)))
    if a.unipen:
        fetch_unipen(a.data)
        print("UNIPEN train_r01_v07: %s, terms in TERMS.txt" % os.path.join(a.data, "unipen"))


if __name__ == "__main__":
    main()
