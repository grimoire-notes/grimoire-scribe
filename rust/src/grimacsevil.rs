//! Grimacs's evil mode (Rust only, Grimacs, issue #492): vim's keys on a toggle, as Doom Emacs has them
//! (docs/GRIMACS.md, "Evil mode"). M-x evil-mode and SPC t e turn it on and off; grimacs.ini keeps `evil=1`.
//!
//! - States: normal (each buffer shown starts in it), insert (every key types and every Emacs binding works, as with
//!   evil off) and visual (`v` by character, `V` by line). Esc, C-[ and C-g go back to normal.
//! - The core is pure: evil_parse reads the keys typed so far as a command (`[count] [operator [count]] motion`, a
//!   text object, or a key of its own), evil_exec runs it on a TextDoc. The host part at the end is what grimacs.rs
//!   and grimacscmd.rs call: the keys, the chips, the leader, `:`, `/` and `?`.
//! - One unnamed register, also put on the keyboard's clipboard (as M-w); a clipboard that differs from it (M-w,
//!   another screen's copy) is what `p` puts in. `.` repeats the last change with what was typed in insert state
//!   after it; a change and its typing are one undo step.
//! - Lines are the text's lines (between line breaks), not the visual lines a long one wraps to.

use crate::grimacs::{self as g, cur, echo, st, Ask, Kind};
use crate::grimacscmd as cmd;
use crate::grimacskeys::{chord_held, Cmd};
use crate::grimacsmini::{mini_filter, Cand};
use crate::prelude::*;
use crate::textedit::{next_char, prev_char};
use crate::textview::*;

/// The keys typed in insert state kept for `.` (past it the rest is not repeated).
const INSERT_KEYS_MAX: usize = 4096;

/// Evil's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Normal,
    Insert,
    Visual,
}

/// A motion: where the cursor goes, and how an operator takes the text it moves over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Down,
    Up,
    /// w, b, e (true: W, B, E)
    Word(bool),
    Back(bool),
    End(bool),
    LineStart,
    FirstNonBlank,
    LineEnd,
    /// gg and G (a count: that line)
    Top,
    Bottom,
    /// f, F, t, T and the character
    Find(u8, char),
    /// ; and , (reversed)
    Again(bool),
    /// %
    Match,
    ParaNext,
    ParaPrev,
    /// C-d, C-u
    HalfDown,
    HalfUp,
    /// H, M, L
    ScreenTop,
    ScreenMid,
    ScreenBot,
    /// RET and +, -
    NextLine,
    PrevLine,
    /// n and N (reversed), * and # (backwards)
    SearchNext(bool),
    Star(bool),
}

/// A text object: a word (true: a WORD), a quoted string, a bracketed one (its open and close), a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obj {
    Word(bool),
    Quote(char),
    Pair(char, char),
    Para,
}

/// An operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
}

/// What an operator takes: a motion's text, a text object (inner, around), or whole lines (dd, cc, yy, >>, <<).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Motion(Motion),
    Inner(Obj),
    Around(Obj),
    Lines,
}

/// What a command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Move(Motion),
    Operate(Op, Target),
    Replace(char),
    Join,
    Case,
    /// p, P (before)
    Paste(bool),
    Undo,
    Redo,
    Repeat,
    /// i, a, I, A, o, O
    Insert(u8),
    /// v, V (by line)
    Visual(bool),
    /// visual's operators (true: by line, as X, D, Y, C, S), ~ and o
    VisOp(Op, bool),
    VisCase,
    VisSwap,
    /// the host's: / and ?, :, SPC
    Search(bool),
    Ex,
    Leader,
}

/// A command and its count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub count: Option<usize>,
    pub act: Act,
}

/// What the keys typed so far are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parse {
    Wait,
    Bad,
    Done(Command),
}

/// What a command did, for the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    None,
    Moved,
    Edited,
    Undone,
    /// a search found nothing
    NotFound,
    Search(bool),
    Ex,
    Leader,
}

/// The lines on screen, for H, M, L, C-d and C-u: the first's and the last's starts, and half the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub top: usize,
    pub bot: usize,
    pub half: usize,
}

impl Default for View {
    fn default() -> View {
        View { top: 0, bot: usize::MAX, half: 10 }
    }
}

/// Evil mode's state (GrimacsState.evil).
#[derive(Clone, Debug, Default)]
pub struct Evil {
    pub on: bool,
    pub state: State,
    /// the keys of a command not complete yet
    pub keys: Vec<String>,
    /// visual: where it started, the cursor, by lines
    pub vstart: usize,
    pub vcur: usize,
    pub vlines: bool,
    /// the unnamed register, and whether it holds lines
    pub reg: String,
    pub reg_lines: bool,
    /// the last f, F, t or T, and the last search (backwards)
    pub find: Option<(u8, char)>,
    pub search: Option<(String, bool)>,
    /// the column j and k keep (usize::MAX: the line's end, after $), and where the cursor was left with it (moved
    /// since by anything else, a tap, C-n, a search: the column starts again from there)
    pub col: Option<usize>,
    pub col_at: usize,
    /// the last change (`.`) and the keys typed in insert state after it
    pub last: Option<(Command, Vec<EditKey>)>,
    /// insert state: the command that entered it, its count, the keys typed, the undo stamp it started at
    pub rec: Option<Command>,
    pub ins: Vec<EditKey>,
    pub ins_count: usize,
    pub ins_mark: u64,
    /// the clipboard as the host read it (p and P), and what a delete or a yank puts on it
    pub clip: String,
    pub clip_out: Option<String>,
    /// what the `:` line's candidates are now (0 none, 1 files, 2 buffers)
    pub ex_cands: u8,
    /// the command a held key runs again (a move, x, X, u, C-r, `.`), set as it ran
    pub repeat: Option<Command>,
}

impl Evil {
    /// A buffer shown: normal state, nothing pending.
    pub fn shown(&mut self) {
        self.state = State::Normal;
        self.keys.clear();
        self.rec = None;
        self.ins.clear();
        self.col = None;
    }
}

// ---- the text's lines and characters ----

fn ch(t: &str, p: usize) -> char {
    t[p..].chars().next().unwrap_or('\n')
}

/// The start of the line holding p.
fn ls(t: &str, p: usize) -> usize {
    t[..p].rfind('\n').map_or(0, |i| i + 1)
}

/// The end of the line holding p (its line break, or the text's end).
fn le(t: &str, p: usize) -> usize {
    t[p..].find('\n').map_or(t.len(), |i| p + i)
}

/// The end of the line holding p with its line break.
fn le_nl(t: &str, p: usize) -> usize {
    let e = le(t, p);
    if e < t.len() {
        e + 1
    } else {
        e
    }
}

/// The line's first character that is not a space or a tab (its end when there is none).
fn fnb(t: &str, p: usize) -> usize {
    let s = ls(t, p);
    let e = le(t, s);
    s + t[s..e].len() - t[s..e].trim_start_matches([' ', '\t']).len()
}

/// The place of the line's last character (its start when it is empty).
fn last_of(t: &str, p: usize) -> usize {
    let s = ls(t, p);
    let e = le(t, s);
    if e > s {
        prev_char(t, e)
    } else {
        s
    }
}

/// p put on a character, as normal state's cursor is (never on a line's break unless the line is empty).
fn clamp(t: &str, p: usize) -> usize {
    let p = p.min(t.len());
    p.min(last_of(t, p))
}

/// The line (from 0) p is on.
fn line_no(t: &str, p: usize) -> usize {
    t.as_bytes()[..p].iter().filter(|&&b| b == b'\n').count()
}

/// The last line: a final line break ends the last line, as a file's does, and starts none.
fn max_line(t: &str) -> usize {
    let n = line_no(t, t.len());
    if n > 0 && t.ends_with('\n') {
        n - 1
    } else {
        n
    }
}

/// Line n's start (the last line's past it).
fn line_at(t: &str, n: usize) -> usize {
    let n = n.min(max_line(t));
    if n == 0 {
        return 0;
    }
    t.match_indices('\n').nth(n - 1).map_or(0, |(i, _)| i + 1)
}

/// p's column, in characters.
fn col_of(t: &str, p: usize) -> usize {
    t[ls(t, p)..p].chars().count()
}

/// The place `col` characters into the line starting at s, never past its last character.
fn at_col(t: &str, s: usize, col: usize) -> usize {
    let e = le(t, s);
    let (mut q, mut k) = (s, 0);
    while k < col && q < e {
        let r = next_char(t, q);
        if r >= e {
            break;
        }
        q = r;
        k += 1;
    }
    q
}

/// A character's class for words: 0 blank, 1 a word's (a letter, a digit, `_`; any non-blank for a WORD), 2 other.
fn class(c: char, big: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big || c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

/// An empty line starts at p.
fn empty_at(t: &str, p: usize) -> bool {
    p < t.len() && t.as_bytes()[p] == b'\n' && (p == 0 || t.as_bytes()[p - 1] == b'\n')
}

/// w: the next word's start (an empty line is one).
fn word_fwd(t: &str, p: usize, big: bool) -> usize {
    let n = t.len();
    if p >= n {
        return n;
    }
    let mut q = p;
    let c0 = class(ch(t, q), big);
    if c0 != 0 {
        while q < n && class(ch(t, q), big) == c0 {
            q = next_char(t, q);
        }
    }
    while q < n && class(ch(t, q), big) == 0 {
        if q != p && empty_at(t, q) {
            return q;
        }
        q = next_char(t, q);
    }
    q
}

/// b: the start of the word before p (or of the one p is inside).
fn word_back(t: &str, p: usize, big: bool) -> usize {
    let mut q = p;
    while q > 0 {
        let r = prev_char(t, q);
        if class(ch(t, r), big) != 0 {
            break;
        }
        if empty_at(t, r) {
            return r;
        }
        q = r;
    }
    if q == 0 {
        return 0;
    }
    let c0 = class(ch(t, prev_char(t, q)), big);
    while q > 0 && class(ch(t, prev_char(t, q)), big) == c0 {
        q = prev_char(t, q);
    }
    q
}

/// e: the end of the word after p (or of the one p is inside, when not at its end).
fn word_end(t: &str, p: usize, big: bool) -> usize {
    let n = t.len();
    let mut q = if p < n { next_char(t, p) } else { p };
    while q < n && class(ch(t, q), big) == 0 {
        q = next_char(t, q);
    }
    if q >= n {
        return p;
    }
    let c0 = class(ch(t, q), big);
    while next_char(t, q) < n && class(ch(t, next_char(t, q)), big) == c0 {
        q = next_char(t, q);
    }
    q
}

/// The end (its last character) of the word p is in: cw's.
fn word_here_end(t: &str, p: usize, big: bool) -> usize {
    let c0 = class(ch(t, p), big);
    let mut q = p;
    while next_char(t, q) < t.len() && class(ch(t, next_char(t, q)), big) == c0 {
        q = next_char(t, q);
    }
    q
}

/// f, F, t, T from p on its line, the nth time; `again` (; and ,) starts t and T a character further.
fn find_char(t: &str, p: usize, k: u8, c: char, n: usize, again: bool) -> Option<usize> {
    let (s, e) = (ls(t, p), le(t, p));
    let fwd = k == b'f' || k == b't';
    let till = k == b't' || k == b'T';
    let mut q = p;
    if again && till {
        q = if fwd { next_char(t, q).min(e) } else { prev_char(t, q).max(s) };
    }
    for _ in 0..n {
        loop {
            if fwd {
                if q >= e {
                    return None;
                }
                q = next_char(t, q);
                if q >= e {
                    return None;
                }
            } else {
                if q <= s {
                    return None;
                }
                q = prev_char(t, q);
            }
            if ch(t, q) == c {
                break;
            }
        }
    }
    Some(match (till, fwd) {
        (false, _) => q,
        (true, true) => prev_char(t, q),
        (true, false) => next_char(t, q),
    })
}

/// %: the bracket matching the first of ()[]{} at or after p on its line.
fn match_pair(t: &str, p: usize) -> Option<usize> {
    let e = le(t, p);
    let b = t[p..e].find(['(', ')', '[', ']', '{', '}']).map(|i| p + i)?;
    let c = ch(t, b);
    let (open, close, fwd) = match c {
        '(' => ('(', ')', true),
        '[' => ('[', ']', true),
        '{' => ('{', '}', true),
        ')' => ('(', ')', false),
        ']' => ('[', ']', false),
        _ => ('{', '}', false),
    };
    if fwd {
        close_of(t, b, open, close)
    } else {
        open_of(t, b, open, close)
    }
}

/// The close matching the open at `o`.
fn close_of(t: &str, o: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in t[o..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(o + i);
            }
        }
    }
    None
}

/// The open matching the close at `c0` (or the open around p when c0 is no close: open_around).
fn open_of(t: &str, c0: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in t[..c0].char_indices().rev() {
        if c == close {
            depth += 1;
        } else if c == open {
            if depth == 0 {
                return Some(i);
            }
            depth -= 1;
        }
    }
    None
}

/// } and {: the next (previous) empty line after (before) the paragraph, or the text's end (start).
fn para_next(t: &str, p: usize) -> usize {
    let mut s = ls(t, p);
    let mut seen = false;
    loop {
        let e = le(t, s);
        if e == s && s < t.len() {
            if seen {
                return s;
            }
        } else {
            seen = true;
        }
        if e >= t.len() {
            return t.len();
        }
        s = e + 1;
    }
}

fn para_prev(t: &str, p: usize) -> usize {
    let mut s = ls(t, p);
    let mut seen = false;
    loop {
        if le(t, s) == s {
            if seen {
                return s;
            }
        } else {
            seen = true;
        }
        if s == 0 {
            return 0;
        }
        s = ls(t, s - 1);
    }
}

/// The word (letters, digits and `_`) at or after p on its line: * and #'s.
fn word_at(t: &str, p: usize) -> Option<(usize, usize)> {
    let e = le(t, p);
    let mut a = p;
    while a < e && class(ch(t, a), false) != 1 {
        a = next_char(t, a);
    }
    if a >= e {
        return None;
    }
    while a > 0 && class(ch(t, prev_char(t, a)), false) == 1 {
        a = prev_char(t, a);
    }
    let mut b = a;
    while b < e && class(ch(t, b), false) == 1 {
        b = next_char(t, b);
    }
    Some((a, b))
}

/// The search's next match from p (backwards with `back`, round past either end): its start. `whole`: only where
/// it is a whole word.
fn search_from(d: &mut TextDoc, q: &str, p: usize, back: bool, whole: bool) -> Option<usize> {
    let mut at = p;
    for _ in 0..64 {
        let s0 = if back { at } else { next_char(d.buf.text(), at).min(d.buf.len()) };
        let (m, _, n) = textdoc_seek(d, q, s0, s0, if back { Seek::Prev } else { Seek::Typed })?;
        let t = d.buf.text();
        let end = m + q.len();
        let edge = |i: usize| i == 0 || i >= t.len() || class(ch(t, i), false) != 1;
        let before = m == 0 || class(ch(t, prev_char(t, m)), false) != 1;
        if !whole || (before && edge(end)) || n == 1 {
            return Some(m);
        }
        at = m;
    }
    None
}

// ---- parsing ----

/// The character a chord types (SPC a space), for f, t and r.
fn ch1(k: &str) -> Option<char> {
    if k == "SPC" {
        return Some(' ');
    }
    let mut it = k.chars();
    let c = it.next()?;
    it.next().is_none().then_some(c)
}

/// A count at keys[i..] (its first digit not 0, which is a motion).
fn count_at(keys: &[String], i: &mut usize) -> Option<usize> {
    let mut n: Option<usize> = None;
    while let Some(d) = keys.get(*i).and_then(|k| ch1(k)).and_then(|c| c.to_digit(10)) {
        if d == 0 && n.is_none() {
            break;
        }
        n = Some((n.unwrap_or(0) * 10 + d as usize).min(99_999));
        *i += 1;
    }
    n
}

fn mul(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (None, None) => None,
        (a, b) => Some((a.unwrap_or(1) * b.unwrap_or(1)).min(99_999)),
    }
}

/// A motion at keys[i..]: Ok(None) while it needs more keys, Err for none.
fn motion_at(keys: &[String], i: &mut usize) -> Result<Option<Motion>, ()> {
    use Motion::*;
    let Some(k) = keys.get(*i) else { return Ok(None) };
    *i += 1;
    Ok(Some(match k.as_str() {
        "h" | "<left>" | "DEL" => Left,
        "l" | "<right>" => Right,
        "j" | "<down>" => Down,
        "k" | "<up>" => Up,
        "w" => Word(false),
        "W" => Word(true),
        "b" => Back(false),
        "B" => Back(true),
        "e" => End(false),
        "E" => End(true),
        "0" | "<home>" => LineStart,
        "^" => FirstNonBlank,
        "$" | "<end>" => LineEnd,
        "G" => Bottom,
        "%" => Match,
        "}" => ParaNext,
        "{" => ParaPrev,
        "C-d" => HalfDown,
        "C-u" => HalfUp,
        "H" => ScreenTop,
        "M" => ScreenMid,
        "L" => ScreenBot,
        "RET" | "+" => NextLine,
        "-" => PrevLine,
        ";" => Again(false),
        "," => Again(true),
        "n" => SearchNext(false),
        "N" => SearchNext(true),
        "*" => Star(false),
        "#" => Star(true),
        "g" | "f" | "F" | "t" | "T" => {
            let Some(k2) = keys.get(*i) else { return Ok(None) };
            *i += 1;
            match (k.as_str(), ch1(k2)) {
                ("g", _) if k2 == "g" => Top,
                ("g", _) | (_, None) => return Err(()),
                (_, Some(c)) => Find(k.as_bytes()[0], c),
            }
        }
        _ => return Err(()),
    }))
}

fn obj_of(k: &str) -> Option<Obj> {
    Some(match k {
        "w" => Obj::Word(false),
        "W" => Obj::Word(true),
        "\"" | "'" | "`" => Obj::Quote(k.chars().next()?),
        "(" | ")" | "b" => Obj::Pair('(', ')'),
        "[" | "]" => Obj::Pair('[', ']'),
        "{" | "}" | "B" => Obj::Pair('{', '}'),
        "<" | ">" => Obj::Pair('<', '>'),
        "p" => Obj::Para,
        _ => return None,
    })
}

/// The keys typed so far (chords as grimacskeys names them) read as a command, in visual state with `visual`.
pub fn evil_parse(keys: &[String], visual: bool) -> Parse {
    let mut i = 0;
    let c1 = count_at(keys, &mut i);
    let Some(k) = keys.get(i).map(|k| k.as_str()) else { return Parse::Wait };
    let done = |count, act| Parse::Done(Command { count, act });
    if visual {
        let a = match k {
            "d" | "x" => Some(Act::VisOp(Op::Delete, false)),
            "X" | "D" => Some(Act::VisOp(Op::Delete, true)),
            "c" | "s" => Some(Act::VisOp(Op::Change, false)),
            "C" | "S" => Some(Act::VisOp(Op::Change, true)),
            "y" => Some(Act::VisOp(Op::Yank, false)),
            "Y" => Some(Act::VisOp(Op::Yank, true)),
            ">" => Some(Act::VisOp(Op::Indent, true)),
            "<" => Some(Act::VisOp(Op::Outdent, true)),
            "~" => Some(Act::VisCase),
            "o" => Some(Act::VisSwap),
            _ => None,
        };
        if let Some(a) = a {
            return done(c1, a);
        }
    }
    let op = match k {
        "d" => Some(Op::Delete),
        "c" => Some(Op::Change),
        "y" => Some(Op::Yank),
        ">" => Some(Op::Indent),
        "<" => Some(Op::Outdent),
        _ => None,
    };
    if let Some(op) = op {
        let mut j = i + 1;
        let c2 = count_at(keys, &mut j);
        let count = mul(c1, c2);
        let Some(k2) = keys.get(j).map(|k| k.as_str()) else { return Parse::Wait };
        if k2 == k {
            return done(count, Act::Operate(op, Target::Lines));
        }
        if k2 == "i" || k2 == "a" {
            let Some(k3) = keys.get(j + 1) else { return Parse::Wait };
            return match obj_of(k3) {
                Some(o) => done(count, Act::Operate(op, if k2 == "i" { Target::Inner(o) } else { Target::Around(o) })),
                None => Parse::Bad,
            };
        }
        return match motion_at(keys, &mut j) {
            Ok(Some(m)) => done(count, Act::Operate(op, Target::Motion(m))),
            Ok(None) => Parse::Wait,
            Err(()) => Parse::Bad,
        };
    }
    let act = match k {
        "x" | "<deletechar>" => Act::Operate(Op::Delete, Target::Motion(Motion::Right)),
        "X" => Act::Operate(Op::Delete, Target::Motion(Motion::Left)),
        "s" => Act::Operate(Op::Change, Target::Motion(Motion::Right)),
        "S" => Act::Operate(Op::Change, Target::Lines),
        "D" => Act::Operate(Op::Delete, Target::Motion(Motion::LineEnd)),
        "C" => Act::Operate(Op::Change, Target::Motion(Motion::LineEnd)),
        "Y" => Act::Operate(Op::Yank, Target::Motion(Motion::LineEnd)),
        "J" => Act::Join,
        "~" => Act::Case,
        "p" => Act::Paste(false),
        "P" => Act::Paste(true),
        "u" => Act::Undo,
        "C-r" => Act::Redo,
        "." => Act::Repeat,
        "i" | "a" | "I" | "A" | "o" | "O" => Act::Insert(k.as_bytes()[0]),
        "v" => Act::Visual(false),
        "V" => Act::Visual(true),
        "/" => Act::Search(false),
        "?" => Act::Search(true),
        ":" => Act::Ex,
        "SPC" => Act::Leader,
        "r" => match keys.get(i + 1) {
            None => return Parse::Wait,
            Some(k2) => match ch1(k2) {
                Some(c) => Act::Replace(c),
                None => return Parse::Bad,
            },
        },
        _ => {
            let mut j = i;
            return match motion_at(keys, &mut j) {
                Ok(Some(m)) => done(c1, Act::Move(m)),
                Ok(None) => Parse::Wait,
                Err(()) => Parse::Bad,
            };
        }
    };
    done(c1, act)
}

/// Whether a command changes the text (refused in a read-only buffer).
pub fn evil_changes(c: &Command) -> bool {
    match c.act {
        Act::Operate(op, _) | Act::VisOp(op, _) => op != Op::Yank,
        Act::Replace(_) | Act::Join | Act::Case | Act::Paste(_) | Act::Undo | Act::Redo | Act::Repeat | Act::Insert(_) | Act::VisCase => true,
        _ => false,
    }
}

// ---- motions and objects ----

/// How an operator takes a motion's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Excl,
    Incl,
    Line,
}

/// Where motion `m` goes from p, and how an operator (`op`) takes it. None when it cannot move.
fn motion(ev: &mut Evil, d: &mut TextDoc, m: Motion, p: usize, count: Option<usize>, v: View, op: bool) -> Option<(usize, Span)> {
    use Motion::*;
    let n = count.unwrap_or(1).max(1);
    match m {
        SearchNext(rev) => {
            let (q, back) = ev.search.clone()?;
            let mut at = p;
            for _ in 0..n {
                at = search_from(d, &q, at, back != rev, false)?;
            }
            return Some((at, Span::Excl));
        }
        Star(back) => {
            let (a, b) = word_at(d.buf.text(), p)?;
            let w = d.buf.text()[a..b].to_string();
            ev.search = Some((w.clone(), back));
            let mut at = if back { a } else { a.max(p) };
            for _ in 0..n {
                at = search_from(d, &w, at, back, true)?;
            }
            return Some((at, Span::Excl));
        }
        _ => {}
    }
    let t = d.buf.text();
    let (s, e) = (ls(t, p), le(t, p));
    let lines = |ev: &mut Evil, down: bool, k: usize| -> Option<(usize, Span)> {
        let l = line_no(t, p);
        let to = if down { (l + k).min(max_line(t)) } else { l.saturating_sub(k) };
        if to == l {
            return None;
        }
        let col = *ev.col.get_or_insert_with(|| col_of(t, p));
        Some((at_col(t, line_at(t, to), col), Span::Line))
    };
    let r = match m {
        Left => {
            let mut q = p;
            for _ in 0..n {
                if q > s {
                    q = prev_char(t, q);
                }
            }
            (q, Span::Excl)
        }
        Right => {
            let mut q = p;
            for _ in 0..n {
                if q < e && (op || next_char(t, q) < e) {
                    q = next_char(t, q);
                }
            }
            (q, Span::Excl)
        }
        Down => return lines(ev, true, n),
        Up => return lines(ev, false, n),
        HalfDown => return lines(ev, true, v.half.max(1)),
        HalfUp => return lines(ev, false, v.half.max(1)),
        Word(big) => {
            let mut q = p;
            for k in 0..n {
                let from = q;
                q = word_fwd(t, q, big);
                // (an operator's last word at a line's end ends there, not at the next line's first word)
                if op && k + 1 == n && line_no(t, q) > line_no(t, from) {
                    let fe = le(t, from);
                    q = if fe > from { fe } else { (from + 1).min(t.len()) };
                }
            }
            (q, Span::Excl)
        }
        Back(big) => {
            let mut q = p;
            for _ in 0..n {
                q = word_back(t, q, big);
            }
            (q, Span::Excl)
        }
        End(big) => {
            let mut q = p;
            for _ in 0..n {
                q = word_end(t, q, big);
            }
            (q, Span::Incl)
        }
        LineStart => (s, Span::Excl),
        FirstNonBlank => (fnb(t, p), Span::Excl),
        LineEnd => {
            let l = line_at(t, line_no(t, p) + n - 1);
            ev.col = Some(usize::MAX);
            if le(t, l) == l {
                (l, Span::Excl)
            } else {
                (last_of(t, l), Span::Incl)
            }
        }
        Top | Bottom => {
            let l = match (m, count) {
                (_, Some(c)) => c.max(1) - 1,
                (Top, None) => 0,
                _ => max_line(t),
            };
            (fnb(t, line_at(t, l)), Span::Line)
        }
        Find(k, c) => {
            ev.find = Some((k, c));
            let q = find_char(t, p, k, c, n, false)?;
            (q, if k == b'f' || k == b't' { Span::Incl } else { Span::Excl })
        }
        Again(rev) => {
            let (k, c) = ev.find?;
            let k = if rev { k ^ 0x20 } else { k };
            let q = find_char(t, p, k, c, n, true)?;
            (q, if k == b'f' || k == b't' { Span::Incl } else { Span::Excl })
        }
        Match => (match_pair(t, p)?, Span::Incl),
        ParaNext | ParaPrev => {
            let mut q = p;
            for _ in 0..n {
                q = if m == ParaNext { para_next(t, q) } else { para_prev(t, q) };
            }
            (q, Span::Excl)
        }
        ScreenTop | ScreenMid | ScreenBot => {
            let (a, b) = (line_no(t, v.top.min(t.len())), line_no(t, v.bot.min(t.len())));
            let l = match m {
                ScreenTop => (a + n - 1).min(b),
                ScreenMid => (a + b) / 2,
                _ => b.saturating_sub(n - 1).max(a),
            };
            (fnb(t, line_at(t, l)), Span::Line)
        }
        NextLine | PrevLine => {
            let l = line_no(t, p);
            let to = if m == NextLine { (l + n).min(max_line(t)) } else { l.saturating_sub(n) };
            if to == l {
                return None;
            }
            (fnb(t, line_at(t, to)), Span::Line)
        }
        SearchNext(_) | Star(_) => return None,
    };
    Some(r)
}

/// An operator's text from p to a motion's q: [from, to) and whether it is whole lines. An exclusive motion that
/// ends at a line's start from a line above ends at that line's end instead, and from at or before its line's first
/// non-blank takes whole lines (vim's rule).
fn range(t: &str, p: usize, q: usize, kind: Span) -> (usize, usize, bool) {
    let (a, b) = (p.min(q), p.max(q));
    match kind {
        Span::Line => (ls(t, a), le_nl(t, b), true),
        Span::Incl => (a, if b < t.len() { next_char(t, b) } else { b }, false),
        Span::Excl => {
            if b > a && b == ls(t, b) && line_no(t, a) < line_no(t, b) {
                if a <= fnb(t, a) {
                    return (ls(t, a), b, true);
                }
                return (a, b - 1, false);
            }
            (a, b, false)
        }
    }
}

/// Blanks after b on its line taken in (an `a` object's), else those before a.
fn with_blanks(t: &str, a: usize, b: usize) -> (usize, usize) {
    let e = le(t, b);
    let mut y = b;
    while y < e && matches!(ch(t, y), ' ' | '\t') {
        y += 1;
    }
    if y > b {
        return (a, y);
    }
    let s = ls(t, a);
    let mut x = a;
    while x > s && matches!(ch(t, x - 1), ' ' | '\t') {
        x -= 1;
    }
    (x, b)
}

/// A text object around p: [from, to) and whether it is whole lines. None when there is none here.
fn object(t: &str, p: usize, o: Obj, inner: bool, n: usize) -> Option<(usize, usize, bool)> {
    let (s, e) = (ls(t, p), le(t, p));
    match o {
        Obj::Word(big) => {
            if p >= e {
                return None;
            }
            let run = |q: usize| -> usize {
                let c0 = class(ch(t, q), big);
                let mut r = q;
                while r < e && class(ch(t, r), big) == c0 {
                    r = next_char(t, r);
                }
                r
            };
            let c0 = class(ch(t, p), big);
            let mut a = p;
            while a > s && class(ch(t, prev_char(t, a)), big) == c0 {
                a = prev_char(t, a);
            }
            let mut b = run(p);
            for _ in 1..n {
                if b < e {
                    b = run(b);
                }
            }
            if inner {
                return Some((a, b, false));
            }
            if c0 == 0 {
                let b = if b < e { run(b) } else { b };
                return Some((a, b, false));
            }
            let (x, y) = with_blanks(t, a, b);
            Some((x, y, false))
        }
        Obj::Quote(q) => {
            let mut at: Vec<usize> = Vec::new();
            let mut prev = '\0';
            for (i, c) in t[s..e].char_indices() {
                if c == q && prev != '\\' {
                    at.push(s + i);
                }
                prev = c;
            }
            // (on a quote, the pairs counted from the line's start; else the quotes either side of p, or the first
            // pair after it)
            let before = at.iter().rev().find(|&&i| i < p).copied();
            let after = at.iter().find(|&&i| i > p).copied();
            let (a, b) = match (at.contains(&p), before, after) {
                (false, Some(a), Some(b)) => (a, b),
                _ => {
                    let w = at.chunks_exact(2).find(|w| w[0] <= p && p <= w[1]).or_else(|| at.chunks_exact(2).find(|w| w[0] > p))?;
                    (w[0], w[1])
                }
            };
            if inner {
                return Some((a + 1, b, false));
            }
            let (x, y) = with_blanks(t, a, b + 1);
            Some((x, y, false))
        }
        Obj::Pair(open, close) => {
            let c = ch(t, p);
            let mut o = if c == open {
                p
            } else if c == close {
                open_of(t, p, open, close)?
            } else {
                open_of(t, p, open, close)?
            };
            for _ in 1..n {
                o = open_of(t, o, open, close)?;
            }
            let cl = close_of(t, o, open, close)?;
            if !inner {
                return Some((o, cl + 1, false));
            }
            let mut a = o + 1;
            if t[a..cl].starts_with('\n') {
                a += 1;
            }
            let mut b = cl;
            if let Some(nl) = t[a..cl].rfind('\n').map(|i| a + i) {
                if t[nl + 1..cl].trim_matches([' ', '\t']).is_empty() {
                    b = nl + 1;
                }
            }
            Some((a, b.max(a), false))
        }
        Obj::Para => {
            let blank = |x: usize| le(t, x) == x;
            let kind = blank(s);
            let mut a = s;
            while a > 0 && blank(ls(t, a - 1)) == kind {
                a = ls(t, a - 1);
            }
            let mut b = le_nl(t, s);
            while b < t.len() && blank(b) == kind {
                b = le_nl(t, b);
            }
            if !inner {
                if b < t.len() {
                    while b < t.len() && blank(b) != kind {
                        b = le_nl(t, b);
                    }
                } else {
                    while a > 0 && blank(ls(t, a - 1)) != kind {
                        a = ls(t, a - 1);
                    }
                }
            }
            Some((a, b, true))
        }
    }
}

// ---- running a command ----

/// The register set (and the clipboard with it).
fn set_reg(ev: &mut Evil, s: String, lines: bool) {
    ev.clip_out = Some(s.clone());
    ev.reg = s;
    ev.reg_lines = lines;
}

/// The caret put at p alone, the undo step typing was making ended. True when it moved.
fn put(d: &mut TextDoc, p: usize) -> bool {
    let was = d.buf.sel();
    d.buf.set_caret(p, false);
    d.hist.seal();
    was != d.buf.sel()
}

/// Insert state entered at p by `c` (None: the chip's), the undo stamp `mark` its step's start.
fn enter_insert(ev: &mut Evil, d: &mut TextDoc, p: usize, c: Option<Command>, mark: u64) {
    put(d, p);
    ev.state = State::Insert;
    ev.rec = c;
    ev.ins.clear();
    // (an operator's count was its motion's)
    ev.ins_count = c.filter(|c| matches!(c.act, Act::Insert(_))).and_then(|c| c.count).unwrap_or(1).clamp(1, 999);
    ev.ins_mark = mark;
    ev.col = None;
}

/// The line break and the indent `o` and `O` put in: the current line's indent.
fn open_line(d: &mut TextDoc, above: bool, t0: u32) {
    let t = d.buf.text();
    let p = d.buf.caret();
    let (s, e) = (ls(t, p), le(t, p));
    let ind = t[s..fnb(t, p)].to_string();
    if above {
        textdoc_replace(d, s, s, &format!("{ind}\n"), t0);
        d.buf.set_caret(s + ind.len(), false);
    } else {
        textdoc_replace(d, e, e, &format!("\n{ind}"), t0);
    }
}

/// Keys typed in insert state made again (`.`, a count).
fn replay(d: &mut TextDoc, keys: &[EditKey], t: u32) {
    for &k in keys {
        textdoc_apply(d, k, t);
    }
}

/// Insert state left: a count's copies made, the change and its typing joined into one undo step and kept for `.`,
/// the cursor back on the last character typed.
pub fn evil_leave_insert(ev: &mut Evil, d: &mut TextDoc, t: u32) {
    if ev.state != State::Insert {
        return;
    }
    let keys = std::mem::take(&mut ev.ins);
    if let Some(c) = ev.rec {
        for _ in 1..ev.ins_count {
            if let Act::Insert(k @ (b'o' | b'O')) = c.act {
                open_line(d, k == b'O', t);
            }
            replay(d, &keys, t);
        }
    }
    d.hist.join_since(ev.ins_mark);
    if let Some(c) = ev.rec.take() {
        ev.last = Some((c, keys));
    }
    ev.state = State::Normal;
    let text = d.buf.text();
    let p = d.buf.caret();
    let q = if p > ls(text, p) { prev_char(text, p) } else { p };
    put(d, clamp(text, q));
    ev.col = None;
}

/// Visual state's text: by character the cursor's character included, by line whole lines.
fn visual_range(t: &str, a: usize, b: usize, lines: bool) -> (usize, usize) {
    let (x, y) = (a.min(b), a.max(b));
    if lines {
        (ls(t, x), le_nl(t, y))
    } else {
        (x, if y < t.len() { next_char(t, y) } else { y })
    }
}

/// Visual state's text shown as the buffer's selection, its caret at the cursor's end.
fn show_visual(ev: &Evil, d: &mut TextDoc) {
    let (x, y) = visual_range(d.buf.text(), ev.vstart, ev.vcur, ev.vlines);
    if ev.vcur >= ev.vstart {
        d.buf.set_caret(x, false);
        d.buf.set_caret(y, true);
    } else {
        d.buf.set_caret(y, false);
        d.buf.set_caret(x, true);
    }
}

/// Visual state left, the cursor where it was.
fn leave_visual(ev: &mut Evil, d: &mut TextDoc) {
    ev.state = State::Normal;
    let p = clamp(d.buf.text(), ev.vcur);
    put(d, p);
}

/// The case of each letter in [from, to) turned.
fn toggle_case(d: &mut TextDoc, from: usize, to: usize, t: u32) -> bool {
    let s: String = d.buf.text()[from..to]
        .chars()
        .flat_map(|c| -> Vec<char> {
            if c.is_lowercase() {
                c.to_uppercase().collect()
            } else {
                c.to_lowercase().collect()
            }
        })
        .collect();
    textdoc_replace(d, from, to, &s, t)
}

/// An operator on [from, to) (`lines`: whole lines) from the cursor at p.
fn apply_op(ev: &mut Evil, d: &mut TextDoc, op: Op, from: usize, to: usize, lines: bool, p: usize, mark: u64, c: Option<Command>, t: u32) -> Out {
    let text = d.buf.text();
    let mut reg = text[from..to].to_string();
    if lines && !reg.ends_with('\n') {
        reg.push('\n');
    }
    match op {
        Op::Yank => {
            set_reg(ev, reg, lines);
            let q = if lines { if from < ls(text, p) { from } else { p } } else { from.min(p) };
            let q = clamp(d.buf.text(), q);
            if put(d, q) {
                Out::Moved
            } else {
                Out::None
            }
        }
        Op::Delete => {
            let mut a = from;
            if lines && !text[from..to].ends_with('\n') && a > 0 {
                // (the last line: the line break before it goes with it)
                a -= 1;
            }
            if a >= to {
                return Out::None;
            }
            set_reg(ev, reg, lines);
            if !textdoc_replace(d, a, to, "", t) {
                return Out::None;
            }
            let t2 = d.buf.text();
            let mut q = a.min(t2.len());
            if lines {
                if q == t2.len() && q > 0 && t2.ends_with('\n') {
                    q -= 1;
                }
                q = fnb(t2, q);
            }
            put(d, clamp(t2, q));
            Out::Edited
        }
        Op::Change => {
            let (a, b) = if lines {
                let b = if text[from..to].ends_with('\n') { to - 1 } else { to };
                (fnb(text, from).min(b), b)
            } else {
                (from, to)
            };
            set_reg(ev, reg, lines);
            let edited = a < b && textdoc_replace(d, a, b, "", t);
            enter_insert(ev, d, a, c, mark);
            if edited {
                Out::Edited
            } else {
                Out::Moved
            }
        }
        Op::Indent | Op::Outdent => {
            let unit = if d.dialect == Dialect::Org { crate::orgline::ORG_INDENT } else { crate::notemd::INDENT };
            let last = if to > from { prev_char(text, to) } else { from };
            let levels = c.map_or(1, |c| if matches!(c.act, Act::VisOp(..)) { c.count.unwrap_or(1) } else { 1 }).min(16);
            let mut did = false;
            for _ in 0..levels {
                let text = d.buf.text();
                let last = last.min(text.len());
                let Some(e) = crate::notemd::md_indent_by(text, from, last.max(from), op == Op::Outdent, unit) else { break };
                let edits: Vec<TextEdit> = e.edits.iter().map(|x| TextEdit { at: x.at, del: x.del, ins: x.ins.to_string() }).collect();
                did |= textdoc_edits(d, &edits, t);
            }
            let q = fnb(d.buf.text(), from.min(d.buf.len()));
            put(d, q);
            if did {
                Out::Edited
            } else {
                Out::None
            }
        }
    }
}

/// A command run on `d` (the host checked that a change may be made), with the screen's lines `v` at `t`.
pub fn evil_exec(ev: &mut Evil, d: &mut TextDoc, c: Command, v: View, t: u32) -> Out {
    let mark = d.hist.stamp();
    let out = if ev.state == State::Visual { visual_exec(ev, d, c, v, mark, t) } else { normal_exec(ev, d, c, v, mark, t) };
    if ev.state != State::Insert {
        d.hist.join_since(mark);
    }
    ev.col_at = d.buf.caret();
    out
}

fn normal_exec(ev: &mut Evil, d: &mut TextDoc, c: Command, v: View, mark: u64, t: u32) -> Out {
    let n = c.count.unwrap_or(1).max(1);
    let c0 = d.buf.caret();
    let collapsed = d.buf.has_selection() && put(d, c0);
    let p = clamp(d.buf.text(), d.buf.caret());
    if c0 != ev.col_at || !matches!(c.act, Act::Move(Motion::Down | Motion::Up | Motion::HalfDown | Motion::HalfUp)) {
        ev.col = None;
    }
    let out = match c.act {
        Act::Move(m) => match motion(ev, d, m, p, c.count, v, false) {
            Some((q, _)) => {
                let q = clamp(d.buf.text(), q);
                if put(d, q) {
                    Out::Moved
                } else {
                    Out::None
                }
            }
            None if matches!(m, Motion::SearchNext(_) | Motion::Star(_)) => Out::NotFound,
            None => Out::None,
        },
        Act::Operate(op, tg) => {
            let t0 = d.buf.text();
            let r = match tg {
                Target::Lines => {
                    let l = line_no(t0, p);
                    let last = (l + n - 1).min(max_line(t0));
                    Some((line_at(t0, l), le_nl(t0, line_at(t0, last)), true))
                }
                Target::Inner(o) | Target::Around(o) => object(t0, p, o, matches!(tg, Target::Inner(_)), n),
                Target::Motion(m) => {
                    if op == Op::Change && matches!(m, Motion::Word(_)) && class(ch(t0, p), false) != 0 && p < le(t0, p) {
                        // (cw changes to the word's end, as ce)
                        let big = m == Motion::Word(true);
                        let mut q = word_here_end(t0, p, big);
                        for _ in 1..n {
                            q = word_end(t0, q, big);
                        }
                        Some(range(t0, p, q, Span::Incl))
                    } else {
                        motion(ev, d, m, p, c.count, v, true).map(|(q, k)| range(d.buf.text(), p, q, k))
                    }
                }
            };
            match r {
                Some((a, b, lines)) => apply_op(ev, d, op, a, b, lines, p, mark, Some(c), t),
                None => Out::None,
            }
        }
        Act::Replace(r) => {
            let t0 = d.buf.text();
            let e = le(t0, p);
            let mut q = p;
            for _ in 0..n {
                if q >= e {
                    return Out::None;
                }
                q = next_char(t0, q);
            }
            let s: String = std::iter::repeat_n(r, n).collect();
            if !textdoc_replace(d, p, q, &s, t) {
                return Out::None;
            }
            let end = p + s.len();
            put(d, prev_char(d.buf.text(), end));
            Out::Edited
        }
        Act::Join => {
            let mut did = false;
            for _ in 0..n.max(2) - 1 {
                let t0 = d.buf.text();
                let e = le(t0, d.buf.caret());
                if e >= t0.len() {
                    break;
                }
                let mut r = e + 1;
                while r < t0.len() && matches!(ch(t0, r), ' ' | '\t') {
                    r += 1;
                }
                let sep = if le(t0, r) == r || t0[..e].ends_with([' ', '\t']) || t0[r..].starts_with(')') || e == ls(t0, e) { "" } else { " " };
                if textdoc_replace(d, e, r, sep, t) {
                    did = true;
                    put(d, e);
                }
            }
            if did {
                Out::Edited
            } else {
                Out::None
            }
        }
        Act::Case => {
            let t0 = d.buf.text();
            let e = le(t0, p);
            let mut q = p;
            for _ in 0..n {
                if q < e {
                    q = next_char(t0, q);
                }
            }
            if q == p || !toggle_case(d, p, q, t) {
                return Out::None;
            }
            let q = clamp(d.buf.text(), q.min(d.buf.len()));
            put(d, q);
            Out::Edited
        }
        Act::Paste(before) => {
            let (s, lines) = if !ev.clip.is_empty() && ev.clip != ev.reg { (ev.clip.clone(), false) } else { (ev.reg.clone(), ev.reg_lines) };
            if s.is_empty() {
                return Out::None;
            }
            let t0 = d.buf.text();
            let body = s.repeat(n);
            if lines {
                let e = le(t0, p);
                let (at, ins, first) = if before {
                    (ls(t0, p), body, ls(t0, p))
                } else if e < t0.len() {
                    (e + 1, body, e + 1)
                } else {
                    (e, format!("\n{}", body.strip_suffix('\n').unwrap_or(&body)), e + 1)
                };
                if !textdoc_replace(d, at, at, &ins, t) {
                    return Out::None;
                }
                let q = fnb(d.buf.text(), first.min(d.buf.len()));
                put(d, q);
            } else {
                let at = if before || p >= le(t0, p) { p } else { next_char(t0, p) };
                if !textdoc_replace(d, at, at, &body, t) {
                    return Out::None;
                }
                let end = d.buf.caret();
                put(d, prev_char(d.buf.text(), end).max(at));
            }
            Out::Edited
        }
        Act::Undo | Act::Redo => {
            let mut did = false;
            for _ in 0..n {
                let ok = if c.act == Act::Undo { d.hist.undo(&mut d.buf) } else { d.hist.redo(&mut d.buf) };
                if !ok {
                    break;
                }
                did = true;
            }
            let a = d.buf.selection().0;
            put(d, clamp(d.buf.text(), a));
            if did {
                Out::Undone
            } else {
                Out::None
            }
        }
        Act::Repeat => {
            let Some((mut rc, keys)) = ev.last.clone() else { return Out::None };
            if c.count.is_some() {
                rc.count = c.count;
            }
            let out = normal_exec(ev, d, rc, v, mark, t);
            if ev.state == State::Insert {
                replay(d, &keys, t);
                ev.ins = keys;
                evil_leave_insert(ev, d, t);
                return Out::Edited;
            }
            return out;
        }
        Act::Insert(k) => {
            let t0 = d.buf.text();
            let (s, e) = (ls(t0, p), le(t0, p));
            match k {
                b'o' | b'O' => {
                    put(d, p);
                    open_line(d, k == b'O', t);
                    let q = d.buf.caret();
                    enter_insert(ev, d, q, Some(c), mark);
                    return Out::Edited;
                }
                _ => {
                    let q = match k {
                        b'a' if p < e => next_char(t0, p),
                        b'I' => fnb(t0, s),
                        b'A' => e,
                        _ => p,
                    };
                    enter_insert(ev, d, q, Some(c), mark);
                    return Out::Moved;
                }
            }
        }
        Act::Visual(lines) => {
            ev.state = State::Visual;
            ev.vstart = p;
            ev.vcur = p;
            ev.vlines = lines;
            show_visual(ev, d);
            return Out::Moved;
        }
        Act::Search(back) => return Out::Search(back),
        Act::Ex => return Out::Ex,
        Act::Leader => return Out::Leader,
        Act::VisOp(..) | Act::VisCase | Act::VisSwap => Out::None,
    };
    if evil_changes(&c) && ev.state == State::Normal && out == Out::Edited && !matches!(c.act, Act::Undo | Act::Redo) {
        ev.last = Some((c, Vec::new()));
    }
    if out == Out::None && collapsed {
        return Out::Moved;
    }
    out
}

fn visual_exec(ev: &mut Evil, d: &mut TextDoc, c: Command, v: View, mark: u64, t: u32) -> Out {
    let text = d.buf.text();
    let (a, b) = visual_range(text, ev.vstart, ev.vcur, ev.vlines);
    match c.act {
        Act::Move(m) => {
            let Some((q, _)) = motion(ev, d, m, ev.vcur, c.count, v, false) else { return Out::None };
            if !matches!(m, Motion::Down | Motion::Up | Motion::HalfDown | Motion::HalfUp | Motion::LineEnd) {
                ev.col = None;
            }
            ev.vcur = clamp(d.buf.text(), q);
            show_visual(ev, d);
            Out::Moved
        }
        Act::Visual(lines) => {
            if lines == ev.vlines {
                leave_visual(ev, d);
            } else {
                ev.vlines = lines;
                show_visual(ev, d);
            }
            Out::Moved
        }
        Act::VisSwap => {
            std::mem::swap(&mut ev.vstart, &mut ev.vcur);
            show_visual(ev, d);
            Out::Moved
        }
        Act::VisOp(op, force) => {
            let lines = ev.vlines || force;
            let (a, b) = visual_range(text, ev.vstart, ev.vcur, lines);
            let p = ev.vstart.min(ev.vcur);
            ev.state = State::Normal;
            put(d, p);
            let out = apply_op(ev, d, op, a, b, lines, p, mark, Some(c), t);
            if out == Out::None {
                return Out::Moved;
            }
            out
        }
        Act::VisCase => {
            ev.state = State::Normal;
            let did = toggle_case(d, a, b, t);
            put(d, clamp(d.buf.text(), a));
            if did {
                Out::Edited
            } else {
                Out::Moved
            }
        }
        Act::Search(back) => {
            leave_visual(ev, d);
            Out::Search(back)
        }
        Act::Ex => {
            leave_visual(ev, d);
            Out::Ex
        }
        Act::Leader => Out::Leader,
        _ => Out::None,
    }
}

/// Esc's: insert or visual state left (true), else false.
pub fn evil_escape(ev: &mut Evil, d: &mut TextDoc, t: u32) -> bool {
    ev.keys.clear();
    match ev.state {
        State::Insert => evil_leave_insert(ev, d, t),
        State::Visual => leave_visual(ev, d),
        State::Normal => return false,
    }
    true
}

/// The keys of a pending command: `key` added, the command run when complete (by `run`) or dropped when it is
/// none. Pure, for the tests and the host: returns the command when one is complete.
pub fn evil_push(ev: &mut Evil, key: &str) -> Option<Command> {
    ev.keys.push(key.to_string());
    match evil_parse(&ev.keys, ev.state == State::Visual) {
        Parse::Wait => None,
        Parse::Bad => {
            ev.keys.clear();
            None
        }
        Parse::Done(c) => {
            ev.keys.clear();
            Some(c)
        }
    }
}

/// What `:` was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ex {
    Nothing,
    Write,
    Quit,
    WriteQuit,
    QuitForce,
    Edit(String),
    Buffer(String),
    Line(usize),
    Unknown(String),
}

/// The `:` line read: w, q, wq, x, q!, e <file>, b <buffer>, a line's number.
pub fn ex_parse(s: &str) -> Ex {
    let s = s.trim().trim_start_matches(':').trim();
    let (c, arg) = s.split_once(' ').map_or((s, ""), |(c, a)| (c, a.trim()));
    match c {
        "" => Ex::Nothing,
        "w" | "write" if arg.is_empty() => Ex::Write,
        "q" | "quit" if arg.is_empty() => Ex::Quit,
        "wq" | "x" | "xit" | "exit" if arg.is_empty() => Ex::WriteQuit,
        "q!" | "quit!" if arg.is_empty() => Ex::QuitForce,
        "e" | "edit" => Ex::Edit(arg.to_string()),
        "b" | "buffer" => Ex::Buffer(arg.to_string()),
        _ if arg.is_empty() && c.bytes().all(|b| b.is_ascii_digit()) => Ex::Line(c.parse().unwrap_or(usize::MAX)),
        _ => Ex::Unknown(s.to_string()),
    }
}

/// The mode line's tag for the state (`<N> `), empty with evil off.
pub fn evil_tag(ev: &Evil) -> &'static str {
    match (ev.on, ev.state) {
        (false, _) => "",
        (_, State::Normal) => "<N> ",
        (_, State::Insert) => "<I> ",
        (_, State::Visual) => "<V> ",
    }
}

/// The runner's `grimacs.evil` (off, normal, insert, visual), `grimacs.evil.keys` and `grimacs.evil.reg`.
pub fn evil_probe(ev: &Evil, key: &str) -> String {
    match key {
        "evil.keys" => ev.keys.join(" "),
        "evil.reg" => ev.reg.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t"),
        _ => match (ev.on, ev.state) {
            (false, _) => "off",
            (_, State::Normal) => "normal",
            (_, State::Insert) => "insert",
            (_, State::Visual) => "visual",
        }
        .to_string(),
    }
}

// ---- the host: grimacs.rs's keys and chips, grimacscmd.rs's asks ----

/// C-[ is Esc while evil mode is on.
pub(crate) fn evil_chord(ev: &Evil, chord: Option<String>) -> Option<String> {
    if ev.on && chord.as_deref() == Some("C-[") {
        return Some("ESC".into());
    }
    chord
}

/// A key typed in insert state noted for `.`.
pub(crate) fn evil_noted(ev: &mut Evil, key: EditKey) {
    if ev.on && ev.state == State::Insert && ev.ins.len() < INSERT_KEYS_MAX {
        ev.ins.push(key);
    }
}

/// The screen's lines for H, M, L, C-d and C-u.
fn view_of(d: &TextDoc) -> View {
    let (first, rows) = textview_shown(d);
    if rows == 0 {
        return View::default();
    }
    let top = textview_line(d, first).map_or(0, |l| l.start);
    let bot = textview_line(d, first + rows - 1).map_or(d.buf.len(), |l| l.start);
    View { top, bot, half: (rows / 2).max(1) }
}

/// The mode line and the chips drawn again as the state changed.
fn state_shown(a: &mut App) {
    if a.scr != ScreenId::Grimacs || !st(a).open {
        return;
    }
    let r = g::draw_mode(a);
    app_invalidate(a, r, RefreshMode::Fast);
    if !st(a).mini.open {
        let e = g::draw_echo(a);
        app_invalidate(a, e, RefreshMode::Fast);
    }
}

/// The evil state's own step on the buffer in front, the screen told what it did.
fn with_doc(a: &mut App, f: impl FnOnce(&mut Evil, &mut TextDoc) -> Out) -> Out {
    let was = st(a).evil.state;
    let s = st(a);
    let i = s.cur.min(s.bufs.len().saturating_sub(1));
    let out = f(&mut s.evil, &mut s.bufs[i].doc);
    if let Some(c) = st(a).evil.clip_out.take() {
        cmd::interprogram_cut(a, &c);
    }
    match out {
        Out::Moved => g::after(a, Did::Moved),
        Out::Edited => g::after(a, Did::Edited),
        Out::Undone => g::after(a, Did::Undone),
        _ => {}
    }
    if st(a).evil.state != was {
        state_shown(a);
    }
    out
}

/// A paired keyboard's key while evil mode is on (grimacs_key, after the minibuffer and describe-key): true when
/// evil took it. Insert state and a pending Emacs prefix leave every key to Emacs but Esc; held keys (C-x, M-x...)
/// go on to Emacs in every state but C-d, C-u and C-r.
pub(crate) fn evil_key(a: &mut App, ch: &str, t: u32) -> bool {
    if !st(a).evil.on {
        return false;
    }
    let emacs = !st(a).prefix.is_empty() || st(a).wk.is_some();
    let state = st(a).evil.state;
    if ch == "ESC" {
        if emacs {
            return false;
        }
        if state == State::Normal && st(a).evil.keys.is_empty() {
            return false;
        }
        with_doc(a, |ev, d| {
            evil_escape(ev, d, t);
            Out::Moved
        });
        return true;
    }
    if emacs || state == State::Insert || ch == "C-g" {
        return false;
    }
    let kind = cur(a).kind;
    // (the start screen and dread keep their own keys: the leader and `:` are evil's there)
    if matches!(kind, Kind::Dashboard | Kind::Dread | Kind::Warnings | Kind::Occur | Kind::Agenda | Kind::Export) {
        return match ch {
            "SPC" => {
                leader(a);
                true
            }
            ":" => {
                ex_open(a);
                true
            }
            _ => false,
        };
    }
    let idle = st(a).evil.keys.is_empty();
    if chord_held(ch) && !matches!(ch, "C-d" | "C-u" | "C-r") {
        st(a).evil.keys.clear();
        return false;
    }
    if idle {
        // (the *org-roam* buffer's q is quit-window on an entry, from the keymap there, and evil's elsewhere, as Emacs
        // with Evil has it: grimacsroambuf.rs)
        let ro_special = matches!(kind, Kind::BufferList | Kind::Messages);
        if (ro_special && ch == "q") || matches!(ch, "<prior>" | "<next>") || ch.starts_with("<f") {
            return false;
        }
        if ch == "TAB" {
            // (on a heading: org-cycle, as evil-org's TAB; on a table's line: the next cell)
            return !(crate::grimacsorg::heading_here(a) || crate::grimacstable::row_here(a));
        }
        if ch == "<backtab>" && cur(a).doc.dialect != Dialect::Fixed {
            return false;
        }
        if ch == "RET" && state == State::Normal && cmd::link_here(a).is_some() {
            cmd::run(a, Cmd::OpenAtPoint);
            return true;
        }
    }
    let Some(c) = evil_push(&mut st(a).evil, ch) else { return true };
    evil_run(a, c, t);
    true
}

/// A complete command run on the buffer in front: a change refused in a read-only buffer ("Buffer is read-only")
/// and looked at first in a file's (its file changed on disk), the host's asks answered.
pub(crate) fn evil_run(a: &mut App, c: Command, t: u32) {
    if evil_changes(&c) {
        let b = cur(a);
        if b.kind == Kind::Dashboard || b.doc.readonly {
            // TRANSLATORS: Grimacs's echo area when an evil mode key that changes text is typed in a buffer that
            // cannot change (Emacs's words). One line of about 700 px at 44 px.
            echo(a, tr("Buffer is read-only"));
            return;
        }
        if !g::may_edit(a) {
            return;
        }
    }
    if matches!(c.act, Act::Paste(_) | Act::Repeat) {
        cmd::interprogram_paste(a);
        st(a).evil.clip = keyboard_clipboard();
    }
    let s = st(a);
    let i = s.cur.min(s.bufs.len().saturating_sub(1));
    let v = view_of(&s.bufs[i].doc);
    let out = with_doc(a, |ev, d| evil_exec(ev, d, c, v, t));
    let ev = &mut st(a).evil;
    let again = matches!(
        c.act,
        Act::Move(Motion::Left | Motion::Right | Motion::Down | Motion::Up | Motion::Word(_) | Motion::Back(_) | Motion::End(_) | Motion::NextLine | Motion::PrevLine)
            | Act::Operate(Op::Delete, Target::Motion(Motion::Left | Motion::Right))
            | Act::Undo
            | Act::Redo
            | Act::Repeat
    );
    ev.repeat = (again && ev.state != State::Insert && matches!(out, Out::Moved | Out::Edited | Out::Undone)).then_some(c);
    match out {
        Out::NotFound => {
            let q = st(a).evil.search.as_ref().map_or(String::new(), |s| s.0.clone());
            not_found(a, &q);
        }
        Out::Search(back) => {
            let start = cur(a).doc.buf.caret();
            cmd::open_mini(a, Ask::EvilSearch(back, start), if back { "?" } else { "/" }, "", Vec::new(), false);
        }
        Out::Ex => ex_open(a),
        Out::Leader => leader(a),
        _ => {}
    }
}

fn not_found(a: &mut App, q: &str) {
    // TRANSLATORS: Grimacs's echo area when evil mode's / ? n N * # find nothing (vim's words): %s is what was
    // searched for. One line of about 1000 px at 44 px.
    echo(a, &cformat!(tr("Pattern not found: %s"), q));
}

/// SPC: the leader, a prefix as C-x is (which-key after the pause).
fn leader(a: &mut App) {
    let s = st(a);
    s.evil.keys.clear();
    s.prefix = "SPC".into();
    s.prefix_at = now_ms() | 1;
    s.echo = "SPC-".into();
}

/// The `:` line.
fn ex_open(a: &mut App) {
    st(a).evil.ex_cands = 0;
    cmd::open_mini(a, Ask::Ex, ":", "", Vec::new(), false);
}

/// The `:` line's input changed: `e ` completes files in Notes as C-x C-f does, `b ` buffers.
pub(crate) fn evil_ex_cands(a: &mut App) {
    let input = st(a).mini.input.text().to_string();
    let want = match input.get(..2) {
        Some("e ") => 1,
        Some("b ") => 2,
        _ => 0,
    };
    if want != st(a).evil.ex_cands {
        let names: Vec<String> = match want {
            1 => {
                let mut v: Vec<String> = crate::roam::roam_files().into_iter().map(|(rel, _)| rel).collect();
                v.sort();
                v
            }
            2 => st(a).bufs.iter().map(|b| b.name.clone()).collect(),
            _ => Vec::new(),
        };
        let head = if want == 1 { "e " } else { "b " };
        let cands = names.into_iter().enumerate().map(|(i, n)| Cand { text: format!("{head}{n}"), note: String::new(), arg: i }).collect();
        let s = st(a);
        s.evil.ex_cands = want;
        s.mini.cands = cands;
        s.mini.keys = None;
    }
    mini_filter(&mut st(a).mini);
}

/// The `:` line's answer.
pub(crate) fn evil_ex(a: &mut App, text: &str) {
    match ex_parse(text) {
        Ex::Nothing => {}
        Ex::Write => cmd::run(a, Cmd::Save),
        Ex::Quit => g::grimacs_back(a),
        Ex::WriteQuit => {
            // (Back writes every note; a computer file is written only on a save asked for, as `:wq` asks: saved first,
            // and left only once it is written, not while a question of its save is up)
            let i = st(a).cur;
            if matches!(st(a).bufs[i].loc, g::Loc::File { .. }) && st(a).bufs[i].dirty {
                cmd::run(a, Cmd::Save);
                if st(a).bufs[i].dirty || st(a).mini.open {
                    return;
                }
            }
            g::grimacs_back(a);
        }
        Ex::QuitForce => {
            // (the edits not yet written dropped: the file read again, or a new file's never made)
            let i = st(a).cur;
            let dirty = st(a).bufs[i].kind == Kind::File && st(a).bufs[i].dirty;
            if dirty && !cmd::revert(a, i) {
                st(a).bufs[i].dirty = false;
            }
            g::grimacs_back(a);
        }
        Ex::Edit(f) if f.is_empty() => cmd::run(a, Cmd::FindFile),
        Ex::Edit(f) => cmd::find_file_answer(a, &f),
        Ex::Buffer(b) if b.is_empty() => cmd::run(a, Cmd::SwitchBuffer),
        Ex::Buffer(b) => {
            let at = g::buf_index(a, &b).or_else(|| st(a).bufs.iter().position(|x| x.name.starts_with(b.as_str())));
            match at {
                Some(i) => cmd::show(a, i),
                // TRANSLATORS: Grimacs's echo area when evil mode's :b names no buffer (vim's words): %s is what was
                // typed. One line of about 1000 px at 44 px.
                None => echo(a, &cformat!(tr("No matching buffer for %s"), b.as_str())),
            }
        }
        Ex::Line(n) => {
            if cur(a).kind == Kind::Dashboard {
                return;
            }
            with_doc(a, |_, d| {
                let t = d.buf.text();
                let p = fnb(t, line_at(t, n.saturating_sub(1)));
                if put(d, p) {
                    Out::Moved
                } else {
                    Out::None
                }
            });
        }
        // TRANSLATORS: Grimacs's echo area for an evil mode `:` command it does not have (vim's words): %s is what
        // was typed. One line of about 1000 px at 44 px.
        Ex::Unknown(s) => echo(a, &cformat!(tr("Not an editor command: %s"), s.as_str())),
    }
}

/// `/` and `?`'s answer: the cursor on the match after (before) where it started; an empty answer searches again
/// for the last.
pub(crate) fn evil_search(a: &mut App, text: &str, back: bool, start: usize) {
    st(a).mark = false;
    let q = if text.is_empty() { st(a).evil.search.as_ref().map_or(String::new(), |s| s.0.clone()) } else { text.to_string() };
    if q.is_empty() {
        return;
    }
    st(a).evil.search = Some((q.clone(), back));
    let out = with_doc(a, |ev, d| {
        let p = start.min(d.buf.len());
        match motion(ev, d, Motion::SearchNext(false), p, None, View::default(), false) {
            Some((m, _)) => {
                put(d, m);
                Out::Moved
            }
            None => {
                put(d, p);
                Out::NotFound
            }
        }
    });
    if out == Out::NotFound {
        g::after(a, Did::Moved);
        not_found(a, &q);
    }
}

/// C-g (keyboard-quit, its key and chip): insert or visual state left as well.
pub(crate) fn evil_quit(a: &mut App) {
    if !st(a).evil.on || cur(a).kind == Kind::Dashboard {
        return;
    }
    let t = now_ms();
    with_doc(a, |ev, d| if evil_escape(ev, d, t) { Out::Moved } else { Out::None });
}

/// The state chip: normal to insert at the cursor (refused in a read-only buffer), insert or visual back to normal.
pub(crate) fn evil_state_chip(a: &mut App) {
    if cur(a).kind == Kind::Dashboard {
        return;
    }
    let t = now_ms();
    if st(a).evil.state != State::Normal {
        with_doc(a, |ev, d| {
            evil_escape(ev, d, t);
            Out::Moved
        });
        return;
    }
    if cur(a).doc.readonly {
        echo(a, tr("Buffer is read-only"));
        return;
    }
    with_doc(a, |ev, d| {
        let p = d.buf.caret();
        let mark = d.hist.stamp();
        enter_insert(ev, d, p, None, mark);
        Out::Moved
    });
}

/// Evil mode on or off for the session (M-x evil-mode, or the init file's `(evil-mode 1)`), in normal state.
pub(crate) fn evil_set(a: &mut App, on: bool) {
    let s = st(a);
    if s.evil.on == on {
        return;
    }
    s.evil.on = on;
    s.evil.shown();
    if on && cur(a).kind != Kind::Dashboard {
        let d = &mut cur(a).doc;
        let p = clamp(d.buf.text(), d.buf.caret());
        put(d, p);
    }
    g::redraw(a);
}

/// M-x evil-mode, SPC t e: evil mode on or off (kept in grimacs.ini), in normal state.
pub(crate) fn evil_toggle(a: &mut App) {
    let on = !st(a).evil.on;
    st(a).ini.evil = on;
    cmd::ini_save(a);
    evil_set(a, on);
    // TRANSLATORS: Grimacs's echo area after M-x evil-mode (vim's keys on, Emacs's words). One line of about 700 px
    // at 44 px.
    let on_msg = tr("Evil mode enabled");
    // TRANSLATORS: Grimacs's echo area after M-x evil-mode again (vim's keys off). One line of about 700 px at 44 px.
    let off_msg = tr("Evil mode disabled");
    let again = crate::grimacsrun::sets_again(a, "evil-mode");
    echo(a, &format!("{}{again}", if on { on_msg } else { off_msg }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of `s` (chords separated by spaces) typed on a document of `text`, the caret at `at`, in normal
    /// state; the commands run as the host runs them (no screen: View::default()).
    fn run(ev: &mut Evil, d: &mut TextDoc, keys: &str) {
        for k in keys.split(' ').filter(|k| !k.is_empty()) {
            if k == "ESC" {
                evil_escape(ev, d, 1);
                continue;
            }
            if ev.state == State::Insert {
                let key = match k {
                    "SPC" => EditKey::Kb(KbInput::Char(' ' as u32)),
                    "RET" => EditKey::Kb(KbInput::Done),
                    "DEL" => EditKey::Kb(KbInput::Backspace),
                    _ => EditKey::Kb(KbInput::Char(k.chars().next().unwrap() as u32)),
                };
                evil_noted(ev, key);
                textdoc_apply(d, key, 1);
                continue;
            }
            if let Some(c) = evil_push(ev, k) {
                ev.clip_out = None;
                evil_exec(ev, d, c, View::default(), 1);
            }
        }
    }

    fn doc(text: &str, at: usize) -> (Evil, TextDoc) {
        let _ = font_init();
        let mut d = TextDoc::new(text, Dialect::Md, false);
        d.buf.set_caret(at, false);
        (Evil { on: true, ..Default::default() }, d)
    }

    /// `keys` from `at` in `text`: the caret after.
    fn caret(text: &str, at: usize, keys: &str) -> usize {
        let (mut ev, mut d) = doc(text, at);
        run(&mut ev, &mut d, keys);
        d.buf.caret()
    }

    /// `keys` from `at` in `text`: the text after.
    fn after(text: &str, at: usize, keys: &str) -> String {
        let (mut ev, mut d) = doc(text, at);
        run(&mut ev, &mut d, keys);
        d.buf.text().to_string()
    }

    // h j k l keep to the lines; w b e and W B E by words (punctuation a word of its own, an empty line one too);
    // 0 ^ $; gg and G, a count G a line; counts multiply moves.
    #[test]
    fn motions_and_counts() {
        let t = "alpha beta.gamma delta\n  two words\n\nlast line";
        assert_eq!(caret(t, 0, "l l l"), 3);
        assert_eq!(caret(t, 0, "3 l"), 3);
        assert_eq!(caret(t, 3, "h h h h h"), 0);
        assert_eq!(caret(t, 0, "$ l"), 21);
        assert_eq!(caret(t, 2, "j"), 25);
        assert_eq!(caret(t, 21, "j"), 33, "the column kept past a shorter line's end");
        assert_eq!(caret(t, 21, "j j k"), 33);
        assert_eq!(caret(t, 21, "j k"), 21, "back at the column");
        assert_eq!(caret(t, 21, "$ j"), 33);
        // (the cursor put elsewhere by a tap or an Emacs key: j's column starts again from there)
        let (mut ev, mut d) = doc(t, 21);
        run(&mut ev, &mut d, "j");
        d.buf.set_caret(26, false);
        run(&mut ev, &mut d, "k");
        assert_eq!(d.buf.caret(), 3);
        assert_eq!(caret(t, 0, "w"), 6);
        assert_eq!(caret(t, 0, "w w"), 10);
        assert_eq!(caret(t, 0, "w w w"), 11);
        assert_eq!(caret(t, 0, "W W"), 17);
        assert_eq!(caret(t, 0, "2 W"), 17);
        assert_eq!(caret(t, 26, "w w"), 35, "an empty line is a word");
        assert_eq!(caret(t, 35, "w"), 36);
        assert_eq!(caret(t, 17, "b"), 11);
        assert_eq!(caret(t, 17, "B"), 6);
        assert_eq!(caret(t, 36, "b"), 35);
        assert_eq!(caret(t, 0, "e"), 4);
        assert_eq!(caret(t, 4, "e"), 9);
        assert_eq!(caret(t, 6, "E"), 15);
        assert_eq!(caret(t, 28, "0"), 23);
        assert_eq!(caret(t, 28, "^"), 25);
        assert_eq!(caret(t, 0, "G"), 36);
        assert_eq!(caret(t, 40, "g g"), 0);
        assert_eq!(caret(t, 0, "2 G"), 25);
        assert_eq!(caret(t, 0, "2 g g"), 25);
        assert_eq!(caret(t, 0, "2 j"), 35);
        assert_eq!(caret(t, 0, "9 j"), 36, "a count past the last line stops there");
        assert_eq!(caret(t, 30, "RET"), 35);
        assert_eq!(caret(t, 36, "-"), 35);
    }

    // f F t T on the line and ; , again; % the matching bracket; { } paragraphs.
    #[test]
    fn finds_brackets_and_paragraphs() {
        let t = "a(b[c]d)e a(x)\n\npara two\nstill two\n\nend";
        assert_eq!(caret(t, 0, "f a"), 10);
        assert_eq!(caret(t, 0, "f ("), 1);
        assert_eq!(caret(t, 0, "f ( ;"), 11);
        assert_eq!(caret(t, 0, "2 f ("), 11);
        assert_eq!(caret(t, 0, "t )"), 6);
        assert_eq!(caret(t, 0, "t ) ;"), 12);
        assert_eq!(caret(t, 13, "F ("), 11);
        assert_eq!(caret(t, 13, "F ( ,"), 11, "`,` reverses: no ( after 11, no move");
        assert_eq!(caret(t, 13, "T a"), 11);
        assert_eq!(caret(t, 0, "f z"), 0);
        assert_eq!(caret(t, 0, "%"), 7);
        assert_eq!(caret(t, 7, "%"), 1);
        assert_eq!(caret(t, 2, "%"), 5);
        assert_eq!(caret(t, 0, "}"), 15);
        assert_eq!(caret(t, 0, "} }"), 35);
        assert_eq!(caret(t, 0, "3 }"), 38);
        assert_eq!(caret(t, 38, "{"), 35);
        assert_eq!(caret(t, 38, "{ {"), 15);
    }

    // Operators with motions: d w, d e, d $, d j (lines), c w (to the word's end), y then P, d f, d t, d %, d } ,
    // and the counts: 2 d w, d 2 w, 3 x.
    #[test]
    fn operators_with_motions() {
        let t = "one two three\nfour five\nsix";
        assert_eq!(after(t, 0, "d w"), "two three\nfour five\nsix");
        assert_eq!(after(t, 0, "2 d w"), "three\nfour five\nsix");
        assert_eq!(after(t, 0, "d 2 w"), "three\nfour five\nsix");
        assert_eq!(after(t, 8, "d w"), "one two \nfour five\nsix", "the last word's d w stops at the line's end");
        assert_eq!(after(t, 0, "d e"), " two three\nfour five\nsix");
        assert_eq!(after(t, 4, "d $"), "one \nfour five\nsix");
        assert_eq!(after(t, 4, "D"), "one \nfour five\nsix");
        assert_eq!(after(t, 0, "d j"), "six");
        assert_eq!(after(t, 18, "d k"), "six");
        assert_eq!(after(t, 0, "c w O N E ESC"), "ONE two three\nfour five\nsix");
        assert_eq!(after(t, 0, "c 2 w X ESC"), "X three\nfour five\nsix");
        assert_eq!(after(t, 0, "3 x"), " two three\nfour five\nsix");
        assert_eq!(after(t, 2, "X"), "oe two three\nfour five\nsix");
        assert_eq!(after(t, 0, "d f w"), "o three\nfour five\nsix");
        assert_eq!(after(t, 0, "d t w"), "wo three\nfour five\nsix");
        assert_eq!(after(t, 8, "d b"), "one three\nfour five\nsix");
        assert_eq!(after(t, 4, "d 0"), "two three\nfour five\nsix");
        assert_eq!(after("f(a, b) c", 1, "d %"), "f c");
        assert_eq!(after("a\nb\n\nc", 0, "d }"), "\nc", "from a line's start, d then a closing brace takes whole lines");
        assert_eq!(after(t, 4, "y w P"), "one two two three\nfour five\nsix");
        assert_eq!(after(t, 0, "C n e w ESC"), "new\nfour five\nsix");
        assert_eq!(after(t, 0, "s X ESC"), "Xne two three\nfour five\nsix");
    }

    // Doubled operators take lines, with counts; D C Y; the last line takes the line break before it.
    #[test]
    fn doubled_operators_and_lines() {
        let t = "  a\nb\nc\n";
        assert_eq!(after(t, 0, "d d"), "b\nc\n");
        assert_eq!(after(t, 0, "2 d d"), "c\n");
        assert_eq!(after(t, 0, "d 2 d"), "c\n");
        assert_eq!(after(t, 0, "9 d d"), "");
        assert_eq!(after(t, 6, "d d"), "  a\nb\n");
        assert_eq!(caret(t, 6, "d d"), 4, "on the line now last, at its first non-blank");
        assert_eq!(after("a\nb", 2, "d d"), "a");
        assert_eq!(after(t, 2, "c c x ESC"), "  x\nb\nc\n", "cc keeps the indent");
        assert_eq!(after(t, 4, "S y ESC"), "  a\ny\nc\n");
        let (mut ev, mut d) = doc(t, 4);
        run(&mut ev, &mut d, "y y");
        assert_eq!((ev.reg.as_str(), ev.reg_lines), ("b\n", true));
        assert_eq!(ev.clip_out.as_deref(), Some("b\n"), "the yank goes to the clipboard too");
        run(&mut ev, &mut d, "p");
        assert_eq!(d.buf.text(), "  a\nb\nb\nc\n");
        assert_eq!(d.buf.caret(), 6);
        run(&mut ev, &mut d, "g g P");
        assert_eq!(d.buf.text(), "b\n  a\nb\nb\nc\n");
        run(&mut ev, &mut d, "G Y");
        assert_eq!((ev.reg.as_str(), ev.reg_lines), ("c", false), "Y yanks to the line's end, as Doom has it");
        assert_eq!(after(t, 0, "> >"), "      a\nb\nc\n", "a Markdown level is four spaces");
        assert_eq!(after(t, 0, "< <"), "a\nb\nc\n");
        assert_eq!(after(t, 0, "2 > >"), "      a\n    b\nc\n");
        assert_eq!(after("a\nb", 2, "y y p"), "a\nb\nb");
    }

    // Text objects: words, WORDs, quotes, brackets (inner and around, nested, over lines), paragraphs.
    #[test]
    fn text_objects() {
        let t = "say \"hi there\" (a (b c) d) foo.bar";
        assert_eq!(after(t, 0, "d i w"), " \"hi there\" (a (b c) d) foo.bar");
        assert_eq!(after(t, 0, "d a w"), "\"hi there\" (a (b c) d) foo.bar");
        assert_eq!(after(t, 7, "d i \""), "say \"\" (a (b c) d) foo.bar");
        assert_eq!(after(t, 7, "d a \""), "say (a (b c) d) foo.bar");
        assert_eq!(after(t, 0, "c i \" y o ESC"), "say \"yo\" (a (b c) d) foo.bar", "before the quotes: the next pair");
        assert_eq!(after(t, 20, "d i ("), "say \"hi there\" (a () d) foo.bar");
        assert_eq!(after(t, 20, "d a ("), "say \"hi there\" (a  d) foo.bar");
        assert_eq!(after(t, 20, "d 2 i ("), "say \"hi there\" () foo.bar");
        assert_eq!(after(t, 16, "d i b"), "say \"hi there\" () foo.bar");
        assert_eq!(after(t, 32, "d i W"), "say \"hi there\" (a (b c) d) ");
        assert_eq!(after(t, 32, "d i w"), "say \"hi there\" (a (b c) d) foo.");
        assert_eq!(after("x = [1, 2]", 6, "c i [ 9 ESC"), "x = [9]");
        assert_eq!(after("f {\n    body\n}", 8, "d i {"), "f {\n}");
        assert_eq!(after("it's 'q' ok", 6, "d i '"), "it's '' ok");
        assert_eq!(after("p1\np1b\n\np2\n", 0, "d i p"), "\np2\n");
        assert_eq!(after("p1\np1b\n\np2\n", 0, "d a p"), "p2\n");
        assert_eq!(after("p1\n\np2\n", 4, "d a p"), "p1\n");
        assert_eq!(after("p1\n\np2\n", 4, "y i p P"), "p1\n\np2\np2\n");
    }

    // x X s S r J ~ p P, u and C-r; the register's lines and characters; a clipboard that differs is what p puts.
    #[test]
    fn small_edits_registers_and_undo() {
        assert_eq!(after("abc", 0, "r z"), "zbc");
        assert_eq!(after("abc", 0, "2 r z"), "zzc");
        assert_eq!(after("abc", 0, "5 r z"), "abc", "past the line: nothing");
        assert_eq!(after("ab\n  cd\nef", 0, "J"), "ab cd\nef");
        assert_eq!(after("ab\n  cd\nef", 0, "3 J"), "ab cd ef");
        assert_eq!(caret("ab\n  cd\nef", 0, "J"), 2);
        assert_eq!(after("ab\n\nef", 0, "J"), "ab\nef");
        assert_eq!(after("abC", 0, "~ ~"), "ABC");
        assert_eq!(caret("abC", 0, "~ ~"), 2);
        assert_eq!(after("abC", 0, "3 ~"), "ABc");
        assert_eq!(after("abc", 0, "x p"), "bac");
        assert_eq!(after("abc", 1, "x P"), "abc");
        assert_eq!(after("abc", 0, "y l 3 p"), "aaaabc");
        assert_eq!(after("ab", 0, "d w u"), "ab");
        assert_eq!(after("ab", 0, "d w u C-r"), "");
        assert_eq!(after("one two", 0, "c w x y z ESC u"), "one two", "a change and its typing: one step");
        assert_eq!(after("ab\ncd", 0, "J u"), "ab\ncd");
        assert_eq!(caret("one two", 4, "d w u"), 4);
        let (mut ev, mut d) = doc("abc", 0);
        ev.reg = "X".into();
        ev.clip = "clip".into();
        run(&mut ev, &mut d, "p");
        assert_eq!(d.buf.text(), "aclipbc", "the clipboard differs from the register: it is what goes in");
        ev.clip = "X".into();
        run(&mut ev, &mut d, "P");
        assert_eq!(d.buf.text(), "acliXpbc");
    }

    // . repeats the last change: a delete, a change with its typing, an insert (a count again), o.
    #[test]
    fn dot_repeats_the_last_change() {
        assert_eq!(after("a b c d", 0, "d w ."), "c d");
        assert_eq!(after("a b c d e", 0, "d w 2 ."), "d e");
        assert_eq!(after("one two", 0, "c w 1 ESC w ."), "1 1");
        assert_eq!(after("x", 0, "i a b ESC ."), "aabbx");
        assert_eq!(after("x", 0, "3 i a ESC"), "aaax");
        assert_eq!(after("x", 0, "A ! ESC j ."), "x!!");
        assert_eq!(after("x\ny", 0, "o z ESC j ."), "x\nz\ny\nz");
        assert_eq!(after("x", 0, "2 o z ESC"), "x\nz\nz");
        assert_eq!(after("abc", 0, "r z l ."), "zzc");
        assert_eq!(after("a\nb\nc", 0, "> > j ."), "    a\n    b\nc");
        assert_eq!(after("ab", 0, "x u ."), "b", "undo is not a change to repeat");
        assert_eq!(after("ab", 0, "y l ."), "ab", "a yank is not one either");
    }

    // Insert entry: i a I A o O; Esc puts the cursor back on the last character typed.
    #[test]
    fn insert_entry() {
        assert_eq!(after("  ab", 3, "i X ESC"), "  aXb");
        assert_eq!(after("  ab", 3, "a X ESC"), "  abX");
        assert_eq!(after("  ab", 3, "I X ESC"), "  Xab");
        assert_eq!(after("  ab", 2, "A X ESC"), "  abX");
        assert_eq!(after("  ab\nc", 2, "o X ESC"), "  ab\n  X\nc", "o carries the line's indent");
        assert_eq!(after("  ab\nc", 5, "O X ESC"), "  ab\nX\nc");
        assert_eq!(caret("ab", 0, "A x y ESC"), 3);
        assert_eq!(caret("ab", 0, "i ESC"), 0);
        let (mut ev, mut d) = doc("ab", 0);
        run(&mut ev, &mut d, "a");
        assert_eq!(ev.state, State::Insert);
        assert_eq!(evil_tag(&ev), "<I> ");
        run(&mut ev, &mut d, "ESC");
        assert_eq!(ev.state, State::Normal);
        assert_eq!(evil_tag(&ev), "<N> ");
    }

    // Visual state: v and V; motions extend; o swaps the ends; d x c y > < ~ act; Esc leaves.
    #[test]
    fn visual_state() {
        let t = "one two\nthree\nfour";
        let (mut ev, mut d) = doc(t, 0);
        run(&mut ev, &mut d, "v e");
        assert_eq!((ev.state, d.buf.selected()), (State::Visual, "one"));
        assert_eq!(evil_tag(&ev), "<V> ");
        run(&mut ev, &mut d, "w");
        assert_eq!(d.buf.selected(), "one t");
        run(&mut ev, &mut d, "o");
        assert_eq!((ev.vcur, d.buf.caret()), (0, 0));
        run(&mut ev, &mut d, "ESC");
        assert_eq!((ev.state, d.buf.has_selection(), d.buf.caret()), (State::Normal, false, 0));
        assert_eq!(after(t, 0, "v e d"), " two\nthree\nfour");
        assert_eq!(after(t, 0, "v e x"), " two\nthree\nfour");
        assert_eq!(after(t, 0, "v e c X ESC"), "X two\nthree\nfour");
        assert_eq!(after(t, 0, "V j d"), "four");
        assert_eq!(after(t, 9, "V d"), "one two\nfour");
        assert_eq!(after(t, 0, "V j >"), "    one two\n    three\nfour");
        assert_eq!(after(t, 0, "v e ~"), "ONE two\nthree\nfour");
        assert_eq!(after(t, 0, "v j D"), "four", "D in visual takes whole lines");
        let (mut ev, mut d) = doc(t, 4);
        run(&mut ev, &mut d, "v e y");
        assert_eq!((ev.reg.as_str(), ev.state, d.buf.caret()), ("two", State::Normal, 4));
        run(&mut ev, &mut d, "V y");
        assert_eq!((ev.reg.as_str(), ev.reg_lines), ("one two\n", true));
        run(&mut ev, &mut d, "v V");
        assert!(ev.vlines && ev.state == State::Visual);
        run(&mut ev, &mut d, "V");
        assert_eq!(ev.state, State::Normal);
    }

    // / ? n N * #: n and N go on with the last search, round past the end; * and # whole words.
    #[test]
    fn searches() {
        let t = "cat dog catalog cat";
        let (mut ev, mut d) = doc(t, 0);
        ev.search = Some(("cat".into(), false));
        run(&mut ev, &mut d, "n");
        assert_eq!(d.buf.caret(), 8);
        run(&mut ev, &mut d, "n");
        assert_eq!(d.buf.caret(), 16);
        run(&mut ev, &mut d, "n");
        assert_eq!(d.buf.caret(), 0, "round past the end");
        run(&mut ev, &mut d, "N");
        assert_eq!(d.buf.caret(), 16);
        let (mut ev, mut d) = doc(t, 0);
        run(&mut ev, &mut d, "*");
        assert_eq!(d.buf.caret(), 16, "* skips catalog: whole words");
        assert_eq!(ev.search, Some(("cat".into(), false)));
        run(&mut ev, &mut d, "#");
        assert_eq!(d.buf.caret(), 0);
        let (mut ev, mut d) = doc(t, 0);
        ev.search = Some(("cow".into(), false));
        let c = evil_push(&mut ev, "n").unwrap();
        assert_eq!(evil_exec(&mut ev, &mut d, c, View::default(), 1), Out::NotFound);
        assert_eq!(after(t, 0, "d SPC"), t, "d SPC is no command");
        let (mut ev, _) = doc(t, 0);
        assert_eq!(evil_push(&mut ev, "/"), Some(Command { count: None, act: Act::Search(false) }));
        assert_eq!(evil_push(&mut ev, "?"), Some(Command { count: None, act: Act::Search(true) }));
    }

    // The parser: counts, pending keys, bad keys dropped, the host's commands (:, SPC), C-d and C-u.
    #[test]
    fn the_parser() {
        let k = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(evil_parse(&k("d"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("d i"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("2"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("g"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("f"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("r"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("d z"), false), Parse::Bad);
        assert_eq!(evil_parse(&k("g x"), false), Parse::Bad);
        assert_eq!(evil_parse(&k("Q"), false), Parse::Bad);
        assert_eq!(evil_parse(&k("1 2 j"), false), Parse::Done(Command { count: Some(12), act: Act::Move(Motion::Down) }));
        assert_eq!(evil_parse(&k("2 d 3 w"), false), Parse::Done(Command { count: Some(6), act: Act::Operate(Op::Delete, Target::Motion(Motion::Word(false))) }));
        assert_eq!(evil_parse(&k("0"), false), Parse::Done(Command { count: None, act: Act::Move(Motion::LineStart) }));
        assert_eq!(evil_parse(&k("1 0 l"), false), Parse::Done(Command { count: Some(10), act: Act::Move(Motion::Right) }));
        assert_eq!(evil_parse(&k(":"), false), Parse::Done(Command { count: None, act: Act::Ex }));
        assert_eq!(evil_parse(&k("SPC"), true), Parse::Done(Command { count: None, act: Act::Leader }));
        assert_eq!(evil_parse(&k("d"), true), Parse::Done(Command { count: None, act: Act::VisOp(Op::Delete, false) }));
        assert_eq!(evil_parse(&k("C-d"), false), Parse::Done(Command { count: None, act: Act::Move(Motion::HalfDown) }));
        assert_eq!(evil_parse(&k("c a ("), false), Parse::Done(Command { count: None, act: Act::Operate(Op::Change, Target::Around(Obj::Pair('(', ')'))) }));
        assert_eq!(evil_parse(&k("r SPC"), false), Parse::Done(Command { count: None, act: Act::Replace(' ') }));
        let mut ev = Evil::default();
        assert_eq!(evil_push(&mut ev, "d"), None);
        assert_eq!(ev.keys, ["d"]);
        assert_eq!(evil_push(&mut ev, "z"), None);
        assert!(ev.keys.is_empty(), "a bad key drops what was pending");
        assert!(evil_changes(&Command { count: None, act: Act::Insert(b'i') }));
        assert!(!evil_changes(&Command { count: None, act: Act::Operate(Op::Yank, Target::Lines) }));
        assert!(!evil_changes(&Command { count: None, act: Act::Move(Motion::Down) }));
        // C-d and C-u half the screen's rows, H M L its lines
        let t = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
        let (mut ev, mut d) = doc(t, 0);
        let v = View { top: 4, bot: 12, half: 3 };
        for (key, want) in [("C-d", 6), ("C-u", 0), ("H", 4), ("L", 12), ("M", 8)] {
            let c = evil_push(&mut ev, key).unwrap();
            evil_exec(&mut ev, &mut d, c, v, 1);
            assert_eq!(d.buf.caret(), want, "{key}");
        }
    }

    // The `:` line: w q wq x q! e b, a line's number, and anything else unknown.
    #[test]
    fn ex_commands() {
        assert_eq!(ex_parse("w"), Ex::Write);
        assert_eq!(ex_parse(" q "), Ex::Quit);
        assert_eq!(ex_parse("wq"), Ex::WriteQuit);
        assert_eq!(ex_parse("x"), Ex::WriteQuit);
        assert_eq!(ex_parse("q!"), Ex::QuitForce);
        assert_eq!(ex_parse("e notes/a.org"), Ex::Edit("notes/a.org".into()));
        assert_eq!(ex_parse("e"), Ex::Edit(String::new()));
        assert_eq!(ex_parse("b *scratch*"), Ex::Buffer("*scratch*".into()));
        assert_eq!(ex_parse("12"), Ex::Line(12));
        assert_eq!(ex_parse(""), Ex::Nothing);
        assert_eq!(ex_parse("w other.org"), Ex::Unknown("w other.org".into()));
        assert_eq!(ex_parse("set number"), Ex::Unknown("set number".into()));
    }

    // Read-only and Esc: a change is refused by the host (evil_changes says which); Esc leaves insert and visual and
    // is nothing in normal state with nothing pending; C-[ is Esc.
    #[test]
    fn esc_and_the_chord() {
        let (mut ev, mut d) = doc("ab", 0);
        assert!(!evil_escape(&mut ev, &mut d, 1));
        run(&mut ev, &mut d, "v");
        assert!(evil_escape(&mut ev, &mut d, 1));
        assert_eq!(evil_chord(&ev, Some("C-[".into())).as_deref(), Some("ESC"));
        ev.on = false;
        assert_eq!(evil_chord(&ev, Some("C-[".into())).as_deref(), Some("C-["));
        assert_eq!(evil_probe(&ev, ""), "off");
        ev.on = true;
        ev.keys = vec!["d".into(), "2".into()];
        assert_eq!(evil_probe(&ev, "evil.keys"), "d 2");
        assert_eq!(evil_probe(&ev, ""), "normal");
    }

    // The leader: Doom's SPC keys run Grimacs's commands; which-key's rows for SPC and its groups.
    #[test]
    fn leader_dispatch() {
        use crate::grimacskeys::{lookup, which_key_rows, Lookup};
        for (keys, c) in [
            ("SPC f f", Cmd::FindFile),
            ("SPC f s", Cmd::Save),
            ("SPC f r", Cmd::Recentf),
            ("SPC b b", Cmd::SwitchBuffer),
            ("SPC b k", Cmd::KillBuffer),
            ("SPC b s", Cmd::Save),
            ("SPC .", Cmd::FindFile),
            ("SPC ,", Cmd::SwitchBuffer),
            ("SPC :", Cmd::Mx),
            ("SPC h k", Cmd::DescribeKey),
            ("SPC q q", Cmd::SaveKill),
            ("SPC n r f", Cmd::NodeFind),
            ("SPC n r i", Cmd::NodeInsert),
            ("SPC n r r", Cmd::RoamBuffer),
            ("SPC n r g", Cmd::Graph),
            ("SPC n r d t", Cmd::DailyToday),
            ("SPC n r d y", Cmd::DailyYesterday),
            ("SPC n r d m", Cmd::DailyTomorrow),
            ("SPC n r n", Cmd::Capture),
            ("SPC n c", Cmd::ChordChart),
            ("SPC t e", Cmd::EvilMode),
            ("SPC d", Cmd::Dashboard),
        ] {
            assert_eq!(lookup(keys), Lookup::Cmd(c), "{keys}");
        }
        for p in ["SPC", "SPC f", "SPC n", "SPC n r", "SPC n r d"] {
            assert_eq!(lookup(p), Lookup::Prefix, "{p}");
        }
        assert_eq!(lookup("SPC z"), Lookup::Undefined);
        let rows = which_key_rows("SPC");
        let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
        assert_eq!(keys, [",", ".", ":", "b", "d", "f", "h", "n", "q", "t"]);
        let group = |k: &str| rows.iter().find(|r| r.key == k).unwrap().desc.clone();
        assert_eq!((group("f"), group("b"), group("n"), group("t"), group("h"), group("q")), ("+file".into(), "+buffer".into(), "+notes".into(), "+toggle".into(), "+help".into(), "+quit".into()));
        assert_eq!(which_key_rows("SPC n").iter().find(|r| r.key == "r").unwrap().desc, "+roam");
        assert_eq!(which_key_rows("SPC n r").iter().find(|r| r.key == "d").unwrap().desc, "+dailies");
        assert_eq!(which_key_rows("SPC t")[0].desc, "evil-mode");
        assert_eq!(crate::grimacskeys::describe_key_text("SPC f f"), "SPC f f runs the command find-file");
    }
}
