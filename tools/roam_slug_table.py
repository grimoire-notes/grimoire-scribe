"""The two Unicode tables rust/src/roamid.rs's slug needs (Grimacs, issue #492), from Python's unicodedata.

org-roam names a new node's file with a slug of its title (org-roam-node-slugify): NFD; 21 combining marks taken
out; NFC; every character that is not alphanumeric (Emacs's [:alnum:]) made `_`. Grimoire has no Unicode crate, so
this script writes the tables once, and roamid.rs carries them between its BEGIN and END marker lines:

- SLUG_MARKS: each character whose NFD holds one of the 21 marks, with its NFC once they are taken out (0 when
  nothing is left: a listed mark, or a mark that decomposes to listed ones). 674 precomposed characters and the 21
  marks themselves. Characters above U+FFFF are in SLUG_MARKS_ASTRAL.
- SLUG_ALNUM: the ranges of characters Emacs's [:alnum:] takes outside ASCII: general categories L*, M*, Nd and Nl
  (Emacs's alphanumericp, character.c).

Run with `python3 -I tools/roam_slug_table.py` to print the block; `--write rust/src/roamid.rs` puts it in place,
`--check rust/src/roamid.rs` exits 1 when the file's block is not what this Python makes.
"""
import sys
import unicodedata

MARKS = [0x300, 0x301, 0x302, 0x303, 0x304, 0x306, 0x307, 0x308, 0x309, 0x30A, 0x30B, 0x30C, 0x31B, 0x323, 0x324,
         0x325, 0x327, 0x32D, 0x32E, 0x330, 0x331]
BEGIN = '// BEGIN tools/roam_slug_table.py'
END = '// END tools/roam_slug_table.py'


def chars():
    return (c for c in range(0x110000) if not 0xD800 <= c <= 0xDFFF)


def mark_table():
    marks = set(MARKS)
    out = []
    for c in chars():
        d = unicodedata.normalize('NFD', chr(c))
        if any(ord(x) in marks for x in d):
            r = unicodedata.normalize('NFC', ''.join(x for x in d if ord(x) not in marks))
            if len(r) > 1:
                raise SystemExit(f'U+{c:04X} leaves more than one character: {r!r}')
            out.append((c, ord(r) if r else 0))
    return out


def alnum_ranges():
    out = []
    start = None
    for c in range(0x80, 0x110001):
        cat = '' if c > 0x10FFFF or 0xD800 <= c <= 0xDFFF else unicodedata.category(chr(c))
        yes = cat[:1] in ('L', 'M') or cat in ('Nd', 'Nl')
        if yes and start is None:
            start = c
        elif not yes and start is not None:
            out.append((start, c - 1))
            start = None
    return out


def block():
    marks = mark_table()
    bmp = [(c, r) for c, r in marks if c <= 0xFFFF and r <= 0xFFFF]
    astral = [(c, r) for c, r in marks if (c, r) not in bmp]
    rng = alnum_ranges()
    lines = [BEGIN + f' (Unicode {unicodedata.unidata_version}; do not edit by hand)',
             f'/// ({len(marks) - len(MARKS)} precomposed characters and the {len(MARKS)} marks) a character, '
             'and what is left of it without the marks (0: nothing).',
             f'const SLUG_MARKS: [(u16, u16); {len(bmp)}] = [']
    for i in range(0, len(bmp), 8):
        lines.append('    ' + ' '.join(f'(0x{c:04X}, 0x{r:04X}),' for c, r in bmp[i:i + 8]))
    lines.append('];')
    lines.append(f'const SLUG_MARKS_ASTRAL: [(u32, u32); {len(astral)}] = [' +
                 ' '.join(f'(0x{c:05X}, 0x{r:05X}),' for c, r in astral) + '];')
    lines.append('/// Emacs\'s [:alnum:] past ASCII (categories L*, M*, Nd, Nl): first and last of each range.')
    lines.append(f'const SLUG_ALNUM: [(u32, u32); {len(rng)}] = [')
    for i in range(0, len(rng), 6):
        lines.append('    ' + ' '.join(f'(0x{a:05X}, 0x{b:05X}),' for a, b in rng[i:i + 6]))
    lines.append('];')
    lines.append(END)
    return '\n'.join(lines) + '\n'


def splice(text, new):
    a = text.index(BEGIN)
    a = text.rindex('\n', 0, a) + 1 if '\n' in text[:a] else 0
    b = text.index(END)
    b = text.index('\n', b) + 1
    return text[:a] + new + text[b:]


def main():
    args = sys.argv[1:]
    new = block()
    if not args:
        sys.stdout.write(new)
        return 0
    if len(args) != 2 or args[0] not in ('--write', '--check'):
        print(__doc__)
        return 2
    with open(args[1], encoding='utf-8') as f:
        text = f.read()
    out = splice(text, new)
    if args[0] == '--check':
        if out != text:
            print(f'{args[1]}: the slug tables are not what this Python makes (Unicode {unicodedata.unidata_version})')
            return 1
        return 0
    with open(args[1], 'w', encoding='utf-8') as f:
        f.write(out)
    return 0


if __name__ == '__main__':
    sys.exit(main())
