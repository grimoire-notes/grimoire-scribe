//! The view and edit core of a text document (Rust only, Grimacs, issue #492): what the text note screen
//! (textnote.rs) drew and edited, moved here so that Grimacs's buffers (grimacs.rs) show and edit their text the same
//! way. A `TextDoc` is a document's text (textedit.rs's TextBuf), its undo history, its dialect (Markdown, or Org,
//! which lays out as Markdown until the Org styling comes), whether it is read only and whether its file's line
//! breaks were CR LF; its `TextView` is what was drawn and where (the layout, the first visual line shown, the rows as
//! drawn, the scroll bar, the task boxes, the grayscale refresh due once typing pauses).
//!
//! - Drawing: `textview_paint` lays the text out, keeps the caret on screen and draws into a canvas the visual lines
//!   whose pixels changed, returning the runs of them for the host to refresh on the fast waveform; the host asks
//!   `textview_settle_due` on its ticks for the grayscale refresh that cleans them once typing pauses. Nothing here
//!   refreshes the panel: the host does, as it holds the App.
//! - Keys: `edit_key_of` reads a paired keyboard's key as an `EditKey`, and `textdoc_apply` does it (an undo step
//!   each edit, textedit.rs's History), returning what it did; a save and Find are asks the host answers.
//! - Files: `textdoc_open` makes a document of a file's bytes, writable only when a save would give the same bytes
//!   back, and `textdoc_bytes` gives the bytes a save writes. A generated text (no file) is `TextDoc::new`.
//! - The accessors (`textview_line`, `textview_shown`, `textview_boxes`, ...) are what the runner's probes and taps
//!   read: the text note's `textnote.line.N.*` and `tap text line.N` go through them.

use crate::notemd::{md_emphasis, md_enter, md_indent, md_line_after, md_toggle, Block, Edits, Enter, Fence, Span, INDENT};
use crate::prelude::*;
use crate::textedit::{move_home_end, move_line, EditKind, History, LineRef, Sel, Shaper, TextBuf, TextLayout, TEXT_MAX};

/// Typing paused this long: one grayscale refresh of what the fast ones drew (the keyboard's KB_SETTLE_MS).
const SETTLE_MS: u32 = 900;
/// The gray a marker is drawn in (`#`, `- `, `**`): lighter than the text, still read.
const MARKER_GRAY: u8 = 0x80;
/// What Tab types where it does not indent a list item.
const TAB: &str = INDENT;

/// How a document's text is read: Markdown (`.md`, `.txt`), or Org (`.org`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dialect {
    #[default]
    Md,
    Org,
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

/// What a paragraph of a document looks like: what it is, its heading level (0 for none), its parts as drawn, where
/// a list item's own text starts (its later lines are indented to it; 0 for none), a task's box (its place, checked),
/// and the code fence open after it (what the paragraph after it is read with).
#[derive(Clone, Debug, PartialEq)]
struct ViewFmt {
    block: Block,
    level: u8,
    spans: Vec<Span>,
    hang: usize,
    task: Option<(usize, bool)>,
    fence: Option<Fence>,
}

/// The size of a paragraph's text: the body text's, a heading's larger (levels 4 to 6 are the body's size, bold).
fn px_of(level: u8) -> f32 {
    let t = ui_text_size();
    match level {
        1 => t * 1.6,
        2 => t * 1.3,
        3 => t * 1.15,
        _ => t,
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

/// The layout's measures: the theme's text faces (as every screen's text, they follow the theme and the font
/// chosen), markdown's styles from each paragraph's own text and the code fence open above it. Org lays out as
/// Markdown for now.
struct ViewShaper {
    #[allow(dead_code)] // (the Org styling reads it)
    dialect: Dialect,
}

impl Shaper for ViewShaper {
    type Fmt = ViewFmt;
    fn format(&self, para: &str, prev: Option<&ViewFmt>) -> ViewFmt {
        let m = md_line_after(para, prev.and_then(|f| f.fence));
        let (level, hang, task) = match m.block {
            Block::Heading(n) => (n, 0, None),
            Block::Item => (0, m.marker_end, None),
            Block::Task(done) => (0, m.marker_end, Some((m.box_at, done))),
            Block::Plain | Block::Rule | Block::Fence | Block::Code => (0, 0, None),
        };
        ViewFmt { block: m.block, level, spans: m.spans(para.len()), hang, task, fence: m.fence }
    }
    fn same_after(&self, a: &ViewFmt, b: &ViewFmt) -> bool {
        a.fence == b.fence
    }
    fn line_h(&self, f: &ViewFmt) -> i32 {
        (px_of(f.level) * 1.45).round_ties_even() as i32
    }
    fn indent(&self, para: &str, f: &ViewFmt, first: bool) -> i32 {
        if first || f.hang == 0 {
            0
        } else {
            self.width(para, f, 0, f.hang)
        }
    }
    fn width(&self, para: &str, f: &ViewFmt, from: usize, to: usize) -> i32 {
        let px = px_of(f.level);
        let mut w = 0;
        // (the spans are in order and do not overlap: those before `from` are passed over by a search, and the walk
        // stops at `to`, so a width costs its own spans and not the paragraph's)
        let first = f.spans.partition_point(|sp| sp.end <= from);
        for sp in f.spans[first..].iter().take_while(|sp| sp.start < to) {
            let (a, b) = (sp.start.max(from), sp.end.min(to));
            if a < b && sp.boxed {
                // (the box's characters are one byte each)
                w += box_char_w(px) * (b - a) as i32;
            } else if a < b {
                w += font_measure(face_of(sp.bold, sp.code), px, &para[a..b]);
            }
        }
        w
    }
}

/// The shaper of a document's dialect.
fn shaper_of(d: &TextDoc) -> ViewShaper {
    ViewShaper { dialect: d.dialect }
}

/// One visual line as drawn: what decides its pixels (compared to draw again only what changed).
#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    y: i32,
    h: i32,
    text: String,
    spans: Vec<Span>,
    block: Block,
    level: u8,
    indent: i32,
    caret: Option<i32>,
    sel: Option<(i32, i32)>,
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
    /// the links' fragments on screen: where, and the link's start (none until the links are styled)
    links: Vec<(Rect, usize)>,
    /// the grayscale refresh due once typing pauses, and what it covers
    settle_at: u32,
    settle_rect: Rect,
    /// the text as find compares it (fold), with the buf's edit count it was made at
    folded: Option<(u64, String)>,
}

/// One document on screen. `crlf`: the file's line endings were all \r\n; textdoc_bytes writes them back.
#[derive(Default)]
pub struct TextDoc {
    pub buf: TextBuf,
    pub hist: History,
    pub dialect: Dialect,
    pub readonly: bool,
    pub crlf: bool,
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
    let sh = shaper_of(d);
    let gen = textview_generation();
    let TextDoc { buf, readonly, view: s, .. } = d;
    let body = s.body;
    s.lay.sync(buf, &sh, body.w, gen);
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
        let row = Row { y: l.y - y0, h: l.h, text: text[l.start..l.end].to_string(), spans, block: p.fmt.block, level: p.fmt.level, indent: l.indent, caret, sel };
        want.push((row, l));
    }
    s.boxes = boxes;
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
        let p = &s.lay.paras[l.para];
        draw_row(c, r, row, &text[l.start..l.end], &p.fmt);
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

/// One visual line drawn into its rect: cleared, its parts in their faces (markers lighter, a task's box as a box, code
/// in the fixed face), a rule's line, the selection inverted, the caret.
fn draw_row(c: &mut Canvas, r: Rect, row: &Row, text: &str, fmt: &ViewFmt) {
    canvas_fill(c, r, 255);
    canvas_set_clip(c, r);
    let px = px_of(fmt.level);
    let (asc, desc) = (font_ascent(FontFace::Regular, px), font_descent(FontFace::Regular, px));
    let base = r.y + (r.h - asc - desc) / 2 + asc;
    let mut x = r.x + row.indent;
    for sp in &row.spans {
        let (a, b, marker, boxed) = (sp.start, sp.end, sp.marker, sp.boxed);
        let part = &text[a..b];
        let face = face_of(sp.bold, sp.code);
        let w = if boxed { box_char_w(px) * (b - a) as i32 } else { font_measure(face, px, part) };
        if boxed && b - a == 3 {
            // a task's box, the side of the text's capitals, centred in the room its three characters take
            let side = asc.min(w).max(ui_px(16.0));
            let bx = Rect::new(x + (w - side) / 2, base - side, side, side);
            let t = ui_px(4.0).max(2);
            canvas_rect_outline(c, bx, t, 0);
            if fmt.task.is_some_and(|(_, done)| done) {
                let (x0, y0, s) = (bx.x as f32, bx.y as f32, side as f32);
                let (ax, ay) = (fmla(s, 0.2, x0), fmla(s, 0.5, y0));
                let (bx, by) = (fmla(s, 0.42, x0), fmla(s, 0.75, y0));
                let (cx, cy) = (fmla(s, 0.82, x0), fmla(s, 0.22, y0));
                canvas_line_aa(c, ax, ay, bx, by, t as f32, 0);
                canvas_line_aa(c, bx, by, cx, cy, t as f32, 0);
            }
        } else {
            font_draw(c, face, px, x, base, part, if marker { MARKER_GRAY } else { 0 });
        }
        x += w;
    }
    if row.block == Block::Rule {
        // a rule: its marks kept (what the caret edits), and a line from after them to the line's end, at its middle
        let t = ui_px(3.0).max(2);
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
    /// textnote's line.N.style names: plain, h1..h6, item, task, done, rule, fence, code
    pub style: &'static str,
    /// while shown: x at the body's left plus its indent, its row's y and h, w to the body's right edge
    pub row: Option<Rect>,
}

/// A paragraph's style name (textnote's line.N.style).
fn style_of(f: &ViewFmt) -> &'static str {
    match (f.level, f.task, f.hang) {
        _ if f.block == Block::Rule => "rule",
        _ if f.block == Block::Fence => "fence",
        _ if f.block == Block::Code => "code",
        (1..=6, _, _) => ["h1", "h2", "h3", "h4", "h5", "h6"][f.level as usize - 1],
        (_, Some((_, true)), _) => "done",
        (_, Some(_), _) => "task",
        (_, _, h) if h > 0 => "item",
        _ => "plain",
    }
}

/// The layout brought up to date for `view.body`'s width and textview_generation(), without drawing (probes call
/// it first; paint does it itself).
pub fn textview_sync(d: &mut TextDoc) {
    let sh = shaper_of(d);
    let gen = textview_generation();
    d.view.lay.sync(&mut d.buf, &sh, d.view.body.w, gen);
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
        .filter(|sp| if code { sp.code && !sp.marker } else { sp.bold && !sp.marker && !sp.code && f.level == 0 })
        .map(|sp| (p.start + sp.start, p.start + sp.end))
        .collect()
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

/// The links' fragments on screen: rect and the link's start, top to bottom, a wrapped link once per fragment
/// (`tap grimacs link.N`). Empty until the links are styled.
pub fn textview_links(d: &TextDoc) -> Vec<(Rect, usize)> {
    d.view.links.clone()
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

/// The code fence open above the paragraph that holds `at`, the layout as the text is now (None outside any).
fn fence_above(lay: &TextLayout<ViewFmt>, at: usize) -> Option<Fence> {
    lay.para_of(at).checked_sub(1).and_then(|i| lay.paras.get(i)).and_then(|p| p.fmt.fence)
}

/// Enter: a line break at the caret (in place of a selection), a list's marker carried on to the new line, or on
/// an empty item its marker taken away (ending the list); inside a code fence (`open`, the fence open above the
/// caret's paragraph) a plain line break.
fn newline(buf: &mut TextBuf, open: Option<Fence>) -> bool {
    if buf.has_selection() {
        return buf.replace_selection("\n");
    }
    let at = buf.caret();
    let (ps, pe) = para_around(buf.text(), at);
    match md_enter(&buf.text()[ps..pe], at - ps, open) {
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
    let TextDoc { buf, hist, view: s, readonly, .. } = d;
    let ro = *readonly;
    match key {
        EditKey::Kb(KbInput::Cancel) => Did::Esc,
        EditKey::Kb(KbInput::Char(c)) if !ro => edited(char::from_u32(c).is_some_and(|ch| buf.replace_selection(ch.encode_utf8(&mut [0u8; 4])))),
        EditKey::Kb(KbInput::Backspace) if !ro => edited(buf.backspace()),
        EditKey::Kb(KbInput::Done) if !ro => {
            let open = fence_above(&s.lay, buf.selection().0);
            edited(newline(buf, open))
        }
        EditKey::Tab if !ro => {
            // (a list item, or lines selected: indented; anywhere else four spaces typed)
            let (anchor, caret) = (buf.anchor(), buf.caret());
            let item = matches!(s.lay.paras[s.lay.para_of(caret)].fmt.block, Block::Item | Block::Task(_));
            if anchor == caret && !item {
                edited(buf.replace_selection(TAB))
            } else {
                let e = md_indent(buf.text(), anchor, caret, false);
                edited(apply_edits(buf, e))
            }
        }
        EditKey::Outdent if !ro => {
            let e = md_indent(buf.text(), buf.anchor(), buf.caret(), true);
            edited(apply_edits(buf, e))
        }
        EditKey::Bold | EditKey::Italic if !ro => {
            let e = md_emphasis(buf.text(), buf.anchor(), buf.caret(), if key == EditKey::Bold { "**" } else { "*" });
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
    let open = fence_above(&d.view.lay, d.buf.selection().0);
    let before = d.buf.sel();
    d.buf.replace_selection(line);
    newline(&mut d.buf, open);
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
    let Some((off, to)) = md_toggle(&d.buf.text()[ps..pe]) else { return false };
    let to = if to == "x" && d.dialect == Dialect::Org { "X" } else { to };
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
        let sh = ViewShaper { dialect: Dialect::Md };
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
        let px = px_of(f.level);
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
        let sh = ViewShaper { dialect: Dialect::Md };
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
}
