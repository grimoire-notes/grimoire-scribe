//! The multi-line text engine of text notes (Rust only, issue #405, Phase 0): a UTF-8 buffer with a caret and a
//! selection, and its layout in visual lines. Nothing here draws or reads a key; the text note screen
//! (textnote.rs) does both, and the page text boxes of a later phase are meant to share this engine.
//!
//! - `TextBuf` holds the text (at most TEXT_MAX bytes), the caret and the selection's other end, both byte offsets
//!   at a character's first byte or the text's end, as the on-screen keyboard keeps its own (keyboard.rs). Every
//!   change goes through `replace_selection`, which also notes what changed (the damage) for the layout.
//! - `TextLayout` cuts each paragraph (the text between two line breaks) into visual lines with its own greedy
//!   wrapper, which returns byte spans. It is not font.rs's `font_wrap_lines`, which keeps at most 16 lines and
//!   balances a two-line text (a break would move as the next line fills). Widths come from a `Shaper`, so the
//!   tests measure with a fixed width per character and the screen with the fonts. A paragraph is laid out again
//!   only when its own text changed: an edit lays out the paragraphs it touched and moves the rest, so a key in a
//!   256 KiB note costs one paragraph's measuring.
//! - Moves that need the layout (Up and Down by visual line, Home and End of a visual line, a tap's place) are free
//!   functions over both.

/// The most a text holds, in bytes: what a text note may grow to (a file larger than this is not opened).
pub const TEXT_MAX: usize = 256 << 10;

/// The text, the caret and the selection. The caret and `anchor` are byte offsets on character boundaries; the
/// selection is the text between them.
#[derive(Clone, Debug, Default)]
pub struct TextBuf {
    text: String,
    caret: usize,
    anchor: usize,
    /// At a soft wrap one offset is both the end of a visual line and the start of the next: true shows the caret at
    /// the end of the first (End put it there), false at the start of the next. Any other move clears it.
    pub at_end: bool,
    /// The x that a run of Up and Down keeps through shorter lines (None: the caret's own x, taken at the first).
    pub goal_x: Option<i32>,
    /// What changed since the layout last read it: the bytes at the start and at the end that are as they were
    /// (None: nothing changed).
    damage: Option<(usize, usize)>,
    /// Edits so far: a caller that keeps what it drew compares it.
    pub edits: u64,
}

/// Whether c may be in a text: every character but the controls, with the line break and the tab kept.
fn keeps(c: char) -> bool {
    c == '\n' || c == '\t' || !c.is_control()
}

/// The start of the character before `pos` in s (0 at the start).
pub fn prev_char(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    while p > 0 {
        p -= 1;
        if s.is_char_boundary(p) {
            return p;
        }
    }
    0
}

/// The end of the character at `pos` in s (the text's end at the end).
pub fn next_char(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    if p >= s.len() {
        return s.len();
    }
    p += 1;
    while p < s.len() && !s.is_char_boundary(p) {
        p += 1;
    }
    p
}

/// `pos` moved back to a character boundary of s (and into it).
fn floor_char(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

/// A character a word is made of: a letter or a digit of any script (kana and kanji included), or the underscore.
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where Ctrl with Left goes from `pos`: back over what is not a word, then over the word before it.
pub fn word_left(s: &str, pos: usize) -> usize {
    let mut p = floor_char(s, pos);
    while p > 0 {
        let q = prev_char(s, p);
        if s[q..p].chars().next().is_some_and(word_char) {
            break;
        }
        p = q;
    }
    while p > 0 {
        let q = prev_char(s, p);
        if !s[q..p].chars().next().is_some_and(word_char) {
            break;
        }
        p = q;
    }
    p
}

/// Where Ctrl with Right goes from `pos`: over the rest of the word it is in (or the next one), then over what
/// follows it up to the next word.
pub fn word_right(s: &str, pos: usize) -> usize {
    let mut p = floor_char(s, pos);
    while p < s.len() && !s[p..].chars().next().is_some_and(word_char) {
        p = next_char(s, p);
    }
    while p < s.len() && s[p..].chars().next().is_some_and(word_char) {
        p = next_char(s, p);
    }
    p
}

impl TextBuf {
    /// A buffer holding `text` (control characters other than the line break and the tab left out, cut at
    /// TEXT_MAX between characters), the caret at its start.
    pub fn new(text: &str) -> TextBuf {
        let mut t: String = text.chars().filter(|&c| keeps(c)).collect();
        if t.len() > TEXT_MAX {
            let cut = floor_char(&t, TEXT_MAX);
            t.truncate(cut);
        }
        TextBuf { text: t, damage: Some((0, 0)), ..Default::default() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn len(&self) -> usize {
        self.text.len()
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// The selection as (start, end), start == end when nothing is selected.
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    /// The text selected ("" for none).
    pub fn selected(&self) -> &str {
        let (s, e) = self.selection();
        &self.text[s..e]
    }

    /// Puts the caret at `pos` (on a character boundary, inside the text); with `extend` the selection's other end
    /// stays where it was, else nothing is selected. It ends a run of Up and Down and shows the caret at the start
    /// of a visual line.
    pub fn set_caret(&mut self, pos: usize, extend: bool) {
        self.caret = floor_char(&self.text, pos);
        if !extend {
            self.anchor = self.caret;
        }
        self.at_end = false;
        self.goal_x = None;
    }

    /// The caret at `pos` as a layout's place gives it: at_end as it says.
    pub fn set_caret_at(&mut self, pos: usize, at_end: bool, extend: bool) {
        self.set_caret(pos, extend);
        self.at_end = at_end;
    }

    /// The whole text selected, the caret at its end.
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.at_end = false;
        self.goal_x = None;
    }

    /// The selection (or nothing, at the caret) replaced by `ins`, whose control characters other than the line
    /// break and the tab are left out. What would take the text past TEXT_MAX is cut between characters. The caret
    /// follows what was put in, with nothing selected. False when nothing changed.
    pub fn replace_selection(&mut self, ins: &str) -> bool {
        let (s, e) = self.selection();
        let mut add: String = ins.chars().filter(|&c| keeps(c)).collect();
        let room = TEXT_MAX.saturating_sub(self.text.len() - (e - s));
        if add.len() > room {
            let cut = floor_char(&add, room);
            add.truncate(cut);
        }
        if s == e && add.is_empty() {
            return false;
        }
        let old_len = self.text.len();
        self.text.replace_range(s..e, &add);
        // (what stayed: the bytes before s, and after e; merged with what changed before the layout read it)
        let tail = old_len - e;
        self.damage = Some(match self.damage {
            Some((p, t)) => (p.min(s), t.min(tail)),
            None => (s, tail),
        });
        self.caret = s + add.len();
        self.anchor = self.caret;
        self.at_end = false;
        self.goal_x = None;
        self.edits += 1;
        true
    }

    /// Backspace: the selection, else the character before the caret. False when nothing changed.
    pub fn backspace(&mut self) -> bool {
        if !self.has_selection() {
            if self.caret == 0 {
                return false;
            }
            self.anchor = prev_char(&self.text, self.caret);
        }
        self.replace_selection("")
    }

    /// Delete: the selection, else the character after the caret. False when nothing changed.
    pub fn delete_forward(&mut self) -> bool {
        if !self.has_selection() {
            if self.caret >= self.text.len() {
                return false;
            }
            self.anchor = next_char(&self.text, self.caret);
        }
        self.replace_selection("")
    }

    /// Ctrl with Backspace (with Delete: `forward`): the selection, else the word before (after) the caret.
    pub fn delete_word(&mut self, forward: bool) -> bool {
        if !self.has_selection() {
            self.anchor = if forward { word_right(&self.text, self.caret) } else { word_left(&self.text, self.caret) };
        }
        self.replace_selection("")
    }

    /// Left or Right by a character (by a word with `word`), selecting with `extend`. Without it, a selection
    /// collapses to its side first. False when the caret did not move and nothing was deselected.
    pub fn move_char(&mut self, left: bool, word: bool, extend: bool) -> bool {
        let (s, e) = self.selection();
        let to = if !extend && s != e && !word {
            if left {
                s
            } else {
                e
            }
        } else if word {
            if left {
                word_left(&self.text, self.caret)
            } else {
                word_right(&self.text, self.caret)
            }
        } else if left {
            prev_char(&self.text, self.caret)
        } else {
            next_char(&self.text, self.caret)
        };
        let before = (self.caret, self.anchor, self.at_end);
        self.set_caret(to, extend);
        before != (self.caret, self.anchor, self.at_end)
    }

    /// Ctrl with Home or End: the text's start or end.
    pub fn move_doc(&mut self, end: bool, extend: bool) -> bool {
        let before = (self.caret, self.anchor, self.at_end);
        self.set_caret(if end { self.text.len() } else { 0 }, extend);
        before != (self.caret, self.anchor, self.at_end)
    }

    /// What changed since this was last asked: the bytes at the start and at the end that are as they were. None
    /// when nothing changed.
    pub fn take_damage(&mut self) -> Option<(usize, usize)> {
        self.damage.take()
    }

    /// The whole text to be laid out again (a buffer the layout has not seen).
    pub fn damage_all(&mut self) {
        self.damage = Some((0, 0));
    }
}

/// What measures a paragraph for the layout: its format (from its text alone: a heading, a list item), the height of
/// its visual lines, the indent of its first and later lines, and the width of a part of it. Widths add: the width
/// of a..c is the width of a..b and b..c, so a line is measured once, part by part.
pub trait Shaper {
    type Fmt: Clone + PartialEq + std::fmt::Debug;
    /// The format of a paragraph (no line break in it).
    fn format(&self, para: &str) -> Self::Fmt;
    /// The height of each visual line of a paragraph of this format.
    fn line_h(&self, fmt: &Self::Fmt) -> i32;
    /// The indent of the paragraph's first visual line (`first`), or of every later one (a list item's hanging indent).
    fn indent(&self, para: &str, fmt: &Self::Fmt, first: bool) -> i32;
    /// The width of para[from..to] (character boundaries) in this format.
    fn width(&self, para: &str, fmt: &Self::Fmt, from: usize, to: usize) -> i32;
}

/// A paragraph laid out: where it is in the text (its line break, if any, is at `end`), its format, where each
/// visual line after the first starts (relative to `start`), and its place among the visual lines and in height.
#[derive(Clone, Debug, PartialEq)]
pub struct Para<F> {
    pub start: usize,
    pub end: usize,
    pub fmt: F,
    pub breaks: Vec<u32>,
    pub first_line: usize,
    pub y: i32,
    pub line_h: i32,
}

impl<F> Para<F> {
    /// How many visual lines it has (at least one: an empty paragraph has one, empty).
    pub fn lines(&self) -> usize {
        self.breaks.len() + 1
    }

    /// Visual line i's span, relative to start.
    pub fn span(&self, i: usize) -> (usize, usize) {
        let s = if i == 0 { 0 } else { self.breaks[i - 1] as usize };
        let e = if i < self.breaks.len() { self.breaks[i] as usize } else { self.end - self.start };
        (s, e)
    }
}

/// One visual line: its paragraph, its span in the text, its top and height, its indent, and whether it ends its
/// paragraph (a line break or the text's end follows; otherwise it was wrapped).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineRef {
    pub para: usize,
    pub index: usize,
    pub start: usize,
    pub end: usize,
    pub y: i32,
    pub h: i32,
    pub indent: i32,
    pub last: bool,
}

/// The text cut into visual lines at a width: every paragraph, each with its visual lines.
#[derive(Clone, Debug)]
pub struct TextLayout<F> {
    pub width: i32,
    pub paras: Vec<Para<F>>,
    /// visual lines in all, and the height of them all
    pub lines: usize,
    pub height: i32,
    /// the shaper's generation the layout was made with (a change of font or size lays it all out again)
    pub generation: u64,
    /// paragraphs laid out since the layout was made (a test's count of the work an edit costs)
    pub laid_out: usize,
}

impl<F> Default for TextLayout<F> {
    fn default() -> Self {
        TextLayout { width: 0, paras: Vec::new(), lines: 0, height: 0, generation: u64::MAX, laid_out: 0 }
    }
}

/// Where a line may end inside a paragraph: after a run of white space, and on either side of a wide character
/// (kana, kanji and the like, which have no space between words).
fn wide(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6)
}

/// The paragraph's break opportunities after `from`, in order, ending with its end.
fn next_break(p: &str, from: usize) -> usize {
    let mut it = p[from..].char_indices().peekable();
    let mut prev: Option<char> = None;
    while let Some((i, c)) = it.next() {
        let at = from + i;
        if let Some(q) = prev {
            // (after white space, before what is not; on either side of a wide character)
            if (q.is_whitespace() && !c.is_whitespace()) || ((wide(q) || wide(c)) && !c.is_whitespace()) {
                return at;
            }
        }
        prev = Some(c);
    }
    p.len()
}

/// The end of what is seen of p[from..to]: before its trailing white space.
fn seen_end(p: &str, from: usize, to: usize) -> usize {
    from + p[from..to].trim_end_matches(char::is_whitespace).len()
}

/// A word's seen part of more bytes than this, or than its line has pixels, is cut between characters as a word wider
/// than the line is, without being measured whole: what a note draws takes a pixel or more for each byte (but
/// characters that draw as nothing and marks drawn over a letter), and measuring a long word whole at each of its lines
/// made it cost its length once for every line it filled.
const LONG_WORD_BYTES: usize = 256;

/// A paragraph's visual lines at width `w` (the starts of the lines after the first, relative to it): greedily, as
/// many break opportunities on a line as fit, the white space at a line's end hanging past it. A word wider than a
/// whole line is cut between characters, at least one a line. Linear in the paragraph's length: each break
/// opportunity is found once (a long word is not scanned again for each of its lines), a word is measured at most at
/// the end of one line and the start of the next, and one longer than LONG_WORD_BYTES and its line's pixels not at all.
pub fn wrap<S: Shaper>(sh: &S, p: &str, fmt: &S::Fmt, w: i32) -> Vec<u32> {
    let mut breaks = Vec::new();
    let (first_indent, indent) = (sh.indent(p, fmt, true), sh.indent(p, fmt, false));
    // the segment from a position: the next break opportunity, and where what is seen of it ends; kept for the
    // positions before that break, which give the same (a word cut over many lines is scanned once)
    let mut kept: Option<(usize, usize, usize)> = None;
    let mut segment = |pos: usize| -> (usize, usize) {
        if let Some((from, nb, vis)) = kept {
            if from <= pos && pos < nb {
                return (nb, vis.max(pos));
            }
        }
        let nb = next_break(p, pos);
        let vis = seen_end(p, pos, nb);
        kept = Some((pos, nb, vis));
        (nb, vis)
    };
    let mut ls = 0usize;
    while ls < p.len() {
        let avail = (w - if breaks.is_empty() { first_indent } else { indent }).max(1);
        let longest = (avail as usize).max(LONG_WORD_BYTES);
        let mut pos = ls;
        let mut acc = 0i32; // the width of p[ls..pos], white space included
        let mut best: Option<usize> = None;
        while pos < p.len() {
            let (nb, vis) = segment(pos);
            if vis - pos > longest {
                break;
            }
            let seen = sh.width(p, fmt, pos, vis);
            if acc + seen <= avail {
                acc += seen + sh.width(p, fmt, vis, nb);
                best = Some(nb);
                pos = nb;
                continue;
            }
            break;
        }
        let end = match best {
            Some(b) => b,
            None => {
                // (the first word alone is too wide: as many of its characters as fit, at least one)
                let mut e = next_char(p, ls);
                let mut acc = sh.width(p, fmt, ls, e);
                while e < p.len() {
                    let n = next_char(p, e);
                    let cw = sh.width(p, fmt, e, n);
                    if acc + cw > avail {
                        break;
                    }
                    acc += cw;
                    e = n;
                }
                e
            }
        };
        if end >= p.len() {
            break;
        }
        breaks.push(end as u32);
        ls = end;
    }
    breaks
}

impl<F: Clone + PartialEq + std::fmt::Debug> TextLayout<F> {
    /// Lays out what changed in buf since the last call (all of it at another width or shaper generation, or on the
    /// first): the paragraphs the change touched are laid out again, those after it moved.
    pub fn sync<S: Shaper<Fmt = F>>(&mut self, buf: &mut TextBuf, sh: &S, width: i32, generation: u64) {
        let damage = buf.take_damage();
        let text = buf.text();
        if self.paras.is_empty() || width != self.width || generation != self.generation {
            self.width = width;
            self.generation = generation;
            self.paras = self.build(sh, text, 0, text.len());
            self.place(0);
            return;
        }
        let Some((prefix, tail)) = damage else { return };
        let old_len = self.paras.last().map_or(0, |p| p.end);
        let new_len = text.len();
        let old_end = old_len.saturating_sub(tail).max(prefix);
        // the paragraphs the change touched: from the one holding its start to the one holding its old end
        let i0 = self.paras.partition_point(|p| p.end < prefix).min(self.paras.len() - 1);
        let i1 = self.paras.partition_point(|p| p.end < old_end).min(self.paras.len() - 1);
        let from = self.paras[i0].start;
        let to_old = self.paras[i1].end;
        let delta = new_len as i64 - old_len as i64;
        let to_new = (to_old as i64 + delta) as usize;
        let fresh = self.build(sh, text, from, to_new);
        for p in self.paras[i1 + 1..].iter_mut() {
            p.start = (p.start as i64 + delta) as usize;
            p.end = (p.end as i64 + delta) as usize;
        }
        self.paras.splice(i0..=i1, fresh);
        self.place(i0);
    }

    /// The paragraphs of text[from..to] (from at a paragraph's start, to at one's end), laid out.
    fn build<S: Shaper<Fmt = F>>(&mut self, sh: &S, text: &str, from: usize, to: usize) -> Vec<Para<F>> {
        let mut out = Vec::new();
        let mut s = from;
        loop {
            let e = text[s..to].find('\n').map_or(to, |i| s + i);
            let p = &text[s..e];
            let fmt = sh.format(p);
            let breaks = wrap(sh, p, &fmt, self.width);
            let line_h = sh.line_h(&fmt).max(1);
            out.push(Para { start: s, end: e, fmt, breaks, first_line: 0, y: 0, line_h });
            self.laid_out += 1;
            if e >= to {
                break;
            }
            s = e + 1;
        }
        out
    }

    /// Each paragraph's first line and top again from paragraph i on.
    fn place(&mut self, i: usize) {
        let (mut line, mut y) = match i.checked_sub(1).and_then(|j| self.paras.get(j)) {
            Some(p) => (p.first_line + p.lines(), p.y + p.lines() as i32 * p.line_h),
            None => (0, 0),
        };
        for p in self.paras[i..].iter_mut() {
            p.first_line = line;
            p.y = y;
            line += p.lines();
            y += p.lines() as i32 * p.line_h;
        }
        self.lines = line;
        self.height = y;
    }

    /// Visual line g (clamped to the last).
    pub fn line<S: Shaper<Fmt = F>>(&self, sh: &S, text: &str, g: usize) -> LineRef {
        let g = g.min(self.lines.saturating_sub(1));
        let pi = self.paras.partition_point(|p| p.first_line + p.lines() <= g).min(self.paras.len().saturating_sub(1));
        let p = &self.paras[pi];
        let i = g - p.first_line;
        let (s, e) = p.span(i);
        LineRef {
            para: pi,
            index: i,
            start: p.start + s,
            end: p.start + e,
            y: p.y + i as i32 * p.line_h,
            h: p.line_h,
            indent: sh.indent(&text[p.start..p.end], &p.fmt, i == 0),
            last: i + 1 == p.lines(),
        }
    }

    /// The paragraph that holds offset `off` (its line break counts as its end).
    pub fn para_of(&self, off: usize) -> usize {
        self.paras.partition_point(|p| p.end < off).min(self.paras.len().saturating_sub(1))
    }

    /// The visual line the caret at `off` is shown on: at a soft wrap, the line it ends (`at_end`) or the next.
    pub fn line_of(&self, off: usize, at_end: bool) -> usize {
        if self.paras.is_empty() {
            return 0;
        }
        let p = &self.paras[self.para_of(off)];
        let rel = (off.max(p.start) - p.start) as u32;
        let mut i = p.breaks.partition_point(|&b| b <= rel);
        if at_end && i > 0 && p.breaks[i - 1] == rel {
            i -= 1;
        }
        p.first_line + i
    }

    /// The visual line at document height y (the first above it, the last below it).
    pub fn line_at_y(&self, y: i32) -> usize {
        if self.paras.is_empty() {
            return 0;
        }
        let pi = self.paras.partition_point(|p| p.y + p.lines() as i32 * p.line_h <= y).min(self.paras.len() - 1);
        let p = &self.paras[pi];
        let i = if y < p.y { 0 } else { ((y - p.y) / p.line_h) as usize };
        p.first_line + i.min(p.lines() - 1)
    }

    /// The x of the caret at `off` shown at_end as `line_of` says, from the text's left edge.
    pub fn x_of<S: Shaper<Fmt = F>>(&self, sh: &S, text: &str, off: usize, at_end: bool) -> i32 {
        if self.paras.is_empty() {
            return 0;
        }
        let l = self.line(sh, text, self.line_of(off, at_end));
        let p = &self.paras[l.para];
        let off = off.clamp(l.start, l.end);
        l.indent + sh.width(&text[p.start..p.end], &p.fmt, l.start - p.start, off - p.start)
    }

    /// The caret's place nearest x on visual line g: its offset, and whether it is shown at that line's end (the end
    /// of a wrapped line, which is the next line's start too).
    pub fn offset_at<S: Shaper<Fmt = F>>(&self, sh: &S, text: &str, g: usize, x: i32) -> (usize, bool) {
        if self.paras.is_empty() {
            return (0, false);
        }
        let l = self.line(sh, text, g);
        let p = &self.paras[l.para];
        let pt = &text[p.start..p.end];
        let (ls, le) = (l.start - p.start, l.end - p.start);
        let mut b = ls;
        let mut wb = l.indent;
        while b < le {
            let n = next_char(pt, b);
            let wn = l.indent + sh.width(pt, &p.fmt, ls, n);
            // (past the middle of a character: after it)
            if x < wb + (wn - wb) / 2 {
                break;
            }
            b = n;
            wb = wn;
        }
        (p.start + b, b == le && !l.last && le > ls)
    }
}

/// Up (or Down: `down`) by a visual line, keeping the x the run of them began at; selecting with `extend`. Up on the
/// first line goes to the text's start, Down on the last to its end. False when nothing moved.
pub fn move_line<S: Shaper>(buf: &mut TextBuf, lay: &TextLayout<S::Fmt>, sh: &S, down: bool, extend: bool) -> bool {
    let before = (buf.caret, buf.anchor, buf.at_end);
    let text = buf.text();
    let g = lay.line_of(buf.caret, buf.at_end);
    let x = buf.goal_x.unwrap_or_else(|| lay.x_of(sh, text, buf.caret, buf.at_end));
    if !down && g == 0 {
        buf.set_caret(0, extend);
    } else if down && g + 1 >= lay.lines {
        let n = buf.len();
        buf.set_caret(n, extend);
    } else {
        let (off, at_end) = lay.offset_at(sh, text, if down { g + 1 } else { g - 1 }, x);
        buf.set_caret_at(off, at_end, extend);
        buf.goal_x = Some(x);
    }
    before != (buf.caret, buf.anchor, buf.at_end)
}

/// Home (or End: `end`) of the caret's visual line, selecting with `extend`. End on a wrapped line puts the caret at
/// that line's end (at_end). False when nothing moved.
pub fn move_home_end<S: Shaper>(buf: &mut TextBuf, lay: &TextLayout<S::Fmt>, sh: &S, end: bool, extend: bool) -> bool {
    let before = (buf.caret, buf.anchor, buf.at_end);
    let l = lay.line(sh, buf.text(), lay.line_of(buf.caret, buf.at_end));
    if end {
        buf.set_caret_at(l.end, !l.last && l.end > l.start, extend);
    } else {
        buf.set_caret(l.start, extend);
    }
    before != (buf.caret, buf.anchor, buf.at_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ten pixels a character, twenty a wide one; a paragraph that starts with "- " hangs its later lines by 20.
    struct Mono;
    impl Shaper for Mono {
        type Fmt = bool;
        fn format(&self, para: &str) -> bool {
            para.starts_with("- ")
        }
        fn line_h(&self, _: &bool) -> i32 {
            20
        }
        fn indent(&self, _: &str, item: &bool, first: bool) -> i32 {
            if *item && !first {
                20
            } else {
                0
            }
        }
        fn width(&self, p: &str, _: &bool, from: usize, to: usize) -> i32 {
            p[from..to].chars().map(|c| if wide(c) { 20 } else { 10 }).sum()
        }
    }

    fn laid(text: &str, w: i32) -> (TextBuf, TextLayout<bool>) {
        let mut b = TextBuf::new(text);
        let mut l = TextLayout::default();
        l.sync(&mut b, &Mono, w, 1);
        (b, l)
    }

    fn lines(b: &TextBuf, l: &TextLayout<bool>) -> Vec<String> {
        (0..l.lines).map(|g| {
            let r = l.line(&Mono, b.text(), g);
            b.text()[r.start..r.end].to_string()
        }).collect()
    }

    #[test]
    fn words_wrap_greedily_and_spaces_hang() {
        let (b, l) = laid("the quick brown fox jumps", 100);
        assert_eq!(lines(&b, &l), ["the quick ", "brown fox ", "jumps"]);
        // ten characters fit exactly; the space after them hangs past the edge
        let (b, l) = laid("abcdefghij klm", 100);
        assert_eq!(lines(&b, &l), ["abcdefghij ", "klm"]);
        assert_eq!(l.height, 40);
    }

    #[test]
    fn a_word_wider_than_the_line_is_cut_between_characters() {
        let (b, l) = laid("abcdefghijklmnopqrstuvwxyz end", 100);
        assert_eq!(lines(&b, &l), ["abcdefghij", "klmnopqrst", "uvwxyz end"]);
        // at a width under one character, one a line
        let (b, l) = laid("abc", 5);
        assert_eq!(lines(&b, &l), ["a", "b", "c"]);
    }

    #[test]
    fn kana_breaks_between_characters_and_utf8_stays_whole() {
        let (b, l) = laid("ひらがなとカタカナ", 100);
        // five wide characters (100 px) a line, never a byte of one cut
        assert_eq!(lines(&b, &l), ["ひらがなと", "カタカナ"]);
        let (b, l) = laid("café crème brûlée", 100);
        assert_eq!(lines(&b, &l), ["café crème ", "brûlée"]);
        let (b, l) = laid("crème brûlée", 50);
        assert_eq!(lines(&b, &l), ["crème ", "brûlé", "e"]);
    }

    #[test]
    fn paragraphs_and_empty_lines_each_have_a_line() {
        let (b, l) = laid("one\n\ntwo\n", 100);
        assert_eq!(l.paras.len(), 4);
        assert_eq!(lines(&b, &l), ["one", "", "two", ""]);
        let (b, l) = laid("", 100);
        assert_eq!(lines(&b, &l), [""]);
        assert_eq!(l.lines, 1);
    }

    #[test]
    fn a_list_item_hangs_its_later_lines() {
        let (b, l) = laid("- one two three four", 100);
        assert_eq!(lines(&b, &l), ["- one two ", "three ", "four"]);
        assert_eq!(l.line(&Mono, b.text(), 1).indent, 20);
        assert_eq!(l.x_of(&Mono, b.text(), b.text().find("three").unwrap(), false), 20);
    }

    #[test]
    fn typing_inserts_at_the_caret_and_backspace_takes_whole_characters() {
        let mut b = TextBuf::new("ab");
        b.set_caret(1, false);
        assert!(b.replace_selection("é"));
        assert_eq!((b.text(), b.caret()), ("aéb", 3));
        assert!(b.backspace());
        assert_eq!((b.text(), b.caret()), ("ab", 1));
        b.set_caret(2, false);
        b.replace_selection("かな");
        assert_eq!(b.text(), "abかな");
        assert!(b.backspace());
        assert_eq!(b.text(), "abか");
        assert!(b.backspace() && b.backspace() && b.backspace());
        assert!(!b.backspace());
        assert_eq!(b.text(), "");
    }

    #[test]
    fn delete_takes_the_next_character_and_the_selection() {
        let mut b = TextBuf::new("añb");
        b.set_caret(1, false);
        assert!(b.delete_forward());
        assert_eq!(b.text(), "ab");
        b.set_caret(2, false);
        assert!(!b.delete_forward());
        b.select_all();
        assert_eq!(b.selected(), "ab");
        assert!(b.delete_forward());
        assert_eq!(b.text(), "");
    }

    #[test]
    fn control_characters_are_left_out_but_breaks_and_tabs_kept() {
        let mut b = TextBuf::new("a\u{7}b\r\nc\td");
        assert_eq!(b.text(), "ab\nc\td");
        b.set_caret(b.len(), false);
        b.replace_selection("\u{1b}x\ny");
        assert_eq!(b.text(), "ab\nc\tdx\ny");
        assert!(!b.replace_selection("\u{0}"));
    }

    #[test]
    fn the_text_never_grows_past_its_cap() {
        let mut b = TextBuf::new(&"a".repeat(TEXT_MAX - 1));
        b.set_caret(b.len(), false);
        // a two-byte character does not fit in the one byte left: nothing is put in
        assert!(!b.replace_selection("é"));
        assert!(b.replace_selection("xyz"));
        assert_eq!(b.len(), TEXT_MAX);
        assert!(b.text().ends_with('x'));
        // a file larger than the cap is cut between characters
        let big = "é".repeat(TEXT_MAX);
        assert!(TextBuf::new(&big).len() <= TEXT_MAX);
        assert!(TextBuf::new(&big).text().chars().all(|c| c == 'é'));
    }

    #[test]
    fn shift_selects_and_a_plain_move_collapses_the_selection() {
        let mut b = TextBuf::new("hello");
        b.set_caret(1, false);
        assert!(b.move_char(false, false, true));
        assert!(b.move_char(false, false, true));
        assert_eq!(b.selected(), "el");
        // Left without Shift: to the selection's start
        assert!(b.move_char(true, false, false));
        assert_eq!((b.caret(), b.has_selection()), (1, false));
        b.set_caret(4, true);
        assert_eq!(b.selected(), "ell");
        assert!(b.replace_selection("ipp"));
        assert_eq!(b.text(), "hippo");
    }

    #[test]
    fn word_moves_skip_words_and_what_is_between_them() {
        let s = "one, two  three";
        assert_eq!(word_right(s, 0), 3);
        assert_eq!(word_right(s, 3), 8);
        assert_eq!(word_left(s, s.len()), 10);
        assert_eq!(word_left(s, 10), 5);
        assert_eq!(word_left(s, 5), 0);
        // kana run as one word, punctuation not
        let k = "かな、カナ";
        assert_eq!(word_right(k, 0), "かな".len());
        assert_eq!(word_left(k, k.len()), "かな、".len());
        let mut b = TextBuf::new("one two");
        b.set_caret(7, false);
        assert!(b.delete_word(false));
        assert_eq!(b.text(), "one ");
    }

    #[test]
    fn up_and_down_keep_their_x_through_short_lines() {
        let (mut b, l) = laid("abcdefgh\nab\nabcdefgh", 100);
        b.set_caret(6, false); // after "abcdef": x 60
        assert!(move_line(&mut b, &l, &Mono, true, false));
        assert_eq!(b.caret(), 11); // the end of "ab"
        assert!(move_line(&mut b, &l, &Mono, true, false));
        assert_eq!(b.caret(), 12 + 6); // x 60 again on the third line
        assert!(move_line(&mut b, &l, &Mono, true, false));
        assert_eq!(b.caret(), b.len()); // Down on the last line: the end
        assert!(move_line(&mut b, &l, &Mono, false, false));
        assert_eq!(b.caret(), 11); // x 80 (the end's) on "ab": its end
        assert!(move_line(&mut b, &l, &Mono, false, false));
        assert_eq!(b.caret(), 8); // x 80 kept: after "abcdefgh"
        assert!(move_line(&mut b, &l, &Mono, false, false));
        assert_eq!(b.caret(), 0); // Up on the first line: the start
        assert!(!move_line(&mut b, &l, &Mono, false, false));
    }

    #[test]
    fn down_selects_with_shift_across_wrapped_lines() {
        let (mut b, l) = laid("the quick brown fox", 100);
        b.set_caret(4, false);
        assert!(move_line(&mut b, &l, &Mono, true, true));
        assert_eq!(b.selected(), "quick brow");
    }

    #[test]
    fn end_of_a_wrapped_line_stays_on_it_and_home_goes_back() {
        let (mut b, l) = laid("the quick brown", 100);
        b.set_caret(2, false);
        assert!(move_home_end(&mut b, &l, &Mono, true, false));
        assert_eq!((b.caret(), b.at_end), (10, true));
        assert_eq!(l.line_of(b.caret(), b.at_end), 0);
        assert_eq!(l.x_of(&Mono, b.text(), b.caret(), b.at_end), 100);
        // the same offset at the start of the next line once the caret moves on
        assert_eq!(l.line_of(10, false), 1);
        assert!(move_home_end(&mut b, &l, &Mono, false, false));
        assert_eq!(b.caret(), 0);
        // on the last line, End is the paragraph's end
        b.set_caret(12, false);
        move_home_end(&mut b, &l, &Mono, true, false);
        assert_eq!((b.caret(), b.at_end), (15, false));
    }

    #[test]
    fn a_tap_finds_the_nearest_boundary() {
        let (b, l) = laid("abcdef\nxyz", 100);
        assert_eq!(l.offset_at(&Mono, b.text(), 0, 0), (0, false));
        assert_eq!(l.offset_at(&Mono, b.text(), 0, 14), (1, false));
        assert_eq!(l.offset_at(&Mono, b.text(), 0, 16), (2, false));
        assert_eq!(l.offset_at(&Mono, b.text(), 0, 999), (6, false));
        assert_eq!(l.offset_at(&Mono, b.text(), 1, 999), (10, false));
        // past a wrapped line's end: its end, shown there
        let (b, l) = laid("the quick brown", 100);
        assert_eq!(l.offset_at(&Mono, b.text(), 0, 999), (10, true));
        assert_eq!(l.line_at_y(25), 1);
        assert_eq!(l.line_at_y(-5), 0);
        assert_eq!(l.line_at_y(999), 1);
        // a kana line: boundaries 20 px apart
        let (b, l) = laid("かなカナ", 100);
        assert_eq!(l.offset_at(&Mono, b.text(), 0, 31), ("かな".len(), false));
        assert_eq!(l.x_of(&Mono, b.text(), "かな".len(), false), 40);
    }

    // An edit lays out only the paragraphs it touched, and what it gives is what a layout made from scratch gives.
    #[test]
    fn an_edit_lays_out_its_paragraphs_alone_and_matches_a_fresh_layout() {
        let mut text = String::new();
        for i in 0..200 {
            text.push_str(&format!("paragraph {i} with some words in it to wrap\n"));
        }
        let mut b = TextBuf::new(&text);
        let mut l = TextLayout::default();
        l.sync(&mut b, &Mono, 120, 1);
        let mut seed = 7u32;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 8) as usize % n.max(1)
        };
        for step in 0..300 {
            let at = rnd(b.len() + 1);
            b.set_caret(at, false);
            let before = l.laid_out;
            match step % 5 {
                0 => {
                    b.replace_selection("x");
                }
                1 => {
                    b.replace_selection("\n");
                }
                2 => {
                    b.backspace();
                }
                3 => {
                    let to = (at + rnd(80)).min(b.len());
                    b.set_caret(to, true);
                    b.replace_selection("joined ");
                }
                _ => {
                    b.replace_selection("かな ");
                    b.delete_forward();
                }
            }
            l.sync(&mut b, &Mono, 120, 1);
            assert!(l.laid_out - before <= 4, "step {step}: {} paragraphs laid out", l.laid_out - before);
            let mut fresh = TextBuf::new(b.text());
            let mut f = TextLayout::default();
            f.sync(&mut fresh, &Mono, 120, 1);
            assert_eq!(l.paras, f.paras, "step {step}");
            assert_eq!((l.lines, l.height), (f.lines, f.height));
        }
        // several edits before one sync: still one layout's worth
        b.set_caret(10, false);
        b.replace_selection("a");
        b.set_caret(b.len() - 5, false);
        b.replace_selection("b");
        l.sync(&mut b, &Mono, 120, 1);
        let mut fresh = TextBuf::new(b.text());
        let mut f = TextLayout::default();
        f.sync(&mut fresh, &Mono, 120, 1);
        assert_eq!(l.paras, f.paras);
    }

    /// Mono, counting what it measures: a byte for each byte of a width asked, and one more for the asking.
    struct Counted(std::cell::Cell<usize>);
    impl Shaper for Counted {
        type Fmt = bool;
        fn format(&self, p: &str) -> bool {
            Mono.format(p)
        }
        fn line_h(&self, f: &bool) -> i32 {
            Mono.line_h(f)
        }
        fn indent(&self, p: &str, f: &bool, first: bool) -> i32 {
            Mono.indent(p, f, first)
        }
        fn width(&self, p: &str, f: &bool, from: usize, to: usize) -> i32 {
            self.0.set(self.0.get() + (to - from) + 1);
            Mono.width(p, f, from, to)
        }
    }

    // Wrapping is linear in a paragraph's length, at open and at each key: one paragraph of words as long as a text
    // may be, one unbroken word as long, and a word with as much white space after it, each laid out measuring a few
    // times its length in bytes (a long word was measured again, and scanned to its end, for each of its lines), with
    // the lines it had; and a key typed in the middle lays it out again for as little, as a layout from scratch would.
    #[test]
    fn wrapping_is_linear_in_a_paragraphs_length() {
        let n = TEXT_MAX - 64;
        let words = "word ".repeat(n / 5);
        let long = "a".repeat(n);
        let spaced = format!("{}{}b", "a".repeat(n / 2), " ".repeat(n / 2));
        let t = std::time::Instant::now();
        for (name, text) in [("words", &words), ("one word", &long), ("a word and its white space", &spaced)] {
            let sh = Counted(Default::default());
            let mut b = TextBuf::new(text);
            let mut l = TextLayout::default();
            l.sync(&mut b, &sh, 100, 1);
            assert!(sh.0.get() <= 4 * text.len(), "{name}: {} bytes measured for {}", sh.0.get(), text.len());
            // ten characters a line, the white space after the last of the word hanging and "b" on its own line
            let br = &l.paras[0].breaks;
            let cut = if name == "a word and its white space" { br.len() - 1 } else { br.len() };
            assert!(br[..cut].iter().enumerate().all(|(k, &x)| x as usize == 10 * (k + 1)), "{name}");
            if cut < br.len() {
                assert_eq!(br[cut] as usize, text.len() - 1);
            }
            // a key in the middle
            b.set_caret(text.len() / 2, false);
            assert!(b.replace_selection("x"));
            sh.0.set(0);
            l.sync(&mut b, &sh, 100, 1);
            assert!(sh.0.get() <= 4 * text.len(), "{name}, a key: {} bytes measured", sh.0.get());
            let mut fresh = TextBuf::new(b.text());
            let mut f = TextLayout::default();
            f.sync(&mut fresh, &Mono, 100, 1);
            assert_eq!(l.paras, f.paras, "{name}");
        }
        assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }

    #[test]
    fn another_width_or_generation_lays_it_all_out_again() {
        let (mut b, mut l) = laid("the quick brown fox jumps", 100);
        assert_eq!(l.lines, 3);
        l.sync(&mut b, &Mono, 300, 1);
        assert_eq!(l.lines, 1);
        let n = l.laid_out;
        l.sync(&mut b, &Mono, 300, 2);
        assert_eq!(l.laid_out, n + 1);
        // nothing changed: nothing laid out
        l.sync(&mut b, &Mono, 300, 2);
        assert_eq!(l.laid_out, n + 1);
    }
}
