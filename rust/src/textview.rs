//! The view and edit core of a text document (Rust only, Grimacs, issue #492): what the text note screen
//! (textnote.rs) draws and edits, shared with Grimacs's buffers (grimacs.rs), which show and edit their text the same
//! way. A `TextDoc` is a document's text (textedit.rs's TextBuf), its undo history, its dialect (Markdown, or Org),
//! whether it is read only and whether its file's line breaks were CR LF; its `TextView` is what was drawn and where
//! (the layout, the first visual line shown, the rows as drawn, the scroll bar, the task boxes and the links' parts
//! on screen, the grayscale refresh due once typing pauses).
//!
//! - Styling: each paragraph is read as Markdown (notemd.rs) or Org (orgline.rs), with what the paragraph above it
//!   left open (a code fence, the front matter, an Org block or drawer), and drawn in its look: headings larger and
//!   bold, list items hanging, boxes drawn, markers gray, code in the fixed face, Org's emphasis, a TODO keyword as
//!   an inverse badge and a DONE one as a light gray badge. Links (notelink.rs, both dialects): what a link shows (its description, else its target) black
//!   and underlined, its brackets and target gray; a target behind a description is collapsed to its scheme and an
//!   ellipsis (`[[id:…][Waves]]`) while the caret is not in its paragraph, and shown whole while it is (the caret's
//!   paragraph is laid out again as the caret comes and goes; a read-only document has no caret shown and keeps them
//!   collapsed). Zero-width characters (U+200B, which Org's writer puts in descriptions, and the like) take no room.
//! - Drawing: `textview_paint` lays the text out, keeps the caret on screen and draws into a canvas the visual lines
//!   whose pixels changed, returning the runs of them for the host to refresh on the fast waveform; the host asks
//!   `textview_settle_due` on its ticks for the grayscale refresh that cleans them once typing pauses. Nothing here
//!   refreshes the panel: the host does, as it holds the App.
//! - Keys: `edit_key_of` reads a paired keyboard's key as an `EditKey`, and `textdoc_apply` does it (an undo step
//!   each edit, textedit.rs's History), returning what it did; a save and Find are asks the host answers. In Org,
//!   Enter carries a list's marker on (a heading's line breaks plainly), Tab indents a list two spaces, Ctrl+B and
//!   Ctrl+I put `*` and `/` pairs, and a box's toggle writes `X`.
//! - Files: `textdoc_open` makes a document of a file's bytes, writable only when a save would give the same bytes
//!   back, and `textdoc_bytes` gives the bytes a save writes. A generated text (no file) is `TextDoc::new`.
//! - The accessors (`textview_line`, `textview_shown`, `textview_boxes`, `textview_links`, ...) are what the runner's
//!   probes and taps read: the text note's `textnote.line.N.*` and `tap text line.N` go through them.

use crate::notelink::{links_in_line, NoteLink};
use crate::notemd::{md_emphasis, md_enter, md_indent_by, md_line_after, md_toggle, Block, Carry, Edits, Enter, Span, INDENT};
use crate::orgline::{org_emphasis, org_enter, org_line_after, org_spans, org_toggle, ORG_INDENT};
use crate::orgpretty::{glyph_draw, glyph_w, lean, pretty_elems, pretty_looks, Pretty};
use crate::prelude::*;
use crate::textedit::{move_home_end, move_line, EditKind, History, LineRef, Sel, Shaper, TextBuf, TextLayout, TEXT_MAX};

/// Typing paused this long: one grayscale refresh of what the fast ones drew (the keyboard's KB_SETTLE_MS).
const SETTLE_MS: u32 = 900;
/// The gray a marker is drawn in (`#`, `- `, `**`, a link's brackets and target): lighter than the text, still read.
const MARKER_GRAY: u8 = 0x80;
/// A DONE keyword's badge: light gray behind black letters, as org-modern draws its done labels (gray90 on a light
/// theme), on one of the panel's 16 levels (13 of 15) so it shows the same after the grayscale refresh.
const DONE_GRAY: u8 = 0xDD;
/// What a collapsed link target shows after its scheme.
const ELLIPSIS: &str = "\u{2026}";

/// How a document's text is read: Markdown (`.md`, `.txt`), or Org (`.org`); or Fixed, a generated text read as
/// nothing but its characters, every line in the fixed face (Grimacs's dread listing, whose columns line up).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    Md,
    Org,
    Fixed,
}

/// `.org` in any ASCII case is Org; every other name is Md (`.md`, `.txt`).
pub fn dialect_of(name: &str) -> Dialect {
    let n = name.as_bytes();
    if n.len() >= 4 && n[n.len() - 4..].eq_ignore_ascii_case(b".org") {
        Dialect::Org
    } else {
        Dialect::Md
    }
}

/// A replacement in a text: `del` bytes at `at` become `ins`. Lists of them run from the text's end to its start.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextEdit {
    pub at: usize,
    pub del: usize,
    pub ins: String,
}

/// What a paragraph of a document looks like: what it is, its heading level (0 for none) and its text's size (a
/// multiple of the body text's), its parts as drawn, where a list item's own text starts (its later lines are indented
/// to it; 0 for none), a task's box (its place, and 0 empty, 1 checked, 2 partly), what it leaves open for the
/// paragraph after it, its links (their bytes), the parts whose look with the caret in them differs from their look
/// away from it (open_at), the one laid out with the caret in it (its markup shown as it is), and the outline level
/// it is under (org-indent).
#[derive(Clone, Debug, PartialEq)]
struct ViewFmt {
    block: Block,
    level: u8,
    scale: f32,
    spans: Vec<Span>,
    hang: usize,
    task: Option<(usize, u8)>,
    carry: Carry,
    links: Vec<(usize, usize)>,
    /// (start, end, line): org-pretty's links, emphasis and entities, the caret strictly inside one (`line` false); a
    /// `#+title:` line, a rule, or (org-pretty off) a line with a link's target to collapse, the caret anywhere on it
    elems: Vec<(usize, usize, bool)>,
    open: Option<(usize, usize)>,
    /// the level of the heading it is under (a heading's own); 0 before the first heading, and with org-indent off
    sect: u8,
    /// left out (a folded subtree's, or outside the narrowing): no visual line
    hidden: bool,
    /// a folded subtree's heading: what follows it is left out, and its last line ends in FOLD_DOTS
    dots: bool,
}

/// What a folded heading's last line ends with (Emacs's org-ellipsis by default).
pub const FOLD_DOTS: &str = "...";

/// The part of `elems` the caret at `c` (from the paragraph's start) shows as it is: the first it is strictly inside,
/// or a whole line's it is anywhere on (org-appear's way: a link just inserted, the caret right after it, is drawn as
/// its description).
fn open_at(elems: &[(usize, usize, bool)], c: usize) -> Option<(usize, usize)> {
    elems.iter().find(|&&(a, b, line)| if line { a <= c && c <= b } else { a < c && c < b }).map(|&(a, b, _)| (a, b))
}

/// The heading levels org-indent measures; a deeper heading's stars are taken to be as wide as this level's.
const INDENT_LEVELS: usize = 16;

/// The size of a paragraph's text: the body text's times its scale.
fn px_of(scale: f32) -> f32 {
    ui_text_size() * scale
}

/// A paragraph's scale: Markdown's headings 1.6, 1.3, 1.15 (levels 4 to 6 the body's size, bold); Org's title 1.5 and
/// headings 1.25, 1.12 (level 3 and deeper the body's size, bold). Grimacs's look (`look`, the body's scale; #550) is
/// subtler: the title and Markdown's level 1 at 1.25, then 1.15 and 1.07, each times the body's scale.
fn scale_of(d: Dialect, b: Block, look: Option<f32>) -> f32 {
    if let Some(z) = look {
        return z * match (d, b) {
            (Dialect::Md, Block::Heading(1)) | (Dialect::Org, Block::Title) => 1.25,
            (Dialect::Md, Block::Heading(2)) | (Dialect::Org, Block::Heading(1)) => 1.15,
            (Dialect::Md, Block::Heading(3)) | (Dialect::Org, Block::Heading(2)) => 1.07,
            _ => 1.0,
        };
    }
    match (d, b) {
        (Dialect::Md, Block::Heading(1)) => 1.6,
        (Dialect::Md, Block::Heading(2)) => 1.3,
        (Dialect::Md, Block::Heading(3)) => 1.15,
        (Dialect::Org, Block::Title) => 1.5,
        (Dialect::Org, Block::Heading(1)) => 1.25,
        (Dialect::Org, Block::Heading(2)) => 1.12,
        _ => 1.0,
    }
}

/// The width of each of a task box's three characters (`[`, the space or `x`, `]`): a third of what `[ ]` measures,
/// so a box checked is as wide as one unchecked and a tap on it moves nothing after it.
fn box_char_w(px: f32) -> i32 {
    font_measure(FontFace::Regular, px, "[ ]") / 3
}

/// A part's face: code in the fixed face (Terminess, whatever the font), bold where what holds it is.
fn face_of(bold: bool, code: bool) -> FontFace {
    match (code, bold) {
        (true, true) => FontFace::FixedBold,
        (true, false) => FontFace::Fixed,
        (false, true) => FontFace::Bold,
        (false, false) => FontFace::Regular,
    }
}

/// The width of the part a..b of span sp (inside it, on character boundaries): nothing for a hidden part, the
/// ellipsis for a stub, a box's characters a third of a box each, else the text measured in its face.
fn part_w(para: &str, sp: &Span, a: usize, b: usize, px: f32) -> i32 {
    if a >= b || sp.hidden {
        0
    } else if sp.glyph != 0 {
        // (a glyph's room counted once, on its first byte)
        if a > sp.start { 0 } else { glyph_w(sp.glyph, face_of(sp.bold, sp.code), px) }
    } else if sp.stub {
        font_measure(face_of(sp.bold, sp.code), px, ELLIPSIS)
    } else if sp.boxed {
        // (the box's characters are one byte each)
        box_char_w(px) * (b - a) as i32
    } else {
        font_measure(face_of(sp.bold, sp.code), px, &para[a..b])
    }
}

/// How a link's part looks: gray (brackets, a target shown), what the link shows (black, underlined), the one
/// character a collapsed target shows as an ellipsis, or hidden (the rest of a collapsed target, a zero-width
/// character).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Look {
    Gray,
    Label,
    Stub,
    Hidden,
    /// org-pretty's: drawn as a glyph (orgpretty.rs)
    Glyph(u8),
}

/// Whether c takes no room: the zero-width space (Org's writer guards a description's `]` with it), non-joiner,
/// joiner, word joiner, and the byte order mark.
fn zero_width(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200D}' | '\u{2060}' | '\u{FEFF}')
}

/// The character of a link's target that shows as an ellipsis while the target is collapsed: the first after its
/// scheme's colon (`id:`, `https:`), or its first. None when the link shows its target (no description) or there is
/// too little after the scheme to hide.
fn stub_of(para: &str, l: &NoteLink) -> Option<(usize, usize)> {
    l.desc?;
    let (t0, t1) = l.target;
    let t = &para[t0..t1];
    let b = t.as_bytes();
    let scheme = t.find(':').filter(|&c| c > 0 && b[0].is_ascii_alphabetic() && b[..c].iter().all(|&x| x.is_ascii_alphanumeric() || matches!(x, b'+' | b'.' | b'-')));
    let k0 = t0 + scheme.map_or(0, |c| c + 1);
    let mut rest = para[k0..t1].chars();
    let first = rest.next()?;
    rest.next()?;
    Some((k0, k0 + first.len_utf8()))
}

/// The looks of the links' parts, in order: what a link shows (its description, else its target) Label, the rest of
/// it Gray, a collapsed target (not `reveal`) its stub and the rest Hidden.
fn link_looks(para: &str, links: &[NoteLink], reveal: bool) -> Vec<(usize, usize, Look)> {
    let mut out = Vec::with_capacity(links.len() * 5);
    for l in links {
        let label = l.desc.unwrap_or(l.target);
        let stub = stub_of(para, l).filter(|_| !reveal);
        let mut cuts = vec![l.start, l.end, label.0, label.1, l.target.0, l.target.1];
        if let Some((a, b)) = stub {
            cuts.extend([a, b]);
        }
        cuts.sort_unstable();
        cuts.dedup();
        for w in cuts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let look = if label.0 <= a && b <= label.1 {
                Look::Label
            } else if let Some((k0, k1)) = stub.filter(|&(k0, _)| k0 <= a && b <= l.target.1) {
                if b <= k1 && a >= k0 && a < k1 {
                    Look::Stub
                } else if a >= k1 {
                    Look::Hidden
                } else {
                    Look::Gray
                }
            } else {
                Look::Gray
            };
            out.push((a, b, look));
        }
    }
    out
}

/// The spans cut where the looks' parts start and end, each part in its look over what it was (in order, not
/// overlapping). Linear in both.
fn overlay(spans: Vec<Span>, looks: &[(usize, usize, Look)]) -> Vec<Span> {
    if looks.is_empty() {
        return spans;
    }
    let mut out = Vec::with_capacity(spans.len() + 2 * looks.len());
    let mut r = 0;
    for sp in spans {
        let mut at = sp.start;
        while at < sp.end {
            while r < looks.len() && looks[r].1 <= at {
                r += 1;
            }
            match looks.get(r) {
                Some(&(rs, re, look)) if rs <= at => {
                    let e = re.min(sp.end);
                    let mut p = Span { start: at, end: e, ..sp };
                    match look {
                        Look::Gray => p.marker = true,
                        Look::Label => p.link = true,
                        Look::Stub => {
                            p.marker = true;
                            p.stub = true;
                        }
                        Look::Hidden => p.hidden = true,
                        Look::Glyph(g) => p.glyph = g,
                    }
                    out.push(p);
                    at = e;
                }
                Some(&(rs, _, _)) if rs < sp.end => {
                    out.push(Span { start: at, end: rs, ..sp });
                    at = rs;
                }
                _ => {
                    out.push(Span { start: at, ..sp });
                    at = sp.end;
                }
            }
        }
    }
    out
}

/// The layout's measures: the theme's text faces (as every screen's text, they follow the theme and the font
/// chosen), each paragraph's look from its own text, its dialect and what the paragraph above it left open, and
/// the caret (None: no paragraph shows its links' targets whole).
struct ViewShaper {
    dialect: Dialect,
    caret: Option<usize>,
    /// org-pretty on (TextDoc.pretty; never for Fixed)
    pretty: bool,
    /// what the text's first paragraph is read with: Carry::Top when it may open Markdown's front matter (front_top)
    top: Carry,
    /// Grimacs's look: the body's scale, headings subtler (TextDoc.look); None for a text note's
    look: Option<f32>,
    /// the paragraphs left out, and the narrowing (TextBuf::hidden, TextBuf::narrow)
    hidden: Vec<(usize, usize)>,
    narrow: Option<(usize, usize)>,
    /// org-indent on (TextDoc.indent, an Org text), the body's width (the indent's cap), and each level's stars as
    /// measured (star_w; -1 not yet)
    indent: bool,
    w: i32,
    stars: std::cell::Cell<[i32; INDENT_LEVELS + 1]>,
}

impl ViewShaper {
    /// A paragraph's format, `start` its place in the text when the layout knows it (the caret's paragraph shows its
    /// links' targets whole).
    fn shape(&self, para: &str, start: Option<usize>, prev: Option<&ViewFmt>) -> ViewFmt {
        if self.dialect == Dialect::Fixed {
            let spans = vec![Span { start: 0, end: para.len(), code: true, ..Default::default() }];
            return ViewFmt { block: Block::Code, level: 0, scale: self.look.unwrap_or(1.0), spans, hang: 0, task: None, carry: Carry::None, links: Vec::new(), elems: Vec::new(), open: None, sect: 0, hidden: false, dots: false };
        }
        let org = self.dialect == Dialect::Org;
        let carried = match prev {
            Some(f) => f.carry,
            None => self.top,
        };
        let m = if org { org_line_after(para, carried) } else { md_line_after(para, carried) };
        let mut spans = if org { org_spans(&m, para) } else { m.spans(para.len()) };
        let (level, hang, task) = match m.block {
            Block::Heading(n) => (n, 0, None),
            Block::Item => (0, m.marker_end, None),
            Block::Task(done) => (0, m.marker_end, Some((m.box_at, done as u8))),
            Block::Partial => (0, m.marker_end, Some((m.box_at, 2))),
            _ => (0, 0, None),
        };
        // links: not in code, comments, drawers and keyword lines (front matter among them), nor on a rule
        let linkable = !matches!(m.block, Block::Fence | Block::Code | Block::Comment | Block::Drawer | Block::Keyword | Block::Rule);
        let links = if linkable { links_in_line(para, self.dialect) } else { Vec::new() };
        let caret_in = match (start, self.caret) {
            (Some(s), Some(c)) if s <= c && c <= s + para.len() => Some(c - s),
            _ => None,
        };
        // org-pretty: its looks, but for the part the caret is in (org-appear's way: a link, emphasis or an entity
        // shows its markup while the caret is inside it, a #+title: line or a rule while the caret is on it); a
        // heading's flower and a list's bullet stay (#550). Without it (a text note, or org-pretty off), and on a
        // line it has nothing for (a table's, a block's), the caret's line shows its links' targets whole.
        let pretty = if self.pretty { pretty_looks(para, &m, &links, self.dialect) } else { Vec::new() };
        let elems = if !pretty.is_empty() {
            pretty_elems(para, &m, &links, &pretty)
        } else if links.iter().any(|l| stub_of(para, l).is_some()) {
            vec![(0, para.len(), true)]
        } else {
            Vec::new()
        };
        let open = caret_in.and_then(|c| open_at(&elems, c));
        if !pretty.is_empty() {
            let looks: Vec<(usize, usize, Look)> = pretty
                .iter()
                .filter(|&&(a, b, _)| !open.is_some_and(|(oa, ob)| oa <= a && b <= ob))
                .map(|&(a, b, p)| {
                    let look = match p {
                        Pretty::Hide => Look::Hidden,
                        Pretty::Glyph(g) => Look::Glyph(g),
                        Pretty::Label => Look::Label,
                    };
                    (a, b, look)
                })
                .collect();
            spans = overlay(spans, &looks);
            // (a link the caret is in: drawn whole, its brackets and target gray, as without org-pretty)
            if let Some(k) = open.and_then(|o| links.iter().position(|l| (l.start, l.end) == o)) {
                spans = overlay(spans, &link_looks(para, &links[k..=k], true));
            }
        } else {
            // (slanted only while pretty)
            spans.iter_mut().for_each(|sp| sp.italic = false);
            if !links.is_empty() {
                spans = overlay(spans, &link_looks(para, &links, open.is_some()));
            }
        }
        if para.bytes().any(|c| c == 0xE2 || c == 0xEF) {
            let hide: Vec<(usize, usize, Look)> = para.char_indices().filter(|&(_, c)| zero_width(c)).map(|(i, c)| (i, i + c.len_utf8(), Look::Hidden)).collect();
            spans = overlay(spans, &hide);
        }
        ViewFmt {
            block: m.block,
            level,
            scale: scale_of(self.dialect, m.block, self.look),
            spans,
            hang,
            task,
            carry: m.carry,
            links: links.iter().map(|l| (l.start, l.end)).collect(),
            elems,
            open,
            sect: match m.block {
                _ if !self.indent => 0,
                Block::Heading(n) => n,
                _ => prev.map_or(0, |f| f.sect),
            },
            hidden: false,
            dots: false,
        }
    }

    /// Whether the paragraph start..end (its line break, or the text's end) is left out, and whether it is a folded
    /// heading (what follows it is left out by a fold).
    fn shown(&self, start: usize, end: usize) -> (bool, bool) {
        let narrowed_out = self.narrow.is_some_and(|(a, b)| end < a || start > b);
        let folded = self.hidden.iter().any(|&(a, b)| a <= start && end <= b);
        let dots = !narrowed_out && !folded && self.hidden.iter().any(|&(a, _)| a == end + 1);
        (narrowed_out || folded, dots)
    }

    /// The room a level-n heading's stars and the space after them take, measured on a heading of its own: its flower
    /// with org-pretty, else its stars.
    fn star_w(&self, n: u8) -> i32 {
        let n = (n as usize).clamp(1, INDENT_LEVELS);
        let mut t = self.stars.get();
        if t[n] < 0 {
            let head = format!("{} x", "*".repeat(n));
            let f = self.shape(&head, None, None);
            t[n] = self.width(&head, &f, 0, n + 1);
            self.stars.set(t);
        }
        t[n]
    }

    /// org-indent: where a level-n heading starts, under its parent's title (with org-pretty off its stars show the
    /// level, as org-indent's hidden leading stars would: it starts at the edge).
    fn head_x(&self, n: u8) -> i32 {
        if self.pretty { (1..n).map(|k| self.star_w(k)).sum() } else { 0 }
    }

    /// org-indent: where a level-n heading's title and the text under it start (0 before the first heading).
    fn text_x(&self, n: u8) -> i32 {
        if n == 0 { 0 } else { self.head_x(n) + self.star_w(n) }
    }
}

impl Shaper for ViewShaper {
    type Fmt = ViewFmt;
    fn format(&self, para: &str, prev: Option<&ViewFmt>) -> ViewFmt {
        self.shape(para, None, prev)
    }
    fn format_at(&self, para: &str, start: usize, prev: Option<&ViewFmt>) -> ViewFmt {
        let mut f = self.shape(para, Some(start), prev);
        if !self.hidden.is_empty() || self.narrow.is_some() {
            (f.hidden, f.dots) = self.shown(start, start + para.len());
        }
        f
    }
    fn hidden(&self, f: &ViewFmt) -> bool {
        f.hidden
    }
    fn same_after(&self, a: &ViewFmt, b: &ViewFmt) -> bool {
        a.carry == b.carry && a.sect == b.sect
    }
    fn line_h(&self, f: &ViewFmt) -> i32 {
        (px_of(f.scale) * 1.45).round_ties_even() as i32
    }
    /// org-indent (Org's line-prefix and wrap-prefix): a heading's first line where its level starts, its later lines
    /// and the text under it where its title starts, at most 2/5 of the body's width; then a list item's hanging indent.
    fn indent(&self, para: &str, f: &ViewFmt, first: bool) -> i32 {
        let base = if !self.indent {
            0
        } else {
            let x = match f.block {
                Block::Heading(n) if first => self.head_x(n),
                Block::Heading(n) => self.text_x(n),
                _ => self.text_x(f.sect),
            };
            x.min(self.w * 2 / 5)
        };
        if first || f.hang == 0 {
            base
        } else {
            base + self.width(para, f, 0, f.hang)
        }
    }
    fn width(&self, para: &str, f: &ViewFmt, from: usize, to: usize) -> i32 {
        let px = px_of(f.scale);
        let mut w = 0;
        // (the spans are in order and do not overlap: those before `from` are passed over by a search, and the walk
        // stops at `to`, so a width costs its own spans and not the paragraph's)
        let first = f.spans.partition_point(|sp| sp.end <= from);
        for sp in f.spans[first..].iter().take_while(|sp| sp.start < to) {
            w += part_w(para, sp, sp.start.max(from), sp.end.min(to), px);
        }
        w
    }
}

/// The shaper of a document's dialect, with its caret when the caret is shown (a writable document).
fn shaper_of(d: &TextDoc) -> ViewShaper {
    ViewShaper {
        dialect: d.dialect,
        caret: (!d.readonly).then(|| d.buf.caret()),
        pretty: d.pretty && d.dialect != Dialect::Fixed,
        top: front_top(d.buf.text(), d.dialect),
        look: d.look,
        hidden: d.buf.hidden().to_vec(),
        narrow: d.buf.narrow(),
        indent: d.indent && d.dialect == Dialect::Org,
        w: d.view.body.w,
        stars: std::cell::Cell::new([-1; INDENT_LEVELS + 1]),
    }
}

/// The most lines after a Markdown text's first `---` line its closing `---` may come in, for front matter.
const FRONT_LINES_MAX: usize = 64;

/// What a text's first line is read with: Carry::Top (front matter may open) for a Markdown text whose first line is
/// `---` and that has a closing `---` line within FRONT_LINES_MAX lines after it, as md-roam's front matter needs one;
/// else Carry::None, so a note that only starts with a `---` rule reads as it always has.
fn front_top(text: &str, dialect: Dialect) -> Carry {
    if dialect != Dialect::Md {
        return Carry::None;
    }
    let mut lines = text.split('\n');
    if lines.next().is_none_or(|l| l.trim_end() != "---") {
        return Carry::None;
    }
    if lines.take(FRONT_LINES_MAX).any(|l| l.trim_end() == "---") {
        Carry::Top
    } else {
        Carry::None
    }
}

/// The layout brought up to date for `view.body`'s width and textview_generation(): what changed laid out again,
/// then the paragraph the caret is in laid out showing its links' targets whole, and one that showed them before
/// (the caret has left it) laid out again collapsing them, each on its own.
fn relayout(d: &mut TextDoc) {
    let sh = shaper_of(d);
    let gen = textview_generation();
    let w = d.view.body.w;
    // (front matter closed or opened by an edit below the first paragraph: that paragraph read again, and the
    // paragraphs after it as what it leaves open changes)
    if d.view.top != sh.top {
        d.view.top = sh.top;
        if let Some(p) = d.view.lay.paras.first() {
            let e = p.end;
            d.buf.damage_range(0, e);
        }
    }
    // (org-pretty or org-indent turned on or off, Grimacs's look changed, or a fold or the narrowing: every paragraph
    // read again)
    if d.view.pretty != sh.pretty || d.view.indent != sh.indent || d.view.look != sh.look || d.view.shown_gen != d.buf.shown_gen {
        d.view.pretty = sh.pretty;
        d.view.indent = sh.indent;
        d.view.look = sh.look;
        d.view.shown_gen = d.buf.shown_gen;
        let n = d.buf.len();
        d.buf.damage_range(0, n);
    }
    d.view.lay.sync(&mut d.buf, &sh, w, gen);
    let want = sh.caret.map(|c| (d.view.lay.para_of(c), c));
    let open = |i: usize, p: &crate::textedit::Para<ViewFmt>| match want {
        Some((w, c)) if w == i && c >= p.start => open_at(&p.fmt.elems, c - p.start),
        _ => None,
    };
    let wrong: Vec<(usize, usize)> = d.view.lay.paras.iter().enumerate().filter(|&(i, p)| p.fmt.open != open(i, p)).map(|(_, p)| (p.start, p.end)).collect();
    for (a, b) in wrong {
        d.buf.damage_range(a, b);
        d.view.lay.sync(&mut d.buf, &sh, w, gen);
    }
}

/// One visual line as drawn: what decides its pixels (compared to draw again only what changed).
#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    y: i32,
    h: i32,
    text: String,
    spans: Vec<Span>,
    block: Block,
    scale: f32,
    task: Option<(usize, u8)>,
    indent: i32,
    caret: Option<i32>,
    sel: Option<(i32, i32)>,
    /// what was drawn there is gone (an overlay covered it): drawn again whatever it holds
    stale: bool,
}

/// What was drawn and where. `body` is set by the host before painting; the rest is private (lay, first, rows,
/// bar, boxes, links, settle) and read only through the accessors below.
#[derive(Default)]
pub struct TextView {
    /// where the lines are drawn
    pub body: Rect,
    lay: TextLayout<ViewFmt>,
    /// the visual line at the top of the body
    first: usize,
    /// the rows as last drawn, and the scroll bar's thumb as last drawn
    rows: Vec<Row>,
    bar: Option<(i32, i32)>,
    /// the task boxes on screen: where (a tap's target), and their paragraph's start
    boxes: Vec<(Rect, usize)>,
    /// the links' parts on screen: where (one for each visual line a link is on), and the link's start
    links: Vec<(Rect, usize)>,
    /// the grayscale refresh due once typing pauses, and what it covers
    settle_at: u32,
    settle_rect: Rect,
    /// the text as find compares it (fold), with the buf's edit count it was made at
    folded: Option<(u64, String)>,
    /// what the layout read the first paragraph with (front_top), to lay it out again when that changes
    top: Carry,
    /// whether the layout was made with org-pretty on, and with org-indent on
    pretty: bool,
    indent: bool,
    /// the look the layout was made with (TextDoc.look)
    look: Option<f32>,
    /// the TextBuf::shown_gen the layout was made with (a fold or the narrowing changed: all of it again)
    shown_gen: u64,
}

/// One document on screen. `crlf`: the file's line endings were all \r\n; textdoc_bytes writes them back. `pretty`:
/// drawn with org-pretty (orgpretty.rs; Grimacs's buffers, while it is on), the link, emphasis or entity the caret is
/// in as it is. `look`: Grimacs's look, the body's scale with headings subtler (scale_of); None for a text note.
/// `indent`: org-indent (an Org text; Grimacs's buffers, while it is on in them): each heading under its parent's
/// title, the text under a heading where its title starts.
#[derive(Default)]
pub struct TextDoc {
    pub buf: TextBuf,
    pub hist: History,
    pub dialect: Dialect,
    pub readonly: bool,
    pub crlf: bool,
    pub pretty: bool,
    pub look: Option<f32>,
    pub indent: bool,
    pub view: TextView,
}

impl TextDoc {
    /// A generated text with no file behind it (*scratch*, *org-roam*, the agenda, help texts). Never for a file.
    pub fn new(text: &str, dialect: Dialect, readonly: bool) -> TextDoc {
        let mut buf = TextBuf::new(text);
        buf.set_journal(!readonly);
        TextDoc { buf, dialect, readonly, ..Default::default() }
    }
}

/// Why a file's doc opened read only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReadOnlyWhy {
    #[default]
    No,
    Asked,
    NotUtf8,
    Controls,
    MixedEndings,
    /// Grimacs on a computer (docs/GRIMACS.md 2.11): a file of Grimoire's data folder that is not in Notes
    Grimoire,
    /// a file in Notes that is not a note
    NotANote,
    /// a file with more than one name (hard links)
    HardLinks,
    /// another user's file
    OtherOwner,
    /// a file the account may not write (or a new one in a folder it may not write)
    WriteProtected,
}

/// Whether c may be in a text as TextBuf keeps it: every character but the controls, with the line break and the
/// tab kept (textedit.rs's own rule).
fn kept(c: char) -> bool {
    c == '\n' || c == '\t' || !c.is_control()
}

/// A FILE's bytes as a doc. None when over TEXT_MAX (the caller says "File too large to open."). Writable only
/// when `writable` and a save would write the same bytes back: valid UTF-8; no character TextBuf leaves out (a
/// control other than \n and \t, so also a \r that is not right before \n); line endings all \n or all \r\n
/// (`crlf` set). Otherwise read only with the reason (`Asked` when `writable` was false; the first failing check
/// in the order above). The text is TextBuf's, so a read-only doc shows what it can.
pub fn textdoc_open(bytes: &[u8], dialect: Dialect, writable: bool) -> Option<(TextDoc, ReadOnlyWhy)> {
    if bytes.len() > TEXT_MAX {
        return None;
    }
    let (text, utf8) = match std::str::from_utf8(bytes) {
        Ok(t) => (std::borrow::Cow::Borrowed(t), true),
        Err(_) => (String::from_utf8_lossy(bytes), false),
    };
    // (a \r right before \n is a line ending; any other is a control TextBuf leaves out)
    let b = text.as_bytes();
    let mut controls = false;
    let (mut lf, mut crlf_n) = (0usize, 0usize);
    for (i, c) in text.char_indices() {
        match c {
            '\r' if b.get(i + 1) == Some(&b'\n') => {}
            '\n' if i > 0 && b[i - 1] == b'\r' => crlf_n += 1,
            '\n' => lf += 1,
            c if !kept(c) => controls = true,
            _ => {}
        }
    }
    let why = if !writable {
        ReadOnlyWhy::Asked
    } else if !utf8 {
        ReadOnlyWhy::NotUtf8
    } else if controls {
        ReadOnlyWhy::Controls
    } else if lf > 0 && crlf_n > 0 {
        ReadOnlyWhy::MixedEndings
    } else {
        ReadOnlyWhy::No
    };
    let crlf = crlf_n > 0 && lf == 0;
    let readonly = why != ReadOnlyWhy::No;
    let buf = if crlf { TextBuf::new(&text.replace("\r\n", "\n")) } else { TextBuf::new(&text) };
    let mut d = TextDoc { buf, dialect, readonly, crlf, ..Default::default() };
    d.buf.set_journal(!readonly);
    Some((d, why))
}

/// The bytes a save writes: the text, each \n written \r\n when `crlf`. For a doc textdoc_open made writable,
/// textdoc_bytes right after opening equals the bytes it was given.
pub fn textdoc_bytes(d: &TextDoc) -> Vec<u8> {
    if d.crlf {
        d.buf.text().replace('\n', "\r\n").into_bytes()
    } else {
        d.buf.text().as_bytes().to_vec()
    }
}

/// The layout's generation: theme, font look, text size (what lays the whole text out again when it changes).
pub fn textview_generation() -> u64 {
    ((ui_theme() as u64) << 48) ^ ((font_look() as u64) << 32) ^ ui_text_size().to_bits() as u64
}

// ---- drawing ----

/// The scroll bar's track: a thin strip at the body's right edge, inside the margin.
fn bar_track(body: Rect) -> Rect {
    Rect::new(body.x + body.w + ui_px(8.0), body.y, ui_px(10.0), body.h)
}

/// The visual line g's rect on screen, its top `y0` below the body's top (the first line shown's y).
fn row_rect(body: Rect, l: &LineRef, y0: i32) -> Rect {
    Rect::new(body.x, body.y + l.y - y0, body.w, l.h)
}

/// textnote's paint, moved: lays out, keeps the caret on screen (`follow`), draws the rows that changed into `c`.
/// `full`: every row and the bar drawn, empty Vec returned (the caller refreshes what it drew). Otherwise the
/// runs of changed rows (and the bar's strip), in order, each for the caller to refresh Fast and flush on its
/// own; the Ui settle is armed.
pub fn textview_paint(c: &mut Canvas, d: &mut TextDoc, full: bool, follow: bool) -> Vec<Rect> {
    relayout(d);
    let sh = shaper_of(d);
    let TextDoc { buf, readonly, view: s, .. } = d;
    let body = s.body;
    let text = buf.text();
    let lines = s.lay.lines.max(1);
    s.first = s.first.min(lines - 1);
    // the caret on screen: the first line moved just enough
    if follow {
        let g = s.lay.line_of(buf.caret(), buf.at_end);
        if g < s.first {
            s.first = g;
        } else {
            let lg = s.lay.line(&sh, text, g);
            let top = s.lay.line(&sh, text, s.first).y;
            if lg.y + lg.h - top > body.h {
                let need = lg.y + lg.h - body.h;
                let mut f = s.lay.line_at_y(need);
                if s.lay.line(&sh, text, f).y < need {
                    f += 1;
                }
                s.first = f.min(g);
            }
        }
    }
    // the rows: from the first, every line that fits whole
    let y0 = s.lay.line(&sh, text, s.first).y;
    let (sel0, sel1) = buf.selection();
    let caret_g = (!*readonly && sel0 == sel1).then(|| s.lay.line_of(buf.caret(), buf.at_end));
    let mut want: Vec<(Row, LineRef)> = Vec::new();
    let mut boxes = Vec::new();
    let mut links = Vec::new();
    for g in s.first..lines {
        let l = s.lay.line(&sh, text, g);
        if l.y + l.h - y0 > body.h && !want.is_empty() {
            break;
        }
        let p = &s.lay.paras[l.para];
        let pt = &text[p.start..p.end];
        let (ls, le) = (l.start - p.start, l.end - p.start);
        let col = |off: usize| l.indent + sh.width(pt, &p.fmt, ls, off.clamp(l.start, l.end) - p.start);
        let caret = (caret_g == Some(g)).then(|| col(buf.caret()));
        let sel = (sel0 < sel1 && sel0 <= l.end && sel1 > l.start).then(|| {
            let x0 = col(sel0.max(l.start));
            let mut x1 = col(sel1.min(l.end));
            // (a selection that goes on past this line: the line's end shown selected too)
            if sel1 > l.end {
                x1 += ui_px(12.0);
            }
            (x0, x1)
        });
        let spans = p.fmt.spans.iter().filter(|sp| sp.end > ls && sp.start < le).map(|sp| Span { start: sp.start.max(ls) - ls, end: sp.end.min(le) - ls, ..*sp }).collect();
        if let Some((at, _)) = p.fmt.task.filter(|&(at, _)| at >= ls && at + 3 <= le) {
            let x = body.x + col(p.start + at);
            let w = sh.width(pt, &p.fmt, at, at + 3);
            boxes.push((rect_inflate(Rect::new(x, body.y + l.y - y0, w, l.h), ui_px(20.0)), p.start));
        }
        // each link's part on this line, where a tap follows it
        for &(a, b) in p.fmt.links.iter().filter(|&&(a, b)| b > ls && a < le) {
            let (x0, x1) = (col(p.start + a.max(ls)), col(p.start + b.min(le)));
            if x1 > x0 {
                links.push((Rect::new(body.x + x0, body.y + l.y - y0, x1 - x0, l.h), p.start + a));
            }
        }
        let mut row = Row { y: l.y - y0, h: l.h, text: text[l.start..l.end].to_string(), spans, block: p.fmt.block, scale: p.fmt.scale, task: p.fmt.task, indent: l.indent, caret, sel, stale: false };
        // (a folded heading's last line: the dots after its text, gray)
        if p.fmt.dots && l.last {
            let n = row.text.len();
            row.text.push_str(FOLD_DOTS);
            row.spans.push(Span { start: n, end: n + FOLD_DOTS.len(), marker: true, ..Default::default() });
        }
        want.push((row, l));
    }
    s.boxes = boxes;
    s.links = links;
    // the scroll bar: its thumb as the share of the text shown, where it is (none while the text fits)
    let shown = want.last().map_or(0, |(r, _)| r.y + r.h);
    let total = s.lay.height.max(1);
    let bar = (total > body.h).then(|| {
        let track = bar_track(body);
        let h = ((track.h as i64 * shown as i64) / total as i64).max(ui_px(40.0) as i64) as i32;
        let y = track.y + ((track.h - h) as i64 * y0 as i64 / (total - shown).max(1) as i64) as i32;
        (y, h.min(track.h))
    });
    // what to draw again: every row in full, else the rows that differ from what was drawn (and those gone)
    let old = std::mem::take(&mut s.rows);
    let mut dirty: Vec<(i32, i32)> = Vec::new();
    if full {
        canvas_fill(c, rect_union(body, bar_track(body)), 255);
    }
    for (k, (row, l)) in want.iter().enumerate() {
        if !full && old.get(k) == Some(row) {
            continue;
        }
        let r = row_rect(body, l, y0);
        draw_row(c, r, row, &row.text);
        dirty.push((r.y, r.y + r.h));
    }
    // (rows drawn before below the last now: cleared)
    let end_y = want.last().map_or(body.y, |(r, _)| body.y + r.y + r.h);
    if !full {
        if let Some(last) = old.iter().filter(|r| body.y + r.y + r.h > end_y).map(|r| body.y + r.y + r.h).max() {
            canvas_fill(c, Rect::new(body.x, end_y, body.w, last - end_y), 255);
            dirty.push((end_y, last));
        }
    }
    let bar_changed = full || bar != s.bar;
    if bar_changed {
        let track = bar_track(body);
        canvas_fill(c, track, 255);
        if let Some((y, h)) = bar {
            canvas_fill(c, Rect::new(track.x + ui_px(3.0), y, track.w - ui_px(6.0), h), 0);
        }
    }
    s.rows = want.into_iter().map(|(r, _)| r).collect();
    s.bar = bar;
    if full {
        return Vec::new();
    }
    // runs of changed rows, each one fast refresh of its own, the bar's strip with the run beside it
    dirty.sort_unstable();
    let mut runs: Vec<(i32, i32)> = Vec::new();
    for (y, e) in dirty {
        match runs.last_mut() {
            Some(last) if y <= last.1 => last.1 = last.1.max(e),
            _ => runs.push((y, e)),
        }
    }
    let mut rects: Vec<Rect> = runs.iter().map(|&(y, e)| Rect::new(body.x, y, body.w, e - y)).collect();
    if bar_changed {
        let track = bar_track(body);
        if bar.is_some() || s.bar.is_some() || full {
            rects.push(track);
        }
    }
    for r in &rects {
        s.settle_rect = rect_union(s.settle_rect, *r);
    }
    textview_settle_arm(d);
    rects
}

/// The grayscale refresh due SETTLE_MS from now, when there is anything for it to clean. textview_paint arms it;
/// a host that refreshes the runs it returned one by one arms it again once they are flushed, so the pause counts
/// from the last of them.
pub(crate) fn textview_settle_arm(d: &mut TextDoc) {
    let s = &mut d.view;
    if !rect_is_empty(s.settle_rect) {
        s.settle_at = now_ms().wrapping_add(SETTLE_MS).max(1);
    }
}

/// One visual line drawn into its rect: cleared, its parts in their faces (markers and a link's target lighter, a
/// task's box as a box, code in the fixed face, a TODO keyword white on black, a DONE one black on light gray), what a link shows
/// and an underline's text underlined, a strike's text struck through, a collapsed target's character as an
/// ellipsis and a hidden part not at all, a rule's line, the selection inverted, the caret.
fn draw_row(c: &mut Canvas, r: Rect, row: &Row, text: &str) {
    canvas_fill(c, r, 255);
    canvas_set_clip(c, r);
    let px = px_of(row.scale);
    let (asc, desc) = (font_ascent(FontFace::Regular, px), font_descent(FontFace::Regular, px));
    let base = r.y + (r.h - asc - desc) / 2 + asc;
    let t = ui_px(3.0).max(2);
    let mut x = r.x + row.indent;
    for sp in &row.spans {
        let (a, b) = (sp.start, sp.end);
        let w = part_w(text, sp, a, b, px);
        if sp.hidden || w == 0 {
            continue;
        }
        let part = &text[a..b];
        let face = face_of(sp.bold, sp.code);
        let gray = if sp.marker { MARKER_GRAY } else { 0 };
        if sp.glyph != 0 {
            // org-pretty's flower, bullet or entity: black, as the text is
            glyph_draw(c, sp.glyph, face, px, x, base, asc, w, if sp.done { MARKER_GRAY } else { 0 });
        } else if sp.boxed && b - a == 3 {
            // a task's box, the side of the text's capitals, centred in the room its three characters take
            let side = asc.min(w).max(ui_px(16.0));
            let bx = Rect::new(x + (w - side) / 2, base - side, side, side);
            let t = ui_px(4.0).max(2);
            canvas_rect_outline(c, bx, t, 0);
            let (x0, y0, s) = (bx.x as f32, bx.y as f32, side as f32);
            match row.task.map(|(_, state)| state) {
                Some(1) => {
                    let (ax, ay) = (fmla(s, 0.2, x0), fmla(s, 0.5, y0));
                    let (bx, by) = (fmla(s, 0.42, x0), fmla(s, 0.75, y0));
                    let (cx, cy) = (fmla(s, 0.82, x0), fmla(s, 0.22, y0));
                    canvas_line_aa(c, ax, ay, bx, by, t as f32, 0);
                    canvas_line_aa(c, bx, by, cx, cy, t as f32, 0);
                }
                // (partly done: a dash across it)
                Some(2) => canvas_fill(c, Rect::new(bx.x + side / 4, bx.y + side / 2 - t / 2, side - side / 2, t), 0),
                _ => {}
            }
        } else if sp.todo || sp.done {
            // a TODO keyword: a badge, black reaching a little into the space around it, its letters white; a DONE one
            // the same badge in light gray, its letters black (org-modern's todo and done labels)
            let pad = ui_px(4.0);
            let (bg, fg) = if sp.todo { (0, 255) } else { (DONE_GRAY, 0) };
            canvas_fill(c, Rect::new(x - pad, r.y + r.h / 8, w + 2 * pad, r.h - r.h / 4), bg);
            font_draw(c, face, px, x, base, part, fg);
        } else if sp.stub {
            font_draw(c, face, px, x, base, ELLIPSIS, MARKER_GRAY);
        } else {
            font_draw(c, face, px, x, base, part, gray);
            if sp.italic {
                lean(c, r, x, x + w);
            }
        }
        if sp.link || sp.underline {
            canvas_fill(c, Rect::new(x, base + desc / 2, w, t), gray);
        }
        if sp.strike {
            canvas_fill(c, Rect::new(x, base - asc * 3 / 8 - t / 2, w, t), gray);
        }
        x += w;
    }
    if row.block == Block::Rule {
        // a rule: its marks kept (what the caret edits), and a line from after them to the line's end, at its middle
        let x0 = x + ui_px(16.0);
        if x0 < r.x + r.w {
            canvas_fill(c, Rect::new(x0, r.y + r.h / 2 - t / 2, r.x + r.w - x0, t), 0);
        }
    }
    if let Some((x0, x1)) = row.sel {
        canvas_invert(c, rect_intersect(Rect::new(r.x + x0, r.y, x1 - x0, r.h), r));
    }
    if let Some(cx) = row.caret {
        let bar = Rect::new((r.x + cx - ui_px(2.0)).min(r.x + r.w - ui_px(4.0)), r.y + r.h / 8, ui_px(4.0).max(2), r.h - r.h / 4);
        canvas_fill(c, bar, 0);
    }
    canvas_reset_clip(c);
}

/// The settle due at `now`: its rect, taken. None when none is due.
pub fn textview_settle_due(d: &mut TextDoc, now: u32) -> Option<Rect> {
    let s = &mut d.view;
    if s.settle_at == 0 || (now.wrapping_sub(s.settle_at) as i32) < 0 {
        return None;
    }
    s.settle_at = 0;
    Some(std::mem::replace(&mut s.settle_rect, RECT_EMPTY))
}

/// The next paint draws every row (an overlay covered them, or the doc was just swapped in).
pub fn textview_forget(d: &mut TextDoc) {
    d.view.rows.clear();
    d.view.bar = None;
}

/// The next paint draws again the rows that reach into `r`, and the scroll bar when its strip does (an overlay
/// covered them and is gone; the host cleared what it covered): the rest of the body as it is.
pub fn textview_forget_in(d: &mut TextDoc, r: Rect) {
    let body = d.view.body;
    for row in d.view.rows.iter_mut() {
        if !rect_is_empty(rect_intersect(Rect::new(body.x, body.y + row.y, body.w, row.h), r)) {
            row.stale = true;
        }
    }
    if !rect_is_empty(rect_intersect(bar_track(body), r)) {
        d.view.bar = None;
    }
}

/// textview_paint of the rows that changed (not `full`), the grayscale settle left as it was: for a host that
/// refreshes what it returns in grays itself (Grimacs's overlays, #606).
pub fn textview_paint_settled(c: &mut Canvas, d: &mut TextDoc, follow: bool) -> Vec<Rect> {
    let (at, r) = (d.view.settle_at, d.view.settle_rect);
    let rects = textview_paint(c, d, false, follow);
    (d.view.settle_at, d.view.settle_rect) = (at, r);
    rects
}

// ---- read-only accessors (what textnote's probe and control points read, and Grimacs's probes, taps and mode
// line) ----

/// One visual line of the layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ViewLine {
    /// its bytes in the text
    pub start: usize,
    pub end: usize,
    /// its paragraph's bytes
    pub para: (usize, usize),
    /// textnote's line.N.style names: plain, h1..h8 (a heading's level), item, task (a box empty), done (a box
    /// checked), partial (a box partly checked, `[-]`), rule, fence (a code fence's line; an Org block's begin and end
    /// lines), code (what a fence or a verbatim block holds; an Org fixed-width line), and for Org, and Markdown's
    /// front matter: title (`#+title:`), keyword (another `#+key:` line; a front matter line), drawer (a drawer's
    /// lines), comment (`# `), table (a table's row)
    pub style: &'static str,
    /// while shown: x at the body's left plus its indent, its row's y and h, w to the body's right edge
    pub row: Option<Rect>,
}

/// A paragraph's style name (textnote's line.N.style; ViewLine.style says which there are).
fn style_of(f: &ViewFmt) -> &'static str {
    match f.block {
        Block::Rule => "rule",
        Block::Fence => "fence",
        Block::Code => "code",
        Block::Title => "title",
        Block::Keyword => "keyword",
        Block::Drawer => "drawer",
        Block::Comment => "comment",
        Block::Table => "table",
        Block::Partial => "partial",
        Block::Heading(n) => ["h1", "h2", "h3", "h4", "h5", "h6", "h7", "h8"][(n.clamp(1, 8) - 1) as usize],
        Block::Task(true) => "done",
        Block::Task(false) => "task",
        Block::Item => "item",
        _ => "plain",
    }
}

/// The layout brought up to date for `view.body`'s width and textview_generation(), without drawing (probes call
/// it first; paint does it itself).
pub fn textview_sync(d: &mut TextDoc) {
    relayout(d);
}

/// Visual line `n`'s indent from the body's left (org-indent's, a list item's hanging one), as laid out. None past
/// the last. The runner's `line.N.x`.
pub fn textview_line_x(d: &TextDoc, n: usize) -> Option<i32> {
    if n >= d.view.lay.lines {
        return None;
    }
    Some(d.view.lay.line(&shaper_of(d), d.buf.text(), n).indent)
}

/// How many visual lines the layout has.
pub fn textview_lines(d: &TextDoc) -> usize {
    d.view.lay.lines
}

/// Visual line `n`'s paragraph and its place in it. None past the last.
fn line_para(d: &TextDoc, n: usize) -> Option<(&crate::textedit::Para<ViewFmt>, usize)> {
    let lay = &d.view.lay;
    if n >= lay.lines || lay.paras.is_empty() {
        return None;
    }
    let pi = lay.paras.partition_point(|p| p.first_line + p.lines() <= n).min(lay.paras.len() - 1);
    let p = &lay.paras[pi];
    Some((p, n - p.first_line))
}

/// Visual line `n`. None past the last.
pub fn textview_line(d: &TextDoc, n: usize) -> Option<ViewLine> {
    let (p, i) = line_para(d, n)?;
    let (s, e) = p.span(i);
    let v = &d.view;
    let row = n.checked_sub(v.first).and_then(|k| v.rows.get(k)).map(|r| {
        let x = v.body.x + r.indent;
        Rect::new(x, v.body.y + r.y, v.body.x + v.body.w - x, r.h)
    });
    Some(ViewLine { start: p.start + s, end: p.start + e, para: (p.start, p.end), style: style_of(&p.fmt), row })
}

/// Line `n`'s paragraph's bold parts (`code` false) or code parts (`code` true), as byte ranges of the text, in
/// order: textnote's line.N.bold and line.N.code.
pub fn textview_line_parts(d: &TextDoc, n: usize, code: bool) -> Vec<(usize, usize)> {
    let Some((p, _)) = line_para(d, n) else { return Vec::new() };
    let f = &p.fmt;
    f.spans
        .iter()
        .filter(|sp| if code { sp.code && !sp.marker } else { sp.bold && !sp.marker && !sp.code && f.level == 0 && f.block != Block::Title })
        .map(|sp| (p.start + sp.start, p.start + sp.end))
        .collect()
}

/// Visual line `n` as it is drawn: hidden parts left out, a glyph of org-pretty's as a character standing for it (a
/// flower `✿ ❀ ✾ ❁` by level, a bullet `– ◦ •`, an entity its character). The runner's `line.N.seen`.
pub fn textview_line_seen(d: &TextDoc, n: usize) -> String {
    let Some((p, i)) = line_para(d, n) else { return String::new() };
    let text = d.buf.text();
    let (s, e) = p.span(i);
    let (ls, le) = (p.start + s, p.start + e);
    let mut out = String::new();
    for sp in &p.fmt.spans {
        let (a, b) = ((p.start + sp.start).max(ls), (p.start + sp.end).min(le));
        if a >= b || sp.hidden {
            continue;
        }
        match sp.glyph {
            0 if sp.stub => out.push_str(ELLIPSIS),
            0 => out.extend(text[a..b].chars().filter(|&c| !zero_width(c))),
            g if a == p.start + sp.start => out.push_str(match g {
                1 => "\u{273F}",
                2 => "\u{2740}",
                3 => "\u{273E}",
                4 => "\u{2741}",
                crate::orgpretty::G_DASH => "\u{2013}",
                crate::orgpretty::G_RING => "\u{25E6}",
                crate::orgpretty::G_DOT => "\u{2022}",
                g => crate::orgpretty::entity_text(g),
            }),
            _ => {}
        }
    }
    if p.fmt.dots && i + 1 == p.lines() {
        out.push_str(FOLD_DOTS);
    }
    out
}

/// Where offset `off` is drawn (#610: corfu's popup under the field it completes): x at it on its visual line,
/// that line's row's y and h (w 0). None while its line is not on screen.
pub fn textview_place_at(d: &TextDoc, off: usize) -> Option<Rect> {
    let s = &d.view;
    if s.lay.paras.is_empty() || off > d.buf.text().len() {
        return None;
    }
    let sh = shaper_of(d);
    let g = s.lay.line_of(off, false);
    let row = s.rows.get(g.checked_sub(s.first)?)?;
    let x = s.lay.x_of(&sh, d.buf.text(), off, false);
    Some(Rect::new(s.body.x + x, s.body.y + row.y, 0, row.h))
}

/// The caret's visual line.
pub fn textview_caret_line(d: &TextDoc) -> usize {
    d.view.lay.line_of(d.buf.caret(), d.buf.at_end)
}

/// (the first visual line shown, how many rows are shown): the mode line's Top/Bot/All/NN%.
pub fn textview_shown(d: &TextDoc) -> (usize, usize) {
    (d.view.first, d.view.rows.len())
}

/// The task boxes on screen: rect and paragraph start, top to bottom (textnote's `box.N`).
pub fn textview_boxes(d: &TextDoc) -> Vec<(Rect, usize)> {
    d.view.boxes.clone()
}

/// The links' parts on screen: rect and the link's start, top to bottom, a wrapped link once for each visual line
/// it is on (`tap text link.N`, `tap grimacs link.N`).
pub fn textview_links(d: &TextDoc) -> Vec<(Rect, usize)> {
    d.view.links.clone()
}

/// Line `n`'s text as drawn: a collapsed link target's hidden part left out and its shown character an ellipsis,
/// a zero-width character left out (textnote's line.N.shown). None past the last.
pub(crate) fn textview_line_shown(d: &TextDoc, n: usize) -> Option<String> {
    let (p, i) = line_para(d, n)?;
    let (ls, le) = p.span(i);
    let pt = &d.buf.text()[p.start..p.end];
    let mut out = String::new();
    for sp in p.fmt.spans.iter().filter(|sp| sp.end > ls && sp.start < le) {
        if sp.hidden {
            continue;
        }
        if sp.stub {
            out.push_str(ELLIPSIS);
        } else {
            out.push_str(&pt[sp.start.max(ls)..sp.end.min(le)]);
        }
    }
    Some(out)
}

/// Line `n`'s paragraph's parts with a look, as byte ranges of the text, in order: `link` what links show, `todo`
/// TODO keywords (DONE ones too, with `done`), `underline`, `strike` (textnote's line.N.links and the like).
pub(crate) fn textview_line_looks(d: &TextDoc, n: usize, look: &str) -> Vec<(usize, usize)> {
    let Some((p, _)) = line_para(d, n) else { return Vec::new() };
    let on = |sp: &Span| match look {
        "link" => sp.link,
        "todo" => sp.todo || sp.done,
        "underline" => sp.underline,
        "strike" => sp.strike,
        _ => false,
    };
    let mut out: Vec<(usize, usize)> = Vec::new();
    for sp in p.fmt.spans.iter().filter(|sp| on(sp)) {
        let (a, b) = (p.start + sp.start, p.start + sp.end);
        // (one range for a look cut in parts: a link's description over a zero-width character)
        match out.last_mut() {
            Some(last) if last.1 == a => last.1 = b,
            _ => out.push((a, b)),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewHit {
    None,
    Text(usize, bool),
    Box(usize),
    Link(usize),
}

/// The caret's place under (x, y) on the body: the visual line there (the last shown below them), the nearest
/// boundary on it, and whether it is shown at that line's end.
fn place_of(d: &TextDoc, x: i32, y: i32) -> (usize, bool) {
    let sh = shaper_of(d);
    let s = &d.view;
    if s.lay.paras.is_empty() {
        return (0, false);
    }
    let text = d.buf.text();
    let top = s.lay.line(&sh, text, s.first).y;
    let last_shown = s.first + s.rows.len().saturating_sub(1);
    let g = s.lay.line_at_y(top + (y - s.body.y).max(0)).clamp(s.first, last_shown.max(s.first));
    s.lay.offset_at(&sh, text, g, x - s.body.x)
}

/// What a contact at (x, y) lands on: a link's start offset, a task box's paragraph start, or a text place.
/// (Never a link until the links are styled.)
pub fn textview_hit(d: &TextDoc, x: i32, y: i32) -> ViewHit {
    let v = &d.view;
    if let Some(&(_, at)) = v.links.iter().find(|(r, _)| rect_contains(*r, x, y)) {
        return ViewHit::Link(at);
    }
    if let Some(&(_, ps)) = v.boxes.iter().find(|(r, _)| rect_contains(*r, x, y)) {
        return ViewHit::Box(ps);
    }
    if !rect_contains(rect_inflate(v.body, ui_px(20.0)), x, y) {
        return ViewHit::None;
    }
    let (off, at_end) = place_of(d, x, y);
    ViewHit::Text(off, at_end)
}

/// The caret put at the place under (x, y) on the body (textview_hit's text place, boxes and links not looked at),
/// the selection's other end kept with `extend`. True when the caret or the selection moved; a caret put somewhere
/// ends the undo step typing was making.
pub(crate) fn textview_place(d: &mut TextDoc, x: f32, y: f32, extend: bool) -> bool {
    let (off, at_end) = place_of(d, x as i32, y as i32);
    let before = d.buf.sel();
    d.buf.set_caret_at(off, at_end, extend);
    let moved = before != d.buf.sel();
    if moved {
        d.hist.seal();
    }
    moved
}

/// The visual line holding byte `off` (the caret's own when it is the caret's place).
pub fn textview_line_of(d: &TextDoc, off: usize) -> usize {
    d.view.lay.line_of(off.min(d.buf.len()), d.buf.at_end && off == d.buf.caret())
}

/// Grimacs's evil scrolls: the caret's visual line put at the top of the body (`at` 0, zt), its middle (1, zz) or
/// its bottom (2, zb), as far as the text allows. The paint after it keeps the caret on the screen.
pub fn textview_recenter(d: &mut TextDoc, at: u8) {
    relayout(d);
    let sh = shaper_of(d);
    let TextDoc { buf, view: s, .. } = d;
    let text = buf.text();
    let g = s.lay.line_of(buf.caret(), buf.at_end);
    let lg = s.lay.line(&sh, text, g);
    let need = match at {
        0 => lg.y,
        1 => lg.y + lg.h / 2 - s.body.h / 2,
        _ => lg.y + lg.h - s.body.h,
    };
    if need <= 0 {
        s.first = 0;
        return;
    }
    let mut f = s.lay.line_at_y(need);
    if at != 0 && s.lay.line(&sh, text, f).y < need {
        f += 1;
    }
    s.first = f.min(g);
}

/// Grimacs's evil C-e and C-y: the screen moved `n` visual lines down the text (n < 0: up), the caret moved onto
/// the screen's first (last) line when it would leave it. False when nothing moved.
pub fn textview_scroll_lines(d: &mut TextDoc, n: i32) -> bool {
    relayout(d);
    let sh = shaper_of(d);
    let TextDoc { buf, view: s, .. } = d;
    let lines = s.lay.lines.max(1);
    let to = (s.first as i64 + n as i64).clamp(0, lines as i64 - 1) as usize;
    if to == s.first {
        return false;
    }
    s.first = to;
    let text = buf.text();
    let g = s.lay.line_of(buf.caret(), buf.at_end);
    let top = s.lay.line(&sh, text, to).y;
    let mut last = to;
    while last + 1 < lines {
        let l = s.lay.line(&sh, text, last + 1);
        if l.y + l.h - top > s.body.h {
            break;
        }
        last += 1;
    }
    let want = if g < to { Some(to) } else if g > last { Some(last) } else { None };
    if let Some(w) = want {
        let x = buf.goal_x.unwrap_or_else(|| s.lay.x_of(&sh, buf.text(), buf.caret(), buf.at_end));
        let (off, at_end) = s.lay.offset_at(&sh, buf.text(), w, x);
        buf.set_caret_at(off, at_end, false);
        buf.goal_x = Some(x);
    }
    true
}

/// A screen on (`down`) or back, the caret along when `caret` (textnote's page). False when nothing moved.
/// The line after the last shown comes to the top, or the screen above it, one line of the last kept; with `caret`
/// the caret goes to the same x on the new top line (Page Up and Page Down); a swipe leaves it.
pub fn textview_page(d: &mut TextDoc, down: bool, caret: bool) -> bool {
    let sh = shaper_of(d);
    let TextDoc { buf, view: s, .. } = d;
    let text = buf.text();
    let lines = s.lay.lines.max(1);
    let shown = s.rows.len().max(1);
    let to = if down {
        (s.first + shown.saturating_sub(1).max(1)).min(lines - 1)
    } else {
        let top = s.lay.line(&sh, text, s.first).y;
        let last = s.lay.line(&sh, text, (s.first + shown.saturating_sub(1)).min(lines - 1));
        let need = top - (s.body.h - (last.y + last.h - top).min(s.body.h)) - (s.body.h - last.h).max(0);
        let mut f = s.lay.line_at_y(need.max(0));
        if s.lay.line(&sh, text, f).y < need {
            f += 1;
        }
        f.min(s.first.saturating_sub(1))
    };
    if to == s.first {
        return false;
    }
    s.first = to;
    if caret {
        let x = buf.goal_x.unwrap_or_else(|| s.lay.x_of(&sh, buf.text(), buf.caret(), buf.at_end));
        let (off, at_end) = s.lay.offset_at(&sh, buf.text(), to, x);
        buf.set_caret_at(off, at_end, false);
        buf.goal_x = Some(x);
    }
    true
}

// ---- keys ----

/// What a key does on a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKey {
    /// what keyboard_key_input says: a character, Backspace, Left, Right, Home, End (Shift: selecting), Ctrl with A,
    /// C, X and V, Esc (Cancel) and Enter (Done, a line break here)
    Kb(KbInput),
    Up(bool),
    Down(bool),
    WordLeft(bool),
    WordRight(bool),
    DocStart(bool),
    DocEnd(bool),
    PageUp,
    PageDown,
    Tab,
    Delete,
    DeleteWordBack,
    DeleteWordForward,
    Save,
    Undo,
    Redo,
    /// Shift+Tab: the lines touched one level out
    Outdent,
    /// Ctrl+B and Ctrl+I: the selection's `**` or `*` on or off
    Bold,
    Italic,
    /// Ctrl+F: the find line
    Find,
}

impl EditKey {
    /// A held key acts again (hidkeys drops the kernel's repeat): what types, deletes, indents or moves the caret, and
    /// undo and redo (as a desktop's do).
    pub fn repeats(self) -> bool {
        match self {
            EditKey::Kb(k) => matches!(k, KbInput::Char(_) | KbInput::Backspace | KbInput::Left(_) | KbInput::Right(_) | KbInput::Done),
            EditKey::Save | EditKey::DocStart(_) | EditKey::DocEnd(_) | EditKey::Bold | EditKey::Italic | EditKey::Find => false,
            _ => true,
        }
    }
}

/// What a paired keyboard's key (Linux evdev code, KEYMOD_* bits) does on a document: keyboard_key_input's keys, and
/// the document's own: Up and Down (103, 108), Page Up and Page Down (104, 109), Tab and Shift+Tab (15), Delete (111);
/// Ctrl or Alt with Left and Right (105, 106) a word, and with Backspace and Delete (14, 111) a word (Meta too, as
/// Cmd); Meta alone with Left and Right the visual line's start and end (Home's and End's), and with Up and Down the
/// document's start and end; Ctrl (or Cmd) with Home and End (102, 107) the document's start and end, with S (31) a
/// save, with Z (44) undo, with Shift and Z, or with Y (21), redo, with B (48) and I (23) bold and italic, with F (33)
/// the find line. Ctrl and Alt together (AltGr on many layouts) is none of these. None for any other key, which goes
/// on to the shortcuts.
pub fn edit_key_of(code: i32, mods: u32) -> Option<EditKey> {
    let has = |m: i32| mods & m as u32 != 0;
    let (shift, ctrl, alt, meta) = (has(KEYMOD_SHIFT), has(KEYMOD_CTRL), has(KEYMOD_ALT), has(KEYMOD_META));
    let plain = !ctrl && !alt && !meta;
    // Ctrl or Cmd: the edit keys, as every keyboard of Grimoire's has them
    let cmd = (ctrl || meta) && !alt;
    // by word: Ctrl, or Alt as a Mac's Option (not both: AltGr), and Ctrl with Cmd as before
    let word = (ctrl != alt && !meta) || (ctrl && meta && !alt);
    // by line: Meta alone, as a Mac's Cmd
    let line = meta && !ctrl && !alt;
    Some(match code {
        103 if plain => EditKey::Up(shift),
        108 if plain => EditKey::Down(shift),
        103 if line => EditKey::DocStart(shift),
        108 if line => EditKey::DocEnd(shift),
        104 if plain => EditKey::PageUp,
        109 if plain => EditKey::PageDown,
        15 if plain && !shift => EditKey::Tab,
        15 if plain => EditKey::Outdent,
        111 if word || line => EditKey::DeleteWordForward,
        111 if plain => EditKey::Delete,
        14 if word || line => EditKey::DeleteWordBack,
        105 if line => EditKey::Kb(KbInput::Home(shift)),
        106 if line => EditKey::Kb(KbInput::End(shift)),
        105 if word => EditKey::WordLeft(shift),
        106 if word => EditKey::WordRight(shift),
        102 if cmd => EditKey::DocStart(shift),
        107 if cmd => EditKey::DocEnd(shift),
        31 if cmd => EditKey::Save,
        44 if cmd && !shift => EditKey::Undo,
        44 if cmd => EditKey::Redo,
        21 if cmd && !shift => EditKey::Redo,
        48 if cmd && !shift => EditKey::Bold,
        23 if cmd && !shift => EditKey::Italic,
        33 if cmd && !shift => EditKey::Find,
        _ => return keyboard_key_input(code, mods).map(EditKey::Kb),
    })
}

/// What an edit made by `key` from the caret and selection `before` is to undo: typing, a run of Backspace or of
/// Delete (each with nothing selected), or a step of its own.
fn edit_kind(key: EditKey, before: Sel) -> EditKind {
    let none = before.caret == before.anchor;
    match key {
        EditKey::Kb(KbInput::Char(_)) => EditKind::Type,
        EditKey::Kb(KbInput::Backspace) if none => EditKind::Back,
        EditKey::Delete if none => EditKind::Forward,
        _ => EditKind::Other,
    }
}

// ---- editing ----

/// The caret's paragraph: where it starts and ends in the text.
fn para_around(text: &str, at: usize) -> (usize, usize) {
    let s = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let e = text[at..].find('\n').map_or(text.len(), |i| at + i);
    (s, e)
}

/// What the paragraph above the one that holds `at` leaves open (a code fence, the front matter, an Org block or
/// drawer), the layout as the text is now: `top` (front_top) for the text's first paragraph.
fn carry_above(lay: &TextLayout<ViewFmt>, at: usize, top: Carry) -> Carry {
    match lay.para_of(at).checked_sub(1).and_then(|i| lay.paras.get(i)) {
        Some(p) => p.fmt.carry,
        None => top,
    }
}

/// Enter: a line break at the caret (in place of a selection), a list's marker carried on to the new line, or on
/// an empty item its marker taken away (ending the list); inside a code fence or an Org block (`open`, what the
/// paragraph above the caret's leaves open) and on an Org heading a plain line break.
fn newline(buf: &mut TextBuf, open: Carry, dialect: Dialect) -> bool {
    if buf.has_selection() {
        return buf.replace_selection("\n");
    }
    let at = buf.caret();
    let (ps, pe) = para_around(buf.text(), at);
    let line = &buf.text()[ps..pe];
    let enter = if dialect == Dialect::Org { org_enter(line, at - ps, open) } else { md_enter(line, at - ps, open) };
    match enter {
        Enter::Plain => buf.replace_selection("\n"),
        Enter::Continue(m) => buf.replace_selection(&format!("\n{m}")),
        Enter::End => {
            buf.set_caret(ps, false);
            buf.set_caret(pe, true);
            buf.replace_selection("")
        }
    }
}

/// Edits of notemd's (Tab, Shift+Tab, Ctrl+B, Ctrl+I: from the text's end to its start) made to buf, each a
/// replacement of its own (one undo step together, History::record), and the selection they leave set. False, and
/// nothing changed, when there are none or they would take the text past TEXT_MAX.
fn apply_edits(buf: &mut TextBuf, e: Option<Edits>) -> bool {
    let Some(e) = e else { return false };
    let grow: i64 = e.edits.iter().map(|d| d.ins.len() as i64 - d.del as i64).sum();
    if buf.text().len() as i64 + grow > TEXT_MAX as i64 {
        return false;
    }
    for d in &e.edits {
        buf.set_caret(d.at, false);
        buf.set_caret(d.at + d.del, true);
        buf.replace_selection(d.ins);
    }
    buf.set_sel(Sel { caret: e.caret, anchor: e.anchor, at_end: false });
    true
}

/// What a key did; Save and Find are asks the host answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Nothing,
    Edited,
    Undone,
    Moved,
    Esc,
    Save,
    Find,
}

/// textnote's apply and act, moved: the key at `t` (ms), an edit recorded as one undo step (History::record), and a
/// move of the caret ends the step typing was making.
pub fn textdoc_apply(d: &mut TextDoc, key: EditKey, t: u32) -> Did {
    let before = d.buf.sel();
    let did = act(d, key);
    match did {
        Did::Edited => d.hist.record(&mut d.buf, before, edit_kind(key, before), t),
        Did::Moved => d.hist.seal(),
        _ => {}
    }
    did
}

/// What a key does to the document.
fn act(d: &mut TextDoc, key: EditKey) -> Did {
    let edited = |changed: bool| if changed { Did::Edited } else { Did::Nothing };
    let undone = |changed: bool| if changed { Did::Undone } else { Did::Nothing };
    let moved = |changed: bool| if changed { Did::Moved } else { Did::Nothing };
    // (the layout as the text is now, for the moves by visual line)
    textview_sync(d);
    match key {
        EditKey::PageUp | EditKey::PageDown => return moved(textview_page(d, key == EditKey::PageDown, true)),
        EditKey::Save => return Did::Save,
        EditKey::Find => return Did::Find,
        _ => {}
    }
    let sh = shaper_of(d);
    let TextDoc { buf, hist, view: s, readonly, dialect, .. } = d;
    let (ro, org) = (*readonly, *dialect == Dialect::Org);
    // (a level of indent: Org's lists take two spaces, Markdown's four)
    let unit = if org { ORG_INDENT } else { INDENT };
    match key {
        EditKey::Kb(KbInput::Cancel) => Did::Esc,
        EditKey::Kb(KbInput::Char(c)) if !ro => edited(char::from_u32(c).is_some_and(|ch| buf.replace_selection(ch.encode_utf8(&mut [0u8; 4])))),
        EditKey::Kb(KbInput::Backspace) if !ro => edited(buf.backspace()),
        EditKey::Kb(KbInput::Done) if !ro => {
            let open = carry_above(&s.lay, buf.selection().0, sh.top);
            edited(newline(buf, open, *dialect))
        }
        EditKey::Tab if !ro => {
            // (a list item, or lines selected: indented; anywhere else a level of indent typed)
            let (anchor, caret) = (buf.anchor(), buf.caret());
            let item = matches!(s.lay.paras[s.lay.para_of(caret)].fmt.block, Block::Item | Block::Task(_) | Block::Partial);
            if anchor == caret && !item {
                edited(buf.replace_selection(unit))
            } else {
                let e = md_indent_by(buf.text(), anchor, caret, false, unit);
                edited(apply_edits(buf, e))
            }
        }
        EditKey::Outdent if !ro => {
            let e = md_indent_by(buf.text(), buf.anchor(), buf.caret(), true, unit);
            edited(apply_edits(buf, e))
        }
        EditKey::Bold | EditKey::Italic if !ro => {
            let bold = key == EditKey::Bold;
            let e = if org { org_emphasis(buf.text(), buf.anchor(), buf.caret(), if bold { b'*' } else { b'/' }) } else { md_emphasis(buf.text(), buf.anchor(), buf.caret(), if bold { "**" } else { "*" }) };
            edited(apply_edits(buf, e))
        }
        EditKey::Delete if !ro => edited(buf.delete_forward()),
        EditKey::DeleteWordBack if !ro => edited(buf.delete_word(false)),
        EditKey::DeleteWordForward if !ro => edited(buf.delete_word(true)),
        EditKey::Undo if !ro => undone(hist.undo(buf)),
        EditKey::Redo if !ro => undone(hist.redo(buf)),
        EditKey::Kb(KbInput::Left(x)) => moved(buf.move_char(true, false, x)),
        EditKey::Kb(KbInput::Right(x)) => moved(buf.move_char(false, false, x)),
        EditKey::WordLeft(x) => moved(buf.move_char(true, true, x)),
        EditKey::WordRight(x) => moved(buf.move_char(false, true, x)),
        EditKey::DocStart(x) => moved(buf.move_doc(false, x)),
        EditKey::DocEnd(x) => moved(buf.move_doc(true, x)),
        EditKey::Kb(KbInput::Home(x)) => moved(move_home_end(buf, &s.lay, &sh, false, x)),
        EditKey::Kb(KbInput::End(x)) => moved(move_home_end(buf, &s.lay, &sh, true, x)),
        EditKey::Up(x) => moved(move_line(buf, &s.lay, &sh, false, x)),
        EditKey::Down(x) => moved(move_line(buf, &s.lay, &sh, true, x)),
        EditKey::Kb(KbInput::SelectAll) => {
            let was = buf.selection();
            buf.select_all();
            moved(was != buf.selection())
        }
        EditKey::Kb(KbInput::Copy) => {
            if buf.has_selection() {
                keyboard_clipboard_set(buf.selected());
            }
            Did::Nothing
        }
        EditKey::Kb(KbInput::Cut) => {
            if !buf.has_selection() {
                return Did::Nothing;
            }
            keyboard_clipboard_set(buf.selected());
            if ro {
                Did::Nothing
            } else {
                edited(buf.replace_selection(""))
            }
        }
        EditKey::Kb(KbInput::Paste) if !ro => edited(buf.replace_selection(&keyboard_clipboard())),
        _ => Did::Nothing,
    }
}

/// A line typed on the on-screen keyboard put in at the caret with a line break after it (Enter's, a list's marker
/// carried on; the fence open above the line's paragraph read before it goes in), one undo step at `t`. False, with
/// nothing done, for a read-only document.
pub(crate) fn textdoc_line_done(d: &mut TextDoc, line: &str, t: u32) -> bool {
    if d.readonly {
        return false;
    }
    textview_sync(d);
    let open = carry_above(&d.view.lay, d.buf.selection().0, front_top(d.buf.text(), d.dialect));
    let before = d.buf.sel();
    d.buf.replace_selection(line);
    newline(&mut d.buf, open, d.dialect);
    d.hist.record(&mut d.buf, before, EditKind::Other, t);
    true
}

/// Whether the edits (end to start, each inside the text and on character boundaries, none overlapping the one
/// after it) may be made: the document writable and the text no longer than TEXT_MAX after them.
fn edits_ok(d: &TextDoc, edits: &[TextEdit]) -> bool {
    if d.readonly {
        return false;
    }
    let text = d.buf.text();
    let mut limit = text.len();
    let mut len = text.len() as i64;
    for e in edits {
        let end = e.at.saturating_add(e.del);
        if end > limit || !text.is_char_boundary(e.at) || !text.is_char_boundary(end) {
            return false;
        }
        limit = e.at;
        len += e.ins.len() as i64 - e.del as i64;
    }
    len <= TEXT_MAX as i64
}

/// [from, to) replaced by `ins` as one undo step (EditKind::Other), caret after it. False when read only or past
/// TEXT_MAX (or when nothing changed).
pub fn textdoc_replace(d: &mut TextDoc, from: usize, to: usize, ins: &str, t: u32) -> bool {
    if from > to || !edits_ok(d, &[TextEdit { at: from, del: to - from, ins: ins.to_string() }]) {
        return false;
    }
    let before = d.buf.sel();
    d.buf.set_caret(from, false);
    d.buf.set_caret(to, true);
    if !d.buf.replace_selection(ins) {
        d.buf.set_sel(before);
        return false;
    }
    d.hist.record(&mut d.buf, before, EditKind::Other, t);
    true
}

/// Where an offset of the text before an edit is after it: before the edit as it was, after the replaced bytes moved
/// by what the edit added (a caret right after them stays after the new text), inside them at the edit's start, and
/// at the edit's start with nothing replaced, before what is put in (as Emacs's save-excursion keeps point).
fn map_through(pos: usize, at: usize, del: usize, ins: usize) -> usize {
    if pos < at || (pos == at && del == 0) {
        pos
    } else if pos >= at + del {
        pos - del + ins
    } else {
        at
    }
}

/// Several edits (end to start) as one undo step, the caret kept where it was in the text's terms. False, and
/// nothing changed, when read only or past TEXT_MAX.
pub fn textdoc_edits(d: &mut TextDoc, edits: &[TextEdit], t: u32) -> bool {
    if !edits_ok(d, edits) {
        return false;
    }
    let before = d.buf.sel();
    let (mut caret, mut anchor) = (before.caret, before.anchor);
    let mut changed = false;
    for e in edits {
        d.buf.set_caret(e.at, false);
        d.buf.set_caret(e.at + e.del, true);
        changed |= d.buf.replace_selection(&e.ins);
        // (what went in: TextBuf leaves controls out of it)
        let ins = d.buf.caret() - e.at;
        caret = map_through(caret, e.at, e.del, ins);
        anchor = map_through(anchor, e.at, e.del, ins);
    }
    d.buf.set_sel(Sel { caret, anchor, at_end: false });
    if !changed {
        d.buf.set_sel(before);
        return false;
    }
    d.hist.record(&mut d.buf, before, EditKind::Other, t);
    true
}

/// A task box toggled (textnote's toggle_box): `x` in Md, `X` in Org. One undo step, the caret and selection where
/// they were on either side of it. False when read only or not a task's line.
pub fn textdoc_toggle_box(d: &mut TextDoc, para_start: usize, t: u32) -> bool {
    if d.readonly || !d.buf.text().is_char_boundary(para_start) {
        return false;
    }
    let ps = para_start;
    let (_, pe) = para_around(d.buf.text(), ps);
    let line = &d.buf.text()[ps..pe];
    let toggled = if d.dialect == Dialect::Org { org_toggle(line) } else { md_toggle(line) };
    let Some((off, to)) = toggled else { return false };
    let before = d.buf.sel();
    d.buf.set_caret(ps + off, false);
    d.buf.set_caret(ps + off + 1, true);
    d.buf.replace_selection(to);
    d.buf.set_sel(before);
    d.hist.record(&mut d.buf, before, EditKind::Other, t);
    true
}

// ---- find ----

/// A character as find compares it: its lower case when that is one character of as many bytes, else itself, so a
/// match's place in the text folded is its place in the text.
fn fold_char(c: char) -> char {
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) if x.len_utf8() == c.len_utf8() => x,
        _ => c,
    }
}

/// Text as find compares it (fold_char), byte for byte as long.
fn fold(t: &str) -> String {
    t.chars().map(fold_char).collect()
}

/// Where find goes from the selection: on as the find line is typed (a match where the selection starts stays), to
/// the next match, or to the one before; past the last or the first, round to the other end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seek {
    Typed,
    Next,
    Prev,
}

/// The match of `q` in `folded` (both folded: case is not compared) that `seek` from the selection s0..s1 lands on:
/// its start, its number from 1, and how many there are. None when there are none (or `q` is empty). One pass, the
/// matches not overlapping.
fn find_in(folded: &str, q: &str, s0: usize, s1: usize, seek: Seek) -> Option<(usize, usize, usize)> {
    if q.is_empty() {
        return None;
    }
    let (mut n, mut pick, mut first, mut last) = (0, None, None, None);
    for (m, _) in folded.match_indices(q) {
        n += 1;
        first = first.or(Some((m, n)));
        last = Some((m, n));
        match seek {
            Seek::Typed if pick.is_none() && m >= s0 => pick = Some((m, n)),
            Seek::Next if pick.is_none() && m >= s1 => pick = Some((m, n)),
            Seek::Prev if m < s0 => pick = Some((m, n)),
            _ => {}
        }
    }
    let (m, k) = pick.or(if seek == Seek::Prev { last } else { first })?;
    Some((m, k, n))
}

/// `query` found in the document (case ignored, the document as find compares it kept while it is not edited) from
/// the selection s0..s1 as `seek` says: the match's start (it is `query.len()` bytes long), its number from 1, and
/// how many there are. None when there are none or `query` is empty.
pub(crate) fn textdoc_seek(d: &mut TextDoc, query: &str, s0: usize, s1: usize, seek: Seek) -> Option<(usize, usize, usize)> {
    let q = fold(query);
    let edits = d.buf.edits;
    let v = &mut d.view;
    if v.folded.as_ref().map(|f| f.0) != Some(edits) {
        v.folded = Some((edits, fold(d.buf.text())));
    }
    let folded = v.folded.as_ref().map_or("", |f| f.1.as_str());
    find_in(folded, &q, s0, s1, seek)
}

/// textnote's find (find_in with its fold cache kept in the doc): the next match of `query` from `from`, case
/// ignored, backwards with `back`, round past either end.
pub fn textdoc_find(d: &mut TextDoc, query: &str, from: usize, back: bool) -> Option<(usize, usize)> {
    let (m, _, _) = textdoc_seek(d, query, from, from, if back { Seek::Prev } else { Seek::Typed })?;
    Some((m, m + query.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // The keys by word, by line and of undo: Ctrl or Alt by word (Shift selecting) and deleting a word; Meta (Cmd, a
    // PC's Windows key) to the visual line's ends as Home and End, and with Up and Down to the note's ends, as Ctrl
    // with Home and End; Ctrl or Cmd with Z undo, with Shift and Z or with Y redo. Ctrl with Alt (AltGr) is none of
    // them, and Alt with Up, Down or a letter goes on to the shortcuts.
    #[test]
    fn keys_by_word_by_line_and_of_undo() {
        let (ctrl, shift, alt, meta) = (KEYMOD_CTRL as u32, KEYMOD_SHIFT as u32, KEYMOD_ALT as u32, KEYMOD_META as u32);
        let k = edit_key_of;
        for m in [ctrl, alt, ctrl | meta] {
            assert_eq!(k(105, m), Some(EditKey::WordLeft(false)), "mods {m}");
            assert_eq!(k(106, m), Some(EditKey::WordRight(false)), "mods {m}");
            assert_eq!(k(105, m | shift), Some(EditKey::WordLeft(true)), "mods {m}");
            assert_eq!(k(106, m | shift), Some(EditKey::WordRight(true)), "mods {m}");
        }
        for m in [ctrl, alt, meta, ctrl | shift, alt | shift] {
            assert_eq!(k(14, m), Some(EditKey::DeleteWordBack), "mods {m}");
            assert_eq!(k(111, m), Some(EditKey::DeleteWordForward), "mods {m}");
        }
        assert_eq!(k(105, meta), Some(EditKey::Kb(KbInput::Home(false))));
        assert_eq!(k(106, meta), Some(EditKey::Kb(KbInput::End(false))));
        assert_eq!(k(105, meta | shift), Some(EditKey::Kb(KbInput::Home(true))));
        assert_eq!(k(106, meta | shift), Some(EditKey::Kb(KbInput::End(true))));
        assert_eq!(k(102, shift), Some(EditKey::Kb(KbInput::Home(true))));
        assert_eq!(k(107, shift), Some(EditKey::Kb(KbInput::End(true))));
        assert_eq!(k(103, meta), Some(EditKey::DocStart(false)));
        assert_eq!(k(108, meta | shift), Some(EditKey::DocEnd(true)));
        for m in [ctrl, meta] {
            assert_eq!(k(102, m), Some(EditKey::DocStart(false)));
            assert_eq!(k(107, m | shift), Some(EditKey::DocEnd(true)));
            assert_eq!(k(44, m), Some(EditKey::Undo));
            assert_eq!(k(44, m | shift), Some(EditKey::Redo));
            assert_eq!(k(21, m), Some(EditKey::Redo));
            assert_eq!(k(31, m), Some(EditKey::Save));
        }
        // the plain keys as they were
        assert_eq!(k(105, 0), Some(EditKey::Kb(KbInput::Left(false))));
        assert_eq!(k(106, shift), Some(EditKey::Kb(KbInput::Right(true))));
        assert_eq!(k(103, shift), Some(EditKey::Up(true)));
        assert_eq!(k(14, 0), Some(EditKey::Kb(KbInput::Backspace)));
        assert_eq!(k(111, 0), Some(EditKey::Delete));
        assert_eq!(k(44, 0), Some(EditKey::Kb(KbInput::Char('z' as u32))));
        assert_eq!(k(21, shift), Some(EditKey::Kb(KbInput::Char('Y' as u32))));
        // AltGr (Ctrl with Alt) moves by a character and deletes nothing as a word; Alt with what is no edit key, and
        // Ctrl with Up, Down or Shift and Y, go on to the shortcuts
        assert_eq!(k(105, ctrl | alt), Some(EditKey::Kb(KbInput::Left(false))));
        assert_eq!(k(14, ctrl | alt), None);
        assert_eq!(k(44, ctrl | alt), None);
        for (code, m) in [(103, alt), (108, alt), (103, ctrl), (108, ctrl), (44, alt), (21, ctrl | shift), (30, alt)] {
            assert_eq!(k(code, m), None, "key {code} mods {m}");
        }
        // undo and redo repeat while held, as typing does; a save does not
        assert!(EditKey::Undo.repeats() && EditKey::Redo.repeats() && !EditKey::Save.repeats());
        // what each edit is to undo
        let none = Sel { caret: 3, anchor: 3, at_end: false };
        let some = Sel { caret: 3, anchor: 1, at_end: false };
        assert_eq!(edit_kind(EditKey::Kb(KbInput::Char('a' as u32)), some), EditKind::Type);
        assert_eq!(edit_kind(EditKey::Kb(KbInput::Backspace), none), EditKind::Back);
        assert_eq!(edit_kind(EditKey::Kb(KbInput::Backspace), some), EditKind::Other);
        assert_eq!(edit_kind(EditKey::Delete, none), EditKind::Forward);
        for key in [EditKey::Kb(KbInput::Done), EditKey::Kb(KbInput::Paste), EditKey::Kb(KbInput::Cut), EditKey::Tab, EditKey::DeleteWordBack, EditKey::Outdent, EditKey::Bold, EditKey::Italic] {
            assert_eq!(edit_kind(key, none), EditKind::Other, "{key:?}");
        }
    }

    // A width costs the spans it meets, not the paragraph's (they are in order: a search finds the first): a paragraph
    // of bold words as long as a text may be (four spans a word) and one unbroken word as long each lay out, and lay out
    // again after a key typed in the middle, in bounded time; and a width over part of a paragraph is what walking
    // every span gives.
    #[test]
    fn a_long_paragraph_lays_out_in_bounded_time() {
        assert_eq!(font_init(), 0);
        let sh = ViewShaper { dialect: Dialect::Md, caret: None, pretty: false, top: Carry::None, look: None, hidden: Vec::new(), narrow: None, indent: false, w: 1200, stars: std::cell::Cell::new([-1; INDENT_LEVELS + 1]) };
        let n = TEXT_MAX - 64;
        let bold = "**bo** ".repeat(n / 7);
        let word = "a".repeat(n);
        for text in [&bold, &word] {
            let t = std::time::Instant::now();
            let mut b = TextBuf::new(text);
            let mut l = TextLayout::default();
            l.sync(&mut b, &sh, 1200, 1);
            assert!(l.lines > 100);
            assert!(text == &word || l.paras[0].fmt.spans.len() >= 4 * (n / 7), "{}", l.paras[0].fmt.spans.len());
            b.set_caret(text.len() / 2, false);
            assert!(b.replace_selection("x"));
            l.sync(&mut b, &sh, 1200, 1);
            assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
        }
        let p = "- [ ] **one** two **three** four";
        let f = sh.format(p, None);
        let px = px_of(f.scale);
        for (a, z) in [(0, p.len()), (2, 9), (6, 20), (9, 9), (12, p.len()), (0, 1), (p.len(), p.len())] {
            let mut every = 0;
            for sp in &f.spans {
                let (x, y) = (sp.start.max(a), sp.end.min(z));
                if x < y && sp.boxed {
                    every += box_char_w(px) * (y - x) as i32;
                } else if x < y {
                    every += font_measure(face_of(sp.bold, sp.code), px, &p[x..y]);
                }
            }
            assert_eq!(sh.width(p, &f, a, z), every, "{a}..{z}");
        }
    }

    // The markdown keys: Tab and Shift+Tab, Ctrl (or Cmd) with B, I and F; with Alt, or Shift with B, I or F, none of
    // them (on to the shortcuts). Bold, italic and find do not repeat while held; Tab and Shift+Tab do.
    #[test]
    fn keys_of_markdown_and_find() {
        let (ctrl, shift, alt, meta) = (KEYMOD_CTRL as u32, KEYMOD_SHIFT as u32, KEYMOD_ALT as u32, KEYMOD_META as u32);
        let k = edit_key_of;
        assert_eq!(k(15, 0), Some(EditKey::Tab));
        assert_eq!(k(15, shift), Some(EditKey::Outdent));
        assert_eq!(k(15, ctrl), None);
        for m in [ctrl, meta] {
            assert_eq!(k(48, m), Some(EditKey::Bold));
            assert_eq!(k(23, m), Some(EditKey::Italic));
            assert_eq!(k(33, m), Some(EditKey::Find));
            for code in [48, 23, 33] {
                assert_eq!(k(code, m | shift), None, "{code}");
                assert_eq!(k(code, m | alt), None, "{code}");
            }
        }
        // the letters themselves, typed
        assert_eq!(k(48, 0), Some(EditKey::Kb(KbInput::Char('b' as u32))));
        assert_eq!(k(23, shift), Some(EditKey::Kb(KbInput::Char('I' as u32))));
        assert!(!EditKey::Bold.repeats() && !EditKey::Italic.repeats() && !EditKey::Find.repeats());
        assert!(EditKey::Tab.repeats() && EditKey::Outdent.repeats());
    }

    // Find ignores case (a character's lower case when it is one character of as many bytes, so a match's place is
    // its place in the note), goes on from the selection as it is typed (a match where it starts stays), next from the
    // match's end and back from its start, round past either end, and counts every match.
    #[test]
    fn find_ignores_case_and_goes_round() {
        let t = fold("Milk, eggs, MILK and milky Ägg");
        assert_eq!(t.len(), "Milk, eggs, MILK and milky Ägg".len());
        assert!(t.starts_with("milk, eggs, milk and milky ägg"));
        // (a lower case of more characters, or of other bytes, stays as it was)
        assert_eq!(fold("\u{130}x"), "\u{130}x");
        let q = fold("MILK");
        assert_eq!(find_in(&t, &q, 0, 0, Seek::Typed), Some((0, 1, 3)));
        assert_eq!(find_in(&t, &q, 0, 4, Seek::Next), Some((12, 2, 3)));
        assert_eq!(find_in(&t, &q, 12, 16, Seek::Next), Some((21, 3, 3)));
        assert_eq!(find_in(&t, &q, 21, 25, Seek::Next), Some((0, 1, 3)));
        assert_eq!(find_in(&t, &q, 0, 4, Seek::Prev), Some((21, 3, 3)));
        assert_eq!(find_in(&t, &q, 21, 25, Seek::Prev), Some((12, 2, 3)));
        // typed on: the match where the selection starts stays, else the next after it, else round to the first
        assert_eq!(find_in(&t, &fold("milky"), 12, 16, Seek::Typed), Some((21, 1, 1)));
        assert_eq!(find_in(&t, &fold("eggs"), 30, 30, Seek::Typed), Some((6, 1, 1)));
        assert_eq!(find_in(&t, &fold("äGG"), 0, 0, Seek::Typed), Some((27, 1, 1)));
        assert_eq!(find_in(&t, "", 0, 0, Seek::Next), None);
        assert_eq!(find_in(&t, "bread", 0, 0, Seek::Next), None);
    }

    // A code fence typed above lines of markdown makes them code, the paragraphs after it laid out again as laying the
    // whole note out afresh lays them, and taken away makes them markdown again; a fence never closed runs to the end.
    #[test]
    fn a_fence_typed_and_taken_away_lays_out_as_a_fresh_layout() {
        assert_eq!(font_init(), 0);
        let sh = ViewShaper { dialect: Dialect::Md, caret: None, pretty: false, top: Carry::None, look: None, hidden: Vec::new(), narrow: None, indent: false, w: 1200, stars: std::cell::Cell::new([-1; INDENT_LEVELS + 1]) };
        let mut b = TextBuf::new("# Head\n- item\n**bold** `x`\n* * *\nend");
        let mut l = TextLayout::default();
        l.sync(&mut b, &sh, 1200, 1);
        let blocks = |l: &TextLayout<ViewFmt>| l.paras.iter().map(|p| p.fmt.block).collect::<Vec<_>>();
        assert_eq!(blocks(&l), [Block::Heading(1), Block::Item, Block::Plain, Block::Rule, Block::Plain]);
        let check = |b: &mut TextBuf, l: &mut TextLayout<ViewFmt>| {
            l.sync(b, &sh, 1200, 1);
            let mut whole = TextLayout::default();
            whole.sync(&mut TextBuf::new(b.text()), &sh, 1200, 1);
            assert_eq!((&l.paras, l.height), (&whole.paras, whole.height), "{:?}", b.text());
        };
        b.set_caret(7, false);
        assert!(b.replace_selection("```\n"));
        check(&mut b, &mut l);
        assert_eq!(blocks(&l), [Block::Heading(1), Block::Fence, Block::Code, Block::Code, Block::Code, Block::Code]);
        // every part of a line in the fence is code (the fixed face), none of it bold
        let code = &l.paras[3];
        assert!(code.fmt.spans.iter().all(|sp| sp.code && !sp.bold));
        // closed before the rule: what follows is markdown again
        b.set_caret(b.text().find("* * *").unwrap(), false);
        assert!(b.replace_selection("```\n"));
        check(&mut b, &mut l);
        assert_eq!(blocks(&l), [Block::Heading(1), Block::Fence, Block::Code, Block::Code, Block::Fence, Block::Rule, Block::Plain]);
        // the opening fence taken away: the closing one opens a fence to the end
        b.set_caret(7, false);
        b.set_caret(11, true);
        assert!(b.replace_selection(""));
        check(&mut b, &mut l);
        assert_eq!(blocks(&l), [Block::Heading(1), Block::Item, Block::Plain, Block::Fence, Block::Code, Block::Code]);
        assert_eq!(l.paras[2].fmt.spans.iter().filter(|sp| sp.code && !sp.marker).count(), 1);
    }

    // A file's bytes as a document: writable only when a save gives the same bytes back. A form feed, a NUL, a lone
    // CR, mixed line endings and bytes that are not UTF-8 each open read only with their reason; all CR LF is
    // writable and written back as it was; a byte order mark is kept; one byte past TEXT_MAX does not open; and a
    // file asked to open read only says so first.
    #[test]
    fn a_file_opens_writable_only_when_a_save_gives_it_back() {
        let open = |b: &[u8]| textdoc_open(b, Dialect::Org, true).map(|(d, why)| (d.readonly, why, d.crlf, textdoc_bytes(&d)));
        for (bytes, why) in [
            (&b"* a\n\x0cpage two\n"[..], ReadOnlyWhy::Controls),
            (&b"a\x00b\n"[..], ReadOnlyWhy::Controls),
            (&b"a\rb\n"[..], ReadOnlyWhy::Controls),
            (&b"a\r"[..], ReadOnlyWhy::Controls),
            (&b"a\x1b[0m\n"[..], ReadOnlyWhy::Controls),
            (&b"a\r\nb\nc\r\n"[..], ReadOnlyWhy::MixedEndings),
            (&b"caf\xe9\n"[..], ReadOnlyWhy::NotUtf8),
            // (not UTF-8 is said before what else is wrong)
            (&b"\xff\r\n\n"[..], ReadOnlyWhy::NotUtf8),
            (&b"\x0c\r\nb\n"[..], ReadOnlyWhy::Controls),
        ] {
            let (ro, got, _, _) = open(bytes).unwrap();
            assert!(ro, "{bytes:?}");
            assert_eq!(got, why, "{bytes:?}");
        }
        // what a read-only document shows: TextBuf's text
        let (d, _) = textdoc_open(b"a\x0cb\r\nc", Dialect::Md, true).unwrap();
        assert_eq!(d.buf.text(), "ab\nc");
        let (d, _) = textdoc_open(b"caf\xe9", Dialect::Md, true).unwrap();
        assert_eq!(d.buf.text(), "caf\u{fffd}");
        // all CR LF: writable, and saved as it came
        let crlf = b":PROPERTIES:\r\n:ID:       X\r\n:END:\r\n#+title: Waves\r\n";
        let (ro, why, is_crlf, back) = open(crlf).unwrap();
        assert_eq!((ro, why, is_crlf, back.as_slice()), (false, ReadOnlyWhy::No, true, &crlf[..]));
        let (d, _) = textdoc_open(crlf, Dialect::Org, true).unwrap();
        assert!(!d.buf.text().contains('\r'));
        // a byte order mark, tabs, no final line break, U+200B: kept, and written back as they were
        for bytes in [&"\u{feff}#+title: x\n\tbody"[..], "", "one line", "a\u{200b}]]b\n\n", "\u{2028}é ブ\n"] {
            let (ro, why, is_crlf, back) = open(bytes.as_bytes()).unwrap();
            assert_eq!((ro, why, is_crlf, back.as_slice()), (false, ReadOnlyWhy::No, false, bytes.as_bytes()), "{bytes:?}");
        }
        // the size cap: TEXT_MAX opens, one byte more does not
        assert!(open(&vec![b'a'; TEXT_MAX]).is_some_and(|(ro, ..)| !ro));
        assert!(open(&vec![b'a'; TEXT_MAX + 1]).is_none());
        // asked read only: Asked, whatever else the file is
        for bytes in [&b"fine\n"[..], b"a\x00", b"caf\xe9"] {
            let (d, why) = textdoc_open(bytes, Dialect::Md, false).unwrap();
            assert!(d.readonly && why == ReadOnlyWhy::Asked, "{bytes:?}");
        }
        assert_eq!(dialect_of("Waves.ORG"), Dialect::Org);
        assert_eq!(dialect_of("x.org.md"), Dialect::Md);
        assert_eq!(dialect_of("org"), Dialect::Md);
    }

    // Edits made through the document: a replacement and several end to start are one undo step each, the caret kept
    // with its text; nothing changes for a read-only document, past TEXT_MAX or off a character boundary. A box toggled
    // writes `x` in Markdown and `X` in Org.
    #[test]
    fn edits_are_one_undo_step_and_keep_the_caret() {
        let mut d = TextDoc::new("* Head\nbody here\n", Dialect::Org, false);
        d.buf.set_caret(9, false);
        let edits = [TextEdit { at: 7, del: 0, ins: "new ".into() }, TextEdit { at: 0, del: 0, ins: ":PROPERTIES:\n:END:\n".into() }];
        assert!(textdoc_edits(&mut d, &edits, 1));
        assert_eq!(d.buf.text(), ":PROPERTIES:\n:END:\n* Head\nnew body here\n");
        assert_eq!(d.buf.caret(), 9 + 4 + 19);
        assert_eq!(d.hist.steps(), (1, 0));
        assert!(d.hist.undo(&mut d.buf));
        assert_eq!((d.buf.text(), d.buf.caret()), ("* Head\nbody here\n", 9));
        assert!(textdoc_replace(&mut d, 2, 6, "Title", 2));
        assert_eq!((d.buf.text(), d.buf.caret()), ("* Title\nbody here\n", 7));
        // refused: past the text's end, edits out of order, off a character boundary, past TEXT_MAX, read only
        assert!(!textdoc_replace(&mut d, 3, 99, "", 3));
        assert!(!textdoc_edits(&mut d, &[TextEdit { at: 0, del: 1, ins: String::new() }, TextEdit { at: 2, del: 1, ins: String::new() }], 3));
        let mut u = TextDoc::new("é", Dialect::Md, false);
        assert!(!textdoc_replace(&mut u, 1, 2, "", 3));
        assert!(!textdoc_replace(&mut u, 0, 0, &"a".repeat(TEXT_MAX), 3));
        let mut ro = TextDoc::new("text", Dialect::Md, true);
        assert!(!textdoc_replace(&mut ro, 0, 1, "T", 3) && !textdoc_edits(&mut ro, &edits[1..], 3));
        assert_eq!(d.buf.text(), "* Title\nbody here\n");
        // a task's box: `x` in Markdown, `X` in Org, one undo step each, the caret where it was
        let mut md = TextDoc::new("- [ ] milk\n", Dialect::Md, false);
        md.buf.set_caret(8, false);
        assert!(textdoc_toggle_box(&mut md, 0, 1));
        assert_eq!((md.buf.text(), md.buf.caret()), ("- [x] milk\n", 8));
        let mut org = TextDoc::new("- [ ] milk\n", Dialect::Org, false);
        assert!(textdoc_toggle_box(&mut org, 0, 1) && org.buf.text() == "- [X] milk\n");
        assert!(!textdoc_toggle_box(&mut org, 11, 1));
        // find: forward from a place (round past the end), backward (round past the start)
        let mut f = TextDoc::new("Wave, wave, WAVE", Dialect::Md, true);
        assert_eq!(textdoc_find(&mut f, "wave", 1, false), Some((6, 10)));
        assert_eq!(textdoc_find(&mut f, "wave", 13, false), Some((0, 4)));
        assert_eq!(textdoc_find(&mut f, "wave", 6, true), Some((0, 4)));
        assert_eq!(textdoc_find(&mut f, "wave", 0, true), Some((12, 16)));
        assert_eq!(textdoc_find(&mut f, "", 0, false), None);
    }

    /// A writable doc of `text` in `dialect`, laid out and drawn into a canvas `w` wide, the caret at `caret`.
    fn painted(text: &str, dialect: Dialect, w: i32, caret: usize) -> (TextDoc, Canvas) {
        assert_eq!(font_init(), 0);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, w + 200, 2400), 0);
        let mut d = TextDoc::new(text, dialect, false);
        d.view.body = Rect::new(20, 20, w, 2300);
        d.buf.set_caret(caret, false);
        textview_paint(&mut c, &mut d, true, false);
        (d, c)
    }

    /// A TODO keyword is a black badge with white letters and a DONE one a light gray badge with black letters (as
    /// org-modern's labels), never gray text.
    #[test]
    fn a_done_keyword_is_a_light_gray_badge() {
        let run = |c: &Canvas, v: u8| {
            (0..c.h).map(|y| {
                let row = &c.px[(y * c.stride) as usize..(y * c.stride + c.w) as usize];
                row.split(|&p| p != v).map(|r| r.len()).max().unwrap_or(0)
            }).max().unwrap_or(0)
        };
        let (_d, c) = painted("* DONE Shipped\n", Dialect::Org, 1300, 0);
        assert!(run(&c, DONE_GRAY) >= 20, "a badge of DONE_GRAY behind the keyword");
        let (_d, plain) = painted("* Shipped\n", Dialect::Org, 1300, 0);
        assert!(run(&plain, DONE_GRAY) < 20, "none without the keyword");
        let (_d, c) = painted("* TODO Ship\n", Dialect::Org, 1300, 0);
        assert!(run(&c, DONE_GRAY) < 20 && run(&c, 0) >= 20, "a TODO's badge is black");
    }

    // A Markdown note that only starts with a `---` rule reads as it always has: a rule, then headings, tasks (their
    // boxes tappable) and items. Front matter needs its closing `---` (md-roam's) within FRONT_LINES_MAX lines; typed
    // in or taken away, the note lays out as a fresh layout of it does.
    #[test]
    fn a_leading_rule_is_front_matter_only_when_it_is_closed() {
        use Block::*;
        let doc = |text: &str| {
            let (mut d, why) = textdoc_open(text.as_bytes(), Dialect::Md, true).unwrap();
            assert_eq!(why, ReadOnlyWhy::No);
            d.view.body = Rect::new(20, 20, 1300, 2300);
            textview_sync(&mut d);
            d
        };
        let blocks = |d: &TextDoc| d.view.lay.paras.iter().map(|p| p.fmt.block).collect::<Vec<_>>();
        assert_eq!(font_init(), 0);
        let d = doc("---\n# Shopping\n- [ ] milk\n- eggs\n\nSome prose here.\n");
        assert_eq!(blocks(&d), [Rule, Heading(1), Task(false), Item, Plain, Plain, Plain]);
        assert_eq!(d.view.lay.paras[2].fmt.task.map(|t| t.1), Some(0), "the task's box is there");
        let d = doc("---\n\n## Notes\n  indented code\n- item\n");
        assert!(!blocks(&d).contains(&Keyword), "{:?}", blocks(&d));
        assert_eq!(blocks(&d)[..3], [Rule, Plain, Heading(2)]);
        // closed: front matter
        let d = doc("---\nid: x\ntitle: T\n---\n# H\n");
        assert_eq!(blocks(&d), [Keyword, Keyword, Keyword, Keyword, Heading(1), Plain]);
        // a closing line further than FRONT_LINES_MAX lines: a rule
        let far = format!("---\n{}---\n", "a: b\n".repeat(FRONT_LINES_MAX));
        assert_eq!(blocks(&doc(&far))[0], Rule);
        let near = format!("---\n{}---\n", "a: b\n".repeat(FRONT_LINES_MAX - 1));
        assert_eq!(blocks(&doc(&near))[0], Keyword);
        // the closing line typed, then taken away: as a fresh layout each time
        let mut d = doc("---\nid: x\n# H\n");
        assert_eq!(blocks(&d), [Rule, Plain, Heading(1), Plain]);
        assert!(textdoc_replace(&mut d, 10, 10, "---\n", 1));
        textview_sync(&mut d);
        assert_eq!(d.buf.text(), "---\nid: x\n---\n# H\n");
        assert_eq!(blocks(&d), blocks(&doc(d.buf.text())));
        assert_eq!(blocks(&d), [Keyword, Keyword, Keyword, Heading(1), Plain]);
        assert!(textdoc_replace(&mut d, 10, 14, "", 2));
        textview_sync(&mut d);
        assert_eq!(blocks(&d), [Rule, Plain, Heading(1), Plain]);
        // Enter on the first line of a note that only starts with a rule: as on any rule (a plain line break)
        assert_eq!(carry_above(&d.view.lay, 0, front_top(d.buf.text(), d.dialect)), Carry::None);
    }

    /// Visual line n's text as drawn (textview_line_shown).
    fn shown(d: &TextDoc, n: usize) -> String {
        textview_line_shown(d, n).unwrap()
    }

    // A link's target collapses to its scheme and an ellipsis while the caret is away from its paragraph, and shows
    // whole while the caret is in it: the paragraph is laid out again as the caret comes and goes, and the layout is
    // the one a fresh layout with the caret there makes. A read-only doc keeps them collapsed; a link with no
    // description shows its target, and a bare address shows whole.
    #[test]
    fn a_link_target_shows_whole_only_while_the_caret_is_in_its_paragraph() {
        let text = "Top line\nSee [[id:7a1e0c44][Pitch]] here\nand [[https://example.com/a][a page]]\n[[id:X][one]] [[Title]] https://example.com";
        let (mut d, mut c) = painted(text, Dialect::Org, 1600, 0);
        assert_eq!(shown(&d, 1), "See [[id:\u{2026}][Pitch]] here");
        assert_eq!(shown(&d, 2), "and [[https:\u{2026}][a page]]");
        // (`id:X`: nothing after its first character to hide)
        assert_eq!(shown(&d, 3), "[[id:X][one]] [[Title]] https://example.com");
        let pitch = text.find("Pitch").unwrap();
        assert_eq!(textview_line_looks(&d, 1, "link"), [(pitch, pitch + 5)]);
        assert_eq!(textview_line_looks(&d, 3, "link").iter().map(|&(a, b)| &text[a..b]).collect::<Vec<_>>(), ["one", "Title", "https://example.com"]);
        let check_fresh = |d: &TextDoc| {
            let mut fresh = TextDoc::new(d.buf.text(), d.dialect, d.readonly);
            fresh.buf.set_caret(d.buf.caret(), false);
            fresh.view.body = d.view.body;
            textview_sync(&mut fresh);
            let fmts = |x: &TextDoc| x.view.lay.paras.iter().map(|p| (p.fmt.clone(), p.breaks.clone())).collect::<Vec<_>>();
            assert_eq!(fmts(d), fmts(&fresh));
            assert_eq!(d.view.lay.height, fresh.view.lay.height);
        };
        check_fresh(&d);
        // the caret into the link's paragraph by key: its target whole; on to the next: collapsed again
        assert_eq!(textdoc_apply(&mut d, EditKey::Down(false), 1), Did::Moved);
        textview_paint(&mut c, &mut d, false, true);
        assert_eq!(shown(&d, 1), "See [[id:7a1e0c44][Pitch]] here");
        assert_eq!(shown(&d, 2), "and [[https:\u{2026}][a page]]");
        check_fresh(&d);
        let before = d.view.lay.laid_out;
        assert_eq!(textdoc_apply(&mut d, EditKey::Down(false), 2), Did::Moved);
        textview_sync(&mut d);
        assert_eq!(shown(&d, 1), "See [[id:\u{2026}][Pitch]] here");
        assert_eq!(shown(&d, 2), "and [[https://example.com/a][a page]]");
        // (only the two paragraphs laid out again, one each)
        assert_eq!(d.view.lay.laid_out - before, 2);
        check_fresh(&d);
        // the caret far off and back: only those laid out again
        let before = d.view.lay.laid_out;
        d.buf.set_caret(0, false);
        textview_sync(&mut d);
        assert_eq!(d.view.lay.laid_out - before, 1);
        assert_eq!(shown(&d, 2), "and [[https:\u{2026}][a page]]");
        check_fresh(&d);
        // read only: no caret shown, every target collapsed
        let mut ro = TextDoc::new(text, Dialect::Org, true);
        ro.view.body = d.view.body;
        ro.buf.set_caret(12, false);
        textview_sync(&mut ro);
        assert_eq!(shown(&ro, 1), "See [[id:\u{2026}][Pitch]] here");
        // Markdown: an inline link's target, `[[Title]]` whole
        let (md, _) = painted("x\n[a page](https://example.com/a) and [[Title]]", Dialect::Md, 1600, 0);
        assert_eq!(shown(&md, 1), "[a page](https:\u{2026}) and [[Title]]");
        assert_eq!(textview_line_looks(&md, 1, "link").len(), 2);
    }

    /// The layout `d` has, paragraph by paragraph, is the one a fresh layout of its text with its caret and looks makes.
    fn as_fresh(d: &TextDoc) {
        let mut f = TextDoc::new(d.buf.text(), d.dialect, d.readonly);
        (f.pretty, f.look, f.indent) = (d.pretty, d.look, d.indent);
        f.buf.set_caret(d.buf.caret(), false);
        f.view.body = d.view.body;
        textview_sync(&mut f);
        let fmts = |x: &TextDoc| x.view.lay.paras.iter().map(|p| (p.fmt.clone(), p.breaks.clone())).collect::<Vec<_>>();
        assert_eq!(fmts(d), fmts(&f));
        assert_eq!(d.view.lay.height, f.view.lay.height);
    }

    // org-indent (#560): a heading starts under its parent's title; its title, its later lines and the text under it
    // (a list item's later lines on top of their hang) where its title starts; before the first heading nothing moves.
    // A heading's level changed moves the text under it, as a fresh layout does. With org-pretty off the stars stay at
    // the edge and the text goes to the title; with org-indent off every line is at the edge; never past 2/5 of the body.
    #[test]
    fn org_indent_puts_each_heading_under_its_parents_title() {
        let long = "word ".repeat(80);
        let text = format!("#+title: T\nintro\n* One\nbody one\n** Two {long}\nbody two\n- {long}\n*** Three\ndeep\n* Back\nlast");
        let (mut d, mut c) = painted(&text, Dialect::Org, 1600, 0);
        (d.pretty, d.look, d.indent) = (true, Some(1.0), true);
        textview_paint(&mut c, &mut d, true, false);
        let first = |d: &TextDoc, at: &str| {
            let off = d.buf.text().find(at).unwrap();
            (0..textview_lines(d)).find(|&g| textview_line(d, g).unwrap().start == off).unwrap()
        };
        let x = |d: &TextDoc, at: &str| textview_line_x(d, first(d, at)).unwrap();
        assert_eq!((x(&d, "#+title"), x(&d, "intro"), x(&d, "* One")), (0, 0, 0));
        let t1 = x(&d, "body one");
        assert!(t1 > 0);
        assert_eq!(x(&d, "** Two"), t1, "a child's flower under its parent's title");
        let t2 = x(&d, "body two");
        assert!(t2 > t1);
        assert_eq!(textview_line_x(&d, first(&d, "** Two") + 1), Some(t2), "a long heading's later lines at its title");
        let item = first(&d, "- word");
        assert_eq!(textview_line_x(&d, item), Some(t2));
        assert!(textview_line_x(&d, item + 1).unwrap() > t2, "the item's hang on top");
        assert_eq!(x(&d, "*** Three"), t2);
        assert!(x(&d, "deep") > t2);
        assert_eq!((x(&d, "* Back"), x(&d, "last")), (0, t1));
        as_fresh(&d);
        // `** Two` made `* Two`: the text under it at the first level's title
        let at = d.buf.text().find("** Two").unwrap();
        d.buf.set_caret(at, false);
        d.buf.set_caret(at + 1, true);
        assert!(d.buf.replace_selection(""));
        textview_sync(&mut d);
        assert_eq!((x(&d, "* Two"), x(&d, "body two"), x(&d, "*** Three")), (0, t1, t2));
        as_fresh(&d);
        // org-pretty off: the stars at the edge, the text at the title
        d.pretty = false;
        textview_sync(&mut d);
        assert_eq!((x(&d, "* One"), x(&d, "*** Three")), (0, 0));
        assert!(x(&d, "deep") > x(&d, "body one") && x(&d, "body one") > 0);
        as_fresh(&d);
        // a narrow body: never past 2/5 of it
        d.pretty = true;
        d.view.body.w = 300;
        textview_sync(&mut d);
        assert!(x(&d, "deep") <= 120, "{}", x(&d, "deep"));
        // org-indent off: every line at the edge
        d.view.body.w = 1600;
        d.indent = false;
        textview_sync(&mut d);
        assert_eq!((x(&d, "body one"), x(&d, "*** Three"), x(&d, "deep")), (0, 0, 0));
        as_fresh(&d);
    }

    // org-pretty's parts show their markup only while the caret is inside them (org-appear's way, #561): right after a
    // link (where C-c n i leaves the caret) the link is its description; inside it, whole, the emphasis after it still
    // without markers; inside the emphasis its markers alone; a #+title: line whole with the caret anywhere on it. Each
    // move lays out that paragraph alone, as a fresh layout with the caret there does.
    #[test]
    fn org_pretty_shows_the_markup_of_the_part_the_caret_is_in() {
        let text = "#+title: T\nSee [[id:7a1e0c44][Pitch]] and *bold* here\nend";
        let (mut d, mut c) = painted(text, Dialect::Org, 1600, 0);
        (d.pretty, d.look) = (true, Some(1.0));
        textview_paint(&mut c, &mut d, true, false);
        let seen = |d: &TextDoc| (0..3).map(|n| textview_line_seen(d, n)).collect::<Vec<_>>();
        assert_eq!(seen(&d), ["#+title: T", "See Pitch and bold here", "end"]);
        as_fresh(&d);
        let to = |d: &mut TextDoc, at: usize| {
            d.buf.set_caret(at, false);
            textview_sync(d);
        };
        to(&mut d, text.find("]] and").unwrap() + 2);
        assert_eq!(seen(&d), ["T", "See Pitch and bold here", "end"], "right after the link: its description");
        as_fresh(&d);
        let before = d.view.lay.laid_out;
        to(&mut d, text.find("Pitch").unwrap() + 1);
        assert_eq!(seen(&d)[1], "See [[id:7a1e0c44][Pitch]] and bold here");
        assert_eq!(d.view.lay.laid_out - before, 1);
        as_fresh(&d);
        to(&mut d, text.find("bold").unwrap() + 1);
        assert_eq!(seen(&d)[1], "See Pitch and *bold* here");
        as_fresh(&d);
        to(&mut d, text.find(" here").unwrap() + 1);
        assert_eq!(seen(&d)[1], "See Pitch and bold here");
        as_fresh(&d);
    }

    // Each visual line a link is on has a rect a tap finds (textview_hit's Link, the link's start): a link wrapped
    // over two lines has two, each on its own line, over what is drawn there; and the widths still add: a line's
    // parts measured one by one make what the whole measures, a hidden part nothing, a collapsed target an ellipsis.
    #[test]
    fn a_wrapped_link_has_a_rect_on_each_line_and_widths_add() {
        let words = "word ".repeat(12);
        let text = format!("{words}[[https://example.com/a][a description long enough to wrap over two lines of the body]] after\u{200B}x");
        let (d, _) = painted(&text, Dialect::Org, 900, 0);
        let links = textview_links(&d);
        assert!(textview_lines(&d) >= 2);
        assert!(links.len() >= 2, "{links:?}");
        assert!(links.iter().all(|&(_, at)| at == words.len()));
        for w in links.windows(2) {
            assert!(w[1].0.y > w[0].0.y, "{links:?}");
        }
        for (r, at) in &links {
            assert_eq!(textview_hit(&d, r.x + r.w / 2, r.y + r.h / 2), ViewHit::Link(*at));
            assert!(r.w > 0 && r.x >= d.view.body.x, "{r:?}");
        }
        // the first part starts where the link's text does on its line, the last ends where it does on its own
        let l0 = textview_line(&d, textview_lay_line_of(&d, words.len())).unwrap();
        assert_eq!(links[0].0.y, l0.row.unwrap().y);
        // widths: the parts of each paragraph measured one by one make what the whole measures
        let sh = shaper_of(&d);
        for p in &d.view.lay.paras {
            let pt = &d.buf.text()[p.start..p.end];
            let whole = sh.width(pt, &p.fmt, 0, pt.len());
            let parts: i32 = p.fmt.spans.iter().map(|sp| sh.width(pt, &p.fmt, sp.start, sp.end)).sum();
            assert_eq!(whole, parts);
            for sp in p.fmt.spans.iter().filter(|sp| sp.hidden) {
                assert_eq!(sh.width(pt, &p.fmt, sp.start, sp.end), 0);
            }
        }
        // a zero-width space takes no room, shown or not
        assert!(shown(&d, textview_lines(&d) - 1).ends_with("afterx"));
        // a collapsed target's ellipsis measures as one
        let (c, _) = painted("x\n[[id:7a1e0c44][P]]", Dialect::Org, 900, 0);
        let p = &c.view.lay.paras[1];
        let px = px_of(p.fmt.scale);
        let stub = p.fmt.spans.iter().find(|sp| sp.stub).expect("a stub");
        let pt = &c.buf.text()[p.start..p.end];
        assert_eq!(sh.width(pt, &p.fmt, stub.start, stub.end), font_measure(FontFace::Regular, px, ELLIPSIS));
    }

    /// The visual line that holds offset `off`.
    fn textview_lay_line_of(d: &TextDoc, off: usize) -> usize {
        d.view.lay.line_of(off, false)
    }

    // An Org text's lines have their style names (ViewLine.style), Org's sizes (the title 1.5, headings 1.25 and
    // 1.12, deeper ones the text's), and Org's keys: Enter continues a list item and breaks a heading plainly, Tab
    // indents an item two spaces, Ctrl+B and Ctrl+I put `*` and `/` pairs, a box's tap writes `X`.
    #[test]
    fn org_lines_have_their_styles_sizes_and_keys() {
        let text = ":PROPERTIES:\n:ID: x\n:END:\n#+title: T\n#+date: d\n* One\n** TODO Two\n*** Three\n- item\n- [ ] task\n- [X] done\n- [-] some\n#+begin_src\n* code\n#+end_src\n| a |\n# c\n-----\n: fixed\nplain";
        let (mut d, _) = painted(text, Dialect::Org, 1600, 0);
        let styles: Vec<&str> = (0..textview_lines(&d)).map(|n| textview_line(&d, n).unwrap().style).collect();
        assert_eq!(styles, ["drawer", "drawer", "drawer", "title", "keyword", "h1", "h2", "h3", "item", "task", "done", "partial", "fence", "code", "fence", "table", "comment", "rule", "code", "plain"]);
        let scale = |n: usize| d.view.lay.paras[n].fmt.scale;
        assert_eq!([scale(3), scale(5), scale(6), scale(7), scale(19)], [1.5, 1.25, 1.12, 1.0, 1.0]);
        assert_eq!(textview_line_looks(&d, 6, "todo"), [(text.find("TODO").unwrap(), text.find("TODO").unwrap() + 4)]);
        // Markdown's sizes as before, and `* item` an item there
        let (md, _) = painted("# One\n## Two\n### Three\n* item", Dialect::Md, 1600, 0);
        let mscale: Vec<f32> = md.view.lay.paras.iter().map(|p| p.fmt.scale).collect();
        assert_eq!(mscale, [1.6, 1.3, 1.15, 1.0]);
        assert_eq!(textview_line(&md, 3).unwrap().style, "item");
        // Enter: on an item the next item; on a heading a plain break
        let item_end = text.find("- item").unwrap() + 6;
        d.buf.set_caret(item_end, false);
        assert_eq!(textdoc_apply(&mut d, EditKey::Kb(KbInput::Done), 1), Did::Edited);
        assert!(d.buf.text().contains("- item\n- \n- [ ] task"));
        let one_end = d.buf.text().find("* One").unwrap() + 5;
        d.buf.set_caret(one_end, false);
        assert_eq!(textdoc_apply(&mut d, EditKey::Kb(KbInput::Done), 2), Did::Edited);
        assert!(d.buf.text().contains("* One\n\n** TODO"));
        // Tab on an item: two spaces
        let at = d.buf.text().find("- [ ] task").unwrap() + 3;
        d.buf.set_caret(at, false);
        assert_eq!(textdoc_apply(&mut d, EditKey::Tab, 3), Did::Edited);
        assert!(d.buf.text().contains("\n  - [ ] task"));
        assert_eq!(textdoc_apply(&mut d, EditKey::Outdent, 4), Did::Edited);
        assert!(d.buf.text().contains("\n- [ ] task"));
        // Ctrl+B and Ctrl+I
        let p = d.buf.text().find("plain").unwrap();
        d.buf.set_caret(p, false);
        d.buf.set_caret(p + 5, true);
        assert_eq!(textdoc_apply(&mut d, EditKey::Bold, 5), Did::Edited);
        assert!(d.buf.text().ends_with("*plain*"));
        assert_eq!(textdoc_apply(&mut d, EditKey::Italic, 6), Did::Edited);
        assert!(d.buf.text().ends_with("*/plain/*"));
        // a box's tap writes X, and a partly done one becomes X too
        let t = d.buf.text().find("- [ ] task").unwrap();
        assert!(textdoc_toggle_box(&mut d, t, 7));
        assert!(d.buf.text().contains("- [X] task"));
        let s = d.buf.text().find("- [-] some").unwrap();
        assert!(textdoc_toggle_box(&mut d, s, 8));
        assert!(d.buf.text().contains("- [X] some"));
    }
}
