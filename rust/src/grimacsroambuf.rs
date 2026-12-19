//! Grimacs's *org-roam* buffer (Rust only, Grimacs, issue #612; docs/GRIMACS.md, sections 2.2 and 2.3): org-roam-mode's
//! sections as magit-section keeps them, over the text C-c n l shows.
//!
//! - The text is org-roam's, the node's title and a blank line first (org-roam's header line): then each section the
//!   init file's org-roam-mode-sections lists (Backlinks and Reflinks by default; Unlinked References when listed),
//!   a heading ("Backlinks (3)"), its entries and a blank line. A backlink's entry is its source's link and outline
//!   path ("Title (Top)"), its preview and a blank line; the notebook pages that link come after the backlinks as
//!   "Pages (N)", a link a line. A section with no entries is left out, as org-roam leaves it, but for Unlinked
//!   References ("Unlinked References:").
//! - Sections fold as magit-section's: a hidden section's body is left out of the view (TextBuf::set_hidden), the
//!   dots after its heading. The keys are org-roam-mode-map's and its parents' (TAB, C-c TAB, C-TAB, M-TAB,
//!   <backtab>, ^, n, p, M-n, M-p, 1-4, M-1-M-4, g, RET, q, SPC, DEL, <, >). In evil mode they are looked up as Emacs
//!   looks them up: the map the section at point puts on its text first (an entry's, a preview's, an unlinked
//!   reference's: every key it binds before evil's), then evil-collection's keys when the init file turns them on,
//!   evil's own, and org-roam-mode-map's for the keys evil leaves free.
//! - RET and a tap visit what the section at point is: a backlink's node (its heading), the place of the link in
//!   the source (its preview, as org-roam-preview-visit), an unlinked reference's line (org-roam-grep-visit), a
//!   page. A tap on a heading off its link folds it (magit-section's double click).
//! - The first showing builds only what the screen holds (and the lists of what comes after it); the rest is put
//!   after it on idle steps, and any key or touch first builds what is left at once, so what it does sees all of it.
//! - Unlinked references are searched for on idle steps after that, the notes a part at a time, the section filling
//!   in above its "Searching..." line; typing never waits for it. The pattern is org-roam's (the title and each
//!   alias, whole words, any case; text inside brackets, as a link's, and the node's own file left out), matched
//!   in the notes the index holds.

use std::collections::HashMap;

use crate::grimacs::{self as g, cur, echo, st, Kind};
use crate::grimacscmd::{self as cmd, Place};
use crate::grimacsinit::RoamSection;
use crate::grimacskeys::Cmd;
use crate::notelink::{link_text, LinkTo};
use crate::prelude::*;
use crate::roam::RoamNode;
use crate::textview::*;

/// Files whose previews one build of entries reads at most, per section (the first ones named; roamindex's).
const PREVIEW_FILES_MAX: usize = 32;
/// An idle step's work at most, as the index's steps (#606: none over 10 ms on the Kindle estimate): this long on
/// the Mac (x20 the Kindle's), after one entry at least.
const STEP_US: u128 = 200;
/// The unlinked references' search: the bytes of notes one step reads and looks through at most, and the files it
/// opens at most.
const SEARCH_STEP_BYTES: usize = 24 << 10;
const SEARCH_STEP_FILES: usize = 6;

/// What a section is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum What {
    /// the whole buffer (the title's line and the blank one after it are its own)
    Root,
    Group(Group),
    /// a backlink's source node: its heading is the link and the outline path
    Node(String),
    /// a backlink's preview: the source's file and where the link is in it
    Preview(String, usize),
    /// an unlinked reference: the file and where in it
    Grep(String, usize),
    /// a notebook page that links
    Page(String, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    Backlinks,
    Reflinks,
    Pages,
    Unlinked,
}

/// One magit section: its place in the tree, where it is in the text and whether its body is hidden.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sect {
    pub what: What,
    pub depth: u8,
    pub parent: usize,
    pub start: usize,
    /// where its body starts, after its heading's line; None: it has no heading (it never shows as folded)
    pub content: Option<usize>,
    pub end: usize,
    pub hidden: bool,
}

/// What the build puts next.
#[derive(Clone, Debug)]
enum Piece {
    Head(Group, String),
    Node { src: RoamNode, pos: usize, preview: bool },
    Page { nb: String, pid: u32, label: String },
    End,
    Unlinked,
}

/// The unlinked references' search under way.
#[derive(Clone, Debug, Default)]
struct Search {
    /// the title then each alias, folded, as chars
    names: Vec<Vec<char>>,
    own: String,
    files: Vec<String>,
    next: usize,
    /// the file being looked through: its path, text, where the next line starts and its number (from 1)
    file: Option<(String, String, usize, usize)>,
    found: usize,
    /// the Unlinked References section
    sect: usize,
}

/// The *org-roam* buffer's sections and what is left to do.
#[derive(Clone, Debug, Default)]
pub(crate) struct RoamBuf {
    pub id: String,
    pub secs: Vec<Sect>,
    pieces: Vec<Piece>,
    next: usize,
    open: Option<usize>,
    search: Option<Search>,
    names: Vec<String>,
    own: String,
    /// the previews and outline paths of pieces ctx_at.. (a run of entries from one file)
    ctx: Vec<(String, Vec<String>)>,
    ctx_at: usize,
}

impl RoamBuf {
    /// Whether every section is in the text (the unlinked references' search may go on).
    pub(crate) fn built(&self) -> bool {
        self.next >= self.pieces.len()
    }

    /// Section i's children, in order (the sections are kept in the text's order, each before its children).
    fn children(&self, i: usize) -> Vec<usize> {
        let d = self.secs[i].depth;
        let end = (i + 1..self.secs.len()).find(|&j| self.secs[j].depth <= d).unwrap_or(self.secs.len());
        (i + 1..end).filter(|&j| self.secs[j].parent == i).collect()
    }

    /// Sections put in at index j: the parents of those after them moved on.
    fn insert_secs(&mut self, j: usize, new: Vec<Sect>) {
        let k = new.len();
        for s in self.secs.iter_mut().skip(j) {
            if s.parent >= j {
                s.parent += k;
            }
        }
        self.secs.splice(j..j, new);
    }

    /// The innermost section at offset `at` (the root when none).
    fn at(&self, at: usize) -> usize {
        let mut best = 0;
        for (i, s) in self.secs.iter().enumerate().skip(1) {
            if s.start <= at && at < s.end {
                best = i;
            }
        }
        best
    }

    /// Every offset at or after `from` moved by `delta` (an edit of the text there).
    fn shift(&mut self, from: usize, delta: isize) {
        let mv = |x: &mut usize| {
            if *x >= from {
                *x = (*x as isize + delta).max(0) as usize;
            }
        };
        for s in self.secs.iter_mut() {
            mv(&mut s.start);
            if let Some(c) = s.content.as_mut() {
                mv(c);
            }
            mv(&mut s.end);
        }
    }

    /// The ranges a view leaves out: each hidden section's body (from its first paragraph to its last).
    fn hidden_ranges(&self) -> Vec<(usize, usize)> {
        self.secs.iter().filter(|s| s.hidden).filter_map(|s| s.content.filter(|&c| c < s.end).map(|c| (c, s.end - 1))).collect()
    }
}

// ---- the text ----

/// The node's lists as the sections show them, in the init file's order: the pieces to build.
fn pieces_of(node: &RoamNode, sections: &[RoamSection]) -> Vec<Piece> {
    let Some((back, refl, pages)) = crate::roamindex::ix_buffer_lists(&node.id) else { return Vec::new() };
    let mut out = Vec::new();
    // (the first PREVIEW_FILES_MAX files of a section have previews, as before #612)
    let entries = |out: &mut Vec<Piece>, list: &[(RoamNode, usize)]| {
        let mut files: Vec<&str> = Vec::new();
        for (src, pos) in list {
            if !files.contains(&src.file.as_str()) && files.len() < PREVIEW_FILES_MAX {
                files.push(&src.file);
            }
            let preview = files.contains(&src.file.as_str());
            out.push(Piece::Node { src: src.clone(), pos: *pos, preview });
        }
    };
    for s in sections {
        match *s {
            RoamSection::Backlinks { unique } => {
                let mut list = back.clone();
                if unique {
                    let mut seen = std::collections::HashSet::new();
                    list.retain(|(n, _)| seen.insert(n.id.clone()));
                }
                if !list.is_empty() {
                    out.push(Piece::Head(Group::Backlinks, format!("Backlinks ({})", list.len())));
                    entries(&mut out, &list);
                    out.push(Piece::End);
                }
                if !pages.is_empty() {
                    out.push(Piece::Head(Group::Pages, format!("Pages ({})", pages.len())));
                    for (nb, pid, label) in &pages {
                        out.push(Piece::Page { nb: nb.clone(), pid: *pid, label: label.clone() });
                    }
                    out.push(Piece::End);
                }
            }
            RoamSection::Reflinks => {
                if !refl.is_empty() {
                    out.push(Piece::Head(Group::Reflinks, format!("Reflinks ({})", refl.len())));
                    entries(&mut out, &refl);
                    out.push(Piece::End);
                }
            }
            RoamSection::Unlinked => out.push(Piece::Unlinked),
        }
    }
    out
}

/// The buffer for node `id` begun: its title's line and the pieces at least `rows` lines take (all of them when
/// `rows` is usize::MAX). None for no node.
pub(crate) fn begin(id: &str, sections: &[RoamSection], rows: usize) -> Option<(RoamBuf, String)> {
    let node = crate::roam::roam_node(id)?;
    let mut rb = RoamBuf { id: id.to_string(), pieces: pieces_of(&node, sections), own: node.file.clone(), ..Default::default() };
    rb.names = std::iter::once(node.title.clone()).chain(node.aliases.iter().cloned()).filter(|n| !n.trim().is_empty()).collect();
    let mut text = format!("{}\n", node.title);
    if !rb.pieces.is_empty() {
        text.push('\n');
    }
    rb.secs.push(Sect { what: What::Root, depth: 0, parent: 0, start: 0, content: Some(0), end: text.len(), hidden: false });
    let mut out = String::new();
    rb.emit(text.len(), &mut out, rows.saturating_sub(2), None);
    text.push_str(&out);
    Some((rb, text))
}

/// The whole text for node `id` (every piece; the unlinked references as their search finds them, all at once).
pub fn text_whole(id: &str, sections: &[RoamSection]) -> Option<String> {
    let (mut rb, mut text) = begin(id, sections, usize::MAX)?;
    let mut doc = TextDoc::new(&text, Dialect::Org, true);
    while let Some(mut s) = rb.search.take() {
        let more = search_step(&mut rb, &mut s, &mut doc, usize::MAX);
        if more {
            rb.search = Some(s);
        } else {
            search_done(&mut rb, &s, &mut doc);
        }
    }
    text = doc.buf.text().to_string();
    Some(text)
}

impl RoamBuf {
    /// Pieces put in `out`, which goes after the `base` bytes the buffer has: until `out` has `rows` lines (or `us`
    /// microseconds went by after one piece at least). True while pieces are left.
    fn emit(&mut self, base: usize, out: &mut String, rows: usize, us: Option<u128>) -> bool {
        let t0 = std::time::Instant::now();
        let mut lines = 0usize;
        let mut did = false;
        // (the text is the buffer's after `base`: offsets are the buffer's)
        let mut text = std::mem::take(out);
        let at = |t: &String| base + t.len();
        while self.next < self.pieces.len() {
            if lines >= rows || (did && us.is_some_and(|u| t0.elapsed().as_micros() >= u)) {
                break;
            }
            let k0 = self.next;
            if let Piece::Node { src, pos, preview } = self.pieces[k0].clone() {
                // (a run of entries from one file: the file read once, their previews made in one go)
                if preview && !(self.ctx_at <= k0 && k0 < self.ctx_at + self.ctx.len()) {
                    // (a file read and parsed: a long note takes most of a step, so it starts one when the step
                    // is past a quarter of its time)
                    if did && us.is_some_and(|u| t0.elapsed().as_micros() * 4 >= u) {
                        break;
                    }
                    let same = |p: &Piece| matches!(p, Piece::Node { src: s, preview: true, .. } if s.file == src.file);
                    let k1 = (k0..self.pieces.len()).find(|&k| !same(&self.pieces[k])).unwrap_or(self.pieces.len());
                    self.ctx = previews(&self.pieces[k0..k1]);
                    self.ctx_at = k0;
                }
                let (preview, olp) = if preview { self.ctx[k0 - self.ctx_at].clone() } else { (String::new(), Vec::new()) };
                let parent = self.open.unwrap_or(0);
                let start = at(&text);
                let olp = if olp.is_empty() { "Top".to_string() } else { olp.join(" > ") };
                text.push_str(&format!("{} ({olp})\n", link_text(&LinkTo::Node(src.id.clone()), &src.title, Dialect::Org)));
                let body = at(&text);
                text.push_str(&preview);
                text.push_str("\n\n");
                let node = self.secs.len();
                self.secs.push(Sect { what: What::Node(src.id.clone()), depth: 2, parent, start, content: Some(body), end: at(&text), hidden: false });
                self.secs.push(Sect { what: What::Preview(src.file.clone(), pos), depth: 3, parent: node, start: body, content: None, end: at(&text), hidden: false });
                lines += 3 + preview.matches('\n').count();
                self.next = k0 + 1;
                did = true;
                continue;
            }
            let start = at(&text);
            match self.pieces[k0].clone() {
                Piece::Head(grp, head) => {
                    text.push_str(&head);
                    text.push('\n');
                    self.secs.push(Sect { what: What::Group(grp), depth: 1, parent: 0, start, content: Some(at(&text)), end: at(&text), hidden: false });
                    self.open = Some(self.secs.len() - 1);
                    lines += 1;
                }
                Piece::Page { nb, pid, label } => {
                    text.push_str(&link_text(&LinkTo::Page(nb.clone(), pid), &label, Dialect::Org));
                    text.push('\n');
                    let parent = self.open.unwrap_or(0);
                    self.secs.push(Sect { what: What::Page(nb, pid), depth: 2, parent, start, content: None, end: at(&text), hidden: false });
                    lines += 1;
                }
                Piece::End => {
                    text.push('\n');
                    if let Some(g) = self.open.take() {
                        self.secs[g].end = at(&text);
                    }
                    lines += 1;
                }
                Piece::Unlinked => {
                    text.push_str("Unlinked References:\nSearching...\n\n");
                    let i = self.secs.len();
                    self.secs.push(Sect { what: What::Group(Group::Unlinked), depth: 1, parent: 0, start, content: Some(start + 21), end: at(&text), hidden: false });
                    self.search = Some(Search { names: self.names.iter().map(|n| n.trim().chars().map(fold).collect()).collect(), own: self.own.clone(), sect: i, ..Default::default() });
                    lines += 3;
                }
                Piece::Node { .. } => {}
            }
            self.next = k0 + 1;
            did = true;
        }
        // (the group being built and the root reach the text's end)
        let end = at(&text);
        if let Some(g) = self.open {
            self.secs[g].end = end;
        }
        if let Some(r) = self.secs.first_mut() {
            r.end = end;
        }
        *out = text;
        self.next < self.pieces.len()
    }
}

/// The previews and outline paths of a run of entries: each file read once (roamfile::link_contexts).
fn previews(run: &[Piece]) -> Vec<(String, Vec<String>)> {
    let mut out = vec![(String::new(), Vec::new()); run.len()];
    let mut by_file: Vec<(String, Dialect, Vec<usize>)> = Vec::new();
    let mut slot: HashMap<String, usize> = HashMap::new();
    for (j, p) in run.iter().enumerate() {
        let Piece::Node { src, preview: true, .. } = p else { continue };
        let k = *slot.entry(src.file.clone()).or_insert_with(|| {
            by_file.push((src.file.clone(), src.dialect, Vec::new()));
            by_file.len() - 1
        });
        by_file[k].2.push(j);
    }
    for (rel, d, js) in by_file {
        let Some(text) = crate::roam::roam_abs_of(&rel).and_then(|abs| read_file_max(&abs, crate::textedit::TEXT_MAX)).map(|b| String::from_utf8_lossy(&b).into_owned()) else { continue };
        let pos: Vec<usize> = js.iter().map(|&j| if let Piece::Node { pos, .. } = &run[j] { *pos } else { 0 }).collect();
        let keep: Vec<(usize, usize)> = js.iter().copied().zip(pos).filter(|&(_, p)| p <= text.len()).collect();
        let ps: Vec<usize> = keep.iter().map(|&(_, p)| p).collect();
        for ((j, _), v) in keep.into_iter().zip(crate::roamfile::link_contexts(&text, d, &ps)) {
            out[j] = v;
        }
    }
    out
}

// ---- the buffer ----

/// The lines the first showing builds at least: more than the body holds at the text's size (a row is a line at
/// least).
fn first_rows(a: &mut App) -> usize {
    let h = st(a).frame.body.h.max(0) as f32;
    let px = ui_text_size() * cmd::text_scale_pct(&st(a).ini) as f32 / 100.0 * 1.4;
    (h / px.max(1.0)) as usize + 4
}

/// C-c n l: the *org-roam* buffer for the node at point (q's again goes back), its first screen built at once.
pub(crate) fn toggle(a: &mut App) {
    if cur(a).kind == Kind::OrgRoam {
        cmd::quit_window(a);
        return;
    }
    let (rel, at) = (cur(a).rel().to_string(), cur(a).doc.buf.caret());
    let node = if cur(a).kind == Kind::File { crate::roam::roam_node_at(&rel, at) } else { None };
    show_for(a, node.map(|n| (n.id, n.title)));
}

/// The buffer made for node (id, title), or empty for none, and shown.
fn show_for(a: &mut App, node: Option<(String, String)>) {
    let rows = first_rows(a);
    let sections = st(a).config.vars.roam_sections.clone();
    let got = node.as_ref().and_then(|(id, _)| begin(id, &sections, rows));
    let (rb, text) = match got {
        Some((rb, t)) => (Some(rb), t),
        None => (None, node.map(|(_, title)| format!("{title}\n")).unwrap_or_default()),
    };
    cmd::special(a, Kind::OrgRoam, "*org-roam*", &text, Dialect::Org);
    if cur(a).kind == Kind::OrgRoam {
        cur(a).roam = rb.map(Box::new);
    }
}

/// `g` (org-roam-buffer-refresh): made again for the same node, point at the start, every section shown.
fn refresh(a: &mut App) {
    let Some(id) = cur(a).roam.as_ref().map(|r| r.id.clone()) else { return };
    let title = crate::roam::roam_title_of(&id).unwrap_or_default();
    show_for(a, Some((id, title)));
    cur(a).doc.buf.set_caret(0, false);
    g::paint_body(a, false, true);
}

/// The buffer index of the *org-roam* buffer with sections.
fn roam_index(a: &mut App) -> Option<usize> {
    let s = a.gm.as_deref()?;
    s.bufs.iter().position(|b| b.kind == Kind::OrgRoam && b.roam.is_some())
}

/// What is left of the build put in at once (any key or touch first: what it does sees all of the text).
pub(crate) fn finish(a: &mut App) {
    let Some(i) = roam_index(a) else { return };
    if st(a).bufs[i].roam.as_ref().is_none_or(|r| r.built()) {
        return;
    }
    build_more(a, i, None);
}

/// More of the build put at the end of buffer `i`'s text (all of it with `us` None); the layout kept up with it
/// when it is in front. True while more is left.
fn build_more(a: &mut App, i: usize, us: Option<u128>) -> bool {
    let b = &mut st(a).bufs[i];
    let Some(rb) = b.roam.as_mut() else { return false };
    let base = b.doc.buf.len();
    let mut text = String::new();
    let more = rb.emit(base, &mut text, usize::MAX, us);
    raw_insert(&mut b.doc, base, &text);
    if st(a).cur == i {
        textview_sync(&mut cur(a).doc);
    }
    more
}

/// `ins` put in at `at` as the buffer's own (no undo step, the caret and the selection kept where they were in the
/// text).
fn raw_insert(d: &mut TextDoc, at: usize, ins: &str) {
    raw_replace(d, at, at, ins);
}

fn raw_replace(d: &mut TextDoc, s: usize, e: usize, ins: &str) {
    if s == e && ins.is_empty() {
        return;
    }
    let (c0, c1) = (d.buf.anchor(), d.buf.caret());
    let delta = ins.len() as isize - (e - s) as isize;
    let moved = |x: usize| if x >= e { (x as isize + delta) as usize } else if x > s { s } else { x };
    d.buf.set_caret(s, false);
    d.buf.set_caret(e, true);
    d.buf.replace_selection(ins);
    let n = d.buf.len();
    d.buf.set_caret(moved(c0).min(n), false);
    d.buf.set_caret(moved(c1).min(n), c0 != c1);
}

// ---- idle steps ----

/// One idle step: more of the build, else of the unlinked references' search; the buffer's rows drawn again when
/// it is in front and what changed is on screen. True while there is more to do.
pub(crate) fn step(a: &mut App) -> bool {
    let Some(i) = roam_index(a) else { return false };
    let front = st(a).cur == i && a.scr == crate::app::ScreenId::Grimacs && st(a).open && !st(a).mini.open;
    if !st(a).bufs[i].roam.as_ref().is_some_and(|r| r.built()) {
        let more = build_more(a, i, Some(STEP_US));
        if !more && front {
            // (the scroll bar: the text grew below what is shown)
            g::paint_body(a, false, false);
        }
        return true;
    }
    let b = &mut st(a).bufs[i];
    let Some(rb) = b.roam.as_mut() else { return false };
    let Some(mut s) = rb.search.take() else { return false };
    let before = b.doc.buf.len();
    let at = rb.secs.get(s.sect).map_or(0, |x| x.end);
    let more = search_step(rb, &mut s, &mut b.doc, SEARCH_STEP_BYTES);
    if more {
        rb.search = Some(s);
    } else {
        search_done(rb, &s, &mut b.doc);
    }
    let changed = b.doc.buf.len() != before || !more;
    if front && changed {
        textview_sync(&mut cur(a).doc);
        let (first, rows) = textview_shown(&cur(a).doc);
        let last = textview_line(&cur(a).doc, first + rows).map_or(usize::MAX, |l| l.start);
        if !more || at <= last {
            g::paint_body(a, false, false);
        }
    }
    more
}

// ---- the unlinked references ----

/// A character as a search that ignores case compares it (Unicode's simple lowercase).
fn fold(c: char) -> char {
    if c.is_ascii() {
        return c.to_ascii_lowercase();
    }
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

/// A word's character for `\b` (PCRE2's with Unicode: a letter, a digit, or `_`).
fn word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Where in `line` a name matches as org-roam's pattern does (rg's -o -i -P with
/// `\[([^[]]++|(?R))*\]|(\bTITLE\b)|(\bALIAS\b)...`), as the pattern means it: from the left, a bracketed part
/// (balanced, on the line) taken whole and passed over, else the first name that matches there as a whole word;
/// each match's byte offset in the line.
pub(crate) fn line_matches(line: &str, names: &[Vec<char>]) -> Vec<usize> {
    let cs: Vec<(usize, char)> = line.char_indices().collect();
    let n = cs.len();
    let mut out = Vec::new();
    let mut i = 0;
    'scan: while i < n {
        let c = cs[i].1;
        if c == '[' {
            let mut depth = 0usize;
            for (k, &(_, x)) in cs.iter().enumerate().skip(i) {
                match x {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            i = k + 1;
                            continue 'scan;
                        }
                    }
                    _ => {}
                }
            }
        }
        let f = fold(c);
        for nm in names {
            let m = nm.len();
            if m == 0 || nm[0] != f || i + m > n {
                continue;
            }
            if !(1..m).all(|k| fold(cs[i + k].1) == nm[k]) {
                continue;
            }
            let before = i.checked_sub(1).map(|k| cs[k].1);
            let after = cs.get(i + m).map(|&(_, x)| x);
            if word(before) != word(Some(c)) && word(Some(cs[i + m - 1].1)) != word(after) {
                out.push(cs[i].0);
                i += m;
                continue 'scan;
            }
        }
        i += 1;
    }
    out
}

/// Whether a line can hold a name at all: one of their first characters is in it, either case (a quick look
/// before the character by character one).
fn may_hold(line: &str, firsts: &[u8], wide: bool) -> bool {
    (wide && !line.is_ascii()) || line.bytes().any(|b| firsts.contains(&b.to_ascii_lowercase()))
}

/// An unlinked reference's line in the buffer: org-roam-grep-section's `name:row:col line`, the name the file's
/// base cut to 15 columns.
fn grep_line(rel: &str, row: usize, col: usize, line: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    let base = name.rsplit_once('.').map_or(name, |(b, _)| b);
    let short = if base.chars().count() > 15 { format!("{}…", base.chars().take(14).collect::<String>()) } else { base.to_string() };
    format!("{short}:{row}:{col} {line}\n")
}

/// One step of the search: the lines of the notes up to `budget` bytes (and SEARCH_STEP_FILES files opened) looked
/// through, what matches put in above the "Searching..." line. True while notes are left.
fn search_step(rb: &mut RoamBuf, s: &mut Search, d: &mut TextDoc, budget: usize) -> bool {
    if s.files.is_empty() && s.next == 0 {
        let mut files: Vec<String> = crate::roam::roam_files().into_iter().map(|(r, _)| r).filter(|r| *r != s.own).collect();
        files.sort();
        s.files = files;
    }
    let firsts: Vec<u8> = s.names.iter().filter_map(|n| n.first()).filter(|c| c.is_ascii()).map(|&c| c as u8).collect();
    let wide = s.names.iter().any(|n| n.first().is_some_and(|c| !c.is_ascii()));
    let (mut bytes, mut opened) = (0usize, 0usize);
    let mut add = String::new();
    let mut add_secs: Vec<(usize, usize, String, usize)> = Vec::new();
    while bytes < budget {
        if s.file.is_none() {
            if s.next >= s.files.len() || opened >= SEARCH_STEP_FILES {
                break;
            }
            let rel = s.files[s.next].clone();
            s.next += 1;
            opened += 1;
            if let Some(t) = crate::roam::roam_abs_of(&rel).and_then(|p| read_file_max(&p, crate::textedit::TEXT_MAX)).map(|b| String::from_utf8_lossy(&b).into_owned()) {
                s.file = Some((rel, t, 0, 1));
            }
            continue;
        }
        let Some((rel, text, at, row)) = s.file.as_mut() else { break };
        let mut done = true;
        while *at < text.len() {
            let e = text[*at..].find('\n').map_or(text.len(), |k| *at + k);
            let line = text[*at..e].trim_end_matches('\r');
            if may_hold(line, &firsts, wide) {
                for col in line_matches(line, &s.names) {
                    let start = add.len();
                    add.push_str(&grep_line(rel, *row, col + 1, line));
                    add_secs.push((start, add.len(), rel.clone(), *at + col));
                }
            }
            bytes += e - *at + 1;
            *at = e + 1;
            *row += 1;
            if bytes >= budget {
                done = *at >= text.len();
                break;
            }
        }
        if done {
            s.file = None;
        }
    }
    if !add.is_empty() {
        let g = s.sect;
        let at = rb.secs[g].end - "Searching...\n\n".len();
        let room = crate::textedit::TEXT_MAX.saturating_sub(d.buf.len());
        if add.len() <= room {
            raw_insert(d, at, &add);
            rb.shift(at, add.len() as isize);
            // (after the section's last child: the sections are in the text's order)
            let j = rb.children(g).last().map_or(g + 1, |&c| c + 1);
            let new = add_secs.into_iter().map(|(a0, a1, rel, off)| Sect { what: What::Grep(rel, off), depth: 2, parent: g, start: at + a0, content: None, end: at + a1, hidden: false }).collect();
            rb.insert_secs(j, new);
            s.found += add.matches('\n').count();
        } else {
            return false;
        }
    }
    s.file.is_some() || s.next < s.files.len()
}

/// The search ended: the "Searching..." line taken out, the heading's count put in (org-roam's, when it found any).
fn search_done(rb: &mut RoamBuf, s: &Search, d: &mut TextDoc) {
    let g = s.sect;
    let Some(sec) = rb.secs.get(g).cloned() else { return };
    let line = "Searching...\n";
    let at = sec.end - "Searching...\n\n".len();
    if d.buf.text().get(at..at + line.len()) == Some(line) {
        raw_replace(d, at, at + line.len(), "");
        rb.shift(at + line.len(), -(line.len() as isize));
    }
    let n = rb.children(g).len();
    if n > 0 {
        let old = "Unlinked References:";
        let new = format!("Unlinked References ({n})");
        if d.buf.text().get(sec.start..sec.start + old.len()) == Some(old) {
            raw_replace(d, sec.start, sec.start + old.len(), &new);
            rb.shift(sec.start + old.len(), new.len() as isize - old.len() as isize);
        }
    }
}

// ---- folding and moving: magit-section's ----

/// The sections' flags made to agree with the view: a body something else showed (a search into it) is shown.
fn agree(rb: &mut RoamBuf, d: &TextDoc) {
    let h = d.buf.hidden();
    for s in rb.secs.iter_mut() {
        if let (true, Some(c)) = (s.hidden, s.content) {
            if c < s.end && !h.iter().any(|&(x, y)| x <= c && s.end - 1 <= y) {
                s.hidden = false;
            }
        }
    }
}

/// The view's hidden ranges set from the flags, the caret out of a body it hid (to its section's start, as
/// magit-section-hide puts point), and the rows that changed drawn again.
fn apply(a: &mut App) {
    let b = cur(a);
    let Some(rb) = b.roam.as_ref() else { return };
    let ranges = rb.hidden_ranges();
    let c = b.doc.buf.caret();
    let to = rb.secs.iter().filter(|s| s.hidden).find(|s| s.content.is_some_and(|x| x <= c && c < s.end && x < s.end)).map(|s| s.start);
    let b = &mut cur(a).doc.buf;
    if let Some(p) = to {
        b.set_caret(p, false);
    }
    b.set_hidden(ranges);
    let c = b.caret();
    cur(a).shown_at = c;
    g::after(a, Did::Moved);
}

fn show_sec(rb: &mut RoamBuf, i: usize) {
    rb.secs[i].hidden = false;
}

fn hide_sec(rb: &mut RoamBuf, i: usize) {
    if i != 0 {
        rb.secs[i].hidden = true;
    }
}

/// magit-section-show-children: the children's bodies shown, `depth` deep (hidden below it), and the section's.
fn show_children(rb: &mut RoamBuf, i: usize, depth: Option<usize>) {
    fn go(rb: &mut RoamBuf, i: usize, depth: Option<usize>) {
        for c in rb.children(i) {
            rb.secs[c].hidden = false;
            match depth {
                Some(0) => hide_sec(rb, c),
                Some(d) => go(rb, c, Some(d - 1)),
                None => go(rb, c, None),
            }
        }
    }
    go(rb, i, depth);
    show_sec(rb, i);
}

/// magit-section-hidden-body.
fn hidden_body(rb: &RoamBuf, i: usize) -> bool {
    let ch = rb.children(i);
    if ch.is_empty() {
        return rb.secs[i].content.is_some() && rb.secs[i].hidden;
    }
    ch.into_iter().any(|c| hidden_body(rb, c))
}

/// magit-section-show-headings.
fn show_headings(rb: &mut RoamBuf, i: usize) {
    fn go(rb: &mut RoamBuf, i: usize) {
        for c in rb.children(i) {
            rb.secs[c].hidden = false;
            if !rb.children(c).is_empty() || rb.secs[c].content.is_none() {
                go(rb, c);
            }
        }
    }
    go(rb, i);
    show_sec(rb, i);
}

/// magit-section-cycle-global.
fn cycle_global(rb: &mut RoamBuf) {
    let ch = rb.children(0);
    if ch.iter().any(|&c| rb.secs[c].hidden) && ch.iter().any(|&c| !rb.children(c).is_empty()) {
        show_headings(rb, 0);
    } else if ch.iter().any(|&c| hidden_body(rb, c)) {
        show_children(rb, 0, None);
    } else {
        for c in ch {
            hide_sec(rb, c);
        }
    }
}

/// magit-section-cycle on section `i`.
fn cycle(rb: &mut RoamBuf, i: usize) {
    if i == 0 {
        return cycle_global(rb);
    }
    if rb.secs[i].hidden {
        show_sec(rb, i);
        for c in rb.children(i) {
            hide_sec(rb, c);
        }
        return;
    }
    let ch = rb.children(i);
    if ch.iter().any(|&c| rb.secs[c].hidden) && ch.iter().any(|&c| !rb.children(c).is_empty()) {
        show_headings(rb, i);
    } else if ch.iter().any(|&c| hidden_body(rb, c)) {
        show_children(rb, i, None);
    } else {
        hide_sec(rb, i);
    }
}

/// magit-section-show-level: `level` > 0 the sections around point up to it (deeper ones hidden), point to the
/// section at that level; < 0 every section up to -level, point up to the section at that level.
fn show_level(rb: &mut RoamBuf, at: usize, level: i32) -> usize {
    let mut s = rb.at(at);
    let mut point = at;
    if level < 0 {
        let level = (-level) as u8;
        while rb.secs[s].depth > level {
            s = rb.secs[s].parent;
            point = rb.secs[s].start;
        }
        show_children(rb, 0, Some(level as usize - 1));
        return point;
    }
    let level = level as u8;
    loop {
        let i = rb.secs[s].depth;
        if i < level {
            show_children(rb, s, Some((level - i - 1) as usize));
            return point;
        }
        if i == level {
            hide_sec(rb, s);
            if rb.secs[s].content.is_some_and(|c| c < point && point < rb.secs[s].end) {
                point = rb.secs[s].start;
            }
            return point;
        }
        point = rb.secs[s].start;
        s = rb.secs[s].parent;
    }
}

/// Whether section `i` is shown (no section around it hidden).
fn visible(rb: &RoamBuf, i: usize) -> bool {
    let mut k = i;
    while k != 0 {
        let p = rb.secs[k].parent;
        if rb.secs[p].hidden && rb.secs[p].content.is_some() {
            return false;
        }
        k = p;
    }
    true
}

fn siblings(rb: &RoamBuf, i: usize, next: bool) -> Option<usize> {
    if i == 0 {
        return None;
    }
    let ch = rb.children(rb.secs[i].parent);
    let k = ch.iter().position(|&c| c == i)?;
    if next {
        ch.get(k + 1).copied()
    } else {
        k.checked_sub(1).map(|j| ch[j])
    }
}

/// magit-section-forward from `at`: where point goes, or None ("No next section").
fn forward(rb: &RoamBuf, at: usize, len: usize) -> Option<usize> {
    if at >= len {
        return None;
    }
    let mut s = rb.at(at);
    if s == 0 {
        // (the title's lines are the root's: on to its first section)
        return rb.children(0).first().map(|&c| rb.secs[c].start);
    }
    let sec = &rb.secs[s];
    let mut next = (!sec.hidden && sec.end != at + 1).then(|| rb.children(s).first().copied()).flatten();
    while next.is_none() && s != 0 {
        match siblings(rb, s, true) {
            Some(n) => next = Some(n),
            None => s = rb.secs[s].parent,
        }
    }
    next.filter(|&n| visible(rb, n)).map(|n| rb.secs[n].start)
}

/// magit-section-backward from `at`.
fn backward(rb: &RoamBuf, at: usize) -> Option<usize> {
    if at == 0 {
        return None;
    }
    let s = rb.at(at);
    let sec = &rb.secs[s];
    let ch = rb.children(s);
    if at + 1 == sec.end && !ch.is_empty() {
        return ch.last().map(|&c| rb.secs[c].start);
    }
    if s != 0 && at != sec.start {
        return Some(sec.start);
    }
    match siblings(rb, s, false) {
        Some(mut p) => {
            while !rb.secs[p].hidden {
                match rb.children(p).last() {
                    Some(&c) => p = c,
                    None => break,
                }
            }
            Some(rb.secs[p].start)
        }
        None if s != 0 => Some(rb.secs[rb.secs[s].parent].start),
        None => Some(0),
    }
}

// ---- keys and taps ----

/// A key on the *org-roam* buffer, nothing pending: org-roam-mode-map's, magit-section-mode-map's and
/// special-mode-map's (that Grimacs has). False for any other key.
pub(crate) fn roam_key(a: &mut App, ch: &str) -> bool {
    cur(a).roam.is_some() && mode_key(a, ch)
}

/// org-roam-mode-map's key `ch` (with magit-section-mode-map and special-mode-map, its parents) run: false for a
/// key none of them binds, or binds to what Grimacs has not (describe-mode, digit-argument).
fn mode_key(a: &mut App, ch: &str) -> bool {
    match ch {
        "TAB" | "C-i" => section_cmd(a, Op::Toggle),
        "C-TAB" | "C-<tab>" | "M-TAB" | "M-<tab>" => section_cmd(a, Op::Cycle),
        "<backtab>" => section_cmd(a, Op::CycleGlobal),
        "^" => section_cmd(a, Op::Up),
        "n" => section_cmd(a, Op::Forward),
        "p" => section_cmd(a, Op::Backward),
        "M-n" => section_cmd(a, Op::NextSibling),
        "M-p" => section_cmd(a, Op::PrevSibling),
        "1" | "2" | "3" | "4" => section_cmd(a, Op::Level(ch.parse::<i32>().unwrap_or(1))),
        "M-1" | "M-2" | "M-3" | "M-4" => section_cmd(a, Op::Level(-ch[2..].parse::<i32>().unwrap_or(1))),
        // (special-mode-map's revert-buffer, remapped to org-roam-buffer-refresh)
        "g" => refresh(a),
        "RET" | "C-m" | "C-RET" | "C-<return>" => visit_thing(a),
        "q" => cmd::quit_window(a),
        "SPC" => cmd::run(a, Cmd::ScrollUp),
        "DEL" => cmd::run(a, Cmd::ScrollDown),
        "<" => cmd::run(a, Cmd::BufStart),
        ">" => cmd::run(a, Cmd::BufEnd),
        _ => return false,
    }
    true
}

/// `C-c TAB` (magit-section-cycle) with C-c pending in the *org-roam* buffer.
pub(crate) fn roam_prefix_key(a: &mut App, ch: &str) -> bool {
    if cur(a).roam.is_none() || st(a).prefix != "C-c" || ch != "TAB" {
        return false;
    }
    g::end_prefix(a);
    section_cmd(a, Op::Cycle);
    true
}

/// Whether the section at point puts a keymap on its text, as magit-section puts its type's map there as a `keymap`
/// text property: a backlink's or reflink's entry (org-roam-node-map), its preview (org-roam-preview-map), an
/// unlinked reference (org-roam-grep-map), a page's line (Grimoire's, as an entry). The title's lines and the
/// sections' headings have none (magit-section-heading-map binds only the mouse).
fn keymap_here(a: &mut App) -> bool {
    let at = cur(a).doc.buf.caret();
    cur(a).roam.as_ref().is_some_and(|rb| matches!(rb.secs[rb.at(at)].what, What::Node(_) | What::Preview(..) | What::Grep(..) | What::Page(..)))
}

/// The keys typed so far, and whether they are a count only (Emacs's digit-argument, after which the key is looked
/// up again from the top).
fn evil_pending(a: &mut App) -> (Vec<String>, bool) {
    let k = st(a).evil.keys.clone();
    let count = !k.is_empty() && k[0] != "0" && k.iter().all(|x| x.len() == 1 && x.as_bytes()[0].is_ascii_digit());
    (k, count)
}

/// Whether evil mode's state is one the *org-roam* buffer's keys are looked at in (normal; visual too, but for
/// evil-collection's, which it binds in normal state alone), nothing of Emacs's or the init file's keys pending.
fn evil_here(a: &mut App, visual_too: bool) -> bool {
    use crate::grimacsevil::State;
    let s = st(a);
    s.evil.on && (s.evil.state == State::Normal || (visual_too && s.evil.state == State::Visual)) && s.prefix.is_empty() && s.wk.is_none() && s.user_keys.is_empty()
}

/// A key on the *org-roam* buffer in evil mode, looked at before the init file's evil keys and evil's own, as Emacs
/// looks it up there: first the keymap the section at point puts on its text (a `keymap` text property, above every
/// emulation map evil's states are), so on an entry, a preview or an unlinked reference every key org-roam-mode-map
/// and its parents bind is theirs (TAB, RET, n, p, ^, 1 to 4, g, q, SPC...); then, when the init file turns them on,
/// evil-collection's magit-section and org-roam keys (normal state keymaps of org-roam-mode-map and
/// magit-section-mode-map, above evil's own normal state map). False for any other key.
pub(crate) fn roam_evil_key(a: &mut App, ch: &str) -> bool {
    if cur(a).roam.is_none() || !evil_here(a, true) {
        return false;
    }
    let (pending, count) = evil_pending(a);
    let digit = ch.len() == 1 && ch.as_bytes()[0].is_ascii_digit();
    let fresh = pending.is_empty() || (count && !digit);
    if fresh && keymap_here(a) {
        st(a).evil.keys.clear();
        if mode_key(a, ch) {
            return true;
        }
        st(a).evil.keys = pending.clone();
    }
    if !evil_here(a, false) {
        return false;
    }
    let ec = st(a).config.vars.evil_collection;
    let pend = |p: &[String], k: &str| p.len() == 1 && p[0] == k;
    // (sequences: evil-collection's own, whatever evil's parser makes of their first key)
    let seq = if pend(&pending, "g") {
        match ch {
            "h" if ec.magit_section => Some(Op::Up),
            "j" if ec.magit_section => Some(Op::NextSibling),
            "k" if ec.magit_section => Some(Op::PrevSibling),
            "r" if ec.org_roam => {
                st(a).evil.keys.clear();
                refresh(a);
                return true;
            }
            _ => None,
        }
    } else if pend(&pending, "z") && ec.magit_section && ec.z_folds {
        match ch {
            "1" | "2" | "3" | "4" => Some(Op::Level(-ch.parse::<i32>().unwrap_or(1))),
            "r" => Some(Op::Level(-4)),
            "a" => Some(Op::Toggle),
            "o" => Some(Op::Show),
            "O" => Some(Op::ShowChildren),
            "c" => Some(Op::Hide),
            "C" => Some(Op::HideChildren),
            _ => None,
        }
    } else if (pend(&pending, "[") || pend(&pending, "]")) && ec.magit_section && ec.unimpaired && ch == pending[0] {
        Some(if ch == "]" { Op::NextSibling } else { Op::PrevSibling })
    } else {
        None
    };
    if let Some(op) = seq {
        st(a).evil.keys.clear();
        section_cmd(a, op);
        return true;
    }
    if !fresh {
        return false;
    }
    if ec.magit_section {
        let op = match ch {
            "TAB" | "C-i" => Some(Op::Toggle),
            "<backtab>" => Some(Op::CycleGlobal),
            "C-TAB" | "C-<tab>" | "M-TAB" | "M-<tab>" => Some(Op::Cycle),
            "1" | "2" | "3" | "4" => Some(Op::Level(ch.parse::<i32>().unwrap_or(1))),
            "M-1" | "M-2" | "M-3" | "M-4" if !ec.z_folds => Some(Op::Level(-ch[2..].parse::<i32>().unwrap_or(1))),
            "C-j" => Some(Op::Forward),
            "C-k" => Some(Op::Backward),
            "]" if !ec.unimpaired => Some(Op::NextSibling),
            "[" if !ec.unimpaired => Some(Op::PrevSibling),
            // (the first key of `[[`, `]]` and the z keys, held for the next: evil's when another follows)
            "[" | "]" if pending.is_empty() => {
                st(a).evil.keys = vec![ch.to_string()];
                return true;
            }
            "z" if ec.z_folds && pending.is_empty() => {
                st(a).evil.keys = vec![ch.to_string()];
                return true;
            }
            _ => None,
        };
        if let Some(op) = op {
            st(a).evil.keys.clear();
            section_cmd(a, op);
            return true;
        }
    }
    if ec.org_roam && matches!(ch, "RET" | "C-m" | "C-RET" | "C-<return>") {
        st(a).evil.keys.clear();
        visit_thing(a);
        return true;
    }
    false
}

/// A key on the *org-roam* buffer in evil mode that evil leaves free (no state of it binds the key, and the init
/// file's evil keys do not), after them and before evil's own: org-roam-mode-map's, the buffer's major mode map,
/// as Emacs falls through to it (S-TAB, C-TAB, M-TAB, M-n, M-p, M-1 to M-4, C-RET). False for any other key.
pub(crate) fn roam_evil_free_key(a: &mut App, ch: &str) -> bool {
    if cur(a).roam.is_none() || !evil_here(a, true) {
        return false;
    }
    let (pending, count) = evil_pending(a);
    if !(pending.is_empty() || count) {
        return false;
    }
    if !matches!(ch, "<backtab>" | "C-TAB" | "C-<tab>" | "M-TAB" | "M-<tab>" | "M-n" | "M-p" | "M-1" | "M-2" | "M-3" | "M-4" | "C-RET" | "C-<return>") {
        return false;
    }
    st(a).evil.keys.clear();
    mode_key(a, ch)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Toggle,
    /// magit-section-show, -hide, -show-children, -hide-children (evil-collection's zo, zc, zO, zC)
    Show,
    Hide,
    ShowChildren,
    HideChildren,
    Cycle,
    CycleGlobal,
    Up,
    Forward,
    Backward,
    NextSibling,
    PrevSibling,
    Level(i32),
}

/// A magit-section command at point.
fn section_cmd(a: &mut App, op: Op) {
    let b = cur(a);
    let (at, len) = (b.doc.buf.caret(), b.doc.buf.len());
    let Some(rb) = b.roam.as_mut() else { return };
    agree(rb, &b.doc);
    match sect_op(rb, op, at, len) {
        Err(words) => echo(a, words),
        Ok((to, fold)) => {
            if let Some(p) = to {
                cur(a).doc.buf.set_caret(p.min(len), false);
            }
            if fold {
                apply(a);
            } else {
                g::after(a, Did::Moved);
            }
        }
    }
}

/// What a magit-section command does to the sections: where point goes, whether a body was hidden or shown; or the
/// user-error's words.
fn sect_op(rb: &mut RoamBuf, op: Op, at: usize, len: usize) -> Result<(Option<usize>, bool), &'static str> {
    let here = rb.at(at);
    // TRANSLATORS: Grimacs's echo area (magit-section's own words) for n with no section after point in the
    // *org-roam* buffer. One line of about 700 px at 44 px.
    let no_next = || tr("No next section");
    // TRANSLATORS: Grimacs's echo area (magit-section's own words) for p with no section before point in the
    // *org-roam* buffer. One line of about 700 px at 44 px.
    let no_prev = || tr("No previous section");
    // TRANSLATORS: Grimacs's echo area (magit-section's own words) for TAB on the *org-roam* buffer's
    // title. One line of about 700 px at 44 px.
    let root = || tr("Cannot hide root section");
    Ok(match op {
        Op::Toggle => {
            if here == 0 {
                return Err(root());
            }
            rb.secs[here].hidden = !rb.secs[here].hidden;
            (None, true)
        }
        Op::Show => {
            show_sec(rb, here);
            (None, true)
        }
        Op::Hide => {
            if here == 0 {
                return Err(root());
            }
            hide_sec(rb, here);
            (None, true)
        }
        Op::ShowChildren => {
            show_children(rb, here, None);
            (None, true)
        }
        Op::HideChildren => {
            for c in rb.children(here) {
                hide_sec(rb, c);
            }
            (None, true)
        }
        Op::Cycle => {
            cycle(rb, here);
            (None, true)
        }
        Op::CycleGlobal => {
            cycle_global(rb);
            (None, true)
        }
        Op::Up => {
            if here == 0 {
                // TRANSLATORS: Grimacs's echo area (magit-section's own words) for ^ on the *org-roam* buffer's
                // title. One line of about 700 px at 44 px.
                return Err(tr("No parent section"));
            }
            (Some(rb.secs[rb.secs[here].parent].start), false)
        }
        Op::Forward => (Some(forward(rb, at, len).ok_or_else(no_next)?), false),
        Op::Backward => (Some(backward(rb, at).ok_or_else(no_prev)?), false),
        Op::NextSibling | Op::PrevSibling => {
            let next = op == Op::NextSibling;
            let to = match siblings(rb, here, next) {
                Some(s) => rb.secs[s].start,
                None if here == 0 && !next => 0,
                None if next => forward(rb, at, len).ok_or_else(no_next)?,
                None => backward(rb, at).ok_or_else(no_prev)?,
            };
            (Some(to), false)
        }
        Op::Level(l) => (Some(show_level(rb, at, l)), true),
    })
}

/// org-roam-buffer-visit-thing at point: the node, the place of the link (a preview), the line (an unlinked
/// reference) or the page; else org-roam's user-error.
fn visit_thing(a: &mut App) {
    let at = cur(a).doc.buf.caret();
    let what = cur(a).roam.as_ref().map(|rb| rb.secs[rb.at(at)].what.clone());
    visit_what(a, what);
}

fn visit_what(a: &mut App, what: Option<What>) {
    match what {
        Some(What::Node(id)) => cmd::follow(a, LinkTo::Node(id)),
        Some(What::Preview(rel, pos)) | Some(What::Grep(rel, pos)) => {
            cmd::visit(a, &rel, Place::At(pos));
        }
        Some(What::Page(nb, pid)) => cmd::follow(a, LinkTo::Page(nb, pid)),
        // TRANSLATORS: Grimacs's echo area (org-roam's own words) for RET where the *org-roam* buffer has nothing
        // to visit (a section's heading). One line of about 1300 px at 44 px.
        _ => echo(a, tr("There is no thing at point that could be visited")),
    }
}

/// A tap on the *org-roam* buffer at (x, y): a preview visits the place of its link, an unlinked reference its
/// line, a node's link the node, a page's its page; a heading off a link folds or unfolds. False for a tap that
/// is none of these (the title's lines), left to the text's own.
pub(crate) fn tap(a: &mut App, x: f32, y: f32) -> bool {
    if cur(a).roam.is_none() {
        return false;
    }
    let hit = textview_hit(&cur(a).doc, x as i32, y as i32);
    let (off, link) = match hit {
        ViewHit::Link(at) => (at, true),
        ViewHit::Text(off, _) => (off, false),
        _ => return false,
    };
    let Some(rb) = cur(a).roam.as_ref() else { return false };
    let i = rb.at(off);
    let sec = rb.secs[i].clone();
    match sec.what {
        What::Root => false,
        What::Node(_) if link => {
            visit_what(a, Some(sec.what));
            true
        }
        What::Node(_) | What::Group(_) => {
            cur(a).doc.buf.set_caret(sec.start, false);
            section_cmd(a, Op::Toggle);
            true
        }
        _ => {
            visit_what(a, Some(sec.what));
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<Vec<char>> {
        v.iter().map(|n| n.chars().map(fold).collect()).collect()
    }

    /// #612: the unlinked references' matching: whole words in any case, the title before an alias, bracketed
    /// text (a link's, any other) passed over, `\b` as PCRE's (`_` a word's, `-` not).
    #[test]
    fn unlinked_matches_are_whole_words_outside_brackets() {
        let n = names(&["Waves", "Wave motion"]);
        assert_eq!(line_matches("waves and WAVES.", &n), [0, 10]);
        assert_eq!(line_matches("airwaves waves_x waves-y", &n), [17]);
        assert_eq!(line_matches("see [[id:X][the waves]] and [waves] here, waves", &n), [42]);
        assert_eq!(line_matches("an [unclosed waves", &n), [13]);
        assert_eq!(line_matches("Wave motion is", &n), [0]);
        assert_eq!(line_matches("Ünïcode wave motion", &names(&["ünïcode", "wave motion"])), [0, 10]);
        assert!(line_matches("nothing here", &n).is_empty());
    }

    #[test]
    fn grep_lines_are_org_roams() {
        assert_eq!(grep_line("sub/a-very-long-file-name.org", 6, 21, "the line"), "a-very-long-fi…:6:21 the line\n");
        assert_eq!(grep_line("b.org", 1, 1, "x"), "b:1:1 x\n");
    }
}
