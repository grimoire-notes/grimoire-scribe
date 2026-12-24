//! Typed text in a notebook's PDF (Rust only, issue #405; docs/DESIGN.md, Typed text in the PDF). A page of the PDF is
//! its picture. What is typed on the page lies over the picture once more, as text nobody sees (text rendering mode 3),
//! each word as wide as it is drawn: a reader finds, selects and copies it where it stands. The web addresses its links
//! go to are links of the PDF's page.
//!
//! - **One font without shapes** for all of it, in the file once and only where something is typed: two empty glyphs, a
//!   letter's number the order it first came in (PdfLetters), and a table from the numbers back to the letters, so
//!   nothing depends on what faces a reader has, and any alphabet is found.
//! - The words are those the page shows (TextBoxLayout::runs): no marks, a link by its words, nothing past a box's end.

use crate::notelink::LinkTo;
use crate::prelude::*;
use std::collections::HashMap;

/// Letters of a line where the page shows them: a word and the white space after it.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub text: String,
    /// page px: where the word starts and ends (the white space, where there is no word), and the baseline
    pub x0: i32,
    pub xw: i32,
    pub base: i32,
    /// the letters' em
    pub em: f32,
}

/// What a page of the PDF has of the page's typed text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageTyped {
    /// box by box from the top of the page, in the order they are read
    pub runs: Vec<TextRun>,
    /// the web addresses its links go to, a rectangle for each line a link is on
    pub webs: Vec<(String, Rect)>,
}

pub fn page_typed(p: &Page, dpi: f32) -> PageTyped {
    let mut out = PageTyped::default();
    for b in crate::textfind::from_the_top(page_text(p)) {
        let Some(l) = page_text_layout_plain(p, b.id, dpi) else { continue };
        out.runs.extend(l.runs());
        let links = text_links(&b.text);
        for at in l.links() {
            let Some(LinkTo::Web(u)) = links.get(at.nth).map(|l| &l.at.to) else { continue };
            if let Some(u) = web_address(u) {
                out.webs.extend(at.rects.iter().map(|r| (u.clone(), *r)));
            }
        }
    }
    out
}

/// The address a link of the PDF names: http, https (as a web link a PDF brings is taken, weblinks.rs) or mailto, letters
/// outside ASCII as a browser sends them. None: the words stay words.
fn web_address(u: &str) -> Option<String> {
    let mut s = String::with_capacity(u.len());
    for c in u.chars() {
        if c.is_ascii() {
            s.push(c);
        } else {
            c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| s.push_str(&format!("%{b:02X}")));
        }
    }
    let plain = |s: &str| s.len() <= WEBLINK_ADDRESS_MAX && s.bytes().all(|c| (0x21..=0x7e).contains(&c) && c != b'\\');
    let mail = s.get(..7).is_some_and(|m| m.eq_ignore_ascii_case("mailto:")) && plain(&s);
    (mail || weblinks_address_ok(s.as_bytes())).then_some(s)
}

/// How wide the font says each letter is, in thousandths of the em: what the words are stretched from. A space is half as
/// wide.
const LETTER: i32 = 500;
/// The most letters a font can number.
const LETTERS_MAX: usize = 0xFFFF;
/// The objects of the font: itself, its one descendant, the descriptor, the file, which glyph a number is, the table back
/// to the letters.
pub const PDF_FONT_OBJECTS: i32 = 6;

/// The letters of a PDF's typed text, numbered from 1 as they come.
#[derive(Default)]
pub struct PdfLetters {
    number: HashMap<u32, usize>,
    letters: Vec<char>,
}

impl PdfLetters {
    pub fn is_empty(&self) -> bool {
        self.letters.is_empty()
    }
    fn number(&mut self, c: char) -> usize {
        let c = if c == '\t' { ' ' } else { c };
        if let Some(&n) = self.number.get(&(c as u32)) {
            return n;
        }
        if self.letters.len() >= LETTERS_MAX {
            return 0;
        }
        self.letters.push(c);
        let n = self.letters.len();
        self.number.insert(c as u32, n);
        n
    }
    /// The runs as a part of a page's content (the font is its /T0), the page `ph` points tall.
    pub fn show(&mut self, runs: &[TextRun], dpi: f32, ph: f32, out: &mut Buf) {
        let s = 72.0 / dpi;
        let (mut em, mut wide) = (0.0f32, 0.0f32);
        buf_printf!(out, "BT 3 Tr\n");
        for r in runs {
            let size = r.em * s;
            let n = r.text.trim_end().chars().count() as f32;
            let own = if n > 0.0 { n } else { r.text.chars().count() as f32 / 2.0 } * size * LETTER as f32 / 1000.0;
            if r.xw <= r.x0 || own <= 0.0 {
                continue;
            }
            let w = 100.0 * (r.xw - r.x0) as f32 * s / own;
            if size != em {
                buf_printf!(out, "/T0 %.2f Tf ", size);
                em = size;
            }
            if w != wide {
                buf_printf!(out, "%.2f Tz ", w);
                wide = w;
            }
            buf_printf!(out, "1 0 0 1 %.2f %.2f Tm <", r.x0 as f32 * s, ph - r.base as f32 * s);
            for c in r.text.chars() {
                buf_printf!(out, "%04X", self.number(c) as i32);
            }
            buf_printf!(out, "> Tj\n");
        }
        buf_printf!(out, "ET\n");
    }
    /// The font's object number k of PDF_FONT_OBJECTS, the first of them object `first`: what is between `obj` and
    /// `endobj`.
    pub fn font_object(&self, k: i32, first: i32, out: &mut Buf) {
        match k {
            0 => {
                buf_printf!(
                    out,
                    "<< /Type /Font /Subtype /Type0 /BaseFont /GrimoireTyped /Encoding /Identity-H /DescendantFonts [%d 0 R] /ToUnicode %d 0 R >>\n",
                    first + 1,
                    first + 5
                );
            }
            1 => {
                buf_printf!(
                    out,
                    "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /GrimoireTyped /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor %d 0 R /DW %d /CIDToGIDMap %d 0 R",
                    first + 2,
                    LETTER,
                    first + 4
                );
                if let Some(n) = self.number.get(&(' ' as u32)) {
                    buf_printf!(out, " /W [%d [%d]]", *n as i32, LETTER / 2);
                }
                buf_printf!(out, " >>\n");
            }
            2 => {
                buf_printf!(
                    out,
                    "<< /Type /FontDescriptor /FontName /GrimoireTyped /Flags 5 /FontBBox [0 %d %d %d] /ItalicAngle 0 /Ascent %d /Descent %d /CapHeight 700 /StemV 80 /FontFile2 %d 0 R >>\n",
                    -FONT_DOWN,
                    LETTER,
                    FONT_UP,
                    FONT_UP,
                    -FONT_DOWN,
                    first + 3
                );
            }
            3 => {
                buf_printf!(out, "<< /Length %d /Length1 %d >>\nstream\n", FONT.len() as i32, FONT.len() as i32);
                buf_append(out, &FONT);
                buf_printf!(out, "\nendstream\n");
            }
            4 => {
                // (every letter is glyph 1; no letter has number 0)
                buf_printf!(out, "<< /Length %d >>\nstream\n", 2 * self.letters.len() as i32 + 2);
                buf_append(out, &[0, 0]);
                self.letters.iter().for_each(|_| {
                    buf_append(out, &[0, 1]);
                });
                buf_printf!(out, "\nendstream\n");
            }
            _ => {
                let mut t = Buf::default();
                buf_printf!(
                    &mut t,
                    "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n"
                );
                for (i, part) in self.letters.chunks(100).enumerate() {
                    buf_printf!(&mut t, "%d beginbfchar\n", part.len() as i32);
                    for (j, c) in part.iter().enumerate() {
                        buf_printf!(&mut t, "<%04X> <", (i * 100 + j + 1) as i32);
                        for u in c.encode_utf16(&mut [0; 2]) {
                            buf_printf!(&mut t, "%04X", *u as i32);
                        }
                        buf_printf!(&mut t, ">\n");
                    }
                    buf_printf!(&mut t, "endbfchar\n");
                }
                buf_printf!(&mut t, "endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
                buf_printf!(out, "<< /Length %d >>\nstream\n", t.data.len() as i32);
                buf_append(out, &t.data);
                buf_printf!(out, "endstream\n");
            }
        }
    }
}

// ---- the font file ----

/// How far the letters go over and under the baseline, thousandths of the em: how tall a reader marks them.
const FONT_UP: i32 = 860;
const FONT_DOWN: i32 = 280;

const UP: [u8; 2] = (FONT_UP as i16).to_be_bytes();
const DOWN: [u8; 2] = (-FONT_DOWN as i16).to_be_bytes();
const WIDE: [u8; 2] = (LETTER as i16).to_be_bytes();

/// The least TrueType file a reader takes as a font of a PDF: glyph 0 and one more, both empty.
#[rustfmt::skip]
const FONT_TABLES: [(&[u8; 4], &[u8]); 6] = [
    (b"glyf", &[0; 4]),
    // version, revision, the whole file's sum (put in below), the magic number, flags, 1000 units an em, made and
    // changed, the box, no style, 8 px at least, left to right, short offsets
    (b"head", &[
        0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x5F, 0x0F, 0x3C, 0xF5, 0, 0, 0x03, 0xE8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, DOWN[0], DOWN[1], WIDE[0], WIDE[1], UP[0], UP[1], 0, 0, 0, 8, 0, 2, 0, 0, 0, 0,
    ]),
    // version, up, down, no gap, the widest; an upright caret; one width for all
    (b"hhea", &[
        0, 1, 0, 0, UP[0], UP[1], DOWN[0], DOWN[1], 0, 0, WIDE[0], WIDE[1], 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 1,
    ]),
    (b"hmtx", &[WIDE[0], WIDE[1], 0, 0, 0, 0]),
    (b"loca", &[0; 6]),
    // version, two glyphs, no points; two zones
    (b"maxp", &[0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
];

const fn padded(n: usize) -> usize {
    n.div_ceil(4) * 4
}

const FONT_LEN: usize = {
    let (mut n, mut i) = (12 + 16 * FONT_TABLES.len(), 0);
    while i < FONT_TABLES.len() {
        n += padded(FONT_TABLES[i].1.len());
        i += 1;
    }
    n
};

/// The file's sum of 32-bit numbers from `at` on, `len` bytes (padded with zeros).
const fn sum(f: &[u8; FONT_LEN], at: usize, len: usize) -> u32 {
    let (mut s, mut i) = (0u32, at);
    while i < at + len {
        s = s.wrapping_add(u32::from_be_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]));
        i += 4;
    }
    s
}

const fn put(f: &mut [u8; FONT_LEN], at: usize, b: &[u8]) {
    let mut i = 0;
    while i < b.len() {
        f[at + i] = b[i];
        i += 1;
    }
}

static FONT: [u8; FONT_LEN] = {
    let mut f = [0u8; FONT_LEN];
    // (6 tables: 4 is the largest power of two in it, and what is left)
    put(&mut f, 0, &[0, 1, 0, 0, 0, 6, 0, 64, 0, 2, 0, 32]);
    let (mut at, mut i, mut head) = (12 + 16 * FONT_TABLES.len(), 0, 0);
    while i < FONT_TABLES.len() {
        let (name, body) = FONT_TABLES[i];
        put(&mut f, at, body);
        let row = 12 + 16 * i;
        put(&mut f, row, name);
        let own = sum(&f, at, padded(body.len()));
        put(&mut f, row + 4, &own.to_be_bytes());
        put(&mut f, row + 8, &(at as u32).to_be_bytes());
        put(&mut f, row + 12, &(body.len() as u32).to_be_bytes());
        if i == 1 {
            head = at;
        }
        at += padded(body.len());
        i += 1;
    }
    let whole = 0xB1B0_AFBAu32.wrapping_sub(sum(&f, 0, FONT_LEN));
    put(&mut f, head + 8, &whole.to_be_bytes());
    f
};
