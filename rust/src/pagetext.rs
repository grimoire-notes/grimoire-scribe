//! Typed text on a notebook's pages (Rust only, issue #405): the boxes a page has, and the chunk `TEXT` that keeps
//! them in its file (docs/FORMAT.md, Typed text). Nothing here draws: pagetextdraw.rs lays a box out and draws it.
//!
//! A box is a rectangle, a face, a size, how its lines lie, and its words, plain markdown (notemd.rs, notelink.rs). The
//! chunk is critical: a version that does not know it shows the page's ink and never writes the page. This version
//! reads it strictly: a chunk that does not read, or that says something of a later version, leaves the page
//! read-only with its bytes as they are.
//!
//! Geometry is in page pixels times 16 (T16), scaled with the page's points (store.rs scale_page). A page holds its
//! boxes in `Page.text`, None for a page without: such a page's file has no chunk and is what it always was.

use crate::notelink::{links_in_line, NoteLink};
use crate::notemd::{md_line_after, Block, Carry};
use crate::prelude::*;
use crate::textseen::LinkSpan;
use crate::textview::Dialect;

/// The chunk's tag: uppercase, critical.
pub const TEXT_TAG: &[u8; 4] = b"TEXT";
/// The chunk version this build writes, and the only one it reads whole.
pub const TEXT_VERSION: u8 = 1;
/// The most boxes on a page, bytes of UTF-8 in one box, and bytes of the chunk's data.
pub const TEXT_BOXES_MAX: usize = 64;
pub const TEXT_BOX_BYTES_MAX: usize = 16 << 10;
pub const TEXT_CHUNK_MAX: usize = 128 << 10;

/// A page pixel in the units boxes are kept in.
pub const T16: i32 = 16;

/// A box's flags. The bits this version knows; any other makes the page read-only.
/// its lines lie on the paper's
pub const TEXT_ON_RULES: u8 = 1;
/// its height was set by hand (else the box is as tall as its text, to the page's end)
pub const TEXT_FIXED_H: u8 = 2;
const TEXT_FLAGS: u8 = TEXT_ON_RULES | TEXT_FIXED_H;

pub const TEXT_LEFT: u8 = 0;
pub const TEXT_CENTER: u8 = 1;
pub const TEXT_RIGHT: u8 = 2;

/// The face numbers of the file, as ids of font.rs's families. The table is frozen (docs/FORMAT.md, Typed text): a
/// number keeps its face, and a new face takes the next one.
pub const TEXT_FACES: [&str; 6] = ["atkinson", "literata", "cozette", "creep2", "terminess", "noto-sans"];
/// The fixed face: code's, whatever the box's own.
pub const TEXT_FACE_FIXED: u16 = 4;

/// Where a box may lie and how large it and its letters may be, T16: the range a stroke's points are held to, the
/// largest page, and an em of 4 to 512 px. Outside them a chunk does not read.
const POS_MIN: i32 = -10_000 * T16;
const POS_MAX: i32 = 30_000 * T16;
const SIDE_MAX: i32 = 20_000 * T16;
const SIZE_MIN: u32 = 4 * T16 as u32;
const SIZE_MAX: u32 = 512 * T16 as u32;
/// The most a box's cell may be (0: the region is in no repeat).
const CELL_MAX: u16 = 1023;
/// A box's bytes besides its text and what a later version keeps after it.
const BOX_FIXED: usize = 4 + 16 + 4 + 2 + 1 + 1 + 2 + 2 + 4;

/// A box of typed text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextBox {
    /// not 0, no other box's on the page
    pub id: u32,
    /// the box, page px times 16. `h` is what its text took when it was last changed, or what was set by hand
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// the em, page px times 16
    pub size: u32,
    /// an index into TEXT_FACES
    pub face: u16,
    pub align: u8,
    pub flags: u8,
    /// the Custom layout region it fills (layout.rs LytBox: node and cell), 0 for none
    pub region: u16,
    pub cell: u16,
    /// markdown, never empty
    pub text: String,
    /// what a later version keeps after the text, carried
    pub rest: Vec<u8>,
}

impl Default for TextBox {
    fn default() -> TextBox {
        TextBox {
            id: 0,
            x: 0,
            y: 0,
            w: T16,
            h: 0,
            size: 50 * T16 as u32,
            face: 0,
            align: TEXT_LEFT,
            flags: 0,
            region: 0,
            cell: 0,
            text: String::new(),
            rest: Vec::new(),
        }
    }
}

impl TextBox {
    pub fn on_rules(&self) -> bool {
        self.flags & TEXT_ON_RULES != 0
    }
    pub fn fixed_h(&self) -> bool {
        self.flags & TEXT_FIXED_H != 0
    }
    /// The box in whole page pixels: each edge rounded, so boxes that meet still do.
    pub fn rect(&self) -> Rect {
        let at = |v: i32| (v + T16 / 2).div_euclid(T16);
        let (x0, y0) = (at(self.x), at(self.y));
        Rect { x: x0, y: y0, w: (at(self.x + self.w) - x0).max(1), h: (at(self.y + self.h) - y0).max(0) }
    }
    /// The box made to fill `r` (page px).
    pub fn set_rect(&mut self, r: Rect) {
        (self.x, self.y, self.w, self.h) = (r.x * T16, r.y * T16, r.w * T16, r.h * T16);
        self.clamp();
    }
    /// The em in page pixels.
    pub fn em(&self) -> f32 {
        self.size as f32 / T16 as f32
    }
    fn clamp(&mut self) {
        self.x = self.x.clamp(POS_MIN, POS_MAX);
        self.y = self.y.clamp(POS_MIN, POS_MAX);
        self.w = self.w.clamp(T16, SIDE_MAX);
        self.h = self.h.clamp(0, SIDE_MAX);
        self.size = self.size.clamp(SIZE_MIN, SIZE_MAX);
        self.cell = self.cell.min(CELL_MAX);
    }
    fn in_range(&self) -> bool {
        (POS_MIN..=POS_MAX).contains(&self.x)
            && (POS_MIN..=POS_MAX).contains(&self.y)
            && (T16..=SIDE_MAX).contains(&self.w)
            && (0..=SIDE_MAX).contains(&self.h)
            && (SIZE_MIN..=SIZE_MAX).contains(&self.size)
            && self.cell <= CELL_MAX
    }
    fn bytes(&self) -> usize {
        4 + BOX_FIXED + self.text.len() + self.rest.len()
    }
}

/// How the box being typed in is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TypedLook {
    /// the first of its lines shown (a text longer than its box scrolls in it)
    pub first: usize,
    /// the link that shows where it goes, by the byte it starts at: the one the caret is in (textseen.rs link_open). Every
    /// other stands as its words, as it is read
    pub open: Option<usize>,
}

/// A page's boxes, in the order they are drawn. Changed only through the functions below, which keep `key` the hash of
/// what is drawn (pagetextdraw.rs keeps layouts by it).
#[derive(Clone, Debug, Default)]
pub struct PageText {
    boxes: Vec<TextBox>,
    key: u64,
    /// each box's own
    keys: Vec<u64>,
    /// the box being typed in, drawn with its markers, and how. Never written.
    editing: Option<(u32, TypedLook)>,
}

impl PartialEq for PageText {
    fn eq(&self, o: &PageText) -> bool {
        self.boxes == o.boxes
    }
}

impl PageText {
    pub fn boxes(&self) -> &[TextBox] {
        &self.boxes
    }
    /// A number for the boxes as they are: another one when anything of them changed.
    pub fn key(&self) -> u64 {
        self.key
    }
    pub fn editing(&self) -> Option<(u32, TypedLook)> {
        self.editing
    }
    fn made(boxes: Vec<TextBox>) -> PageText {
        let mut t = PageText { boxes, ..Default::default() };
        t.rekey();
        t
    }
    /// The same for box i alone.
    pub fn box_key(&self, i: usize) -> u64 {
        self.keys.get(i).copied().unwrap_or(0)
    }
    fn rekey(&mut self) {
        let mix = |h: u64, v: u64| {
            let h = (h ^ v).wrapping_mul(0x100_0000_01b3);
            h ^ (h >> 32)
        };
        let key = |b: &TextBox| {
            let mut d = Vec::with_capacity(b.bytes());
            write_box(b, &mut d);
            d.chunks(8).fold(0xcbf2_9ce4_8422_2325u64, |h, c| {
                let mut w = [0u8; 8];
                w[..c.len()].copy_from_slice(c);
                mix(h, u64::from_le_bytes(w))
            })
        };
        self.keys = self.boxes.iter().map(key).collect();
        self.key = self.keys.iter().fold(1, |h, &k| mix(h, k));
    }
}

/// Why a box was not put on a page (page_text_put).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRefused {
    /// the page is read-only
    ReadOnly,
    /// the page has TEXT_BOXES_MAX boxes
    Boxes,
    /// the box's text is over TEXT_BOX_BYTES_MAX
    BoxFull,
    /// the page's boxes would be over TEXT_CHUNK_MAX together
    PageFull,
}

// ---- a page's boxes ----

/// The page's boxes, in the order they are drawn (none for most pages).
pub fn page_text(p: &Page) -> &[TextBox] {
    p.text.as_ref().map_or(&[], |t| &t.boxes)
}

pub fn page_text_get(p: &Page, id: u32) -> Option<&TextBox> {
    page_text(p).iter().find(|b| b.id == id)
}

/// An id no box of the page has.
pub fn page_text_new_id(p: &Page) -> u32 {
    let most = page_text(p).iter().map(|b| b.id).max().unwrap_or(0);
    // (past the largest number there is, the smallest that is free)
    most.checked_add(1).unwrap_or_else(|| (1..=u32::MAX).find(|&i| page_text_get(p, i).is_none()).unwrap_or(1))
}

/// Text as a box keeps it: line breaks as `\n`, no other control character but the tab.
pub fn text_clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\r' => {
                if it.peek() != Some(&'\n') {
                    out.push('\n');
                }
            }
            '\n' | '\t' => out.push(c),
            '\u{2028}' | '\u{2029}' => out.push('\n'),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// Whether a text says nothing: a box of it is no box.
pub fn text_is_blank(s: &str) -> bool {
    s.chars().all(char::is_whitespace)
}

/// Puts a box on the page: in place of the box with its id, or as the last. One whose text is blank takes that box
/// away. Its numbers are brought into the ranges the file has. What was there before (None: no box), or why nothing
/// was done.
pub fn page_text_put(p: &mut Page, mut b: TextBox) -> Result<Option<TextBox>, TextRefused> {
    if p.readonly || p.heavy {
        return Err(TextRefused::ReadOnly);
    }
    if text_is_blank(&b.text) {
        return Ok(page_text_remove(p, b.id));
    }
    b.clamp();
    b.text = text_clean(&b.text);
    b.flags &= TEXT_FLAGS;
    b.align = b.align.min(TEXT_RIGHT);
    b.face = if (b.face as usize) < TEXT_FACES.len() { b.face } else { 0 };
    if b.region == 0 {
        b.cell = 0;
    }
    if b.text.len() > TEXT_BOX_BYTES_MAX {
        return Err(TextRefused::BoxFull);
    }
    if b.id == 0 {
        b.id = page_text_new_id(p);
    }
    let at = page_text(p).iter().position(|o| o.id == b.id);
    if at.is_none() && page_text(p).len() >= TEXT_BOXES_MAX {
        return Err(TextRefused::Boxes);
    }
    let others: usize = page_text(p).iter().filter(|o| o.id != b.id).map(TextBox::bytes).sum();
    if 4 + others + b.bytes() > TEXT_CHUNK_MAX {
        return Err(TextRefused::PageFull);
    }
    let t = p.text.get_or_insert_with(Default::default);
    let was = match at {
        Some(i) => Some(std::mem::replace(&mut t.boxes[i], b)),
        None => {
            t.boxes.push(b);
            None
        }
    };
    t.rekey();
    Ok(was)
}

/// Whether the page takes `more` boxes besides its own (a paste), or why not.
pub fn page_text_room(p: &Page, more: &[TextBox]) -> Result<(), TextRefused> {
    if p.readonly || p.heavy {
        return Err(TextRefused::ReadOnly);
    }
    if page_text(p).len() + more.len() > TEXT_BOXES_MAX {
        return Err(TextRefused::Boxes);
    }
    if 4 + page_text(p).iter().chain(more).map(TextBox::bytes).sum::<usize>() > TEXT_CHUNK_MAX {
        return Err(TextRefused::PageFull);
    }
    Ok(())
}

/// Takes box `id` off the page: the box, or None when the page has none (or is read-only).
pub fn page_text_remove(p: &mut Page, id: u32) -> Option<TextBox> {
    if p.readonly {
        return None;
    }
    let t = p.text.as_deref_mut()?;
    let i = t.boxes.iter().position(|b| b.id == id)?;
    let b = t.boxes.remove(i);
    t.rekey();
    if t.boxes.is_empty() {
        p.text = None;
    }
    Some(b)
}

/// All the page's boxes as they were or are to be (undo, Clear page): None for none.
pub fn page_text_replace(p: &mut Page, boxes: Vec<TextBox>) {
    p.text = (!boxes.is_empty()).then(|| Box::new(PageText::made(boxes)));
}

/// One box as a change found it and left it: its place among the page's, and it (None: the page had, or has, no such
/// box).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxEdit {
    pub before: Option<(usize, TextBox)>,
    pub after: Option<(usize, TextBox)>,
}

impl BoxEdit {
    pub fn id(&self) -> u32 {
        self.before.as_ref().or(self.after.as_ref()).map_or(0, |b| b.1.id)
    }
}

/// What an undo step keeps of a change to a page's boxes: those it changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextStep {
    pub boxes: Vec<BoxEdit>,
}

impl TextStep {
    /// Its size in memory, about.
    pub fn bytes(&self) -> usize {
        self.boxes.iter().flat_map(|b| [&b.before, &b.after]).flatten().map(|b| b.1.bytes()).sum()
    }
}

/// What changed from the boxes `before` to those `after`: None when nothing did.
pub fn text_edit(before: &[TextBox], after: &[TextBox]) -> Option<TextStep> {
    let find = |v: &[TextBox], id: u32| v.iter().position(|b| b.id == id).map(|i| (i, v[i].clone()));
    let mut boxes: Vec<BoxEdit> = Vec::new();
    for b in before.iter().chain(after.iter()) {
        if boxes.iter().any(|e| e.id() == b.id) {
            continue;
        }
        let e = BoxEdit { before: find(before, b.id), after: find(after, b.id) };
        if e.before.as_ref().map(|b| &b.1) != e.after.as_ref().map(|b| &b.1) {
            boxes.push(e);
        }
    }
    (!boxes.is_empty()).then_some(TextStep { boxes })
}

/// The boxes of a change put back as they were (`undo`) or as they were left.
pub fn page_text_apply(p: &mut Page, e: &TextStep, undo: bool) {
    let mut boxes: Vec<TextBox> = page_text(p).iter().filter(|b| !e.boxes.iter().any(|c| c.id() == b.id)).cloned().collect();
    let mut back: Vec<&(usize, TextBox)> = e.boxes.iter().filter_map(|c| if undo { c.before.as_ref() } else { c.after.as_ref() }).collect();
    back.sort_by_key(|b| b.0);
    for (i, b) in back {
        boxes.insert((*i).min(boxes.len()), b.clone());
    }
    page_text_replace(p, boxes);
}

/// The box typed in now, drawn with its markers (None: no box is). A page drawn so is never kept as the page's own
/// drawing (page_text_editing).
pub fn page_text_set_editing(p: &mut Page, editing: Option<(u32, TypedLook)>) {
    if let Some(t) = p.text.as_deref_mut() {
        t.editing = editing.filter(|&(id, _)| t.boxes.iter().any(|b| b.id == id));
    }
}

/// Whether the page draws a box as it is typed in: its picture is not what its file shows.
pub fn page_text_editing(p: &Page) -> bool {
    p.text.as_ref().is_some_and(|t| t.editing.is_some())
}

/// The boxes scaled with the page's points (store.rs scale_page): across by sx, down by sy. The em goes with the
/// width, so a line breaks where it did.
pub fn page_text_scale(p: &mut Page, sx: f32, sy: f32) {
    let Some(t) = p.text.as_deref_mut() else { return };
    let by = |v: i32, k: f32| (v as f64 * k as f64).round_ties_even().clamp(i32::MIN as f64, i32::MAX as f64) as i32;
    for b in &mut t.boxes {
        (b.x, b.w) = (by(b.x, sx), by(b.w, sx));
        (b.y, b.h) = (by(b.y, sy), by(b.h, sy));
        b.size = by(b.size as i32, sx).max(0) as u32;
        b.clamp();
    }
    t.rekey();
}

// ---- the links in a text ----

/// A link in a box's text: its number among the text's (what links.ini's `text.` line names), and where it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextLink {
    pub nth: usize,
    /// the whole link, its words and its target, bytes of the text (notelink.rs NoteLink, moved to the text's start)
    pub at: NoteLink,
}

/// The links of a box's text in order, as they are drawn (none inside code): the one reading of them that the drawing,
/// a tap and links.ini share.
pub fn text_links(text: &str) -> Vec<TextLink> {
    let mut out = Vec::new();
    let mut carry = Carry::None;
    let mut s = 0;
    for p in text.split('\n') {
        let m = md_line_after(p, carry);
        carry = m.carry;
        if !matches!(m.block, Block::Code | Block::Fence | Block::Rule) {
            for l in links_in_line(p, Dialect::Md).into_iter().filter(|l| l.start >= m.marker_end) {
                let by = |r: (usize, usize)| (r.0 + s, r.1 + s);
                out.push(TextLink { nth: out.len(), at: NoteLink { start: l.start + s, end: l.end + s, target: by(l.target), desc: l.desc.map(by), to: l.to } });
            }
        }
        s += p.len() + 1;
    }
    out
}

/// Those of them with more to them than the words that are read: a target, brackets.
pub fn text_link_spans(text: &str) -> Vec<LinkSpan> {
    text_links(text).into_iter().map(|l| LinkSpan { start: l.at.start, end: l.at.end, words: l.at.desc.unwrap_or(l.at.target) }).filter(|l| l.words != (l.start, l.end)).collect()
}

// ---- the chunk ----

fn write_box(b: &TextBox, w: &mut Vec<u8>) {
    w.extend_from_slice(&((BOX_FIXED + b.text.len() + b.rest.len()) as u32).to_le_bytes());
    w.extend_from_slice(&b.id.to_le_bytes());
    for v in [b.x, b.y, b.w, b.h] {
        w.extend_from_slice(&v.to_le_bytes());
    }
    w.extend_from_slice(&b.size.to_le_bytes());
    w.extend_from_slice(&b.face.to_le_bytes());
    w.push(b.align);
    w.push(b.flags);
    w.extend_from_slice(&b.region.to_le_bytes());
    w.extend_from_slice(&b.cell.to_le_bytes());
    w.extend_from_slice(&(b.text.len() as u32).to_le_bytes());
    w.extend_from_slice(b.text.as_bytes());
    w.extend_from_slice(&b.rest);
}

/// The chunk's data for these boxes.
pub fn text_chunk(boxes: &[TextBox]) -> Vec<u8> {
    let mut w = Vec::with_capacity(4 + boxes.iter().map(TextBox::bytes).sum::<usize>());
    w.extend_from_slice(&[TEXT_VERSION, 0]);
    w.extend_from_slice(&(boxes.len() as u16).to_le_bytes());
    for b in boxes {
        write_box(b, &mut w);
    }
    w
}

/// What a chunk's data reads as: its boxes, and why the page is read-only with it (None: this version reads all of
/// it, and writes it back byte for byte).
#[derive(Debug, Default)]
pub struct TextRead {
    pub text: Option<PageText>,
    pub readonly: Option<&'static str>,
}

struct Cur<'a>(&'a [u8]);
impl<'a> Cur<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Option<i32> {
        self.u32().map(|v| v as i32)
    }
}

fn read_box(c: &mut Cur) -> Option<TextBox> {
    let len = c.u32()? as usize;
    let mut b = Cur(c.take(len)?);
    let mut t = TextBox { id: b.u32()?, x: b.i32()?, y: b.i32()?, w: b.i32()?, h: b.i32()?, size: b.u32()?, face: b.u16()?, align: b.u8()?, flags: b.u8()?, region: b.u16()?, cell: b.u16()?, ..Default::default() };
    let n = b.u32()? as usize;
    if n == 0 || n > TEXT_BOX_BYTES_MAX || t.id == 0 || !t.in_range() {
        return None;
    }
    t.text = std::str::from_utf8(b.take(n)?).ok()?.to_string();
    t.rest = b.0.to_vec();
    Some(t)
}

fn read_boxes(c: &mut Cur) -> Option<Vec<TextBox>> {
    let n = c.u16()? as usize;
    if n == 0 || n > TEXT_BOXES_MAX {
        return None;
    }
    let mut boxes: Vec<TextBox> = Vec::with_capacity(n);
    for _ in 0..n {
        let b = read_box(c)?;
        if boxes.iter().any(|o| o.id == b.id) {
            return None;
        }
        boxes.push(b);
    }
    c.0.is_empty().then_some(boxes)
}

/// Reads a `TEXT` chunk's data. A chunk of a later version is not drawn; one that says something this version lacks (a
/// flag, a face, a way to lie) is drawn as far as it is known; one that does not read has no boxes. Each leaves the
/// page read-only.
pub fn text_read(d: &[u8]) -> TextRead {
    let bad = |why| TextRead { text: None, readonly: Some(why) };
    let mut c = Cur(d);
    let (Some(version), Some(flags)) = (c.u8(), c.u8()) else { return bad("typed text that does not read") };
    if version > TEXT_VERSION {
        return bad("typed text of a later version");
    }
    let boxes = if version == TEXT_VERSION && d.len() <= TEXT_CHUNK_MAX { read_boxes(&mut c) } else { None };
    let Some(boxes) = boxes else { return bad("typed text that does not read") };
    let newer = flags != 0 || boxes.iter().any(|b| b.flags & !TEXT_FLAGS != 0 || b.align > TEXT_RIGHT || b.face as usize >= TEXT_FACES.len());
    TextRead { text: Some(PageText::made(boxes)), readonly: newer.then_some("typed text with something of a later version") }
}

/// Where the first chunk `tag` of a page's tail is, its header with it. The chunks before it must read.
pub fn tail_chunk(tail: &[u8], tag: &[u8; 4]) -> Option<(usize, usize)> {
    let mut at = 0usize;
    while let Some(h) = tail.get(at..at + 8) {
        let end = (at + 8).checked_add(u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize)?;
        if end > tail.len() {
            return None;
        }
        if &h[..4] == tag {
            return Some((at, end));
        }
        at = end;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_box(id: u32, text: &str) -> TextBox {
        TextBox { id, x: 100 * T16, y: 200 * T16 + 3, w: 900 * T16, h: 70 * T16, size: 50 * T16 as u32, text: text.to_string(), ..Default::default() }
    }

    #[test]
    fn the_chunk_reads_back_as_it_was_written() {
        let boxes = vec![
            a_box(1, "# Reading list\n- [ ] The tide tables"),
            TextBox { face: 5, align: TEXT_RIGHT, flags: TEXT_ON_RULES | TEXT_FIXED_H, region: 12, cell: 7, rest: vec![9, 8, 7], x: -40, ..a_box(9, "\u{e1}\u{1f642}") },
        ];
        let d = text_chunk(&boxes);
        let r = text_read(&d);
        assert_eq!(r.readonly, None);
        assert_eq!(r.text.as_ref().unwrap().boxes(), &boxes[..]);
        assert_eq!(text_chunk(r.text.unwrap().boxes()), d);
    }

    #[test]
    fn a_chunk_that_does_not_read_has_no_boxes() {
        let good = text_chunk(&[a_box(1, "one"), a_box(2, "two")]);
        assert!(text_read(&good).text.is_some());
        for n in 0..good.len() {
            let r = text_read(&good[..n]);
            assert!(r.text.is_none() && r.readonly.is_some(), "cut to {n}");
        }
        let with = |f: &dyn Fn(&mut Vec<u8>)| {
            let mut d = good.clone();
            f(&mut d);
            text_read(&d)
        };
        assert!(with(&|d| d.push(0)).text.is_none(), "bytes after the last box");
        assert!(with(&|d| d[8] = 0).text.is_none(), "an id of 0");
        assert!(with(&|d| d[4 + 43 + 4] = 1).text.is_none(), "an id twice");
        assert!(with(&|d| d[2] = 0).text.is_none(), "no box");
        assert!(with(&|d| d[2] = 3).text.is_none(), "a box that is not there");
        assert!(with(&|d| d[0] = 0).text.is_none(), "version 0");
        assert!(with(&|d| d[44] = 0xFF).text.is_none(), "bytes that are not UTF-8");
        assert!(with(&|d| d[28..32].fill(0)).text.is_none(), "letters of no size");
        assert_eq!(with(&|d| d[0] = 2).readonly, Some("typed text of a later version"));
        // what a later version adds inside this one's records: drawn as far as known, read-only
        for (at, v) in [(1usize, 1u8), (32, 200), (34, 3), (35, 0x80)] {
            let r = with(&|d| d[at] = v);
            assert!(r.text.is_some() && r.readonly == Some("typed text with something of a later version"), "byte {at}");
        }
        // an empty box is never written, so one is not a chunk of this version's
        assert!(text_read(&text_chunk(&[TextBox { text: String::new(), ..a_box(1, "") }])).text.is_none());
        let many: Vec<TextBox> = (1..=TEXT_BOXES_MAX as u32 + 1).map(|i| a_box(i, "x")).collect();
        assert!(text_read(&text_chunk(&many)).text.is_none());
        assert!(text_read(&text_chunk(&many[..TEXT_BOXES_MAX])).text.is_some());
    }

    #[test]
    fn boxes_are_put_and_taken_within_the_caps() {
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        assert_eq!(page_text_put(&mut p, a_box(0, "first")), Ok(None));
        assert_eq!(page_text(&p)[0].id, 1);
        let k = p.text.as_ref().unwrap().key();
        assert_eq!(page_text_put(&mut p, a_box(1, "first,\r\nmore\u{7}")).unwrap().unwrap().text, "first");
        assert_eq!(page_text(&p)[0].text, "first,\nmore");
        assert_ne!(p.text.as_ref().unwrap().key(), k);
        assert_eq!(page_text_put(&mut p, a_box(2, &"y".repeat(TEXT_BOX_BYTES_MAX + 1))), Err(TextRefused::BoxFull));
        // a blank text takes its box away, and the last box leaves a page with none
        assert!(page_text_put(&mut p, a_box(1, " \n ")).unwrap().is_some());
        assert!(p.text.is_none());
        for i in 0..TEXT_BOXES_MAX {
            assert_eq!(page_text_put(&mut p, a_box(0, "a")), Ok(None), "box {i}");
        }
        assert_eq!(page_text_put(&mut p, a_box(0, "a")), Err(TextRefused::Boxes));
        let full = "z".repeat(TEXT_BOX_BYTES_MAX);
        let mut n = 0;
        while page_text_put(&mut p, a_box(n + 1, &full)).is_ok() {
            n += 1;
        }
        assert_eq!(n, 7, "128 KiB hold seven full boxes beside the small ones");
        let d = text_chunk(page_text(&p));
        assert!(d.len() <= TEXT_CHUNK_MAX && text_read(&d).readonly.is_none());
        p.readonly = true;
        assert_eq!(page_text_put(&mut p, a_box(1, "no")), Err(TextRefused::ReadOnly));
        assert!(page_text_remove(&mut p, 1).is_none());
    }

    #[test]
    fn a_change_is_taken_back_and_made_again() {
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        for t in ["one", "two", "three", "four"] {
            page_text_put(&mut p, a_box(0, t)).unwrap();
        }
        let was = page_text(&p).to_vec();
        assert_eq!(text_edit(&was, &was), None);
        // the second goes, the third changes, one is new
        page_text_remove(&mut p, 2);
        page_text_put(&mut p, a_box(3, "three, longer")).unwrap();
        page_text_put(&mut p, a_box(0, "five")).unwrap();
        let is = page_text(&p).to_vec();
        let e = text_edit(&was, &is).unwrap();
        assert_eq!(e.boxes.iter().map(BoxEdit::id).collect::<Vec<_>>(), [2, 3, 5]);
        for _ in 0..2 {
            page_text_apply(&mut p, &e, true);
            assert_eq!(page_text(&p), was);
            page_text_apply(&mut p, &e, false);
            assert_eq!(page_text(&p), is);
        }
        // a cleared page has no boxes, and gets every one back
        let e = text_edit(&is, &[]).unwrap();
        page_text_apply(&mut p, &e, false);
        assert!(p.text.is_none());
        page_text_apply(&mut p, &e, true);
        assert_eq!(page_text(&p), is);
    }

    #[test]
    fn boxes_scale_with_the_page() {
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        page_text_put(&mut p, a_box(1, "a")).unwrap();
        page_text_scale(&mut p, 0.5, 0.25);
        let b = &page_text(&p)[0];
        assert_eq!((b.x, b.y, b.w, b.h, b.size), (50 * T16, 50 * T16 + 1, 450 * T16, 17 * T16 + 8, 25 * T16 as u32));
        // however far a page is scaled, what is written reads again
        page_text_scale(&mut p, 1e-6, 1e-6);
        assert!(text_read(&text_chunk(page_text(&p))).readonly.is_none());
        page_text_scale(&mut p, 1e9, 1e9);
        assert!(text_read(&text_chunk(page_text(&p))).readonly.is_none());
    }
}
