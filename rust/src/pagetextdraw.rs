//! Typed text on a page laid out and drawn (Rust only, issue #405; docs/DESIGN.md, Typed text on pages). One layout
//! (`TextBoxLayout`) answers where a box's lines are, the caret's place for an offset and the offset for a place, the
//! task boxes and the links' rectangles; the drawing below draws exactly that, so what a tap meets is what is seen.
//!
//! - The words are markdown (notemd.rs, notelink.rs; a box starts with nothing open above it, so it has no front matter).
//!   On the page the markers are gone; in the box being typed in they show in the lighter gray, as in a text note, but
//!   for a link's: where it goes shows while the caret is in it (TypedLook).
//! - The lines are textedit.rs's (`TextLayout`): widths in units of a PAGE_EM-th of the box's em (font.rs), so where a
//!   line breaks depends on w / size and the faces alone, never on the scale it is drawn at.
//! - A box's lines lie on the paper's rules (bit 0, where the page has rules under it) or a pitch of 1.35 em apart. The
//!   layout's heights are screen pixels, or whole rules.
//! - Everything is drawn as ink that only darkens (canvas_darken), at whole-pixel places that do not depend on the
//!   region: a page drawn in pieces is the page drawn at once, and text drawn again over ink is what it was.

use crate::notemd::{md_italic, md_line_after, Block, Carry};
use crate::notelink::links_in_line;
use crate::prelude::*;
use crate::textedit::{Shaper, TextBuf, TextLayout};
use crate::textkeys::{Dialect, EditFmt};
use std::cell::RefCell;
use std::rc::Rc;

/// The gray a marker has in the box being typed in (textview.rs's).
const MARKER_GRAY: u8 = 0x80;
/// The baseline over a rule.
const OVER_RULE_MM: f32 = 0.8;
/// How far text bound to a layout's region is inside it is layoutdraw.rs's (LytTextPlace).
///
/// The pitch of lines off the rules, in hundredths of the em; a heading's by its own size.
const PITCH: i32 = 135;
/// What a list's text is indented by, a number's room, and what a level of a nested list's leading space is, in
/// hundredths of the em; and the room a task's box and a bullet take of it.
const ITEM_IN: i32 = 130;
const NUMBER_IN: i32 = 165;
const NUMBER_GAP: i32 = 40;
const SPACE_IN: i32 = 55;
/// A task's box, its side.
const TASK_SIDE: i32 = 74;

/// The sizes a box is offered at, in hundredths of a mm (its em), and the one it starts with.
pub const TEXT_SIZES_HMM: [i32; 7] = [300, 360, 420, 500, 600, 800, 1200];
pub const TEXT_SIZE_HMM: i32 = 420;

fn units(hundredths: i32) -> i32 {
    hundredths * (PAGE_EM / 100)
}

/// A family (font.rs FONT_FAMILIES) for a face number of the file; the first face for one this version lacks.
pub fn text_family(face: u16) -> usize {
    let id = TEXT_FACES.get(face as usize).copied().unwrap_or(TEXT_FACES[0]);
    FONT_FAMILIES.iter().position(|f| f.id == id).unwrap_or(0)
}

impl TextBox {
    /// The letters' size, hundredths of a millimetre.
    pub fn size_hmm(&self, dpi: f32) -> i32 {
        (self.em() * 2540.0 / dpi).round() as i32
    }
    pub fn set_size_hmm(&mut self, hmm: i32, dpi: f32) {
        self.size = (hmm as f32 * dpi / 2540.0 * T16 as f32).round() as u32;
    }
    pub fn size_mm(&self, dpi: f32) -> f32 {
        self.size_hmm(dpi) as f32 / 100.0
    }
}

/// How much larger a heading of `level` is, in hundredths.
fn heading_scale(level: u8) -> i32 {
    match level {
        1 => 160,
        2 => 130,
        _ => 115,
    }
}

// ---- a paragraph's look ----

const BOLD: u8 = 1;
const SLANT: u8 = 2;
const CODE: u8 = 4;
const MARK: u8 = 8;
const LINK: u8 = 16;
/// a marker of a link shown as its words alone, in the box being typed in too
const SHUT: u8 = 32;

/// A part of a paragraph in one look (its bytes, the bits above).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Part {
    start: usize,
    end: usize,
    look: u8,
}

/// A paragraph's look: what the layout measures it by and the drawing draws.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ParaLook {
    pub block: Block,
    carry: Carry,
    /// hundredths of the box's em
    scale: i32,
    /// a list's marker, its bytes, and the room it has, in units (0: no list)
    marker: (usize, usize),
    field: i32,
    task_at: usize,
    parts: Vec<Part>,
    /// the links, each with what is shown of it (bytes of the paragraph)
    links: Vec<(usize, usize)>,
}

impl EditFmt for ParaLook {
    fn in_list(&self) -> bool {
        matches!(self.block, Block::Item | Block::Task(_) | Block::Partial)
    }
    fn leaves(&self) -> Carry {
        self.carry
    }
}

/// What measures a box's paragraphs.
#[derive(Clone, Debug, PartialEq)]
pub struct BoxShaper {
    family: usize,
    /// the markers show (the box is typed in), those of a link only when it starts at `open`
    marks: bool,
    open: Option<usize>,
    /// the em, px, and the paper's pitch when the lines lie on its rules
    em: f32,
    pitch: Option<f32>,
}

impl BoxShaper {
    fn face(&self, look: u8) -> PageFace {
        let family = if look & CODE != 0 { text_family(TEXT_FACE_FIXED) } else { self.family };
        PageFace { family, bold: look & BOLD != 0, slant: look & SLANT != 0 }
    }
    /// Whether a part of this look takes no room and is not drawn.
    fn unseen(&self, look: u8) -> bool {
        look & MARK != 0 && (!self.marks || look & SHUT != 0)
    }
    fn scaled(w: i32, f: &ParaLook) -> i32 {
        (w as i64 * f.scale as i64 / 100) as i32
    }
    /// The widths of the marker's bytes up to `off`, in units: what is typed as it is, and the rest of its room with its
    /// last byte, so the text after it starts at the same place in both looks.
    fn in_marker(&self, p: &str, f: &ParaLook, off: usize) -> i32 {
        if off >= f.marker.1 {
            return f.field;
        }
        if !self.marks || off <= f.marker.0 {
            return 0;
        }
        font_page_width(self.face(0), &p[f.marker.0..off]).min(f.field)
    }
    /// What the leading white space of a list line takes up to `off`.
    fn lead(p: &str, f: &ParaLook, off: usize) -> i32 {
        p.as_bytes()[..off.min(f.marker.0)].iter().map(|&c| units(if c == b'\t' { ITEM_IN } else { SPACE_IN })).sum()
    }
    /// The width of the bytes from..to in units of the em: the parts between.
    fn parts_width(&self, p: &str, f: &ParaLook, from: usize, to: usize) -> i32 {
        let i = f.parts.partition_point(|q| q.end <= from);
        let w = |q: &Part| if self.unseen(q.look) { 0 } else { font_page_width(self.face(q.look), &p[q.start.max(from)..q.end.min(to)]) };
        Self::scaled(f.parts[i..].iter().take_while(|q| q.start < to).map(w).sum(), f)
    }
}

impl Shaper for BoxShaper {
    type Fmt = ParaLook;
    fn format(&self, p: &str, prev: Option<&ParaLook>) -> ParaLook {
        self.format_at(p, 0, prev)
    }
    fn format_at(&self, p: &str, start: usize, prev: Option<&ParaLook>) -> ParaLook {
        let m = md_line_after(p, prev.map_or(Carry::None, |q| q.carry));
        let mut f = ParaLook { block: m.block, carry: m.carry, scale: 100, ..Default::default() };
        if let Block::Heading(l) = m.block {
            f.scale = heading_scale(l);
        }
        let mut look = vec![0u8; p.len()];
        let mut set = |from: usize, to: usize, bit: u8| look[from..to].iter_mut().for_each(|b| *b |= bit);
        match m.block {
            Block::Code => set(0, p.len(), CODE),
            Block::Fence => set(0, p.len(), CODE | MARK),
            Block::Rule => set(0, p.len(), MARK),
            _ => {
                let list = matches!(m.block, Block::Item | Block::Task(_));
                if list {
                    f.marker = (m.marker_start, m.marker_end);
                    f.task_at = m.box_at;
                    let own = font_page_width(self.face(0), p[m.marker_start..m.marker_end].trim_end());
                    let number = p.as_bytes()[m.marker_start].is_ascii_digit();
                    f.field = if number { units(NUMBER_IN).max(own + units(NUMBER_GAP)) } else { units(ITEM_IN) };
                    if self.marks {
                        // (a done task's room and one's to do are the same: `[x]` is the wider)
                        let typed = p[m.marker_start..m.marker_end].replace("[ ]", "[x]");
                        f.field = f.field.max(font_page_width(self.face(0), &typed));
                    }
                } else {
                    // (white space before a heading's marks is nobody's: it goes with them)
                    set(if matches!(m.block, Block::Heading(_)) { 0 } else { m.marker_start }, m.marker_end, MARK);
                }
                if matches!(m.block, Block::Heading(_)) {
                    set(0, p.len(), BOLD);
                }
                for &(o, c) in &m.bold {
                    set(o, o + 2, MARK);
                    set(o + 2, c, BOLD);
                    set(c, c + 2, MARK);
                }
                for &(o, n, c) in &m.code {
                    set(o, o + n, MARK);
                    set(o + n, c, CODE);
                    set(c, c + n, MARK);
                }
                let links = links_in_line(p, Dialect::Md);
                let skip: Vec<(usize, usize)> = links.iter().map(|l| l.target).collect();
                for (o, c) in md_italic(p, &m, &skip) {
                    set(o, o + 1, MARK);
                    set(o + 1, c, SLANT);
                    set(c, c + 1, MARK);
                }
                for l in links.iter().filter(|l| l.start >= m.marker_end) {
                    let (a, b) = l.desc.unwrap_or(l.target);
                    let mark = if self.open == Some(start + l.start) { MARK } else { MARK | SHUT };
                    set(l.start, a, mark);
                    set(a, b, LINK);
                    set(b, l.end, mark);
                    // (a bracket in the words is written after a backslash)
                    for i in a..b.saturating_sub(1) {
                        if p.as_bytes()[i] == b'\\' && matches!(p.as_bytes()[i + 1], b'[' | b']') {
                            set(i, i + 1, mark);
                        }
                    }
                    f.links.push((a, b));
                }
            }
        }
        // (the parts: runs of one look, a list's marker apart from them)
        let mut at = f.marker.1;
        while at < p.len() {
            let end = look[at..].iter().position(|&l| l != look[at]).map_or(p.len(), |n| at + n);
            f.parts.push(Part { start: at, end, look: look[at] });
            at = end;
        }
        f
    }
    fn same_after(&self, a: &ParaLook, b: &ParaLook) -> bool {
        a.carry == b.carry
    }
    fn line_h(&self, f: &ParaLook) -> i32 {
        match self.pitch {
            // (letters go in a row while a tenth more than their em does)
            Some(p) => (self.em * f.scale as f32 * 0.011 / p.max(1.0) - 0.02).ceil().max(1.0) as i32,
            None => (self.em * (PITCH * f.scale) as f32 / 10_000.0).round().max(1.0) as i32,
        }
    }
    fn indent(&self, p: &str, f: &ParaLook, first: bool) -> i32 {
        if first || f.field == 0 {
            0
        } else {
            Self::lead(p, f, f.marker.0) + f.field
        }
    }
    fn width(&self, p: &str, f: &ParaLook, from: usize, to: usize) -> i32 {
        if f.field == 0 {
            return self.parts_width(p, f, from, to);
        }
        let at = |off: usize| Self::lead(p, f, off) + if off > f.marker.0 { self.in_marker(p, f, off) } else { 0 };
        at(to) - at(from) + if to > f.marker.1 { self.parts_width(p, f, from.max(f.marker.1), to) } else { 0 }
    }
    fn hidden(&self, f: &ParaLook) -> bool {
        f.block == Block::Fence && !self.marks
    }
}

/// The text a paragraph at a time as a page shows it: the parts of each that are read, bytes of the text, without
/// marks, a list's bullet, a link's target, fences and rules.
pub fn text_read_parts(text: &str) -> Vec<Vec<(usize, usize)>> {
    let sh = BoxShaper { family: text_family(0), marks: false, open: None, em: 1.0, pitch: None };
    let (mut out, mut prev, mut s) = (Vec::new(), None::<ParaLook>, 0);
    for p in text.split('\n') {
        let f = sh.format_at(p, s, prev.as_ref());
        out.push(f.parts.iter().filter(|q| !sh.unseen(q.look)).map(|q| (s + q.start, s + q.end)).collect());
        prev = Some(f);
        s += p.len() + 1;
    }
    out
}

// ---- a box laid out ----

/// A line of a box, in page px.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextLine {
    /// its bytes in the box's text (the white space it breaks at with it)
    pub start: usize,
    pub end: usize,
    /// its paragraph and its number among the paragraph's lines
    pub para: usize,
    pub index: usize,
    /// where its text starts and ends
    pub x0: i32,
    pub x1: i32,
    pub top: i32,
    pub baseline: i32,
    pub bottom: i32,
    /// how far the line is moved in the box by the way its lines lie, in units
    shift: i32,
    /// its letters' size, hundredths of the em
    pub scale: i32,
}

/// A link of a box's text where it is on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextLinkPlace {
    /// its number among the box's links (pagetext.rs text_links)
    pub nth: usize,
    /// a rectangle for each line it is on (page px)
    pub rects: Vec<Rect>,
}

/// A task's box on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextTask {
    /// the byte its line starts at
    pub at: usize,
    pub done: bool,
    /// the drawn box
    pub rect: Rect,
}

/// A box of text laid out on its page, page px.
#[derive(Clone, Debug)]
pub struct TextBoxLayout {
    b: TextBox,
    sh: BoxShaper,
    lay: TextLayout<ParaLook>,
    /// the lines from the first shown on, as far as the box goes
    lines: Vec<TextLine>,
    /// the first line shown (a box scrolled while it is typed in)
    first: usize,
    /// there are lines after the last of `lines`
    more: bool,
    x: f64,
    w: f64,
    /// everything drawn is inside it
    bounds: Rect,
    height: i32,
}

/// What a box is laid out in: the page's rules under it, and where it must end.
struct Room {
    rules: Option<TextRules>,
    limit: i32,
}

/// The rules under box b on page p (bit 0), None where the page has none there.
pub fn page_text_rules_under(p: &Page, b: &TextBox, dpi: f32) -> Option<TextRules> {
    rules_under(p, b, dpi)
}

fn rules_under(p: &Page, b: &TextBox, dpi: f32) -> Option<TextRules> {
    if !b.on_rules() {
        return None;
    }
    if !paper_is_layout(p.paper) {
        return paper_text_rules(p.paper, p.h, dpi).filter(|t| t.pitch >= 1.0);
    }
    let (doc, vars) = lyt_of_page(p)?;
    if b.region != 0 {
        if let Some(t) = lyt_text_place(&doc, &vars, p.w, p.h, dpi, b.region, b.cell) {
            return t.rules;
        }
    }
    let r = b.rect();
    // (the region its first letters are in)
    lyt_text_at(&doc, &vars, p.w, p.h, dpi, r.x + px_of(b, 0.5), r.y + px_of(b, 0.7))?.2.rules
}

fn room_of(p: &Page, b: &TextBox, dpi: f32) -> Room {
    let end = if b.fixed_h() || b.region != 0 { let r = b.rect(); r.y + r.h } else { p.h };
    Room { rules: rules_under(p, b, dpi), limit: end + 2 }
}

fn px_of(b: &TextBox, ems: f32) -> i32 {
    (b.em() * ems).round() as i32
}

fn make_layout(b: &TextBox, room: Room, typed: Option<TypedLook>, dpi: f32) -> TextBoxLayout {
    let em = b.em();
    let family = text_family(b.face);
    let sh = BoxShaper { family, marks: typed.is_some(), open: typed.and_then(|t| t.open), em, pitch: room.rules.as_ref().map(|r| r.pitch) };
    let width = (b.w as i64 * PAGE_EM as i64 / b.size.max(1) as i64).clamp(1, 1 << 30) as i32;
    let mut lay = TextLayout::default();
    let mut buf = TextBuf::new(&b.text);
    lay.sync(&mut buf, &sh, width, 0);
    let first = typed.map_or(0, |t| t.first).min(lay.lines.saturating_sub(1));
    let (x, w) = (b.x as f64 / T16 as f64, b.w as f64 / T16 as f64);
    let y = b.rect().y;
    let cap = font_page_metrics(family).cap as f32 / PAGE_EM as f32;
    let over = (OVER_RULE_MM * dpi / 25.4).round() as i32;
    let per = em as f64 / PAGE_EM as f64;
    let from = room.rules.as_ref().map(|r| r.at(y + (r.pitch / 2.0) as i32));
    let mut out = TextBoxLayout { b: b.clone(), sh, lay, lines: Vec::new(), first, more: false, x, w, bounds: RECT_EMPTY, height: 0 };
    let mut y0 = None;
    for g in first..out.lay.lines {
        let l = out.lay.line(&out.sh, &b.text, g);
        let f = &out.lay.paras[l.para];
        let y0 = *y0.get_or_insert(l.y);
        let scale = f.fmt.scale;
        let (top, baseline, bottom) = match (&room.rules, from) {
            (Some(r), Some(i)) => {
                let last = i + l.y - y0 + l.h - 1;
                (r.y(last - l.h), r.y(last) - over, r.y(last))
            }
            _ => {
                let top = y + l.y - y0;
                // (a capital in the middle of the line)
                (top, top + ((l.h as f32 + cap * em * scale as f32 / 100.0) / 2.0).round() as i32, top + l.h)
            }
        };
        // (what is under the last line's baseline goes past the end of a box on rules, as writing does)
        let ends = if room.rules.is_some() { bottom } else { bottom - px_of(b, 0.12) };
        if ends > room.limit && g > first {
            out.more = true;
            break;
        }
        let para = &b.text[f.start..f.end];
        let seen = para[l.start - f.start..l.end - f.start].trim_end();
        let ink = out.sh.width(para, &f.fmt, l.start - f.start, l.start - f.start + seen.len());
        let room = out.lay.width - l.indent - ink;
        let shift = match b.align {
            TEXT_CENTER => room.max(0) / 2,
            TEXT_RIGHT => room.max(0),
            _ => 0,
        };
        let at = |u: i32| (x + u as f64 * per).round() as i32;
        out.lines.push(TextLine { start: l.start, end: l.end, para: l.para, index: l.index, x0: at(shift + l.indent), x1: at(shift + l.indent + ink), top, baseline, bottom, shift, scale });
    }
    let end = out.lines.last().map_or(y, |l| if room.rules.is_some() { l.bottom + px_of(b, 0.25) } else { l.bottom });
    out.height = (end - y).max(1);
    let side = px_of(b, 0.35).max(2);
    let first = out.lines.first().map_or(y, |l| l.top.min(l.baseline - px_of(b, l.scale as f32 / 100.0)));
    let last = out.lines.last().map_or(y, |l| l.baseline + px_of(b, 0.45 * l.scale as f32 / 100.0));
    let (x0, x1) = ((x - side as f64).floor() as i32, (x + w + side as f64).ceil() as i32);
    out.bounds = Rect { x: x0, y: first.min(y) - 2, w: x1 - x0, h: last.max(y) - first.min(y) + 4 };
    out
}

impl TextBoxLayout {
    pub fn text_box(&self) -> &TextBox {
        &self.b
    }
    /// The lines shown, from the first.
    pub fn lines(&self) -> &[TextLine] {
        &self.lines
    }
    /// The number of the first line shown, and of the text's lines in all.
    pub fn first(&self) -> usize {
        self.first
    }
    pub fn line_count(&self) -> usize {
        self.lay.lines
    }
    /// Whether text goes on past the box's end (its mark is drawn).
    pub fn more(&self) -> bool {
        self.more
    }
    /// The lines shown as they are drawn, for a script: without what takes no room, " | " between them.
    pub fn seen(&self) -> String {
        let line = |l: &TextLine| {
            let (p, s, f) = self.para(l);
            let parts = f.parts.iter().filter(|q| !self.sh.unseen(q.look)).map(|q| (q.start.max(l.start - s), q.end.min(l.end - s)));
            let marker = if l.index == 0 { &p[..f.marker.1] } else { "" };
            parts.filter(|(a, b)| a < b).fold(marker.to_string(), |t, (a, b)| t + &p[a..b]).trim_end().to_string()
        };
        self.lines.iter().map(line).collect::<Vec<_>>().join(" | ")
    }
    /// The lines shown a word at a time, each with the white space after it, where they are drawn (pdftext.rs): without
    /// what takes no room, a list's marker as it looks. A paragraph's text goes on over its lines.
    pub fn runs(&self) -> Vec<TextRun> {
        let mut out = Vec::new();
        for l in &self.lines {
            let (p, s, f) = self.para(l);
            let em = self.b.em() * l.scale as f32 / 100.0;
            let mut add = |text: &str, u0: i32, uw: i32| out.push(TextRun { text: text.to_string(), x0: self.px(l, u0), xw: self.px(l, uw), base: l.baseline, em });
            if l.index == 0 && f.field != 0 {
                let typed = p[f.marker.0..f.marker.1].trim_end();
                let marker = match f.block {
                    Block::Task(true) => "\u{2611} ".to_string(),
                    Block::Task(false) => "\u{2610} ".to_string(),
                    _ if typed.starts_with(|c: char| c.is_ascii_digit()) => format!("{typed} "),
                    _ => "\u{2022} ".to_string(),
                };
                // (its field with the space, which is half a letter wide: PdfLetters)
                let (from, n) = (BoxShaper::lead(p, f, f.marker.0), marker.chars().count() as i32 - 1);
                add(&marker, from, from + f.field * 2 * n / (2 * n + 1));
            }
            for q in f.parts.iter().filter(|q| !self.sh.unseen(q.look)) {
                let (mut at, end) = (q.start.max(l.start - s), q.end.min(l.end - s));
                while at < end {
                    let word = p[at..end].find(char::is_whitespace).map_or(end, |i| at + i);
                    let to = p[word..end].find(|c: char| !c.is_whitespace()).map_or(end, |i| word + i);
                    add(&p[at..to], self.x_units(l, at), self.x_units(l, if word > at { word } else { to }));
                    at = to;
                }
            }
        }
        out
    }
    /// How tall the lines shown are from the box's top, page px: what a box that grows with its text has for h.
    pub fn height(&self) -> i32 {
        self.height
    }
    /// The rectangle everything the box draws is in.
    pub fn bounds(&self) -> Rect {
        self.bounds
    }
    /// textedit.rs's lines, and what measures them: for its moves by line (move_line, move_home_end).
    pub fn wrapped(&self) -> (&TextLayout<ParaLook>, &BoxShaper) {
        (&self.lay, &self.sh)
    }
    fn per(&self) -> f64 {
        self.b.em() as f64 / PAGE_EM as f64
    }
    fn px(&self, l: &TextLine, u: i32) -> i32 {
        (self.x + (l.shift + u) as f64 * self.per()).round() as i32
    }
    fn em_px(&self, l: &TextLine, hundredths: i32) -> i32 {
        (self.b.em() * (l.scale * hundredths) as f32 / 10_000.0).round() as i32
    }
    fn para(&self, l: &TextLine) -> (&str, usize, &ParaLook) {
        let p = &self.lay.paras[l.para];
        (&self.b.text[p.start..p.end], p.start, &p.fmt)
    }
    /// Where byte `off` of the paragraph is on line l, in units from the box's left edge.
    fn x_units(&self, l: &TextLine, off: usize) -> i32 {
        let (p, s, f) = self.para(l);
        let from = l.start - s;
        self.sh.indent(p, f, l.index == 0) + self.sh.width(p, f, from, off.clamp(from, l.end - s))
    }
    fn line_no(&self, off: usize, at_end: bool) -> Option<usize> {
        self.lay.line_of(off, at_end).checked_sub(self.first).filter(|&i| i < self.lines.len())
    }
    /// The caret at byte `off` of the text (`at_end`: at a soft break, on the line it ends): a rectangle no wider than a
    /// pixel, from over the letters to under them. None: its line is not shown.
    pub fn caret(&self, off: usize, at_end: bool) -> Option<Rect> {
        let l = self.lines[self.line_no(off, at_end)?];
        let x = self.px(&l, self.x_units(&l, off - self.lay.paras[l.para].start.min(off)));
        let (up, down) = (self.em_px(&l, 92), self.em_px(&l, 24));
        Some(Rect { x, y: l.baseline - up, w: 1, h: up + down })
    }
    /// The byte of the text nearest (x, y), and whether the caret is shown there at its line's end.
    pub fn offset_at(&self, x: i32, y: i32) -> (usize, bool) {
        let Some(i) = self.lines.iter().position(|l| y < l.bottom + self.em_px(l, 12)).or(self.lines.len().checked_sub(1)) else { return (0, false) };
        let l = &self.lines[i];
        let u = ((x as f64 - self.x) / self.per()).round() as i64 - l.shift as i64;
        self.lay.offset_at(&self.sh, &self.b.text, self.first + i, u.clamp(-(1 << 30), 1 << 30) as i32)
    }
    /// The bytes from..to of the text as rectangles, one for each line they are on (a selection, a link's words).
    pub fn rects(&self, from: usize, to: usize) -> Vec<Rect> {
        let mut out = Vec::new();
        for l in self.lines.iter().filter(|l| l.start < to && l.end > from) {
            let s = self.lay.paras[l.para].start;
            let (a, b) = (self.px(l, self.x_units(l, from.max(l.start) - s)), self.px(l, self.x_units(l, to.min(l.end) - s)));
            if b > a {
                let (up, down) = (self.em_px(l, 86), self.em_px(l, 28));
                out.push(Rect { x: a, y: l.baseline - up, w: b - a, h: up + down });
            }
        }
        out
    }
    /// The words as the page shows them, a rectangle for each line that has any, with a list's marker, and a rule drawn
    /// across: what a lasso takes the box by, and what shows that it did.
    pub fn words(&self) -> Vec<Rect> {
        let of = |l: &TextLine| {
            let (p, _, f) = self.para(l);
            let (a, b) = if f.block == Block::Rule && !self.sh.marks {
                (self.x.round() as i32, (self.x + self.w).round() as i32)
            } else if f.field != 0 && l.index == 0 {
                (self.px(l, BoxShaper::lead(p, f, f.marker.0)), l.x1)
            } else {
                (l.x0, l.x1)
            };
            let up = self.em_px(l, 86);
            (b > a).then(|| Rect { x: a, y: l.baseline - up, w: b - a, h: up + self.em_px(l, 28) })
        };
        self.lines.iter().filter_map(of).collect()
    }
    /// The links on the lines shown, each with its number among the text's (pagetext.rs text_links).
    pub fn links(&self) -> Vec<TextLinkPlace> {
        let mut out = Vec::new();
        let mut nth = 0;
        for p in &self.lay.paras {
            for &(a, b) in &p.fmt.links {
                let rects = self.rects(p.start + a, p.start + b);
                if !rects.is_empty() {
                    out.push(TextLinkPlace { nth, rects });
                }
                nth += 1;
            }
        }
        out
    }
    /// The task boxes on the lines shown.
    pub fn tasks(&self) -> Vec<TextTask> {
        self.lines.iter().filter_map(|l| self.task(l)).collect()
    }
    fn task(&self, l: &TextLine) -> Option<TextTask> {
        let (p, s, f) = self.para(l);
        let Block::Task(done) = f.block else { return None };
        if l.index != 0 {
            return None;
        }
        let x = self.sh.indent(p, f, true) + BoxShaper::lead(p, f, f.marker.0);
        let side = self.em_px(l, TASK_SIDE).max(4);
        // (typed in: where its brackets are typed)
        let at = if self.sh.marks { x + self.sh.in_marker(p, f, f.task_at) } else { x };
        let x = self.px(l, at) + if self.sh.marks { 0 } else { self.em_px(l, 8) };
        let mid = l.baseline - self.cap(l) / 2;
        Some(TextTask { at: s, done, rect: Rect { x, y: mid - side / 2, w: side, h: side } })
    }
    /// Where line l first reads otherwise than line m of o does (page px), None where they are the same.
    fn first_unlike(&self, l: &TextLine, o: &TextBoxLayout, m: &TextLine) -> Option<i32> {
        let ((p, s, f), (q, t, g)) = (self.para(l), o.para(m));
        let same_head = f.scale == g.scale && f.block == g.block && f.field == g.field && f.task_at == g.task_at && (f.marker.1 - f.marker.0) == (g.marker.1 - g.marker.0);
        if (l.top, l.baseline, l.shift, l.index == 0) != (m.top, m.baseline, m.shift, m.index == 0) || !same_head {
            return Some(l.x0.min(m.x0));
        }
        let look = |f: &ParaLook, at: usize| f.parts.get(f.parts.partition_point(|q| q.end <= at)).filter(|q| q.start <= at).map_or(0, |q| q.look);
        let (a, b) = (&p.as_bytes()[l.start - s..l.end - s], &q.as_bytes()[m.start - t..m.end - t]);
        let at = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i) || look(f, l.start - s + i) != look(g, m.start - t + i))?;
        // (the letter before it too: two that are set closer together)
        let mut at = (l.start - s + at.min(a.len())).min(p.len());
        while !p.is_char_boundary(at) {
            at -= 1;
        }
        let before = p[l.start - s..at].char_indices().next_back().map_or(at, |(i, _)| l.start - s + i);
        Some(self.px(l, self.x_units(l, before)))
    }
    /// What line l draws on from x to its end.
    fn line_ink(&self, l: &TextLine, x: i32) -> Rect {
        let side = self.em_px(l, 35).max(2);
        let (top, foot) = (l.top.min(l.baseline - self.em_px(l, 100)) - 1, l.bottom.max(l.baseline + self.em_px(l, 45)) + 1);
        Rect { x: x - side, y: top, w: (l.x1 - x).max(0) + 2 * side, h: foot - top }
    }
    /// A capital's height on line l, px.
    fn cap(&self, l: &TextLine) -> i32 {
        self.em_px(l, font_page_metrics(self.sh.family).cap / (PAGE_EM / 100))
    }
}

// ---- the layouts kept ----

#[derive(Clone, PartialEq, Eq)]
struct Key {
    text: u64,
    /// the page's paper, for a box on its rules (0: not)
    paper: (u32, u64),
    page: (i32, i32, u32),
    typed: Option<TypedLook>,
}

const KEPT: usize = 2 * TEXT_BOXES_MAX;

thread_local! {
    // The boxes laid out last, the most recent last: a page is drawn many times a second while a pen erases on it.
    static LAYOUTS: RefCell<Vec<(Key, Rc<TextBoxLayout>)>> = const { RefCell::new(Vec::new()) };
}

/// Box i of page p laid out, as it is drawn (kept: the same box again costs a look).
fn layout_at(p: &Page, i: usize, dpi: f32) -> Option<Rc<TextBoxLayout>> {
    let t = p.text.as_deref()?;
    let id = t.boxes().get(i)?.id;
    layout_as(p, i, t.editing().filter(|e| e.0 == id).map(|e| e.1), dpi)
}

/// The same as it is typed in, or as it is read (None).
fn layout_as(p: &Page, i: usize, typed: Option<TypedLook>, dpi: f32) -> Option<Rc<TextBoxLayout>> {
    let t = p.text.as_deref()?;
    let b = t.boxes().get(i)?;
    let paper = if b.on_rules() { (p.paper.0, lyt_page_key(p)) } else { (0, 0) };
    let key = Key { text: t.box_key(i), paper, page: (p.w, p.h, dpi.to_bits()), typed };
    let hit = LAYOUTS.with(|l| {
        let mut l = l.borrow_mut();
        let i = l.iter().rposition(|e| e.0 == key)?;
        let e = l.remove(i);
        let d = e.1.clone();
        l.push(e);
        Some(d)
    });
    if hit.is_some() {
        return hit;
    }
    let d = Rc::new(make_layout(b, room_of(p, b, dpi), typed, dpi));
    LAYOUTS.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() >= KEPT {
            l.remove(0);
        }
        l.push((key, d.clone()));
    });
    Some(d)
}

/// Box `id` of page p as it is laid out on the page.
pub fn page_text_layout(p: &Page, id: u32, dpi: f32) -> Option<Rc<TextBoxLayout>> {
    layout_at(p, page_text(p).iter().position(|b| b.id == id)?, dpi)
}

/// Box `id` as it is read, though it is being typed in: where its links are when the typing is done.
pub fn page_text_layout_plain(p: &Page, id: u32, dpi: f32) -> Option<Rc<TextBoxLayout>> {
    layout_as(p, page_text(p).iter().position(|b| b.id == id)?, None, dpi)
}

/// Box b laid out where it would be on page p while it is typed in and shown so: one that is not on the page (nothing is
/// typed in it yet), or not as it is given.
pub fn page_text_layout_typed(p: &Page, b: &TextBox, typed: TypedLook, dpi: f32) -> Rc<TextBoxLayout> {
    if page_text_get(p, b.id) == Some(b) {
        if let Some(d) = page_text(p).iter().position(|o| o.id == b.id).and_then(|i| layout_as(p, i, Some(typed), dpi)) {
            return d;
        }
    }
    Rc::new(make_layout(b, room_of(p, b, dpi), Some(typed), dpi))
}

/// What of the page changed from a box laid out as `was` to the same box as `now`, both as it is typed in: the lines
/// that read otherwise, each from its first letter that does. Everything, where the box itself is another (its place, its
/// width, its face or size, how its lines lie).
pub fn page_text_lines_changed(was: &TextBoxLayout, now: &TextBoxLayout) -> Rect {
    let box_of = |l: &TextBoxLayout| (l.b.x, l.b.y, l.b.w, l.b.size, l.b.face, l.b.align, l.b.flags, l.b.region, l.first, l.sh.marks);
    if box_of(was) != box_of(now) {
        return rect_union(was.bounds, now.bounds);
    }
    let mut out = RECT_EMPTY;
    for i in 0..was.lines.len().max(now.lines.len()) {
        let (a, b) = (was.lines.get(i), now.lines.get(i));
        let x = match (a, b) {
            (Some(a), Some(b)) => match now.first_unlike(b, was, a) {
                Some(x) => x,
                None => continue,
            },
            (Some(l), None) | (None, Some(l)) => l.x0,
            _ => continue,
        };
        out = [(was, a), (now, b)].iter().filter_map(|(d, l)| l.map(|l| d.line_ink(l, x))).fold(out, rect_union);
    }
    if was.more != now.more {
        // (the mark that there is more, under the last line)
        out = [was, now].iter().filter_map(|d| d.lines.last().map(|l| d.line_ink(l, d.bounds.x))).fold(out, rect_union);
    }
    out
}

/// The box drawn at (x, y), the uppermost: its rectangle, or a line of it, is there.
pub fn page_text_at(p: &Page, x: i32, y: i32, dpi: f32) -> Option<u32> {
    (0..page_text(p).len()).rev().find_map(|i| {
        let d = layout_at(p, i, dpi)?;
        let mut r = d.b.rect();
        r.h = r.h.max(d.height);
        rect_contains(r, x, y).then_some(d.b.id)
    })
}

/// Everything the page's text draws on is in it (empty: no text).
pub fn page_text_bounds(p: &Page, dpi: f32) -> Rect {
    (0..page_text(p).len()).filter_map(|i| layout_at(p, i, dpi)).fold(RECT_EMPTY, |r, d| rect_union(r, d.bounds))
}

/// The same for the boxes `ids` alone.
pub fn page_text_bounds_of(p: &Page, ids: &[u32], dpi: f32) -> Rect {
    ids.iter().filter_map(|&id| page_text_layout(p, id, dpi)).fold(RECT_EMPTY, |r, d| rect_union(r, d.bounds))
}

/// The rectangle the words of the boxes `ids` are in, not what is empty of their frames (empty: none of them).
pub fn page_text_words_of(p: &Page, ids: &[u32], dpi: f32) -> Rect {
    ids.iter().filter_map(|&id| page_text_layout(p, id, dpi)).flat_map(|d| d.words()).fold(RECT_EMPTY, rect_union)
}

/// Puts a box on the page (pagetext.rs page_text_put), and gives one that grows with its text the height the text has.
pub fn page_text_set(p: &mut Page, b: TextBox, dpi: f32) -> Result<Option<TextBox>, TextRefused> {
    let id = if b.id == 0 { page_text_new_id(p) } else { b.id };
    let was = page_text_put(p, TextBox { id, ..b })?;
    if let Some(d) = page_text_layout(p, id, dpi) {
        if !d.b.fixed_h() && d.b.region == 0 {
            let mut b = d.b.clone();
            b.h = d.height * T16;
            page_text_put(p, b)?;
        }
    }
    Ok(was)
}

/// Where a new box started at (x, y) goes, and how it starts: bound to the region of a Custom layout it is in (which it
/// fills), else from there to the page's side; on the paper's rules where there are any, the letters 4.2 mm (less on a
/// close rule). Its text is empty and its id 0: page_text_set puts it down once there is some.
pub fn page_text_new_box(p: &Page, x: i32, y: i32, dpi: f32) -> TextBox {
    page_text_new_box_as(p, x, y, TextStyle::default(), dpi)
}

/// How a new box's text is set: the letters' size in hundredths of a millimetre, the face and the side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextStyle {
    pub size_hmm: i32,
    pub face: u16,
    pub align: u8,
}

impl Default for TextStyle {
    fn default() -> TextStyle {
        TextStyle { size_hmm: TEXT_SIZE_HMM, face: 0, align: TEXT_LEFT }
    }
}

/// The same with its text set as `style` says (smaller where the rules are close).
pub fn page_text_new_box_as(p: &Page, x: i32, y: i32, style: TextStyle, dpi: f32) -> TextBox {
    let px = |hmm: i64| lyt_mm_px(hmm, dpi);
    let mut b = TextBox { face: style.face, align: style.align, ..Default::default() };
    b.set_size_hmm(style.size_hmm, dpi);
    let (mut rules, mut r) = (None, None);
    if let Some((doc, vars)) = lyt_of_page(p) {
        if let Some((node, cell, t)) = lyt_text_at(&doc, &vars, p.w, p.h, dpi, x, y) {
            (b.region, b.cell) = (node, cell);
            (rules, r) = (t.rules, Some(t.rect));
        }
    } else {
        rules = paper_text_rules(p.paper, p.h, dpi);
    }
    let r = r.unwrap_or_else(|| {
        // (right of the margin, when the tap is there or near it; to 8 mm from the side, and at least 60 mm wide)
        let m = paper_text_margin(p.paper, p.w, dpi) + px(200);
        let left = if x < m + px(800) && x > m - px(800) && m > px(200) { m } else { x.min(p.w - px(800) - px(6000)).max(px(300)) };
        let top = match &rules {
            Some(t) => t.y(t.at(y) - 1) + 1,
            None => y - (b.em() * 0.6) as i32,
        };
        Rect { x: left, y: top.max(0), w: (p.w - px(800) - left).max(px(1500)), h: 0 }
    });
    if let Some(t) = &rules {
        b.flags = TEXT_ON_RULES;
        if style.size_hmm <= TEXT_SIZE_HMM {
            // (a larger size was chosen: it takes two rules where one is too low)
            b.size = b.size.min((t.pitch * 0.655 * T16 as f32) as u32).max(px(200) as u32 * T16 as u32);
        }
    }
    b.set_rect(r);
    b
}

/// The same for one whose width was drawn, from x0 to x1 at y: bound to no region, on the lines it lies over.
pub fn page_text_new_box_across(p: &Page, x0: i32, x1: i32, y: i32, style: TextStyle, dpi: f32) -> TextBox {
    let mut b = page_text_new_box_as(p, x0, y, style, dpi);
    let least = lyt_mm_px(1000, dpi);
    let r = b.rect();
    let top = if b.region != 0 {
        // (a region's box starts at the region's head: this one where it was drawn)
        match rules_under(p, &b, dpi) {
            Some(t) => t.y(t.at(y) - 1) + 1,
            None => y - (b.em() * 0.6) as i32,
        }
    } else {
        r.y
    };
    (b.region, b.cell) = (0, 0);
    let x = x0.clamp(0, (p.w - least).max(0));
    b.set_rect(Rect { x, y: top.max(0), w: (x1 - x).clamp(least, (p.w - x).max(least)), h: 0 });
    b
}

/// The row a box of b's look starts at when it is put at y: on the paper's rules the line that is nearest.
fn on_a_line(p: &Page, b: &TextBox, y: i32, dpi: f32) -> i32 {
    let Some(t) = rules_under(p, b, dpi) else { return y };
    let i = t.at(y);
    let (a, z) = (t.y(i - 1) + 1, t.y(i) + 1);
    if y - a <= z - y { a } else { z }
}

/// Box b dragged so that its corner would be at `to`, by a contact that went from `from` to `at` (all page px). In a Custom
/// layout one that fills a region stays there while it is dropped in it, fills another it is dropped in (one no other
/// box fills), and is bound to none where it is dropped outside; one bound to none fills a region it is dropped in when it
/// was dragged there from outside it.
pub fn page_text_moved(p: &Page, b: &TextBox, to: (i32, i32), from: (i32, i32), at: (i32, i32), dpi: f32) -> TextBox {
    let mut b = b.clone();
    if let Some((doc, vars)) = lyt_of_page(p) {
        let region = |(x, y): (i32, i32)| lyt_text_at(&doc, &vars, p.w, p.h, dpi, x, y);
        let own = if b.region != 0 { Some((b.region, b.cell)) } else { region(from).map(|r| (r.0, r.1)) };
        match region(at) {
            Some((n, c, _)) if own == Some((n, c)) && b.region != 0 => return b,
            Some((n, c, t)) if own != Some((n, c)) && !page_text(p).iter().any(|o| o.id != b.id && (o.region, o.cell) == (n, c)) => {
                (b.region, b.cell) = (n, c);
                b.flags = (b.flags & !(TEXT_FIXED_H | TEXT_ON_RULES)) | if t.rules.is_some() { TEXT_ON_RULES } else { 0 };
                b.set_rect(t.rect);
                return b;
            }
            _ => {}
        }
    }
    let r = b.rect();
    if b.region != 0 {
        (b.region, b.cell) = (0, 0);
    }
    let x = to.0.clamp(0, (p.w - r.w).max(0));
    let line = px_of(&b, 1.6);
    b.set_rect(Rect { x, y: to.1.clamp(0, (p.h - line).max(0)), ..r });
    let y = on_a_line(p, &b, b.rect().y, dpi).clamp(0, (p.h - line).max(0));
    b.set_rect(Rect { x, y, ..r });
    b
}

/// Where the lines of box b end if it stood on page p as it is, all of them; and the least width that has them end there.
fn line_ends(p: &Page, b: &TextBox, dpi: f32) -> (Vec<usize>, i32) {
    let l = make_layout(b, room_of(p, b, dpi), None, dpi);
    let (mut ends, mut widest) = (Vec::with_capacity(l.lay.lines), 0);
    for g in 0..l.lay.lines {
        let at = l.lay.line(&l.sh, &b.text, g);
        let f = &l.lay.paras[at.para];
        let seen = b.text[at.start..at.end].trim_end().len();
        widest = widest.max(at.indent + l.sh.width(&b.text[f.start..f.end], &f.fmt, at.start - f.start, at.start - f.start + seen));
        ends.push(at.end);
    }
    (ends, (widest as i64 * b.size.max(1) as i64 / PAGE_EM as i64).min(i32::MAX as i64 - 1) as i32 + 1)
}

/// Box b put where a lasso's group goes, with the group's ink (lasso.rs Spot; a paste too, b then as its own page has
/// it): moved by whole pixels, or scaled with the letters' size, so its lines break where they did. It fills no
/// region of a layout any more: it goes with what it was taken with, wherever that is dropped. On the paper's rules it
/// begins on the line that is nearest. What of its frame is past the page's edge, beside its words, is cut off.
pub fn page_text_placed(p: &Page, b: &TextBox, spot: Spot, dpi: f32) -> TextBox {
    let mut b = TextBox { region: 0, cell: 0, ..b.clone() };
    let near = |v: f64| v.round_ties_even().clamp(i32::MIN as f64, i32::MAX as f64) as i32;
    let k = spot.scale as f64;
    let at = |v: i32, d: f32| near(v as f64 * k + d as f64 * T16 as f64);
    (b.x, b.y) = (at(b.x, spot.dx), at(b.y, spot.dy));
    if spot.scale != 1.0 {
        let was = line_ends(p, &b, dpi).0;
        (b.w, b.h) = (at(b.w, 0.0), at(b.h, 0.0));
        b.size = at(b.size.min(i32::MAX as u32) as i32, 0.0).max(0) as u32;
        // (a frame that is only as wide as its words: a hair of it lost by rounding would break them anew)
        let w = b.w;
        let same = [0, 4, -4, 8, -8, T16, -T16].into_iter().map(|d| w + d).find(|&w| w > 0 && line_ends(p, &TextBox { w, ..b.clone() }, dpi).0 == was);
        b.w = same.unwrap_or(w);
    }
    let page = p.w * T16;
    let (left, right) = ((-b.x).max(0), (b.x + b.w - page).max(0));
    if left > 0 || right > 0 {
        let spare = (b.w - line_ends(p, &b, dpi).1).max(0);
        let (l, r) = match b.align {
            TEXT_LEFT => (0, right.min(spare)),
            TEXT_RIGHT => (left.min(spare), 0),
            // (both sides alike, so the words stay where they are)
            _ => (left.max(right).min(spare / 2), left.max(right).min(spare / 2)),
        };
        (b.x, b.w) = (b.x + l, b.w - l - r);
        // (and what is less than a pixel past it, on it)
        let over = b.x + b.w - page;
        if b.x < 0 && b.x > -T16 {
            b.x = 0;
        } else if over > 0 && over < T16 {
            b.x -= over;
        }
    }
    if b.fixed_h() {
        b.h = b.h.min((p.h * T16 - b.y).max(T16));
    }
    if let Some(t) = rules_under(p, &b, dpi) {
        let y = b.rect().y;
        let i = t.at(y);
        let (above, below) = (t.y(i - 1) + 1, t.y(i) + 1);
        let on = if y - above <= below - y || below + b.rect().h > p.h { above } else { below };
        if on != y {
            b.y = on * T16;
        }
    }
    b
}

/// Box b made `w` px wide: at least 15 mm, and to the page's edge at most. One that filled a region fills it no more.
pub fn page_text_wide(p: &Page, b: &TextBox, w: i32, dpi: f32) -> TextBox {
    let mut b = b.clone();
    let r = b.rect();
    (b.region, b.cell) = (0, 0);
    let least = lyt_mm_px(1500, dpi);
    b.set_rect(Rect { w: w.clamp(least, (p.w - r.x).max(least)), ..r });
    b
}

/// Box b made `h` px tall, at least a line: it stays so, whatever its text (TEXT_FIXED_H).
pub fn page_text_tall(p: &Page, b: &TextBox, h: i32, _dpi: f32) -> TextBox {
    let mut b = b.clone();
    let r = b.rect();
    (b.region, b.cell) = (0, 0);
    b.flags |= TEXT_FIXED_H;
    let least = px_of(&b, 1.6);
    b.set_rect(Rect { h: h.clamp(least, (p.h - r.y).max(least)), ..r });
    b
}

/// A copy of box b beside it: under it where there is room, else a little down and across. Bound to no region, its id 0.
pub fn page_text_copy_of(p: &Page, b: &TextBox, dpi: f32) -> TextBox {
    let mut c = TextBox { id: 0, region: 0, cell: 0, ..b.clone() };
    let r = b.rect();
    let step = lyt_mm_px(500, dpi);
    let under = r.y + r.h + if b.on_rules() { 0 } else { px_of(b, 0.5) };
    let (x, y) = if b.region == 0 && under + r.h <= p.h { (r.x, under) } else { ((r.x + step).min(p.w - r.w).max(0), (r.y + step).min(p.h - r.h).max(0)) };
    c.set_rect(Rect { x, y, ..r });
    let y = on_a_line(p, &c, y, dpi).max(0);
    c.set_rect(Rect { x, y, ..r });
    c
}

/// The page's boxes on the paper it has now (after its paper, its layout or its size changed): one bound to a region of
/// a layout goes where that region is, and stays where it is, bound to none, when the region is gone; one that grows
/// with its text has the height its lines take on these rules. Whether any changed.
pub fn page_text_follow_paper(p: &mut Page, dpi: f32) -> bool {
    if page_text(p).is_empty() {
        return false;
    }
    let was = page_text(p).to_vec();
    let mut boxes = was.clone();
    if boxes.iter().any(|b| b.region != 0) {
        let found = lyt_of_page(p);
        for b in boxes.iter_mut().filter(|b| b.region != 0) {
            match found.as_ref().and_then(|(doc, vars)| lyt_text_place(doc, vars, p.w, p.h, dpi, b.region, b.cell)) {
                Some(t) => b.set_rect(t.rect),
                None => (b.region, b.cell) = (0, 0),
            }
        }
        page_text_replace(p, boxes.clone());
    }
    for b in boxes.iter_mut().filter(|b| b.region == 0 && !b.fixed_h()) {
        if let Some(d) = page_text_layout_plain(p, b.id, dpi) {
            b.h = d.height * T16;
        }
    }
    if boxes != page_text(p) {
        page_text_replace(p, boxes);
    }
    page_text(p) != was
}

/// What drawing the page's text costs, in page_cost's measure (page.rs): its letters' pixels, and a share for each byte
/// laid out.
pub fn page_text_cost(p: &Page) -> f64 {
    let page = p.w.max(0) as f64 * p.h.max(0) as f64;
    page_text(p).iter().map(|b| (b.text.len() as f64 * (b.em() as f64).powi(2)).min(2.0 * page) + COST_PER_POINT * b.text.len() as f64).sum()
}

// ---- drawn ----

/// Something drawn in black on a white canvas of its own, as large as `r`, then put on c with every pixel the darker.
fn darkened(c: &mut Canvas, r: Rect, gray: u8, draw: impl FnOnce(&mut Canvas)) {
    if rect_is_empty(rect_intersect(r, c.clip)) {
        return;
    }
    let mut k = Canvas::default();
    if canvas_init(&mut k, r.w, r.h) != 0 {
        return;
    }
    draw(&mut k);
    let cover: Vec<u8> = (0..r.h).flat_map(|y| k.px[(y * k.stride) as usize..(y * k.stride + r.w) as usize].iter().map(|&p| 255 - p)).collect();
    canvas_darken(c, &cover, r.w, r.h, r.x, r.y, gray);
}

fn bar(c: &mut Canvas, r: Rect) {
    darkened(c, r, 0, |k| canvas_fill(k, Rect { x: 0, y: 0, w: r.w, h: r.h }, 0));
}

impl TextBoxLayout {
    /// The thickness of a line drawn with the letters of line l (an underline, a task's box, a rule).
    fn pen(&self, l: &TextLine) -> i32 {
        self.em_px(l, 5).max(if self.b.em() >= 24.0 { 2 } else { 1 })
    }

    fn draw(&self, c: &mut Canvas) {
        for l in &self.lines {
            let (up, down) = (self.em_px(l, 125), self.em_px(l, 50));
            if l.baseline + down < c.clip.y || l.baseline - up > c.clip.y + c.clip.h {
                continue;
            }
            self.draw_line(c, l);
        }
        if let Some(l) = self.lines.last().filter(|_| self.more) {
            // there is more: a small mark at the box's foot, pointing down, just past its right side, clear of the words
            let s = px_of(&self.b, 0.15).max(3);
            let (x, y) = ((self.x + self.w).round() as i32 + s, l.baseline - s);
            darkened(c, Rect { x: x - s, y, w: 2 * s + 1, h: s + 1 }, 0, |k| {
                for i in 0..=s {
                    canvas_fill(k, Rect { x: i, y: i, w: 2 * (s - i) + 1, h: 1 }, 0);
                }
            });
        }
    }

    fn draw_line(&self, c: &mut Canvas, l: &TextLine) {
        let (p, s, f) = self.para(l);
        let em = self.b.em() * l.scale as f32 / 100.0;
        let t = self.pen(l);
        if f.block == Block::Rule && !self.sh.marks {
            let y = l.baseline - self.cap(l) / 2;
            bar(c, Rect { x: self.x.round() as i32, y: y - t / 2, w: self.w.round() as i32, h: t });
            return;
        }
        if f.field != 0 && l.index == 0 {
            self.draw_marker(c, l, em);
        }
        let (from, to) = ((l.start - s).max(f.marker.1), l.end - s);
        let i = f.parts.partition_point(|q| q.end <= from);
        for q in f.parts[i..].iter().take_while(|q| q.start < to) {
            if self.sh.unseen(q.look) {
                continue;
            }
            let (a, b) = (q.start.max(from), q.end.min(to));
            let mark = q.look & MARK != 0;
            let x = self.x + (l.shift + self.x_units(l, a)) as f64 * self.per();
            font_page_draw(c, self.sh.face(q.look), em, x, l.baseline, &p[a..b], if mark { MARKER_GRAY } else { 0 });
            if q.look & LINK != 0 && !mark {
                self.underline(c, l, em, x, a, a + p[a..b].trim_end().len(), q.look);
            }
        }
    }

    /// The line under a link's words, broken where a letter comes down through it.
    #[allow(clippy::too_many_arguments)]
    fn underline(&self, c: &mut Canvas, l: &TextLine, em: f32, x: f64, a: usize, b: usize, look: u8) {
        let (p, _, _) = self.para(l);
        let (x0, x1) = (x.round() as i32, self.px(l, self.x_units(l, b)));
        // (on the paper's rules a little higher, clear of the rule)
        let down = self.em_px(l, if self.sh.pitch.is_some() { 7 } else { 11 }).max(2);
        let (t, y) = (self.pen(l), l.baseline + down);
        let gap = t + 1;
        let r = Rect { x: x0, y, w: x1 - x0, h: t };
        if r.w <= 0 || rect_is_empty(rect_intersect(r, c.clip)) {
            return;
        }
        let mut k = Canvas::default();
        if canvas_init(&mut k, r.w + 2 * gap, t + 2) != 0 {
            return;
        }
        font_page_draw(&mut k, self.sh.face(look), em, x - (x0 - gap) as f64, 1 - down, &p[a..b], 0);
        let inked: Vec<bool> = (0..k.w).map(|x| (0..k.h).any(|y| k.px[(y * k.stride + x) as usize] < 160)).collect();
        let clear = |x: i32| !inked[x as usize..(x + 2 * gap + 1).min(k.w) as usize].contains(&true);
        let mut row: Vec<u8> = (0..r.w).map(|x| if clear(x) { 255 } else { 0 }).collect();
        // (a bit of line left beside such a letter reads as a speck of ink: none that short, unless it is all there is)
        let short = self.em_px(l, 12) as usize;
        if row.chunk_by(|a, b| a == b).any(|run| run[0] != 0 && run.len() > short) {
            row.chunk_by_mut(|a, b| a == b).filter(|run| run.len() <= short).for_each(|run| run.fill(0));
        }
        for i in 0..t {
            canvas_darken(c, &row, r.w, 1, r.x, r.y + i, 0);
        }
    }

    /// A list's bullet or number, or a task's box.
    fn draw_marker(&self, c: &mut Canvas, l: &TextLine, em: f32) {
        let (p, _, f) = self.para(l);
        let lead = BoxShaper::lead(p, f, f.marker.0);
        let words = p[f.marker.0..f.marker.1].trim_end();
        let at = |u: i32| self.x + (l.shift + lead + u) as f64 * self.per();
        let face = self.sh.face(0);
        if let Some(k) = self.task(l) {
            if self.sh.marks {
                font_page_draw(c, face, em, at(0), l.baseline, p[f.marker.0..f.task_at].trim_end(), MARKER_GRAY);
            }
            return self.draw_task(c, k, self.pen(l));
        }
        if self.sh.marks {
            font_page_draw(c, face, em, at(0), l.baseline, words, MARKER_GRAY);
        } else if words.as_bytes()[0].is_ascii_digit() {
            // (numbers end at one place, so 9 and 10 are under one another)
            let w = font_page_width(face, words);
            font_page_draw(c, face, em, at(f.field - units(NUMBER_GAP) - w), l.baseline, words, 0);
        } else {
            // a bullet in the middle of a small letter
            let r = em * 0.115;
            let (cx, cy) = (at(units(62)) as f32, l.baseline as f32 - em * font_page_metrics(self.sh.family).x_height as f32 / PAGE_EM as f32 * 0.52);
            let q = Rect { x: (cx - r).floor() as i32 - 1, y: (cy - r).floor() as i32 - 1, w: (2.0 * r).ceil() as i32 + 3, h: (2.0 * r).ceil() as i32 + 3 };
            darkened(c, q, 0, |k| canvas_disc_aa(k, cx - q.x as f32, cy - q.y as f32, r, 0, 1.0));
        }
    }

    fn draw_task(&self, c: &mut Canvas, k: TextTask, t: i32) {
        let s = k.rect.w;
        darkened(c, rect_inflate(k.rect, 1), 0, |d| {
            canvas_rect_outline(d, Rect { x: 1, y: 1, w: s, h: s }, t, 0);
            if k.done {
                let at = |f: f32| 1.0 + f * s as f32;
                let w = t as f32 * 1.5;
                canvas_line_aa(d, at(0.24), at(0.52), at(0.43), at(0.72), w, 0);
                canvas_line_aa(d, at(0.43), at(0.72), at(0.77), at(0.29), w, 0);
            }
        });
    }
}

/// Draws the page's text over region of c, every box in its order, over whatever is there (page.rs render_from calls it
/// after the last stroke; the editor again where a pen just drew over text). With a mask, its marked tiles only.
pub fn page_text_render(c: &mut Canvas, p: &Page, region: Rect, dpi: f32, mask: Option<&TileMask>) {
    let saved = c.clip;
    let page = Rect { x: 0, y: 0, w: p.w, h: p.h };
    for i in 0..page_text(p).len() {
        let Some(d) = layout_at(p, i, dpi) else { continue };
        let r = rect_intersect(rect_intersect(d.bounds, page), rect_intersect(region, saved));
        if rect_is_empty(r) {
            continue;
        }
        let mut in_rect = |q: Rect| {
            canvas_set_clip(c, q);
            d.draw(c);
        };
        match mask {
            None => in_rect(r),
            Some(m) => tile_mask_runs(m, r).for_each(in_rect),
        }
    }
    c.clip = saved;
}

/// The renderer's fingerprint (page.rs) moved by a sample of typed text: every look, in every face, on rules and off
/// them. A build that draws any of it otherwise trusts none of another's pictures.
pub fn page_text_fingerprint(fp: u64) -> u64 {
    let mut p = page_new(700, 900, PAPER_MEDIUM_NM);
    let words = "# Head *lean*\n- item [words](https://a.example) `code`\n- [ ] do\n- [x] done **bold**\n1. one\n---\n```\nx = 1\n```\nplain gjpqy";
    for (i, _) in TEXT_FACES.iter().enumerate() {
        let b = TextBox { x: (10 + 340 * (i as i32 % 2)) * T16, y: (90 + 270 * (i as i32 / 2)) * T16, w: 330 * T16, size: 26 * T16 as u32, face: i as u16, flags: (i as u8 / 2) % 2, align: i as u8 % 3, text: words.to_string(), ..Default::default() };
        let _ = page_text_put(&mut p, b);
    }
    let mut c = Canvas::default();
    if canvas_init(&mut c, p.w, p.h) != 0 {
        return 0;
    }
    page_text_render(&mut c, &p, Rect { x: 0, y: 0, w: p.w, h: p.h }, 150.0, None);
    c.px.iter().fold(fp ^ 0x5445_5854, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notelink::LinkTo;

    const DPI: f32 = 300.0;

    fn px16(mm: f32) -> i32 {
        (mm * DPI / 25.4 * T16 as f32).round() as i32
    }
    fn a_box(text: &str) -> TextBox {
        TextBox { x: px16(12.0), y: px16(30.0), w: px16(110.0), size: px16(4.2) as u32, text: text.to_string(), ..Default::default() }
    }
    fn page_of(paper: PaperKind, b: TextBox) -> Box<Page> {
        let mut p = page_new(1860, 2480, paper);
        page_text_set(&mut p, b, DPI).unwrap();
        p
    }
    fn of(b: TextBox) -> TextBoxLayout {
        let p = page_of(PAPER_BLANK, b);
        (*page_text_layout(&p, 1, DPI).unwrap()).clone()
    }
    fn words(d: &TextBoxLayout) -> Vec<String> {
        d.lines().iter().map(|l| d.text_box().text[l.start..l.end].trim_end().to_string()).collect()
    }
    fn drawn_page(p: &Page) -> Canvas {
        let mut c = Canvas::default();
        canvas_init(&mut c, p.w, p.h);
        page_render(&mut c, p, Rect { x: 0, y: 0, w: p.w, h: p.h }, DPI);
        c
    }
    const LONG: &str = "The harbour wall was finished in the spring, and by the summer the *smaller* boats had **moved** in behind it, two and three to a ring.";

    #[test]
    fn breaks_do_not_depend_on_the_scale() {
        for face in 0..TEXT_FACES.len() as u16 {
            let b = TextBox { face, w: 20_790, size: 780, ..a_box(LONG) };
            let want = words(&of(b.clone()));
            assert!(want.len() >= 3);
            for k in [2, 3, 5] {
                let s = TextBox { x: b.x / k, y: b.y / k, w: b.w / k, size: b.size / k as u32, ..b.clone() };
                assert_eq!(words(&of(s)), want, "face {face} at 1/{k}");
            }
        }
    }

    #[test]
    fn a_caret_and_its_place_are_each_others() {
        let text = "# Harbour\n\nplain and `code` with **bold words** in it, long enough to break over the box's width twice or so, w\u{e9}ll\n- item one\n  - item two\n12. twelve\n- [x] done";
        for first in [None, Some(0)] {
            for align in 0..3 {
                let mut p = page_of(PAPER_BLANK, TextBox { align, ..a_box(text) });
                page_text_set_editing(&mut p, first.map(|first| (1, TypedLook { first, open: None })));
                let d = page_text_layout(&p, 1, DPI).unwrap();
                if first.is_none() {
                    continue; // (carets are asked for in the box being typed in; the other look only draws)
                }
                for (i, _) in text.char_indices().chain([(text.len(), ' ')]) {
                    let r = d.caret(i, false).unwrap();
                    let (at, end) = d.offset_at(r.x, r.y + r.h / 2);
                    // (a character that takes no room has two carets in one place)
                    let back = d.caret(at, end).unwrap();
                    assert!((back.x - r.x).abs() <= 1 && back.y == r.y, "align {align} byte {i}: {r:?} {at} {back:?}");
                }
            }
        }
    }

    #[test]
    fn lines_lie_on_the_papers_rules() {
        for (paper, mm) in [(PAPER_MEDIUM, 7.1f32), (PAPER_NARROW, 5.5), (PAPER_WIDE_NM, 9.0), (PAPER_CORNELL, 7.1)] {
            let mut b = a_box(&format!("# Head\n{LONG}\n\n- one"));
            b.flags = TEXT_ON_RULES;
            let p = page_of(paper, b);
            let rules = paper_text_rules(paper, p.h, DPI).unwrap();
            assert!((rules.pitch - mm * DPI / 25.4).abs() < 0.01);
            let d = page_text_layout(&p, 1, DPI).unwrap();
            for l in d.lines() {
                assert!(rules.ys.contains(&(l.baseline + 9)), "{paper:?}: {l:?} is 0.8 mm over a rule");
            }
            // (the paper draws a rule where they say one is)
            let mut c = Canvas::default();
            canvas_init(&mut c, p.w, p.h);
            page_paper_render(&mut c, &p, Rect { x: 0, y: 0, w: p.w, h: p.h }, DPI);
            for &y in &rules.ys {
                assert!(c.px[(y * c.stride + 1200) as usize] < 255 && c.px[((y - 4) * c.stride + 1200) as usize] == 255, "{paper:?} rule at {y}");
            }
        }
    }

    #[test]
    fn a_page_in_pieces_is_the_page() {
        let mut p = page_of(PAPER_MEDIUM, TextBox { flags: TEXT_ON_RULES, ..a_box(&format!("# A head\n{LONG}\n- [ ] a task\n- [the words of a link, gjpqy](https://a.example)")) });
        page_text_set(&mut p, TextBox { id: 2, face: 2, y: px16(110.0), align: TEXT_CENTER, ..a_box(LONG) }, DPI).unwrap();
        let mut prm = ToolParams::default();
        tool_params_default(TOOL_MARKER, &mut prm);
        let mut s = stroke_new(TOOL_MARKER, &prm, 7);
        for k in 0..60 {
            stroke_append(&mut s, &PenSample { x: 200.0 + 14.0 * k as f32, y: 420.0 + 9.0 * k as f32, pressure: 0.6, t_ms: k * 8, ..Default::default() }, DPI);
        }
        page_add(&mut p, s);
        let whole = drawn_page(&p);
        let mut c = Canvas::default();
        canvas_init(&mut c, p.w, p.h);
        let (w, h) = (137, 91);
        for y in (0..p.h).step_by(h) {
            for x in (0..p.w).step_by(w) {
                page_render(&mut c, &p, Rect { x, y, w: w as i32, h: h as i32 }, DPI);
            }
        }
        assert!(c.px == whole.px, "in rectangles");
        // tiles marked here and there, over a page drawn without them: only they change
        let mut m = tile_mask_new(p.w, p.h).unwrap();
        for k in 0..40 {
            tile_mask_mark(&mut m, Rect { x: (k * 211) % 1700, y: 300 + (k * 97) % 1300, w: 60, h: 40 });
        }
        tile_mask_seal(&mut m);
        let mut t = whole.clone();
        for r in tile_mask_runs(&m, Rect { x: 0, y: 0, w: p.w, h: p.h }) {
            canvas_fill(&mut t, r, 7);
        }
        page_render_tiles(&mut t, &p, Rect { x: 0, y: 0, w: p.w, h: p.h }, &Rc::new(m), DPI);
        assert!(t.px == whole.px, "in tiles");
        // and put on again it is what it was
        page_text_render(&mut t, &p, Rect { x: 0, y: 0, w: p.w, h: p.h }, DPI, None);
        assert!(t.px == whole.px, "twice");
        assert!(rect_contains_rect(page_text_bounds(&p, DPI), page_text_layout(&p, 1, DPI).unwrap().bounds()));
    }

    #[test]
    fn a_box_shows_what_it_has_room_for() {
        let mut p = page_of(PAPER_BLANK, TextBox { h: px16(20.0), flags: TEXT_FIXED_H, ..a_box(&"line\n".repeat(30)) });
        let d = page_text_layout(&p, 1, DPI).unwrap();
        assert!(d.more() && d.lines().len() == 3, "{}", d.lines().len());
        // scrolled while it is typed in
        page_text_set_editing(&mut p, Some((1, TypedLook { first: 26, open: None })));
        let d = page_text_layout(&p, 1, DPI).unwrap();
        assert_eq!((d.first(), d.lines()[0].start, d.more()), (26, 130, true));
        // one that grows ends at the page's end
        let p = page_of(PAPER_BLANK, a_box(&"line\n".repeat(300)));
        let d = page_text_layout(&p, 1, DPI).unwrap();
        assert!(d.more() && d.lines().last().unwrap().baseline < p.h);
        let b = &page_text(&p)[0];
        assert_eq!(b.h, d.height() * T16);
    }

    #[test]
    fn links_and_tasks_have_their_places() {
        let text = "see [the chart room](grimoire:n:a1:p2) or [[Tide tables]]\n```\n[no](x.md)\n```\n- [x] done\n- [ ] to do, https://a.example/b";
        let l = text_links(text);
        assert_eq!(l.len(), 3);
        assert_eq!(&text[l[0].at.desc.unwrap().0..l[0].at.desc.unwrap().1], "the chart room");
        assert_eq!(l[2].at.to, LinkTo::Web("https://a.example/b".to_string()));
        let d = of(a_box(text));
        let at = d.links();
        assert_eq!(at.iter().map(|l| l.nth).collect::<Vec<_>>(), [0, 1, 2]);
        assert!(at[0].rects[0].x > d.lines()[0].x0 && at[1].rects[0].x > at[0].rects[0].x + at[0].rects[0].w);
        let t = d.tasks();
        assert_eq!(t.iter().map(|t| (t.done, text[t.at..].starts_with("- ["))).collect::<Vec<_>>(), [(true, true), (false, true)]);
        // a link over two lines has a rectangle on each
        let d = of(a_box(&format!("{} [these words go over the end of the line and on](https://a.example)", "word ".repeat(8))));
        assert_eq!(d.links()[0].rects.len(), 2);
    }

    #[test]
    fn a_links_line_leaves_no_specks() {
        // the line under the words' last px, below the baseline: there after an l, and no bit of it after a g
        for (word, ends) in [("sail", true), ("sailing", false)] {
            let p = page_of(PAPER_BLANK, a_box(&format!("[{word}](https://a.example)")));
            let (d, c) = (page_text_layout(&p, 1, DPI).unwrap(), drawn_page(&p));
            let (r, base) = (d.links()[0].rects[0], d.lines()[0].baseline);
            let dark = |x: i32| (base + 1..base + 12).any(|y| c.px[(y * c.stride + x) as usize] < 128);
            assert!(dark(r.x + 3), "{word}");
            assert_eq!((r.x + r.w - 2..r.x + r.w + 1).any(dark), ends, "{word}");
        }
    }
}
