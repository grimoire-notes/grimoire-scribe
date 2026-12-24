//! Typed words for Find (Rust only, issue #405): what the boxes of a notebook's pages say, read from the page files as
//! a search is typed, and where on a page the words searched for are.
//!
//! **No index.** What a page says is in its file alone. The files are read when a search is typed, a few milliseconds
//! at a time (TypedReader::step), and what they said is remembered while Grimoire runs, each with its file's stamp
//! (filestamp.rs): a second search looks at the stamps and reads only what changed. Nothing is written, so nothing has
//! to be kept in step. Typed text is in a page's last chunks, so no stroke is read: only the file's end is
//! (page_file_text). docs/DESIGN.md (Find) has what it costs.
//!
//! **What is searched** is what a page shows: the words without their marks, a link by its words, no target. A line
//! break of the text ends what one match can be in; a line that is only wrapped does not. Capitals, accents and marks
//! are ignored (`words_fold`), as Find ignores them in names and in handwriting.

use crate::filestamp::{file_stamp, stamp_holds};
use crate::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The end of a page's file typed text is looked for in: the largest chunk of it, its header, and room for a Custom
/// layout's (64 KiB of text and what goes with it) and a page's layers beside it.
const END_BYTES: usize = TEXT_CHUNK_MAX + (96 << 10);
/// The bytes of words remembered of files, all notebooks together: past them everything is forgotten.
const KEPT_BYTES: usize = 8 << 20;
/// How many letters of a line stand before the word found in it, at most, where the line has to be cut for it.
const LEAD: usize = 18;

/// A line of typed text as it is read (without its marks), and folded for a search.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedLine {
    pub text: String,
    pub folded: String,
}

/// Letters folded for a search, and which bytes of the text each byte of them is from.
struct Folding {
    out: String,
    from: Vec<(u32, u32)>,
    gap: bool,
}

impl Folding {
    fn new() -> Folding {
        Folding { out: String::new(), from: Vec::new(), gap: false }
    }
    /// The letters of s, which starts at byte `at` of the text. Between two words there is one space, whatever was there.
    fn add(&mut self, s: &str, at: usize) {
        for (i, c) in s.char_indices() {
            let end = i + c.len_utf8();
            if !c.is_alphanumeric() {
                // (an accent written after its letter is no gap: the folding drops it)
                self.gap |= !('\u{300}'..='\u{36f}').contains(&c);
                continue;
            }
            let span = ((at + i) as u32, (at + end) as u32);
            if std::mem::take(&mut self.gap) && !self.out.is_empty() {
                self.out.push(' ');
                self.from.push((span.0, span.0));
            }
            for l in c.to_lowercase() {
                let (mut b, mut f) = ([0u8; 4], Vec::with_capacity(4));
                i18n_fold_into(l.encode_utf8(&mut b).as_bytes(), &mut f);
                if let Ok(f) = std::str::from_utf8(&f) {
                    self.out.push_str(f);
                    self.from.resize(self.out.len(), span);
                }
            }
        }
    }
    /// Where q is, one place after the other, as bytes of the text.
    fn find(&self, q: &str) -> Vec<(usize, usize)> {
        if q.is_empty() {
            return Vec::new();
        }
        self.out.match_indices(q).map(|(i, m)| (self.from[i].0 as usize, self.from[i + m.len() - 1].1 as usize)).collect()
    }
}

/// What a search is for: its letters and digits, without capitals, accents and marks, one space between words.
pub fn words_fold(s: &str) -> String {
    let mut f = Folding::new();
    f.add(s, 0);
    f.out
}

/// The lines of a box's text as they are read.
fn typed_lines(text: &str, out: &mut Vec<TypedLine>) {
    for parts in text_read_parts(text) {
        let mut f = Folding::new();
        let mut line = String::new();
        for (a, b) in parts {
            f.add(&text[a..b], a);
            line.push_str(&text[a..b]);
        }
        if !f.out.is_empty() {
            out.push(TypedLine { text: line.split_whitespace().collect::<Vec<_>>().join(" "), folded: f.out });
        }
    }
}

/// The places of q (words_fold) in a box's text, in order, bytes of the text (a word with a part in bold is one place,
/// its marks in it).
pub fn typed_places(text: &str, q: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for parts in text_read_parts(text) {
        let mut f = Folding::new();
        for (a, b) in parts {
            f.add(&text[a..b], a);
        }
        out.extend(f.find(q));
    }
    out
}

/// How often q is in a line.
pub fn typed_count(l: &TypedLine, q: &str) -> usize {
    if q.is_empty() { 0 } else { l.folded.matches(q).count() }
}

/// The line as a list shows it for q: from its start, or from a word shortly before q where q is far into it.
pub fn typed_label(l: &TypedLine, q: &str) -> String {
    let mut f = Folding::new();
    f.add(&l.text, 0);
    let at = f.find(q).first().map_or(0, |p| p.0);
    let before = l.text[..at].chars().count();
    if before <= 2 * LEAD {
        return l.text.clone();
    }
    // (from a word's start, at most LEAD letters back, or from q itself where the word before it is a long one)
    let from = l.text[..at].char_indices().rev().take(LEAD).filter(|&(i, _)| l.text[..i].ends_with(' ')).last().map_or(at, |(i, _)| i);
    format!("\u{2026}{}", &l.text[from..])
}

/// The places of q on page p: for each, its rectangles (page px, one a line it is on) in the order they are read, box by
/// box from the top of the page. A place past the end of its box is where the box ends.
pub fn typed_marks(p: &Page, q: &str, dpi: f32) -> Vec<Vec<Rect>> {
    let mut out = Vec::new();
    for b in from_the_top(page_text(p)) {
        let places = typed_places(&b.text, q);
        let Some(l) = (!places.is_empty()).then(|| page_text_layout(p, b.id, dpi)).flatten() else { continue };
        for (from, to) in places {
            let mut r = l.rects(from, to);
            if r.is_empty() {
                r.extend(l.words().last());
            }
            out.push(r);
        }
    }
    out
}

/// A page's boxes in the order they are read, from the top of the page.
pub fn from_the_top(boxes: &[TextBox]) -> Vec<&TextBox> {
    let mut boxes: Vec<&TextBox> = boxes.iter().collect();
    boxes.sort_by_key(|b| (b.y, b.x));
    boxes
}

/// The lines of a page's boxes, box by box from the top of the page.
pub fn typed_lines_of(boxes: &[TextBox]) -> Vec<TypedLine> {
    let mut out = Vec::new();
    from_the_top(boxes).iter().for_each(|b| typed_lines(&b.text, &mut out));
    out
}

// ---- a page's file ----

/// Whether the bytes from `at` on are whole chunks to the end.
fn chunks_to_end(d: &[u8], mut at: usize) -> bool {
    while at < d.len() {
        let Some(h) = d.get(at..at + 8) else { return false };
        if !h[..4].iter().all(u8::is_ascii_alphanumeric) {
            return false;
        }
        at = at.saturating_add(8 + u32::from_le_bytes([h[4], h[5], h[6], h[7]]) as usize);
    }
    at == d.len()
}

/// The typed text at the end of a page's file: `end` is its last bytes, all of it where `whole`. A chunk is told from
/// ink that has its letters by the chunks after it, which end where the file does, and by reading strictly.
fn end_text(end: &[u8], whole: bool) -> Vec<TextBox> {
    let from = if whole { page_strokes_end(end).unwrap_or(end.len()) } else { 0 };
    let mut at = from;
    while let Some(i) = end[at..].windows(4).position(|w| w == TEXT_TAG) {
        at += i;
        if chunks_to_end(end, at) {
            let len = u32::from_le_bytes([end[at + 4], end[at + 5], end[at + 6], end[at + 7]]) as usize;
            if let Some(t) = text_read(&end[at + 8..at + 8 + len]).text {
                return t.boxes().to_vec();
            }
        }
        at += 1;
    }
    Vec::new()
}

/// The boxes of the page file at `path`, with none of its ink read.
pub fn page_file_text(path: &str) -> Vec<TextBox> {
    use std::os::unix::fs::FileExt;
    let Ok((f, md)) = open_read_nofollow(path) else { return Vec::new() };
    let size = md.len() as usize;
    if size > PAGE_FILE_MAX {
        return Vec::new();
    }
    let n = size.min(END_BYTES);
    let mut end = vec![0u8; n];
    if f.read_exact_at(&mut end, (size - n) as u64).is_err() {
        return Vec::new();
    }
    end_text(&end, n == size)
}

thread_local! {
    // what the page files read said, by path, each with its file's stamp, and the bytes of it all
    static KEPT: RefCell<(HashMap<String, (u64, Rc<Vec<TypedLine>>)>, usize)> = RefCell::new((HashMap::new(), 0));
}

/// The lines of the page file at `path`: read, or as remembered while the file is the one that was read.
pub fn page_file_lines(path: &str) -> Rc<Vec<TypedLine>> {
    let now = file_stamp(path);
    if let Some(l) = KEPT.with(|k| k.borrow().0.get(path).filter(|e| stamp_holds(e.0, now)).map(|e| e.1.clone())) {
        return l;
    }
    let lines = Rc::new(typed_lines_of(&page_file_text(path)));
    KEPT.with(|k| {
        let (map, bytes) = &mut *k.borrow_mut();
        let of = |path: &str, l: &[TypedLine]| path.len() + 64 + l.iter().map(|l| l.text.len() + l.folded.len() + 48).sum::<usize>();
        if let Some((_, was)) = map.remove(path) {
            *bytes -= of(path, &was);
        }
        if *bytes > KEPT_BYTES {
            map.clear();
            *bytes = 0;
        }
        *bytes += of(path, &lines);
        map.insert(path.to_string(), (now, lines.clone()));
    });
    lines
}

// ---- a notebook's ----

/// The typed lines of a notebook's pages, read a little at a time.
#[derive(Clone, Debug, Default)]
pub struct TypedReader {
    dir: String,
    pids: Vec<u32>,
    at: usize,
    /// the pages that have any, in page order
    pub pages: Vec<TypedPage>,
}

/// The typed lines of one page of a notebook: its place in it (0 the first) and its number.
#[derive(Clone, Debug)]
pub struct TypedPage {
    pub index: i32,
    pub pid: u32,
    pub lines: Rc<Vec<TypedLine>>,
}

impl TypedReader {
    /// `open`: the page that is open and its boxes, which its file may not have yet.
    pub fn new(nb: &NotebookInfo, open: Option<(u32, &[TextBox])>) -> TypedReader {
        let mut dir = String::new();
        if store_notebook_dir(nb.id.as_str(), &mut dir, 600) != 0 {
            return TypedReader::default();
        }
        let mut r = TypedReader { dir, pids: nb.page_ids.to_vec(), ..Default::default() };
        if let Some((pid, boxes)) = open {
            if let Some(i) = r.pids.iter().position(|&p| p == pid) {
                // (in its place now, so the reading passes over it)
                r.pages.push(TypedPage { index: i as i32, pid, lines: Rc::new(typed_lines_of(boxes)) });
            }
        }
        r
    }
    pub fn done(&self) -> bool {
        self.at >= self.pids.len()
    }
    /// Reads on for about `ms`; true when it read the last page now.
    pub fn step(&mut self, ms: u32) -> bool {
        if self.done() {
            return false;
        }
        let t = std::time::Instant::now();
        while let Some(&pid) = self.pids.get(self.at) {
            let index = self.at as i32;
            self.at += 1;
            let to = self.pages.partition_point(|p| p.index < index);
            if self.pages.get(to).is_none_or(|p| p.index != index) {
                let lines = page_file_lines(&format!("{}/p{pid}.qpg", self.dir));
                if !lines.is_empty() {
                    self.pages.insert(to, TypedPage { index, pid, lines });
                }
            }
            if t.elapsed().as_millis() as u32 >= ms {
                break;
            }
        }
        self.done()
    }
    /// The first line of each page that has q, in page order, as far as the pages are read: the page's place, the line.
    pub fn found<'a>(&'a self, q: &'a str) -> impl Iterator<Item = (i32, &'a TypedLine)> + 'a {
        self.pages.iter().filter_map(move |p| p.lines.iter().find(|l| typed_count(l, q) > 0).map(|l| (p.index, l)))
    }
    /// How often q is on each page that has it, in page order: the page's place, its number, how often.
    pub fn counts(&self, q: &str) -> Vec<(i32, u32, usize)> {
        let of = |p: &TypedPage| (p.index, p.pid, p.lines.iter().map(|l| typed_count(l, q)).sum());
        self.pages.iter().map(of).filter(|p| p.2 > 0).collect()
    }
}

// ---- what a row of the Find sheet stands for ----

/// What the Find sheet hands over with a row of words found.
pub struct Found {
    /// what was typed
    pub text: String,
    pub typed: TypedReader,
    /// the pages whose handwriting has it, by their numbers, and how many lines of each
    pub ink: Vec<(u32, usize)>,
}

/// What `text` finds in a notebook that is not open, and the number of the first page that has it. None for nothing.
pub fn found_in(nb: &NotebookInfo, text: &str) -> Option<(Found, u32)> {
    let mut typed = TypedReader::new(nb, None);
    while !typed.done() {
        typed.step(1000);
    }
    let ink = ink_counts(nb, &crate::hwrindex::ink_text_lines(nb), &crate::hwrindex::fold(text));
    let typed_on = typed.counts(&words_fold(text));
    let pid = nb.page_ids.iter().copied().find(|&pid| typed_on.iter().any(|t| t.1 == pid) || ink.iter().any(|i| i.0 == pid))?;
    Some((Found { text: text.to_string(), typed, ink }, pid))
}

/// The pages of handwriting lines (hwrindex.rs ink_text_lines) that have q, and how many lines of each.
pub fn ink_counts(nb: &NotebookInfo, lines: &[(i32, String, String)], q: &str) -> Vec<(u32, usize)> {
    let mut out: Vec<(u32, usize)> = Vec::new();
    for (page, _, folded) in lines {
        let Some(&pid) = nb.page_ids.get(*page as usize) else { continue };
        if q.is_empty() || !folded.contains(q) {
            continue;
        }
        match out.last_mut().filter(|l| l.0 == pid) {
            Some(l) => l.1 += 1,
            None => out.push((pid, 1)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(s: &str) -> TypedLine {
        let mut out = Vec::new();
        typed_lines(s, &mut out);
        out.remove(0)
    }

    #[test]
    fn a_search_ignores_capitals_accents_marks_and_markdown() {
        assert_eq!(words_fold("  Reunión,  del LUNES!"), "reunion del lunes");
        assert_eq!(words_fold("Reunio\u{301}n"), "reunion", "an accent after its letter");
        assert_eq!(words_fold("Москва"), "москва");
        assert_eq!(words_fold("--"), "");
        let t = "# The **Re**unión\n- [ ] call [the dentist](grimoire:n:B:p2)\n---\n```\nlet x\n```";
        let mut l = Vec::new();
        typed_lines(t, &mut l);
        let said: Vec<&str> = l.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(said, ["The Reunión", "call the dentist", "let x"]);
        // (a word with a part in bold is one place, from its first letter to its last)
        let p = typed_places(t, "reunion");
        assert_eq!(p.iter().map(|&(a, b)| &t[a..b]).collect::<Vec<_>>(), ["Re**unión"]);
        assert_eq!(typed_places(t, "dentist").len(), 1);
        assert!(typed_places(t, "grimoire").is_empty(), "a link's target is not read");
        assert!(typed_places(t, "reunion call").is_empty(), "two lines");
        assert!(typed_places(t, "").is_empty());
        assert_eq!(typed_places("one, two one", "one").len(), 2);
    }

    #[test]
    fn a_label_begins_near_what_was_found() {
        let l = line("Buy milk and bread");
        assert_eq!(typed_label(&l, "bread"), "Buy milk and bread");
        let l = line("A long line of words that goes on and on before the dentist is named in it");
        assert_eq!(typed_label(&l, "dentist"), "\u{2026}and on before the dentist is named in it");
        assert_eq!(typed_label(&l, "long"), l.text);
        let l = line(&format!("{} end", "x".repeat(80)));
        assert_eq!(typed_label(&l, "end"), "\u{2026}end");
    }

    #[test]
    fn the_end_of_a_page_file_gives_its_text() {
        let b = |id: u32, y: i32, s: &str| TextBox { id, x: 1600, y, w: 9600, h: 960, size: 640, text: s.into(), ..Default::default() };
        let mut p = page_new(1860, 2480, PAPER_BLANK);
        page_text_put(&mut p, b(1, 9000, "below")).unwrap();
        page_text_put(&mut p, b(2, 900, "above")).unwrap();
        // ink with the chunk's own letters in it, right before the text
        let mut s = stroke_new(TOOL_FINELINER, &ToolParams::default(), 1);
        s.ext = *b"TEX";
        let q = PenSample { x: f32::from_le_bytes(*b"TEXT"), y: 5.0, pressure: 1.0, ..Default::default() };
        stroke_append(&mut s, &q, 300.0);
        page_add(&mut p, s);
        let mut d = Vec::new();
        assert_eq!(page_serialize(&p, &mut d), 0);
        for whole in [true, false] {
            let said = typed_lines_of(&end_text(&d, whole));
            assert_eq!(said.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["above", "below"], "whole {whole}");
        }
        // a chunk after it, one that does not end where the file does, and a page with ink alone
        let mut more = d.clone();
        more.extend_from_slice(b"note\x02\0\0\0hi");
        assert_eq!(end_text(&more, true).len(), 2);
        assert_eq!(end_text(&more, false).len(), 2);
        more.push(0);
        assert!(end_text(&more, false).is_empty());
        page_text_replace(&mut p, Vec::new());
        assert_eq!(page_serialize(&p, &mut d), 0);
        assert!(end_text(&d, true).is_empty() && end_text(&d, false).is_empty());
    }
}
