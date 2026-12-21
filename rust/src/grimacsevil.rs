//! Grimacs's evil mode (Rust only, Grimacs, issues #492 and #607): Evil's keys as evil-maps.el has them at
//! emacs-evil/evil 76e094309f, at Evil's defaults (docs/GRIMACS.md, "Evil mode"). M-x evil-mode and the init file's
//! `(evil-mode 1)` turn it on and off; grimacs.ini keeps `evil=1`.
//!
//! - States: normal (each buffer shown starts in it), insert (Evil's insert keys, then every Emacs binding), visual
//!   (`v` by character, `V` by line), replace (`R`) and Emacs state (`C-z`: every key Emacs's but C-z). Esc and C-[
//!   go back to normal; C-g is keyboard-quit and leaves no state but visual, as in Evil.
//! - The core is pure: evil_parse reads the keys typed so far as a command (`["x] [count] [operator [count]]
//!   motion`, a text object, or a key of its own; C-u a count of 4, as universal-argument), evil_exec runs it on a
//!   TextDoc. The host part at the end is what grimacs.rs and grimacscmd.rs call: the keys, the chips, the leader
//!   (evil-set-leader's key, none at first), `:`, `/` and `?`, macros, and each buffer's jump list.
//! - Registers as Evil's: the unnamed one (the kill ring's latest, also put on the keyboard's clipboard as M-w), "a
//!   to "z (A to Z append), "0 the last yank, "1 to "9 the kill ring, "- a small delete, "_ none, "+ and "* the
//!   clipboard, ". ": "/ "% read only. A clipboard that differs from the unnamed register (M-w, another screen's
//!   copy) is what `p` puts in. `.` repeats the last change with what was typed in insert state after it; a change
//!   and its typing are one undo step.
//! - Lines are the text's lines (between line breaks), not the visual lines a long one wraps to (gj, gk, g0, g^ and
//!   g$ go by those).

use std::collections::BTreeMap;

use crate::grimacs::{self as g, cur, echo, st, Ask, Kind};
use crate::grimacscmd as cmd;
use crate::grimacsedit::MacroKey;
use crate::grimacskeys::{chord_held, Cmd};
use crate::grimacsmini::{mini_filter, Cand};
use crate::prelude::*;
use crate::textedit::{next_char, prev_char};
use crate::textview::*;

/// The keys typed in insert state kept for `.` (past it the rest is not repeated).
const INSERT_KEYS_MAX: usize = 4096;

/// The jump list's places per buffer (Evil's evil-jumps-max-length).
const JUMPS_MAX: usize = 100;

/// A buffer's marks (TextBuf::marks) are a letter's code, `<` and `>` (visual's ends), `^` (where insert state was
/// left), `.` (the last change) and the backquote (the place before the last jump); the jump list's places are
/// JUMP and after.
const JUMP: u32 = 0x1_0000;

/// Evil's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Normal,
    Insert,
    Visual,
    Replace,
    Emacs,
}

/// A motion: where the cursor goes, and how an operator takes the text it moves over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Down,
    Up,
    /// w, b, e, ge (true: W, B, E, gE)
    Word(bool),
    Back(bool),
    End(bool),
    BackEnd(bool),
    LineStart,
    FirstNonBlank,
    LineEnd,
    /// g_
    LastNonBlank,
    /// gg and G (a count: that line)
    Top,
    Bottom,
    /// f, F, t, T and the character
    Find(u8, char),
    /// ; and , (reversed)
    Again(bool),
    /// % (a count: that percent of the lines)
    Match,
    ParaNext,
    ParaPrev,
    /// C-d, and C-u with evil-want-C-u-scroll
    HalfDown,
    HalfUp,
    /// H, M, L
    ScreenTop,
    ScreenMid,
    ScreenBot,
    /// RET and +, -, _
    NextLine,
    PrevLine,
    CurLine,
    /// | (the count's column), gM (the count's percent of the line), go (the count's character)
    Column,
    LinePercent,
    Char,
    /// n and N (reversed), * and # (backwards), g* and g# (inside words too), gd (the first in the text)
    SearchNext(bool),
    Star(bool),
    StarPart(bool),
    Definition,
    /// ` and ' and a mark (true: its line)
    Mark(char, bool),
    /// [( [{ (back to the open) and ]) ]} (on to the close)
    Unmatched(char),
    /// gj, gk, g0, g^, g$: by the visual lines a long line wraps to
    VisDown,
    VisUp,
    VisStart,
    VisFirst,
    VisEnd,
}

/// A text object: a word (true: a WORD), a symbol, a quoted string, a bracketed one (its open and close), a paragraph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obj {
    Word(bool),
    Symbol,
    Quote(char),
    Pair(char, char),
    Para,
}

/// An operator: d c y > <, g~ gu gU g?, gq gw (true: the cursor kept).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Delete,
    Change,
    Yank,
    Indent,
    Outdent,
    Invert,
    Lower,
    Upper,
    Rot13,
    Fill(bool),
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
    /// J (true) and gJ
    Join(bool),
    Case,
    /// p, P (before); gp, gP (true: the cursor after it)
    Paste(bool, bool),
    Undo,
    Redo,
    Repeat,
    /// i, a, I, A, o, O, gi (`g`), gI (`0`)
    Insert(u8),
    /// v, V (by line)
    Visual(bool),
    /// visual's operators (true: by line, as X, D, Y, C, S, R), o and O, r, p and P, I and A, J and gJ, gv, a text
    /// object
    VisOp(Op, bool),
    VisSwap,
    VisReplace(char),
    VisPaste(bool),
    VisInsert(bool),
    VisJoin(bool),
    VisRestore,
    VisObj(Obj, bool),
    /// m and a mark; R; C-z; \; zt zz zb z. z- z RET (the key after z); C-e and C-y (true: down); C-f and C-b;
    /// C-o and C-i (true: on); g; and g,
    SetMark(char),
    ReplaceState,
    EmacsState,
    EmacsOnce,
    Scroll(u8),
    ScrollLine(bool),
    Page(bool),
    Jump(bool),
    LastChange,
    /// C-p and C-n (true: the more recent kill)
    PastePop(bool),
    /// the host's: / and ?, :, q and a register, @ and a register (`@` the last played), Q, ZZ (true) and ZQ, & and
    /// g& (true), C-^, gf, zo zO zc za zr zm (the key after z), and a key Evil binds that Grimacs has not (said
    /// undefined)
    Search(bool),
    Ex,
    Record(char),
    Play(char),
    PlayLast,
    Zed(bool),
    SubstAgain(bool),
    AltBuffer,
    /// gf [f ]f (true: gF [F ]F, the line too)
    FileAt(bool),
    /// gx
    BrowseUrl,
    Fold(u8),
    Undefined,
}

/// A command, its count and its register ("x).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub count: Option<usize>,
    pub act: Act,
    pub reg: Option<char>,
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

/// The init file's evil-want-C-u-scroll, evil-want-Y-yank-to-eol, evil-want-C-i-jump, evil-want-C-u-delete,
/// evil-want-C-d-scroll, evil-want-C-w-delete, evil-shift-width and fill-column (gq), at Evil's defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub cu_scroll: bool,
    pub y_eol: bool,
    pub ci_jump: bool,
    pub cu_delete: bool,
    pub cd_scroll: bool,
    pub cw_delete: bool,
    pub shift: usize,
    pub fill: usize,
}

impl Default for Want {
    fn default() -> Want {
        Want { cu_scroll: false, y_eol: false, ci_jump: true, cu_delete: false, cd_scroll: true, cw_delete: true, shift: 4, fill: 70 }
    }
}

/// Evil mode's state (GrimacsState.evil).
#[derive(Clone, Debug, Default)]
pub struct Evil {
    pub on: bool,
    pub state: State,
    pub want: Want,
    /// the keys of a command not complete yet (in insert state: C-r, C-k, C-q and what follows them)
    pub keys: Vec<String>,
    /// visual: where it started, the cursor, by lines; the last visual's by lines (gv)
    pub vstart: usize,
    pub vcur: usize,
    pub vlines: bool,
    pub vlast: bool,
    /// the unnamed register, and whether it holds lines; the kill ring's latest nine ("1 to "9, the first the unnamed
    /// register's); the other registers
    pub reg: String,
    pub reg_lines: bool,
    pub ring: Vec<(String, bool)>,
    pub regs: BTreeMap<char, (String, bool)>,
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
    /// replace state: what each character typed took the place of (None: it was put in)
    pub rep: Vec<Option<char>>,
    /// C-o in insert state: one command in normal state, then insert again; `\`: one in Emacs state
    pub once: bool,
    pub emacs_once: u8,
    /// Emacs state entered from insert state: C-z goes back there (evil-exit-emacs-state's previous state)
    pub emacs_from_insert: bool,
    /// the clipboard as the host read it (p and P), and what a delete or a yank puts on it
    pub clip: String,
    pub clip_out: Option<String>,
    /// what the `:` line's candidates are now (0 none, 1 files, 2 buffers)
    pub ex_cands: u8,
    /// the command a held key runs again (a move, x, X, u, C-r, `.`), set as it ran
    pub repeat: Option<Command>,
    /// macros by register, the register being recorded to, the last played and the last recorded
    pub(crate) macros: BTreeMap<char, Vec<MacroKey>>,
    pub recording: Option<char>,
    pub played: Option<char>,
    pub recorded: Option<char>,
    /// where C-o and C-i are in the jump list (None: past its end)
    pub jump_at: Option<usize>,
    /// the last paste (for C-p and C-n): its command and the kill ring's entry it put; set by the paste, dropped by
    /// any other command
    pub pasted: Option<(Command, usize)>,
    /// the last :s (its pattern, its text, its flags)
    pub subst: Option<(String, String, String)>,
    /// insert state's C-n and C-p: where the word completed starts, what was typed, the words offered and which
    pub comp: Option<(usize, String, Vec<String>, usize)>,
}

impl Evil {
    /// A buffer shown: normal state, nothing pending.
    pub fn shown(&mut self) {
        self.state = State::Normal;
        self.keys.clear();
        self.rec = None;
        self.ins.clear();
        self.col = None;
        self.once = false;
        self.emacs_once = 0;
        self.jump_at = None;
        self.pasted = None;
        self.comp = None;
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

/// ge: the end of the word before p (an empty line is one).
fn word_back_end(t: &str, p: usize, big: bool) -> usize {
    let mut q = p;
    let c0 = class(ch(t, q), big);
    if c0 != 0 {
        while q > 0 && class(ch(t, q), big) == c0 {
            q = prev_char(t, q);
        }
        if class(ch(t, q), big) == c0 {
            return p;
        }
    }
    while q > 0 && class(ch(t, q), big) == 0 {
        if q != p && empty_at(t, q) {
            return q;
        }
        q = prev_char(t, q);
    }
    q
}

/// ]) and ]}: the close after p that no open after p matches.
fn close_after(t: &str, p: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    let from = if p < t.len() { next_char(t, p) } else { return None };
    for (i, c) in t[from..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            if depth == 0 {
                return Some(from + i);
            }
            depth -= 1;
        }
    }
    None
}

// ---- parsing ----

/// The character a chord types (SPC a space), for f, t, r, m, a register.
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

/// A register's name ("x): a to z, A to Z, 0 to 9, and " - _ + * . : / %.
fn reg_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || "\"-_+*.:/%".contains(c)
}

/// A motion at keys[i..]: Ok(None) while it needs more keys, Err for none. C-u is one only with `cu_scroll`.
fn motion_at(keys: &[String], i: &mut usize, w: Want) -> Result<Option<Motion>, ()> {
    use Motion::*;
    let Some(k) = keys.get(*i) else { return Ok(None) };
    *i += 1;
    Ok(Some(match k.as_str() {
        "h" | "<left>" | "DEL" => Left,
        "l" | "<right>" | "SPC" => Right,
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
        "C-d" if w.cd_scroll => HalfDown,
        "C-u" if w.cu_scroll => HalfUp,
        "H" => ScreenTop,
        "M" => ScreenMid,
        "L" => ScreenBot,
        "RET" | "+" => NextLine,
        "-" => PrevLine,
        "_" => CurLine,
        "|" => Column,
        ";" => Again(false),
        "," => Again(true),
        "n" => SearchNext(false),
        "N" => SearchNext(true),
        "*" => Star(false),
        "#" => Star(true),
        "g" | "f" | "F" | "t" | "T" | "`" | "'" | "[" | "]" => {
            let Some(k2) = keys.get(*i) else { return Ok(None) };
            *i += 1;
            match (k.as_str(), k2.as_str()) {
                ("g", "g") => Top,
                ("g", "e") => BackEnd(false),
                ("g", "E") => BackEnd(true),
                ("g", "_") => LastNonBlank,
                ("g", "o") => Char,
                ("g", "M") => LinePercent,
                ("g", "*") => StarPart(false),
                ("g", "#") => StarPart(true),
                ("g", "d") => Definition,
                ("g", "j" | "<down>") => VisDown,
                ("g", "k" | "<up>") => VisUp,
                ("g", "0") => VisStart,
                ("g", "^" | "<home>") => VisFirst,
                ("g", "$" | "<end>") => VisEnd,
                ("[", "(" | "{") | ("]", ")" | "}") => Unmatched(k2.chars().next().unwrap_or('(')),
                ("g" | "[" | "]", _) => return Err(()),
                ("`" | "'", _) => match ch1(k2) {
                    Some(c) => Mark(c, k == "'"),
                    None => return Err(()),
                },
                (_, _) => match ch1(k2) {
                    Some(c) => Find(k.as_bytes()[0], c),
                    None => return Err(()),
                },
            }
        }
        _ => return Err(()),
    }))
}

fn obj_of(k: &str) -> Option<Obj> {
    Some(match k {
        "w" => Obj::Word(false),
        "W" => Obj::Word(true),
        "o" => Obj::Symbol,
        "\"" | "'" | "`" => Obj::Quote(k.chars().next()?),
        "(" | ")" | "b" => Obj::Pair('(', ')'),
        "[" | "]" => Obj::Pair('[', ']'),
        "{" | "}" | "B" => Obj::Pair('{', '}'),
        "<" | ">" => Obj::Pair('<', '>'),
        "p" => Obj::Para,
        _ => return None,
    })
}

/// An operator's keys at keys[i..]: the operator and how many keys it took (0: none; None: it needs more).
fn op_at(keys: &[String], i: usize) -> Option<(Option<Op>, usize)> {
    let k = keys.get(i).map(String::as_str);
    Some(match k {
        Some("d") => (Some(Op::Delete), 1),
        Some("c") => (Some(Op::Change), 1),
        Some("y") => (Some(Op::Yank), 1),
        Some(">") => (Some(Op::Indent), 1),
        Some("<") => (Some(Op::Outdent), 1),
        Some("g") => match keys.get(i + 1).map(String::as_str) {
            None => return None,
            Some("~") => (Some(Op::Invert), 2),
            Some("u") => (Some(Op::Lower), 2),
            Some("U") => (Some(Op::Upper), 2),
            Some("?") => (Some(Op::Rot13), 2),
            Some("q") => (Some(Op::Fill(false)), 2),
            Some("w") => (Some(Op::Fill(true)), 2),
            _ => (None, 0),
        },
        _ => (None, 0),
    })
}

/// The keys typed so far (chords as grimacskeys names them) read as a command, in visual state with `visual`, at
/// Evil's defaults (parse_with for the init file's).
pub fn evil_parse(keys: &[String], visual: bool) -> Parse {
    parse_with(keys, visual, Want::default())
}

/// The keys typed so far read as a command, with the init file's evil-want-* `w`.
pub fn parse_with(keys: &[String], visual: bool, w: Want) -> Parse {
    let mut i = 0;
    // (C-u: universal-argument, 4 and 4 times again; digits after it the count)
    let mut c1 = None;
    if !w.cu_scroll && keys.first().is_some_and(|k| k == "C-u") {
        let mut n = 1usize;
        while keys.get(i).is_some_and(|k| k == "C-u") {
            n = (n * 4).min(99_999);
            i += 1;
        }
        c1 = count_at(keys, &mut i).or(Some(n));
    }
    let mut c1 = c1.or_else(|| count_at(keys, &mut i));
    let mut reg = None;
    if keys.get(i).is_some_and(|k| k == "\"") {
        let Some(r) = keys.get(i + 1) else { return Parse::Wait };
        match ch1(r).filter(|&c| reg_name(c)) {
            Some(c) => reg = Some(c),
            None => return Parse::Bad,
        }
        i += 2;
        let c2 = count_at(keys, &mut i);
        c1 = mul(c1, c2);
    }
    let Some(k) = keys.get(i).map(|k| k.as_str()) else { return Parse::Wait };
    let next = keys.get(i + 1).map(String::as_str);
    let done = |count, act| Parse::Done(Command { count, act, reg });
    // (a key after this one: Wait while there is none)
    macro_rules! then {
        () => {
            match next {
                Some(x) => x,
                None => return Parse::Wait,
            }
        };
    }
    if visual {
        let a = match k {
            "d" | "x" | "<deletechar>" => Some(Act::VisOp(Op::Delete, false)),
            "X" | "D" => Some(Act::VisOp(Op::Delete, true)),
            "c" | "s" => Some(Act::VisOp(Op::Change, false)),
            "C" | "S" | "R" => Some(Act::VisOp(Op::Change, true)),
            "y" => Some(Act::VisOp(Op::Yank, false)),
            "Y" => Some(Act::VisOp(Op::Yank, true)),
            ">" => Some(Act::VisOp(Op::Indent, true)),
            "<" => Some(Act::VisOp(Op::Outdent, true)),
            "~" => Some(Act::VisOp(Op::Invert, false)),
            "u" => Some(Act::VisOp(Op::Lower, false)),
            "U" => Some(Act::VisOp(Op::Upper, false)),
            "o" | "O" => Some(Act::VisSwap),
            "p" => Some(Act::VisPaste(false)),
            "P" => Some(Act::VisPaste(true)),
            "I" => Some(Act::VisInsert(false)),
            "A" => Some(Act::VisInsert(true)),
            "J" => Some(Act::VisJoin(true)),
            "." | "<insert>" | "=" => Some(Act::Undefined),
            "r" => match ch1(then!()) {
                Some(c) => Some(Act::VisReplace(c)),
                None => return Parse::Bad,
            },
            "i" | "a" => match obj_of(then!()) {
                Some(o) => Some(Act::VisObj(o, k == "i")),
                None => return Parse::Bad,
            },
            "g" => match then!() {
                "J" => Some(Act::VisJoin(false)),
                "~" => Some(Act::VisOp(Op::Invert, false)),
                "u" => Some(Act::VisOp(Op::Lower, false)),
                "U" => Some(Act::VisOp(Op::Upper, false)),
                "?" => Some(Act::VisOp(Op::Rot13, false)),
                "q" => Some(Act::VisOp(Op::Fill(false), true)),
                "w" => Some(Act::VisOp(Op::Fill(true), true)),
                "v" => Some(Act::VisRestore),
                _ => None,
            },
            _ => None,
        };
        if let Some(a) = a {
            return done(c1, a);
        }
    }
    let Some((op, n_op)) = op_at(keys, i) else { return Parse::Wait };
    if let Some(op) = op {
        let mut j = i + n_op;
        let c2 = count_at(keys, &mut j);
        let count = mul(c1, c2);
        let Some(k2) = keys.get(j).map(|k| k.as_str()) else { return Parse::Wait };
        // (doubled: dd, cc, yy, >>, <<; g~~ or g~g~, guu, gUU, g??, gqq, gww)
        let own = &keys[i..i + n_op];
        let last = own[n_op - 1].as_str();
        if n_op == 1 && k2 == k {
            return done(count, Act::Operate(op, Target::Lines));
        }
        if n_op == 2 && k2 == last {
            return done(count, Act::Operate(op, Target::Lines));
        }
        if n_op == 2 && k2 == "g" {
            match keys.get(j + 1) {
                None => return Parse::Wait,
                Some(x) if x == last => return done(count, Act::Operate(op, Target::Lines)),
                _ => {}
            }
        }
        if k2 == "i" || k2 == "a" {
            let Some(k3) = keys.get(j + 1) else { return Parse::Wait };
            return match obj_of(k3) {
                Some(o) => done(count, Act::Operate(op, if k2 == "i" { Target::Inner(o) } else { Target::Around(o) })),
                None => Parse::Bad,
            };
        }
        return match motion_at(keys, &mut j, w) {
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
        // (evil-yank-line: the line; evil-want-Y-yank-to-eol: to its end)
        "Y" if w.y_eol => Act::Operate(Op::Yank, Target::Motion(Motion::LineEnd)),
        "Y" => Act::Operate(Op::Yank, Target::Lines),
        "J" => Act::Join(true),
        "~" => Act::Case,
        "p" => Act::Paste(false, false),
        "P" => Act::Paste(true, false),
        "u" => Act::Undo,
        "C-r" => Act::Redo,
        "." => Act::Repeat,
        "i" | "a" | "I" | "A" | "o" | "O" => Act::Insert(k.as_bytes()[0]),
        "<insert>" => Act::Insert(b'i'),
        "v" => Act::Visual(false),
        "V" => Act::Visual(true),
        "/" => Act::Search(false),
        "?" => Act::Search(true),
        ":" => Act::Ex,
        "R" => Act::ReplaceState,
        "C-z" => Act::EmacsState,
        "\\" => Act::EmacsOnce,
        "Q" => Act::PlayLast,
        "&" => Act::SubstAgain(false),
        "C-e" => Act::ScrollLine(true),
        "C-y" => Act::ScrollLine(false),
        "C-f" => Act::Page(true),
        "C-b" => Act::Page(false),
        "C-o" => Act::Jump(false),
        "C-i" | "TAB" if w.ci_jump => Act::Jump(true),
        // (M-y: evil-paste-pop, as Evil remaps yank-pop)
        "C-p" | "M-y" => Act::PastePop(false),
        "C-n" => Act::PastePop(true),
        "C-^" | "C-6" => Act::AltBuffer,
        // (Evil's keys for what Grimacs has not: block visual, tags, man pages, repeat-pop; C-w's windows)
        "C-v" | "C-]" | "C-t" | "K" | "C-." | "M-." | "=" => Act::Undefined,
        "C-w" => {
            then!();
            Act::Undefined
        }
        "r" | "m" | "q" | "@" => {
            let Some(c) = ch1(then!()) else { return Parse::Bad };
            match k {
                "r" => Act::Replace(c),
                "m" if c.is_ascii_alphabetic() || "`'<>[]".contains(c) => Act::SetMark(c),
                "q" if c.is_ascii_alphanumeric() || c == '"' => Act::Record(c),
                "@" if reg_name(c) || c == '@' => Act::Play(c),
                _ => return Parse::Bad,
            }
        }
        "Z" => match then!() {
            "Z" => Act::Zed(true),
            "Q" => Act::Zed(false),
            _ => return Parse::Bad,
        },
        "z" => match then!() {
            "t" | "z" | "b" | "." | "-" => Act::Scroll(next.map_or(b't', |x| x.as_bytes()[0])),
            "RET" => Act::Scroll(b'\n'),
            "o" | "O" | "c" | "a" | "r" | "m" => Act::Fold(next.map_or(b'a', |x| x.as_bytes()[0])),
            "=" | "h" | "l" | "e" | "s" | "H" | "L" | "<left>" | "<right>" | "S-<left>" | "S-<right>" => Act::Undefined,
            _ => return Parse::Bad,
        },
        "g" if next.is_some_and(|x| matches!(x, "J" | "i" | "I" | "p" | "P" | "v" | ";" | "," | "&" | "f" | "F" | "x" | "8" | "a" | "t" | "T" | "C-]")) => match next.unwrap_or("") {
            "J" => Act::Join(false),
            "i" => Act::Insert(b'g'),
            "I" => Act::Insert(b'0'),
            "p" => Act::Paste(false, true),
            "P" => Act::Paste(true, true),
            "v" => Act::VisRestore,
            ";" | "," => Act::LastChange,
            "&" => Act::SubstAgain(true),
            "f" | "F" => Act::FileAt(next == Some("F")),
            "x" => Act::BrowseUrl,
            _ => Act::Undefined,
        },
        "[" | "]" if next.is_some_and(|x| matches!(x, "f" | "F" | "s")) => {
            if next == Some("s") {
                Act::Undefined
            } else {
                Act::FileAt(next == Some("F"))
            }
        }
        _ => {
            let mut j = i;
            return match motion_at(keys, &mut j, w) {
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
        Act::Replace(_)
        | Act::Join(_)
        | Act::Case
        | Act::Paste(..)
        | Act::Undo
        | Act::Redo
        | Act::Repeat
        | Act::Insert(_)
        | Act::VisReplace(_)
        | Act::VisPaste(_)
        | Act::VisInsert(_)
        | Act::VisJoin(_)
        | Act::ReplaceState
        | Act::PastePop(_)
        | Act::SubstAgain(_) => true,
        _ => false,
    }
}

/// Whether a key is one Evil's normal (true: visual) state binds, so that a leader set for normal state leads in
/// visual state too only where visual's own keys leave it (Evil reads the normal map after them).
pub fn evil_binds(key: &str, visual: bool) -> bool {
    let k = vec![key.to_string()];
    let p = parse_with(&k, visual, Want::default());
    p != Parse::Bad || (key.len() == 1 && key.chars().all(|c| c.is_ascii_digit()))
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
        Star(back) | StarPart(back) => {
            let (a, b) = word_at(d.buf.text(), p)?;
            let w = d.buf.text()[a..b].to_string();
            ev.search = Some((w.clone(), back));
            let mut at = if back { a } else { a.max(p) };
            for _ in 0..n {
                at = search_from(d, &w, at, back, matches!(m, Star(_)))?;
            }
            return Some((at, Span::Excl));
        }
        Definition => {
            // (evil-goto-definition-search: the word's first place in the text)
            let (a, b) = word_at(d.buf.text(), p)?;
            let w = d.buf.text()[a..b].to_string();
            ev.search = Some((w.clone(), false));
            let t = d.buf.text();
            let edge = |i: usize| i == 0 || i >= t.len() || class(ch(t, i), false) != 1;
            let at = t.match_indices(w.as_str()).map(|(i, _)| i).find(|&i| (i == 0 || edge(prev_char(t, i))) && edge(i + w.len()))?;
            return Some((at, Span::Excl));
        }
        VisDown | VisUp | VisStart | VisFirst | VisEnd => {
            let (was, x) = (d.buf.sel(), d.buf.goal_x);
            d.buf.set_caret(p, false);
            let key = match m {
                VisDown => EditKey::Down(false),
                VisUp => EditKey::Up(false),
                VisEnd => EditKey::Kb(KbInput::End(false)),
                _ => EditKey::Kb(KbInput::Home(false)),
            };
            for _ in 0..if matches!(m, VisDown | VisUp) { n } else { 1 } {
                textdoc_apply(d, key, 0);
            }
            let mut q = d.buf.caret();
            d.buf.set_sel(was);
            d.buf.goal_x = x;
            let t = d.buf.text();
            if m == VisFirst {
                while q < le(t, q) && matches!(ch(t, q), ' ' | '\t') {
                    q = next_char(t, q);
                }
            }
            if m == VisEnd && q > ls(t, q) && q > p {
                q = prev_char(t, q);
            }
            let kind = if matches!(m, VisDown | VisUp) { Span::Line } else if m == VisEnd { Span::Incl } else { Span::Excl };
            return (q != p || kind != Span::Line).then_some((q, kind));
        }
        Mark(c, line) => {
            let q = mark_get(d, mark_id(c))?.min(d.buf.len());
            let t = d.buf.text();
            return Some(if line { (fnb(t, q), Span::Line) } else { (q, Span::Excl) });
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
        BackEnd(big) => {
            let mut q = p;
            for _ in 0..n {
                q = word_back_end(t, q, big);
            }
            (q, Span::Incl)
        }
        LastNonBlank => {
            let l = line_at(t, line_no(t, p) + n - 1);
            let e = le(t, l);
            let mut q = e;
            while q > l && matches!(ch(t, prev_char(t, q)), ' ' | '\t') {
                q = prev_char(t, q);
            }
            (if q > l { prev_char(t, q) } else { l }, Span::Incl)
        }
        CurLine => (fnb(t, line_at(t, (line_no(t, p) + n - 1).min(max_line(t)))), Span::Line),
        Column => (at_col(t, s, n - 1), Span::Excl),
        LinePercent => {
            let len = t[s..e].chars().count();
            (at_col(t, s, (len * count.unwrap_or(50).min(100) + 99) / 100), Span::Excl)
        }
        Char => {
            let k = count.unwrap_or(1).max(1) - 1;
            (t.char_indices().nth(k).map_or(t.len(), |(i, _)| i), Span::Excl)
        }
        Unmatched(c) => {
            let (open, close) = if matches!(c, '(' | ')') { ('(', ')') } else { ('{', '}') };
            let mut q = p;
            for _ in 0..n {
                q = if c == open { open_of(t, q, open, close)? } else { close_after(t, q, open, close)? };
            }
            (q, Span::Excl)
        }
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
            // (the column kept, as evil-ensure-column does with evil-start-of-line nil)
            let col = *ev.col.get_or_insert_with(|| col_of(t, p));
            (at_col(t, line_at(t, l), col), Span::Line)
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
        Match if count.is_some() => {
            // (a count: that percent of the lines, the column kept)
            let lines = max_line(t) + 1;
            let l = ((count.unwrap_or(100).min(100) * lines + 99) / 100).max(1) - 1;
            let col = *ev.col.get_or_insert_with(|| col_of(t, p));
            (at_col(t, line_at(t, l), col), Span::Line)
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
            let col = *ev.col.get_or_insert_with(|| col_of(t, p));
            (at_col(t, line_at(t, l), col), Span::Line)
        }
        NextLine | PrevLine => {
            let l = line_no(t, p);
            let to = if m == NextLine { (l + n).min(max_line(t)) } else { l.saturating_sub(n) };
            if to == l {
                return None;
            }
            (fnb(t, line_at(t, to)), Span::Line)
        }
        _ => return None,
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
        Obj::Word(_) | Obj::Symbol => {
            if p >= e {
                return None;
            }
            // (a symbol: letters, digits, `_` and `-`)
            let big = o == Obj::Word(true);
            let class = |c: char, big: bool| -> u8 {
                if o != Obj::Symbol {
                    class(c, big)
                } else if c.is_whitespace() {
                    0
                } else if c.is_alphanumeric() || c == '_' || c == '-' {
                    1
                } else {
                    2
                }
            };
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

/// A mark's id in TextBuf::marks: ` and ' are one mark (the place before the last jump).
fn mark_id(c: char) -> u32 {
    if c == '\'' {
        '`' as u32
    } else {
        c as u32
    }
}

fn mark_get(d: &TextDoc, id: u32) -> Option<usize> {
    d.buf.marks.iter().find(|m| m.0 == id).map(|m| m.1)
}

fn mark_set(d: &mut TextDoc, id: u32, p: usize) {
    match d.buf.marks.iter_mut().find(|m| m.0 == id) {
        Some(m) => m.1 = p,
        None => d.buf.marks.push((id, p)),
    }
}

/// The buffer's jump list, oldest first.
fn jumps(d: &TextDoc) -> Vec<usize> {
    let mut v: Vec<(u32, usize)> = d.buf.marks.iter().filter(|m| m.0 >= JUMP).copied().collect();
    v.sort();
    v.into_iter().map(|m| m.1).collect()
}

fn set_jumps(d: &mut TextDoc, v: &[usize]) {
    d.buf.marks.retain(|m| m.0 < JUMP);
    d.buf.marks.extend(v.iter().enumerate().map(|(i, &p)| (JUMP + i as u32, p)));
}

/// A jump from p (G, %, n, a mark...): p kept as the place before it (the backquote mark) and put last in the jump
/// list, an older place on its line taken out.
fn jump_from(ev: &mut Evil, d: &mut TextDoc, p: usize) {
    let t = d.buf.text();
    let l = line_no(t, p.min(t.len()));
    let mut v: Vec<usize> = jumps(d).into_iter().filter(|&q| line_no(t, q.min(t.len())) != l).collect();
    v.push(p);
    if v.len() > JUMPS_MAX {
        v.remove(0);
    }
    set_jumps(d, &v);
    mark_set(d, '`' as u32, p);
    ev.jump_at = None;
}

/// Whether a motion is a jump (Evil's `:jump t`).
fn is_jump(m: Motion) -> bool {
    use Motion::*;
    matches!(m, Top | Bottom | Match | ParaNext | ParaPrev | ScreenTop | ScreenMid | ScreenBot | SearchNext(_) | Star(_) | StarPart(_) | Definition | Mark(..) | Unmatched(_))
}

/// What a yank or a delete keeps (Evil's registers): in `reg` when one was named (A to Z appended to a to z), "0 for
/// a yank without one, "- for a delete of less than a line without one; and always (but for "_) as the kill ring's
/// latest, which is the unnamed register and goes on the clipboard.
fn store(ev: &mut Evil, reg: Option<char>, s: String, lines: bool, yank: bool) {
    match reg {
        Some('_') => return,
        Some(c) if c.is_ascii_lowercase() => {
            ev.regs.insert(c, (s.clone(), lines));
        }
        Some(c) if c.is_ascii_uppercase() => {
            let e = ev.regs.entry(c.to_ascii_lowercase()).or_default();
            e.0.push_str(&s);
            e.1 |= lines;
        }
        None if yank => {
            ev.regs.insert('0', (s.clone(), lines));
        }
        None if !s.contains('\n') => {
            ev.regs.insert('-', (s.clone(), lines));
        }
        _ => {}
    }
    ev.ring.insert(0, (s.clone(), lines));
    ev.ring.truncate(9);
    ev.clip_out = Some(s.clone());
    ev.reg = s;
    ev.reg_lines = lines;
}

/// What register `reg` holds for a paste and whether it is lines (None: the unnamed one, or the clipboard when that
/// differs from it). None when it holds nothing.
fn fetch(ev: &Evil, reg: Option<char>) -> Option<(String, bool)> {
    let r = match reg {
        None | Some('"') => {
            if !ev.clip.is_empty() && ev.clip != ev.reg {
                (ev.clip.clone(), false)
            } else {
                (ev.reg.clone(), ev.reg_lines)
            }
        }
        Some('+' | '*') if !ev.clip.is_empty() => (ev.clip.clone(), ev.clip == ev.reg && ev.reg_lines),
        Some('+' | '*') => (ev.reg.clone(), ev.reg_lines),
        Some(c @ '1'..='9') => ev.ring.get(c as usize - '1' as usize).cloned()?,
        Some(c) => ev.regs.get(&c.to_ascii_lowercase()).cloned()?,
    };
    (!r.0.is_empty()).then_some(r)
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
    ev.rep.clear();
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

/// Keys typed in insert state made again (`.`, a count); in replace state each takes a character's place.
fn replay(ev: &mut Evil, d: &mut TextDoc, keys: &[EditKey], t: u32) {
    for &k in keys {
        if ev.state == State::Replace {
            replace_key(ev, d, k, t);
        } else {
            textdoc_apply(d, k, t);
        }
    }
}

/// The text keys typed in insert state put in (the `.` register's).
fn typed(keys: &[EditKey]) -> String {
    let mut s = String::new();
    for k in keys {
        match *k {
            EditKey::Kb(KbInput::Char(c)) => s.extend(char::from_u32(c)),
            EditKey::Kb(KbInput::Done) => s.push('\n'),
            EditKey::Tab => s.push('\t'),
            EditKey::Kb(KbInput::Backspace) => {
                s.pop();
            }
            _ => {}
        }
    }
    s
}

/// Insert (or replace) state left: a count's copies made, the change and its typing joined into one undo step and
/// kept for `.`, what was typed kept in the `.` register, the cursor back on the last character typed.
pub fn evil_leave_insert(ev: &mut Evil, d: &mut TextDoc, t: u32) {
    if !matches!(ev.state, State::Insert | State::Replace) {
        return;
    }
    let keys = std::mem::take(&mut ev.ins);
    if let (Some(c), State::Insert) = (ev.rec, ev.state) {
        for _ in 1..ev.ins_count {
            if let Act::Insert(k @ (b'o' | b'O')) = c.act {
                open_line(d, k == b'O', t);
            }
            replay(ev, d, &keys, t);
        }
    }
    d.hist.join_since(ev.ins_mark);
    ev.regs.insert('.', (typed(&keys), false));
    if let Some(c) = ev.rec.take() {
        ev.last = Some((c, keys));
    }
    ev.state = State::Normal;
    ev.once = false;
    ev.rep.clear();
    ev.comp = None;
    let p = d.buf.caret();
    mark_set(d, '^' as u32, p);
    mark_set(d, '.' as u32, p);
    let text = d.buf.text();
    let q = if p > ls(text, p) { prev_char(text, p) } else { p };
    put(d, clamp(d.buf.text(), q));
    ev.col = None;
}

/// A key typed in replace state: a character takes the place of the one under the cursor (put in at a line's end),
/// DEL gives back what the last one took the place of (past them it only moves back), RET puts a line break in.
/// Noted for `.`. False when it is none of those.
pub fn replace_key(ev: &mut Evil, d: &mut TextDoc, key: EditKey, t: u32) -> bool {
    let p = d.buf.caret();
    let text = d.buf.text();
    match key {
        EditKey::Kb(KbInput::Char(c)) => {
            let Some(c) = char::from_u32(c) else { return false };
            let e = le(text, p);
            let (to, was) = if p < e { (next_char(text, p), Some(ch(text, p))) } else { (p, None) };
            if !textdoc_replace(d, p, to, &c.to_string(), t) {
                return false;
            }
            d.buf.set_caret(p + c.len_utf8(), false);
            ev.rep.push(was);
        }
        EditKey::Kb(KbInput::Done) => {
            if !textdoc_replace(d, p, p, "\n", t) {
                return false;
            }
            d.buf.set_caret(p + 1, false);
            ev.rep.push(None);
        }
        EditKey::Kb(KbInput::Backspace) => {
            if p == 0 {
                return false;
            }
            let q = prev_char(text, p);
            match ev.rep.pop() {
                Some(Some(c)) => {
                    textdoc_replace(d, q, p, &c.to_string(), t);
                }
                Some(None) => {
                    textdoc_replace(d, q, p, "", t);
                }
                None => {}
            }
            d.buf.set_caret(q, false);
        }
        _ => return false,
    }
    if ev.ins.len() < INSERT_KEYS_MAX {
        ev.ins.push(key);
    }
    true
}

/// Text put in at the caret in insert state (C-a, C-r, C-k, C-q, C-y, C-e), noted for `.` as if typed.
pub fn ins_text(ev: &mut Evil, d: &mut TextDoc, s: &str, t: u32) -> bool {
    if s.is_empty() {
        return false;
    }
    let keys: Vec<EditKey> = s
        .chars()
        .map(|c| match c {
            '\n' => EditKey::Kb(KbInput::Done),
            '\t' => EditKey::Tab,
            c => EditKey::Kb(KbInput::Char(c as u32)),
        })
        .collect();
    if ev.state == State::Replace {
        for k in keys {
            replace_key(ev, d, k, t);
        }
        return true;
    }
    let p = d.buf.caret();
    if !textdoc_replace(d, p, p, s, t) {
        return false;
    }
    d.buf.set_caret(p + s.len(), false);
    for k in keys {
        if ev.ins.len() < INSERT_KEYS_MAX {
            ev.ins.push(k);
        }
    }
    true
}

/// Insert state's C-w (evil-delete-backward-word): back to the word's start, not past the line's start; at a line's
/// start the line break before it. In replace state, DEL's to there.
pub fn ins_delete_word(ev: &mut Evil, d: &mut TextDoc, t: u32) -> bool {
    let text = d.buf.text();
    let p = d.buf.caret();
    let s = ls(text, p);
    let b = if p > s {
        word_back(text, p, false).max(s)
    } else if p > 0 {
        p - 1
    } else {
        return false;
    };
    if ev.state == State::Replace {
        while d.buf.caret() > b && replace_key(ev, d, EditKey::Kb(KbInput::Backspace), t) {}
        return true;
    }
    let ok = textdoc_replace(d, b, p, "", t);
    d.buf.set_caret(b, false);
    ok
}

/// Insert state's C-u with evil-want-C-u-delete (evil-delete-back-to-indentation): back to the line's first
/// non-blank, or from there to the line's start, or at the start the line break before.
pub fn ins_delete_indent(ev: &mut Evil, d: &mut TextDoc, t: u32) -> bool {
    let text = d.buf.text();
    let p = d.buf.caret();
    let s = ls(text, p);
    let f = fnb(text, s).min(le(text, s));
    let b = if p > f {
        f
    } else if p > s {
        s
    } else if p > 0 {
        p - 1
    } else {
        return false;
    };
    if ev.state == State::Replace {
        while d.buf.caret() > b && replace_key(ev, d, EditKey::Kb(KbInput::Backspace), t) {}
        return true;
    }
    let ok = textdoc_replace(d, b, p, "", t);
    d.buf.set_caret(b, false);
    ok
}

/// The place `col` characters into the line starting at s, its end at most (insert state's cursor may be there).
fn at_col_end(t: &str, s: usize, col: usize) -> usize {
    let e = le(t, s);
    let mut q = s;
    for _ in 0..col {
        if q >= e {
            break;
        }
        q = next_char(t, q);
    }
    q
}

/// Lines from the one holding `from` to the one holding `to` shifted `n` times evil-shift-width (`w`) right (n < 0:
/// left), to a multiple of it (evil-shift-round), with spaces; blank lines emptied unless `keep` (C-t and C-d). The
/// edits, and how many columns the first line moved.
fn shift_edits(t: &str, from: usize, to: usize, n: i64, w: usize, keep: bool) -> (Vec<TextEdit>, i64) {
    let w = w.max(1) as i64;
    let last = ls(t, to.min(t.len()));
    let mut out = Vec::new();
    let mut first = None;
    let mut s = ls(t, from.min(t.len()));
    loop {
        let e = le(t, s);
        let line = &t[s..e];
        let ws = line.len() - line.trim_start_matches([' ', '\t']).len();
        let mut indent = 0i64;
        for c in line[..ws].chars() {
            indent = if c == '\t' { (indent / 8 + 1) * 8 } else { indent + 1 };
        }
        let new = if n > 0 { (indent / w + n) * w } else { (indent / w + n + i64::from(indent % w != 0)) * w }.max(0);
        first.get_or_insert(new - indent);
        let ins = if ws == line.len() && !keep { String::new() } else { " ".repeat(new as usize) };
        if ins != line[..ws] {
            out.push(TextEdit { at: s, del: ws, ins });
        }
        if e >= t.len() || s >= last {
            break;
        }
        s = e + 1;
    }
    // (textdoc_edits takes them from the text's end back)
    out.reverse();
    (out, first.unwrap_or(0))
}

/// Insert state's C-t and C-d (evil-shift-right-line, evil-shift-left-line): the line shifted by evil-shift-width,
/// the cursor with its text.
pub fn ins_shift(ev: &mut Evil, d: &mut TextDoc, left: bool, t: u32) -> bool {
    let text = d.buf.text();
    let p = d.buf.caret();
    let s = ls(text, p);
    let col = col_of(text, p) as i64;
    let (edits, moved) = shift_edits(text, p, p, if left { -1 } else { 1 }, ev.want.shift, true);
    if edits.is_empty() || !textdoc_edits(d, &edits, t) {
        return false;
    }
    let q = at_col_end(d.buf.text(), s, (col + moved).max(0) as usize);
    d.buf.set_caret(q, false);
    true
}

/// Insert state's C-y and C-e (evil-copy-from-above, evil-copy-from-below): the character at the cursor's column on
/// the line above (below), the nearest one not blank, put in.
pub fn ins_copy_line(ev: &mut Evil, d: &mut TextDoc, below: bool, t: u32) -> bool {
    let text = d.buf.text();
    let p = d.buf.caret();
    let col = col_of(text, p);
    let mut l = line_no(text, p) as i64;
    let s = loop {
        l += if below { 1 } else { -1 };
        if l < 0 || l > max_line(text) as i64 {
            return false;
        }
        let s = line_at(text, l as usize);
        if !text[s..le(text, s)].trim().is_empty() {
            break s;
        }
    };
    let q = at_col_end(text, s, col);
    if q >= le(text, s) {
        return false;
    }
    let c = ch(text, q).to_string();
    ins_text(ev, d, &c, t)
}

/// Insert state's C-n (evil-complete-next: the nearest word before the cursor that starts as the one typed does, then
/// those after it) and C-p (after first, then before); again, the next of them, back to what was typed after the
/// last.
pub fn ins_complete(ev: &mut Evil, d: &mut TextDoc, next: bool, t: u32) -> bool {
    let text = d.buf.text();
    let p = d.buf.caret();
    let again = ev.comp.as_ref().is_some_and(|c| c.0 + c.2[c.3].len() == p && text.get(c.0..p) == Some(c.2[c.3].as_str()));
    if !again {
        let mut a = p;
        while a > 0 && class(ch(text, prev_char(text, a)), false) == 1 {
            a = prev_char(text, a);
        }
        let pre = text[a..p].to_string();
        if pre.is_empty() {
            return false;
        }
        let words = |s: &str| s.split(|c: char| class(c, false) != 1).filter(|w| !w.is_empty()).map(str::to_string).collect::<Vec<String>>();
        let before: Vec<String> = words(&text[..a]).into_iter().rev().collect();
        let after = words(&text[p..]);
        let mut list = vec![pre.clone()];
        let order = if next { [before, after] } else { [after, before] };
        for w in order.into_iter().flatten() {
            if w.starts_with(&pre) && w != pre && !list.contains(&w) {
                list.push(w);
            }
        }
        ev.comp = Some((a, pre, list, 0));
    }
    let Some(c) = ev.comp.as_mut() else { return false };
    if c.2.len() < 2 {
        return false;
    }
    let now = c.2[c.3].clone();
    c.3 = (c.3 + 1) % c.2.len();
    let new = c.2[c.3].clone();
    let at = c.0;
    let ok = textdoc_replace(d, at, at + now.len(), &new, t);
    d.buf.set_caret(at + new.len(), false);
    ok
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

/// The `<` and `>` marks at visual state's ends, for gv and `:'<,'>`.
fn visual_marks(ev: &mut Evil, d: &mut TextDoc) {
    mark_set(d, '<' as u32, ev.vstart.min(ev.vcur));
    mark_set(d, '>' as u32, ev.vstart.max(ev.vcur));
    ev.vlast = ev.vlines;
}

/// Visual state left, the cursor where it was.
fn leave_visual(ev: &mut Evil, d: &mut TextDoc) {
    visual_marks(ev, d);
    ev.state = State::Normal;
    let p = clamp(d.buf.text(), ev.vcur);
    put(d, p);
}

/// [from, to)'s letters as g~ (`Invert`, and ~), gu, gU and g? have them.
fn cased(s: &str, op: Op) -> String {
    match op {
        Op::Lower => s.to_lowercase(),
        Op::Upper => s.to_uppercase(),
        Op::Rot13 => s
            .chars()
            .map(|c| match c {
                'a'..='z' => (((c as u8 - b'a' + 13) % 26) + b'a') as char,
                'A'..='Z' => (((c as u8 - b'A' + 13) % 26) + b'A') as char,
                c => c,
            })
            .collect(),
        _ => s
            .chars()
            .flat_map(|c| -> Vec<char> {
                if c.is_lowercase() {
                    c.to_uppercase().collect()
                } else {
                    c.to_lowercase().collect()
                }
            })
            .collect(),
    }
}

/// The lines of [from, to) filled to `width` (gq, gw): each run of lines that are not blank one paragraph.
fn filled(t: &str, from: usize, to: usize, width: usize) -> String {
    let body = t[from..to].strip_suffix('\n').unwrap_or(&t[from..to]);
    let mut out: Vec<String> = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    for line in body.split('\n') {
        if line.trim().is_empty() {
            if !para.is_empty() {
                out.push(crate::grimacsedit::fill_lines(&para, width));
                para.clear();
            }
            out.push(line.to_string());
        } else {
            para.push(line);
        }
    }
    if !para.is_empty() {
        out.push(crate::grimacsedit::fill_lines(&para, width));
    }
    let mut s = out.join("\n");
    if t[from..to].ends_with('\n') {
        s.push('\n');
    }
    s
}

/// An operator on [from, to) (`lines`: whole lines) from the cursor at p; `col`: the column a line operator leaves
/// the cursor at (evil-operator-start-col; None: the first non-blank).
#[allow(clippy::too_many_arguments)]
fn apply_op(ev: &mut Evil, d: &mut TextDoc, op: Op, from: usize, to: usize, lines: bool, p: usize, mark: u64, c: Option<Command>, col: Option<usize>, t: u32) -> Out {
    let text = d.buf.text();
    let mut reg = text[from..to].to_string();
    if lines && !reg.ends_with('\n') {
        reg.push('\n');
    }
    let r = c.and_then(|c| c.reg);
    let line_cursor = |d: &mut TextDoc, at: usize| {
        let t2 = d.buf.text();
        let at = at.min(t2.len());
        let q = match col {
            Some(k) => at_col(t2, ls(t2, at), k),
            None => fnb(t2, at),
        };
        put(d, clamp(d.buf.text(), q));
    };
    match op {
        Op::Yank => {
            store(ev, r, reg, lines, true);
            let q = if lines { p } else { from.min(p) };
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
            store(ev, r, reg, lines, false);
            if !textdoc_replace(d, a, to, "", t) {
                return Out::None;
            }
            let t2 = d.buf.text();
            let mut q = a.min(t2.len());
            if lines {
                if q == t2.len() && q > 0 && t2.ends_with('\n') {
                    q -= 1;
                }
                line_cursor(d, q);
            } else {
                put(d, clamp(t2, q));
            }
            Out::Edited
        }
        Op::Change => {
            let (a, b) = if lines {
                let b = if text[from..to].ends_with('\n') { to - 1 } else { to };
                (fnb(text, from).min(b), b)
            } else {
                (from, to)
            };
            store(ev, r, reg, lines, false);
            let edited = a < b && textdoc_replace(d, a, b, "", t);
            enter_insert(ev, d, a, c, mark);
            if edited {
                Out::Edited
            } else {
                Out::Moved
            }
        }
        Op::Indent | Op::Outdent => {
            let last = if to > from { prev_char(text, to) } else { from };
            let levels = c.map_or(1, |c| if matches!(c.act, Act::VisOp(..)) { c.count.unwrap_or(1) } else { 1 }).min(16) as i64;
            let n = if op == Op::Outdent { -levels } else { levels };
            let (edits, _) = shift_edits(text, from, last.max(from), n, ev.want.shift, false);
            let did = !edits.is_empty() && textdoc_edits(d, &edits, t);
            line_cursor(d, from);
            if did {
                Out::Edited
            } else {
                Out::None
            }
        }
        Op::Invert | Op::Lower | Op::Upper | Op::Rot13 => {
            let s = cased(&text[from..to], op);
            let did = s != text[from..to] && textdoc_replace(d, from, to, &s, t);
            let q = clamp(d.buf.text(), from);
            put(d, q);
            if did {
                Out::Edited
            } else {
                Out::Moved
            }
        }
        Op::Fill(keep) => {
            let (a, b) = (ls(text, from), le_nl(text, if to > from { prev_char(text, to) } else { from }));
            let s = filled(text, a, b, ev.want.fill);
            let same = s == text[a..b];
            mark_set(d, 0xFFFF, p);
            let did = !same && textdoc_replace(d, a, b, &s, t);
            let back = mark_get(d, 0xFFFF).unwrap_or(p);
            d.buf.marks.retain(|m| m.0 != 0xFFFF);
            let t2 = d.buf.text();
            let q = if keep { back } else { fnb(t2, ls(t2, prev_char(t2, (a + s.len()).min(t2.len())).max(a))) };
            put(d, clamp(d.buf.text(), q));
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
    if !matches!(c.act, Act::PastePop(_)) {
        ev.pasted = None;
    }
    let out = if ev.state == State::Visual { visual_exec(ev, d, c, v, mark, t) } else { normal_exec(ev, d, c, v, mark, t) };
    if !matches!(ev.state, State::Insert | State::Replace) {
        d.hist.join_since(mark);
    }
    if out == Out::Edited {
        let p = d.buf.caret();
        mark_set(d, '.' as u32, p);
    }
    ev.col_at = d.buf.caret();
    out
}

/// p or P's text put in (`n` times, before p or after it; `after`: gp and gP's cursor after it).
#[allow(clippy::too_many_arguments)]
fn paste(d: &mut TextDoc, s: &str, lines: bool, before: bool, after: bool, n: usize, p: usize, t: u32) -> Out {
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
        let len = ins.len();
        if !textdoc_replace(d, at, at, &ins, t) {
            return Out::None;
        }
        let t2 = d.buf.text();
        let q = if after { (at + len).min(t2.len()) } else { fnb(t2, first.min(t2.len())) };
        put(d, clamp(d.buf.text(), q).max(if after { q.min(d.buf.len()) } else { 0 }));
    } else {
        let at = if before || p >= le(t0, p) { p } else { next_char(t0, p) };
        if !textdoc_replace(d, at, at, &body, t) {
            return Out::None;
        }
        let end = at + body.len();
        let q = if after { end } else { prev_char(d.buf.text(), end).max(at) };
        put(d, q);
    }
    Out::Edited
}

/// J and gJ (`spaces` false) on line l: the line break after it taken out; J also the next line's indent and the
/// blanks at this one's end, with one space between unless at a `)` or after a `(` or an empty line (fixup-whitespace).
fn join_at(d: &mut TextDoc, l: usize, spaces: bool, t: u32) -> Option<usize> {
    let t0 = d.buf.text();
    let e = le(t0, l);
    if e >= t0.len() {
        return None;
    }
    if !spaces {
        return textdoc_replace(d, e, e + 1, "", t).then_some(e);
    }
    let mut a = e;
    while a > ls(t0, e) && matches!(ch(t0, a - 1), ' ' | '\t') {
        a -= 1;
    }
    let mut r = e + 1;
    while r < t0.len() && matches!(ch(t0, r), ' ' | '\t') {
        r += 1;
    }
    let sep = if le(t0, r) == r || t0[r..].starts_with(')') || a == ls(t0, e) || t0[..a].ends_with('(') { "" } else { " " };
    textdoc_replace(d, a, r, sep, t).then_some(a)
}

fn normal_exec(ev: &mut Evil, d: &mut TextDoc, c: Command, v: View, mark: u64, t: u32) -> Out {
    let n = c.count.unwrap_or(1).max(1);
    let c0 = d.buf.caret();
    let collapsed = d.buf.has_selection() && put(d, c0);
    let p = clamp(d.buf.text(), d.buf.caret());
    if c0 != ev.col_at || !matches!(c.act, Act::Move(Motion::Down | Motion::Up | Motion::HalfDown | Motion::HalfUp)) {
        ev.col = None;
    }
    let start_col = col_of(d.buf.text(), p);
    let out = match c.act {
        Act::Move(m) => match motion(ev, d, m, p, c.count, v, false) {
            Some((q, _)) => {
                let q = clamp(d.buf.text(), q);
                if is_jump(m) && q != p {
                    jump_from(ev, d, p);
                }
                if put(d, q) {
                    Out::Moved
                } else {
                    Out::None
                }
            }
            None if matches!(m, Motion::SearchNext(_) | Motion::Star(_) | Motion::StarPart(_)) => Out::NotFound,
            None => Out::None,
        },
        Act::Operate(op, tg) => {
            let t0 = d.buf.text();
            let mut col = Some(start_col);
            let r = match tg {
                Target::Lines => {
                    let l = line_no(t0, p);
                    let last = (l + n - 1).min(max_line(t0));
                    Some((line_at(t0, l), le_nl(t0, line_at(t0, last)), true))
                }
                Target::Inner(o) | Target::Around(o) => object(t0, p, o, matches!(tg, Target::Inner(_)), n),
                Target::Motion(m) => {
                    if matches!(m, Motion::Word(_)) {
                        col = None;
                    }
                    if op == Op::Change && matches!(m, Motion::Word(_)) && class(ch(t0, p), false) != 0 && p < le(t0, p) {
                        // (cw changes to the word's end, as ce)
                        let big = m == Motion::Word(true);
                        let mut q = word_here_end(t0, p, big);
                        for _ in 1..n {
                            q = word_end(t0, q, big);
                        }
                        Some(range(t0, p, q, Span::Incl))
                    } else {
                        motion(ev, d, m, p, c.count, v, true).map(|(q, k)| {
                            let t1 = d.buf.text();
                            let (a, b, lines) = range(t1, p, q, k);
                            // (evil-delete's "Vi strangeness": from a line's start to a line's end over lines,
                            // whole lines)
                            if op == Op::Delete && !lines && k != Span::Line && a == ls(t1, a) && (b == t1.len() || ch(t1, b) == '\n') && line_no(t1, b) > line_no(t1, a) {
                                (a, le_nl(t1, b), true)
                            } else {
                                (a, b, lines)
                            }
                        })
                    }
                }
            };
            match r {
                Some((a, b, lines)) => apply_op(ev, d, op, a, b, lines, p, mark, Some(c), col, t),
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
        Act::Join(spaces) => {
            let mut did = false;
            let l = ls(d.buf.text(), p);
            for _ in 0..n.max(2) - 1 {
                match join_at(d, l, spaces, t) {
                    Some(q) => {
                        did = true;
                        put(d, clamp(d.buf.text(), q));
                    }
                    None => break,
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
            let s = cased(&t0[p..q], Op::Invert);
            if q == p || !textdoc_replace(d, p, q, &s, t) {
                return Out::None;
            }
            let q = clamp(d.buf.text(), q.min(d.buf.len()));
            put(d, q);
            Out::Edited
        }
        Act::Paste(before, after) => {
            let Some((s, lines)) = fetch(ev, c.reg) else { return Out::None };
            let out = paste(d, &s, lines, before, after, n, p, t);
            if out == Out::Edited && c.reg.is_none() {
                ev.pasted = Some((c, 0));
            }
            out
        }
        Act::PastePop(newer) => {
            // (evil-paste-pop: the last paste's text taken back, the kill ring's next put in its place)
            let Some((pc, i)) = ev.pasted else { return Out::None };
            let j = if newer { i.checked_sub(1) } else { Some(i + 1) };
            let Some((s, lines)) = j.and_then(|j| ev.ring.get(j).cloned()) else { return Out::None };
            d.hist.undo(&mut d.buf);
            let q = clamp(d.buf.text(), d.buf.selection().0);
            let Act::Paste(before, after) = pc.act else { return Out::None };
            let out = paste(d, &s, lines, before, after, pc.count.unwrap_or(1).max(1), q, t);
            ev.pasted = Some((pc, j.unwrap_or(0)));
            out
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
            if matches!(ev.state, State::Insert | State::Replace) {
                replay(ev, d, &keys, t);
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
                        b'0' => s,
                        // (gi: where insert state was left last)
                        b'g' => mark_get(d, '^' as u32).unwrap_or(p).min(t0.len()),
                        _ => p,
                    };
                    enter_insert(ev, d, q, Some(c), mark);
                    return Out::Moved;
                }
            }
        }
        Act::ReplaceState => {
            enter_insert(ev, d, p, Some(c), mark);
            ev.state = State::Replace;
            return Out::Moved;
        }
        Act::EmacsState | Act::EmacsOnce => {
            ev.state = State::Emacs;
            ev.emacs_once = u8::from(c.act == Act::EmacsOnce);
            ev.emacs_from_insert = false;
            return Out::Moved;
        }
        Act::Visual(lines) => {
            ev.state = State::Visual;
            ev.vstart = p;
            ev.vcur = p;
            ev.vlines = lines;
            show_visual(ev, d);
            return Out::Moved;
        }
        Act::VisRestore => {
            let (Some(a), Some(b)) = (mark_get(d, '<' as u32), mark_get(d, '>' as u32)) else { return Out::None };
            let t0 = d.buf.text();
            ev.state = State::Visual;
            ev.vstart = clamp(t0, a);
            ev.vcur = clamp(t0, b);
            ev.vlines = ev.vlast;
            show_visual(ev, d);
            return Out::Moved;
        }
        Act::SetMark(m) => {
            mark_set(d, mark_id(m), p);
            Out::None
        }
        Act::Scroll(k) => {
            if let Some(l) = c.count {
                let t0 = d.buf.text();
                put(d, fnb(t0, line_at(t0, l.max(1) - 1)));
            }
            textview_recenter(d, match k {
                b't' | b'\n' => 0,
                b'z' | b'.' => 1,
                _ => 2,
            });
            if matches!(k, b'\n' | b'.' | b'-') {
                let q = fnb(d.buf.text(), d.buf.caret());
                put(d, q);
            }
            Out::Moved
        }
        Act::ScrollLine(down) => {
            let moved = textview_scroll_lines(d, if down { n as i32 } else { -(n as i32) });
            let q = clamp(d.buf.text(), d.buf.caret());
            put(d, q);
            if moved {
                Out::Moved
            } else {
                Out::None
            }
        }
        Act::Page(down) => {
            let mut moved = false;
            for _ in 0..n {
                moved |= textview_page(d, down, true);
            }
            let q = clamp(d.buf.text(), d.buf.caret());
            put(d, q);
            if moved {
                Out::Moved
            } else {
                Out::None
            }
        }
        Act::Jump(on) => {
            let mut v = jumps(d);
            let at = match ev.jump_at {
                Some(i) if i < v.len() => i,
                _ if on => return Out::None,
                _ => {
                    // (C-o from past the list's end: here kept first, to come back to with C-i)
                    jump_from(ev, d, p);
                    v = jumps(d);
                    v.len() - 1
                }
            };
            let to = if on { at + n } else { at.saturating_sub(n) };
            if to >= v.len() || to == at {
                return Out::None;
            }
            ev.jump_at = Some(to);
            let q = clamp(d.buf.text(), v[to]);
            if put(d, q) {
                Out::Moved
            } else {
                Out::None
            }
        }
        Act::LastChange => {
            let Some(q) = mark_get(d, '.' as u32) else { return Out::None };
            let q = clamp(d.buf.text(), q);
            if put(d, q) {
                Out::Moved
            } else {
                Out::None
            }
        }
        Act::Search(back) => return Out::Search(back),
        Act::Ex => return Out::Ex,
        _ => Out::None,
    };
    if evil_changes(&c) && ev.state == State::Normal && out == Out::Edited && !matches!(c.act, Act::Undo | Act::Redo | Act::PastePop(_)) {
        ev.last = Some((c, Vec::new()));
    }
    if out == Out::None && collapsed {
        return Out::Moved;
    }
    out
}

fn visual_exec(ev: &mut Evil, d: &mut TextDoc, c: Command, v: View, mark: u64, t: u32) -> Out {
    if c.act == Act::VisRestore {
        // (gv in visual state: this selection and the last swapped)
        let (Some(a), Some(b)) = (mark_get(d, '<' as u32), mark_get(d, '>' as u32)) else { return Out::None };
        let was = (ev.vstart.min(ev.vcur), ev.vstart.max(ev.vcur), ev.vlines);
        let t0 = d.buf.text();
        ev.vstart = clamp(t0, a);
        ev.vcur = clamp(t0, b);
        ev.vlines = ev.vlast;
        mark_set(d, '<' as u32, was.0);
        mark_set(d, '>' as u32, was.1);
        ev.vlast = was.2;
        show_visual(ev, d);
        return Out::Moved;
    }
    visual_marks(ev, d);
    let text = d.buf.text();
    let (a, b) = visual_range(text, ev.vstart, ev.vcur, ev.vlines);
    let n = c.count.unwrap_or(1).max(1);
    match c.act {
        Act::Move(m) => {
            let Some((q, _)) = motion(ev, d, m, ev.vcur, c.count, v, false) else { return Out::None };
            if !matches!(m, Motion::Down | Motion::Up | Motion::HalfDown | Motion::HalfUp | Motion::LineEnd) {
                ev.col = None;
            }
            if is_jump(m) {
                let p = ev.vcur;
                jump_from(ev, d, p);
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
        Act::VisObj(o, inner) => {
            let Some((x, y, lines)) = object(text, ev.vcur, o, inner, n) else { return Out::None };
            if y > x {
                ev.vstart = x;
                ev.vcur = clamp(d.buf.text(), prev_char(d.buf.text(), y));
                ev.vlines = lines;
            }
            show_visual(ev, d);
            Out::Moved
        }
        Act::VisOp(op, force) => {
            let lines = ev.vlines || force;
            let (a, b) = visual_range(text, ev.vstart, ev.vcur, lines);
            let p = ev.vstart.min(ev.vcur);
            ev.state = State::Normal;
            put(d, p);
            let out = apply_op(ev, d, op, a, b, lines, p, mark, Some(c), None, t);
            if out == Out::None {
                return Out::Moved;
            }
            out
        }
        Act::VisReplace(r) => {
            ev.state = State::Normal;
            let s: String = text[a..b].chars().map(|x| if x == '\n' { x } else { r }).collect();
            let did = textdoc_replace(d, a, b, &s, t);
            put(d, clamp(d.buf.text(), a));
            if did {
                Out::Edited
            } else {
                Out::Moved
            }
        }
        Act::VisPaste(before) => {
            // (evil-visual-paste: the selection's place taken by the register's text; what it held goes to the
            // unnamed register, but for P: evil-kill-on-visual-paste the other way)
            let Some((s, reg_lines)) = fetch(ev, c.reg) else { return Out::None };
            let old = text[a..b].to_string();
            ev.state = State::Normal;
            let ins = match (ev.vlines, reg_lines) {
                (false, true) => format!("\n{s}"),
                (true, false) => format!("{s}\n"),
                _ => s.repeat(n),
            };
            if !textdoc_replace(d, a, b, &ins, t) {
                return Out::Moved;
            }
            if !before {
                store(ev, None, old, ev.vlines, false);
            }
            let t2 = d.buf.text();
            let q = if reg_lines || ev.vlines { fnb(t2, (a + usize::from(!ev.vlines && reg_lines)).min(t2.len())) } else { prev_char(t2, a + ins.len()).max(a) };
            put(d, clamp(d.buf.text(), q));
            Out::Edited
        }
        Act::VisInsert(append) => {
            ev.state = State::Normal;
            let q = match (append, ev.vlines) {
                (false, _) => a,
                (true, false) => b,
                (true, true) => le(text, prev_char(text, b).max(a)),
            };
            enter_insert(ev, d, q, Some(c), mark);
            Out::Moved
        }
        Act::VisJoin(spaces) => {
            ev.state = State::Normal;
            let lines = (line_no(text, prev_char(text, b).max(a)) - line_no(text, a)).max(1);
            let l = ls(text, a);
            let mut did = false;
            for _ in 0..lines {
                match join_at(d, l, spaces, t) {
                    Some(q) => {
                        did = true;
                        put(d, clamp(d.buf.text(), q));
                    }
                    None => break,
                }
            }
            if did {
                Out::Edited
            } else {
                put(d, clamp(d.buf.text(), a));
                Out::Moved
            }
        }
        Act::SetMark(m) => {
            mark_set(d, mark_id(m), ev.vcur);
            Out::None
        }
        Act::Search(back) => {
            leave_visual(ev, d);
            Out::Search(back)
        }
        Act::Ex => {
            // (the `:` line's '<,'> range: the selection's lines)
            leave_visual(ev, d);
            Out::Ex
        }
        _ => Out::None,
    }
}

/// Esc's: insert, replace, visual or Emacs state left (true), else false.
pub fn evil_escape(ev: &mut Evil, d: &mut TextDoc, t: u32) -> bool {
    ev.keys.clear();
    match ev.state {
        State::Insert | State::Replace => evil_leave_insert(ev, d, t),
        State::Visual => leave_visual(ev, d),
        State::Emacs => {
            ev.state = State::Normal;
            ev.emacs_once = 0;
            let p = clamp(d.buf.text(), d.buf.caret());
            put(d, p);
        }
        State::Normal => return false,
    }
    true
}

/// The keys of a pending command: `key` added, what they are read as (kept while more are wanted, dropped when they
/// are a command or none).
pub fn evil_push_parse(ev: &mut Evil, key: &str) -> Parse {
    ev.keys.push(key.to_string());
    let p = parse_with(&ev.keys, ev.state == State::Visual, ev.want);
    if p != Parse::Wait {
        ev.keys.clear();
    }
    p
}

/// evil_push_parse's command when one is complete (for the tests and the host).
pub fn evil_push(ev: &mut Evil, key: &str) -> Option<Command> {
    match evil_push_parse(ev, key) {
        Parse::Done(c) => Some(c),
        _ => None,
    }
}

/// A `:` line's address: a line's number, `.`, `$`, a mark (`'a`, `'<`), and what is added to it (`.+2`, `$-1`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Base {
    Num(usize),
    Dot,
    Last,
    Mark(char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Addr {
    pub base: Base,
    pub off: i64,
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
    /// wa, qa, wqa (and xa), up, e!
    WriteAll,
    QuitAll,
    WriteQuitAll,
    Update,
    Revert,
    /// bn (true), bp and bN; bd and bw; ls, buffers and files; noh
    BufferStep(bool),
    BufferKill(String),
    Buffers,
    NoHighlight,
    /// a command with a range (`%` is 1,$): d, y, j, >, <, m, t (co), s, &, &&, sor, u, red, an address alone
    Range(Option<(Addr, Addr)>, String, bool, String),
}

/// An address at the start of `s`, and the rest.
fn addr_at(s: &str) -> Option<(Addr, &str)> {
    let b = s.as_bytes();
    let (base, mut rest) = match b.first()? {
        b'.' => (Base::Dot, &s[1..]),
        b'$' => (Base::Last, &s[1..]),
        b'\'' => (Base::Mark(s[1..].chars().next()?), &s[1 + s[1..].chars().next()?.len_utf8()..]),
        c if c.is_ascii_digit() => {
            let k = s.bytes().take_while(u8::is_ascii_digit).count();
            (Base::Num(s[..k].parse().unwrap_or(usize::MAX)), &s[k..])
        }
        b'+' | b'-' => (Base::Dot, s),
        _ => return None,
    };
    let mut off = 0i64;
    while let Some(c) = rest.chars().next().filter(|c| *c == '+' || *c == '-') {
        let k = rest[1..].bytes().take_while(u8::is_ascii_digit).count();
        let n: i64 = if k == 0 { 1 } else { rest[1..1 + k].parse().unwrap_or(0) };
        off += if c == '+' { n } else { -n };
        rest = &rest[1 + k..];
    }
    Some((Addr { base, off }, rest))
}

/// The `:` line read: a range (`%`, `N,M`, `'<,'>`, `.`, `$`, marks) and a command: w, q, wq, x, q!, wa, qa, wqa,
/// up, e <file>, e!, b <buffer>, bn, bp, bd, ls, noh, and those of lines (d, y, j, >, <, m, t, co, s, &, &&, sort, u,
/// red); a line's number alone goes there.
pub fn ex_parse(s: &str) -> Ex {
    let s = s.trim().trim_start_matches(':').trim();
    let mut rest = s;
    let mut range = None;
    if let Some(r) = rest.strip_prefix('%') {
        range = Some((Addr { base: Base::Num(1), off: 0 }, Addr { base: Base::Last, off: 0 }));
        rest = r;
    } else if let Some((a, r)) = addr_at(rest) {
        let r = r.trim_start();
        match r.strip_prefix(',').or_else(|| r.strip_prefix(';')).map(str::trim_start).and_then(addr_at) {
            Some((b, r2)) => {
                range = Some((a, b));
                rest = r2;
            }
            None => {
                range = Some((a, a));
                rest = r;
            }
        }
    }
    let rest = rest.trim();
    let k = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
    let (mut c, mut arg) = (&rest[..k], &rest[k..]);
    if c.is_empty() && !arg.is_empty() {
        // (a command of signs: > < & && and s's delimiter after nothing)
        let n = arg.find(|ch: char| !"<>&".contains(ch)).unwrap_or(arg.len()).max(1).min(arg.len());
        c = &arg[..n];
        arg = &arg[n..];
    }
    let bang = arg.starts_with('!');
    let arg = arg.trim_start_matches('!').trim();
    let plain = range.is_none();
    match (c, bang) {
        ("", _) if plain => Ex::Nothing,
        ("", _) => match range {
            Some((Addr { base: Base::Num(n), off: 0 }, b)) if b == range.unwrap().0 && arg.is_empty() => Ex::Line(n),
            _ if arg.is_empty() => Ex::Range(range, String::new(), false, String::new()),
            _ => Ex::Unknown(s.to_string()),
        },
        ("w" | "write", false) if plain && arg.is_empty() => Ex::Write,
        ("q" | "quit", false) if plain && arg.is_empty() => Ex::Quit,
        ("wq" | "x" | "xit" | "exit", _) if plain && arg.is_empty() => Ex::WriteQuit,
        ("q" | "quit", true) if plain && arg.is_empty() => Ex::QuitForce,
        ("wa" | "wall", _) if plain && arg.is_empty() => Ex::WriteAll,
        ("qa" | "qall" | "quita" | "quitall", _) if plain && arg.is_empty() => Ex::QuitAll,
        ("wqa" | "wqall" | "xa" | "xall", _) if plain && arg.is_empty() => Ex::WriteQuitAll,
        ("up" | "update", _) if plain && arg.is_empty() => Ex::Update,
        ("e" | "edit", true) if plain && arg.is_empty() => Ex::Revert,
        ("e" | "edit", false) if plain => Ex::Edit(arg.to_string()),
        ("b" | "buffer", _) if plain => Ex::Buffer(arg.to_string()),
        ("bn" | "bnext", _) if plain => Ex::BufferStep(true),
        ("bp" | "bprevious" | "bN" | "bNext", _) if plain => Ex::BufferStep(false),
        ("bd" | "bdelete" | "bw" | "bwipeout", _) if plain => Ex::BufferKill(arg.to_string()),
        ("ls" | "buffers" | "files", _) if plain => Ex::Buffers,
        ("noh" | "nohlsearch", _) if plain => Ex::NoHighlight,
        ("d" | "delete" | "y" | "yank" | "j" | "join" | "m" | "move" | "t" | "co" | "copy" | "s" | "substitute" | "&" | "&&" | "sor" | "sort" | "u" | "undo" | "red" | "redo", _)
        | (">" | ">>" | ">>>" | "<" | "<<" | "<<<", _) => {
            let name = match c {
                "delete" => "d",
                "yank" => "y",
                "join" => "j",
                "move" => "m",
                "co" | "copy" => "t",
                "substitute" => "s",
                "sort" => "sor",
                "undo" => "u",
                "redo" => "red",
                c => c,
            };
            // (s's own text: what follows its name, its delimiter first)
            let arg = if name == "s" || name == "&" || name == "&&" { rest[k..].trim_start_matches('!').to_string() } else { arg.to_string() };
            Ex::Range(range, name.to_string(), bang, arg)
        }
        _ => Ex::Unknown(s.to_string()),
    }
}

/// An address's line (from 0) in `t`, the cursor at p. None for a mark not set.
fn addr_line(d: &TextDoc, a: Addr, p: usize) -> Option<usize> {
    let t = d.buf.text();
    let base = match a.base {
        Base::Num(n) => n as i64 - 1,
        Base::Dot => line_no(t, p) as i64,
        Base::Last => max_line(t) as i64,
        Base::Mark(c) => line_no(t, mark_get(d, mark_id(c))?.min(t.len())) as i64,
    };
    Some((base + a.off).clamp(0, max_line(t) as i64) as usize)
}

/// s's text (`/pat/rep/flags`, any delimiter): the pattern, the replacement, the flags.
fn subst_parts(arg: &str) -> Option<(String, String, String)> {
    let mut it = arg.chars();
    let delim = it.next()?;
    if delim.is_alphanumeric() || delim == ' ' {
        return None;
    }
    let rest: String = it.collect();
    let mut parts: Vec<String> = vec![String::new()];
    let mut esc = false;
    for c in rest.chars() {
        if esc {
            if c != delim {
                parts.last_mut()?.push('\\');
            }
            parts.last_mut()?.push(c);
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == delim && parts.len() < 3 {
            parts.push(String::new());
        } else {
            parts.last_mut()?.push(c);
        }
    }
    let mut p = parts.into_iter();
    Some((p.next().unwrap_or_default(), p.next().unwrap_or_default(), p.next().unwrap_or_default().trim().to_string()))
}

/// :s on lines l1..=l2: `pat` (as typed, not a regexp: Grimacs has none) put `rep`'s place, the first on each line or
/// every one with the `g` flag, case ignored with `i`. How many lines changed, and where the last change's line starts.
fn subst_lines(d: &mut TextDoc, l1: usize, l2: usize, pat: &str, rep: &str, flags: &str, t: u32) -> (usize, usize) {
    if pat.is_empty() {
        return (0, 0);
    }
    let all = flags.contains('g');
    let fold = flags.contains('i');
    let text = d.buf.text();
    let (a, b) = (line_at(text, l1), le(text, line_at(text, l2)));
    let mut out = String::new();
    let (mut n, mut last) = (0, a);
    let mut s = a;
    loop {
        let e = le(text, s);
        let line = &text[s..e];
        let mut at = 0;
        let mut done = String::new();
        let mut hit = false;
        while let Some(m) = crate::grimacsedit::find(line, pat, at, line.len(), fold) {
            done.push_str(&line[at..m]);
            done.push_str(rep);
            at = m + pat.len();
            hit = true;
            if !all || pat.is_empty() {
                break;
            }
        }
        done.push_str(&line[at..]);
        if hit {
            n += 1;
            last = a + out.len();
        }
        out.push_str(&done);
        if e >= b {
            break;
        }
        out.push('\n');
        s = e + 1;
    }
    if n > 0 {
        textdoc_replace(d, a, b, &out, t);
    }
    (n, last)
}

/// The mode line's tag for the state (`<N> `), empty with evil off.
pub fn evil_tag(ev: &Evil) -> &'static str {
    match (ev.on, ev.state) {
        (false, _) => "",
        (_, State::Normal) => "<N> ",
        (_, State::Insert) => "<I> ",
        (_, State::Visual) => "<V> ",
        (_, State::Replace) => "<R> ",
        (_, State::Emacs) => "<E> ",
    }
}

/// Whether a chip's label is the state's tag (`<N>`...), the one a tap goes in and out of insert state with.
pub fn is_state_tag(l: &str) -> bool {
    matches!(l, "<N>" | "<I>" | "<V>" | "<R>" | "<E>")
}

/// The runner's `grimacs.evil` (off, normal, insert, visual, replace, emacs), `grimacs.evil.keys` and
/// `grimacs.evil.reg`.
pub fn evil_probe(ev: &Evil, key: &str) -> String {
    match key {
        "evil.keys" => ev.keys.join(" "),
        "evil.reg" => ev.reg.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t"),
        _ => match (ev.on, ev.state) {
            (false, _) => "off",
            (_, State::Normal) => "normal",
            (_, State::Insert) => "insert",
            (_, State::Visual) => "visual",
            (_, State::Replace) => "replace",
            (_, State::Emacs) => "emacs",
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

/// The init file's evil-want-* and fill-column as evil's keys read them.
fn want_of(cfg: &crate::grimacsinit::Config) -> Want {
    let v = &cfg.vars;
    Want {
        cu_scroll: v.evil_c_u_scroll,
        y_eol: v.evil_y_eol,
        ci_jump: v.evil_c_i_jump,
        cu_delete: v.evil_c_u_delete,
        cd_scroll: v.evil_c_d_scroll,
        cw_delete: v.evil_c_w_delete,
        shift: v.evil_shift_width.max(1),
        fill: crate::grimacsinit::fill_column(cfg),
    }
}

/// The state as evil-set-leader names it (grimacsinit's LEAD_ bits).
fn lead_of(s: State) -> u8 {
    use crate::grimacsinit as gi;
    match s {
        State::Normal => gi::LEAD_NORMAL,
        State::Visual => gi::LEAD_VISUAL,
        State::Insert => gi::LEAD_INSERT,
        State::Replace => gi::LEAD_REPLACE,
        State::Emacs => gi::LEAD_EMACS,
    }
}

/// The leader key's chip: the key evil-set-leader set for the state evil is in; None without one (Evil's state with no
/// leader, as Evil has none until the init file sets one).
pub(crate) fn leader_chip(s: &g::GrimacsState) -> Option<String> {
    if !s.evil.on {
        return None;
    }
    let lead = lead_of(s.evil.state);
    s.config.vars.leader.iter().map(|(_, k)| k).find(|k| crate::grimacsinit::is_leader(&s.config, lead, k)).cloned()
}

/// A paired keyboard's key while evil mode is on (grimacs_key, after the minibuffer and describe-key): true when
/// evil took it. A pending Emacs prefix leaves every key to Emacs; Emacs state every key but C-z; insert and replace
/// state take Evil's insert keys (C-w, C-t, C-r...) and leave the rest to Emacs; in normal and visual state a held
/// key Evil does not bind (C-x, C-c, M-x...) goes on to Emacs, as Evil's global map has it.
pub(crate) fn evil_key(a: &mut App, ch: &str, t: u32) -> bool {
    if !st(a).evil.on {
        return false;
    }
    let w = want_of(&st(a).config);
    st(a).evil.want = w;
    let emacs = !st(a).prefix.is_empty() || st(a).wk.is_some();
    // (`\`: one Emacs command, then normal state again)
    if st(a).evil.state == State::Emacs && st(a).evil.emacs_once > 0 && !emacs {
        if st(a).evil.emacs_once == 2 {
            st(a).evil.emacs_once = 0;
            with_doc(a, |ev, d| {
                evil_escape(ev, d, t);
                Out::Moved
            });
        } else {
            st(a).evil.emacs_once = 2;
            return false;
        }
    }
    let state = st(a).evil.state;
    if ch == "ESC" {
        if emacs || state == State::Emacs {
            return false;
        }
        if state == State::Normal && st(a).evil.keys.is_empty() {
            // (evil-force-normal-state: nothing to leave, nothing said)
            st(a).mark = false;
            return true;
        }
        with_doc(a, |ev, d| {
            evil_escape(ev, d, t);
            Out::Moved
        });
        return true;
    }
    if emacs || ch == "C-g" {
        return false;
    }
    // (the leader: evil-set-leader's key, in the states it was set for; a prefix as C-x is)
    if st(a).evil.keys.is_empty() && crate::grimacsinit::is_leader(&st(a).config, lead_of(state), ch) {
        leader(a, ch);
        return true;
    }
    match state {
        State::Emacs => {
            if ch != "C-z" {
                return false;
            }
            if st(a).evil.emacs_from_insert {
                st(a).evil.state = State::Insert;
                state_shown(a);
                return true;
            }
            with_doc(a, |ev, d| {
                evil_escape(ev, d, t);
                Out::Moved
            });
            return true;
        }
        State::Insert | State::Replace => return insert_key(a, ch, t),
        _ => {}
    }
    let kind = cur(a).kind;
    // (the start screen and the special buffers keep their own keys: `:` is evil's there)
    if matches!(kind, Kind::Dashboard | Kind::Dread | Kind::Warnings | Kind::Occur | Kind::Agenda | Kind::Export) {
        if ch == ":" {
            ex_open(a, false);
            return true;
        }
        return false;
    }
    let idle = st(a).evil.keys.is_empty();
    let visual = state == State::Visual;
    if chord_held(ch) {
        let mut k = st(a).evil.keys.clone();
        k.push(ch.to_string());
        if parse_with(&k, visual, w) == Parse::Bad {
            st(a).evil.keys.clear();
            return false;
        }
    }
    if idle {
        // (the *org-roam* buffer's q is quit-window on an entry, from the keymap there, and evil's elsewhere, as Emacs
        // with Evil has it: grimacsroambuf.rs)
        let ro_special = matches!(kind, Kind::BufferList | Kind::Messages | Kind::Guide);
        if (ro_special && ch == "q") || matches!(ch, "<prior>" | "<next>") || ch.starts_with("<f") {
            return false;
        }
        // (on a heading: org-cycle, as evil-org's TAB; on a table's line: the next cell; with evil-want-C-i-jump
        // nil, the mode's)
        if ch == "TAB" && (!w.ci_jump || crate::grimacsorg::heading_here(a) || crate::grimacstable::row_here(a)) {
            return false;
        }
        if ch == "<backtab>" && cur(a).doc.dialect != Dialect::Fixed {
            return false;
        }
        // (q ends a macro being recorded)
        if ch == "q" && st(a).evil.recording.is_some() {
            macro_end(a);
            return true;
        }
        // (the special buffers' RET opens what is at point, as their own mode's RET)
        if ch == "RET" && ro_special && cmd::link_here(a).is_some() {
            cmd::run(a, Cmd::OpenAtPoint);
            return true;
        }
    }
    let typed = {
        let mut k = st(a).evil.keys.clone();
        k.push(ch.to_string());
        k.join(" ")
    };
    match evil_push_parse(&mut st(a).evil, ch) {
        Parse::Wait => {}
        Parse::Bad => undefined(a, &typed),
        Parse::Done(c) if c.act == Act::Undefined => undefined(a, &typed),
        Parse::Done(c) => evil_run(a, c, t),
    }
    true
}

/// A key (or the keys before it) Evil does not bind here, or binds to what Grimacs has not: said undefined, as Emacs
/// says it.
fn undefined(a: &mut App, keys: &str) {
    st(a).run.failed = true;
    echo(a, &cformat!(tr("%s is undefined"), keys));
}

/// Insert and replace state's own keys (Evil's evil-insert-state-bindings): C-w, C-t, C-d, C-y, C-e, C-a, C-@, C-o,
/// C-r and a register, C-k and a digraph, C-q and C-v and a key, C-n, C-p, S-<left>, S-<right>, <insert>, C-z; in
/// replace state the keys that type too. False for the rest (Emacs's).
fn insert_key(a: &mut App, ch: &str, t: u32) -> bool {
    let pending = st(a).evil.keys.clone();
    if !pending.is_empty() {
        st(a).evil.keys.push(ch.to_string());
        let lit = match ch {
            "SPC" => Some(" ".to_string()),
            "TAB" => Some("\t".to_string()),
            "RET" => Some("\n".to_string()),
            k => ch1(k).map(String::from),
        };
        let text = match pending[0].as_str() {
            "C-r" => {
                st(a).evil.keys.clear();
                if ch1(ch).is_some_and(|c| c == '+' || c == '*') {
                    cmd::interprogram_paste(a);
                    st(a).evil.clip = keyboard_clipboard();
                }
                ch1(ch).and_then(|c| fetch(&st(a).evil, Some(c))).map(|r| r.0)
            }
            "C-k" if pending.len() < 2 => return true,
            "C-k" => {
                st(a).evil.keys.clear();
                match (ch1(&pending[1]), ch1(ch)) {
                    (Some(x), Some(y)) => crate::grimacsdigraph::digraph(x, y).map(String::from),
                    _ => None,
                }
            }
            _ => {
                st(a).evil.keys.clear();
                lit
            }
        };
        if let Some(s) = text {
            with_doc(a, |ev, d| if ins_text(ev, d, &s, t) { Out::Edited } else { Out::None });
        }
        return true;
    }
    let replace = st(a).evil.state == State::Replace;
    match ch {
        "C-r" | "C-k" | "C-q" | "C-v" => {
            st(a).evil.keys.push(ch.to_string());
        }
        // (evil-want-C-w-delete nil: C-w is the window map, which Grimacs has not)
        "C-w" if !st(a).evil.want.cw_delete => undefined(a, "C-w"),
        "C-w" => {
            with_doc(a, |ev, d| if ins_delete_word(ev, d, t) { Out::Edited } else { Out::None });
        }
        // (evil-want-C-u-delete: evil-delete-back-to-indentation; else Emacs's universal-argument)
        "C-u" if st(a).evil.want.cu_delete => {
            with_doc(a, |ev, d| if ins_delete_indent(ev, d, t) { Out::Edited } else { Out::None });
        }
        "C-t" | "C-d" => {
            with_doc(a, |ev, d| if ins_shift(ev, d, ch == "C-d", t) { Out::Edited } else { Out::None });
        }
        "C-y" | "C-e" => {
            with_doc(a, |ev, d| if ins_copy_line(ev, d, ch == "C-e", t) { Out::Edited } else { Out::None });
        }
        "C-a" | "C-@" => {
            let s = st(a).evil.regs.get(&'.').map(|r| r.0.clone()).unwrap_or_default();
            with_doc(a, |ev, d| if ins_text(ev, d, &s, t) { Out::Edited } else { Out::None });
            if ch == "C-@" {
                with_doc(a, |ev, d| {
                    evil_escape(ev, d, t);
                    Out::Moved
                });
            }
        }
        "C-n" | "C-p" => {
            with_doc(a, |ev, d| if ins_complete(ev, d, ch == "C-n", t) { Out::Edited } else { Out::None });
        }
        "C-o" => {
            // (evil-execute-in-normal-state: one command, then insert state again where it was)
            let s = st(a);
            s.evil.once = true;
            s.evil.state = State::Normal;
            state_shown(a);
        }
        "S-<left>" | "S-<right>" => {
            with_doc(a, |_, d| {
                let t0 = d.buf.text();
                let p = d.buf.caret();
                let q = if ch == "S-<left>" { word_back(t0, p, false) } else { word_fwd(t0, p, false) };
                d.buf.set_caret(q, false);
                Out::Moved
            });
        }
        "<insert>" => {
            // (insert state's <insert> is replace state; replace state's is evil-append: insert state a character on)
            if replace {
                with_doc(a, |_, d| {
                    let t0 = d.buf.text();
                    let p = d.buf.caret();
                    if p < t0.len() && t0.as_bytes()[p] != b'\n' {
                        d.buf.set_caret(next_char(t0, p), false);
                    }
                    Out::Moved
                });
            }
            let s = st(a);
            s.evil.state = if replace { State::Insert } else { State::Replace };
            s.evil.rep.clear();
            state_shown(a);
        }
        "C-z" => {
            with_doc(a, |ev, d| {
                evil_leave_insert(ev, d, t);
                ev.state = State::Emacs;
                ev.emacs_from_insert = true;
                Out::Moved
            });
        }
        _ if replace => {
            let key = match ch {
                "SPC" => EditKey::Kb(KbInput::Char(' ' as u32)),
                "RET" => EditKey::Kb(KbInput::Done),
                "DEL" => EditKey::Kb(KbInput::Backspace),
                k => match ch1(k) {
                    Some(c) if !chord_held(k) => EditKey::Kb(KbInput::Char(c as u32)),
                    _ => return false,
                },
            };
            if g::may_edit(a) {
                with_doc(a, |ev, d| if replace_key(ev, d, key, t) { Out::Edited } else { Out::None });
            }
        }
        _ => return false,
    }
    true
}

/// A complete command run on the buffer in front: a change refused in a read-only buffer ("Buffer is read-only")
/// and looked at first in a file's (its file changed on disk), the host's asks answered.
pub(crate) fn evil_run(a: &mut App, c: Command, t: u32) {
    match c.act {
        Act::Record(r) => return macro_start(a, r),
        Act::Play(r) => return macro_play(a, r, c.count.unwrap_or(1)),
        Act::PlayLast => {
            if let Some(r) = st(a).evil.recorded {
                macro_play(a, r, c.count.unwrap_or(1));
            }
            return;
        }
        Act::Zed(write) => return evil_ex(a, if write { "x" } else { "q" }),
        Act::AltBuffer => {
            let s = st(a);
            let i = s.cur;
            let other = s.bufs.iter().enumerate().filter(|(k, _)| *k != i).max_by_key(|(k, b)| (b.shown, std::cmp::Reverse(*k))).map(|(k, _)| k);
            if let Some(k) = other {
                cmd::show(a, k);
            }
            return;
        }
        Act::FileAt(with_line) => {
            // (find-file-at-point: the file name the cursor is on; gF, [F and ]F go to the line after its colon)
            let d = &cur(a).doc;
            let tx = d.buf.text();
            let p = d.buf.caret().min(tx.len());
            let (s, e) = (ls(tx, p), le(tx, p));
            let stop = |c: char| c.is_whitespace() || "\"'()[]<>{}".contains(c);
            let x = tx[s..p].rfind(stop).map_or(s, |k| s + k + 1);
            let y = tx[p..e].find(stop).map_or(e, |k| p + k);
            let mut name = tx[x..y].trim_start_matches("file:").to_string();
            let mut line = None;
            if with_line {
                if let Some((f, n)) = name.rsplit_once(':').filter(|(_, n)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())) {
                    (line, name) = (Some(n.to_string()), f.to_string());
                }
            }
            if !name.is_empty() {
                cmd::find_file_answer(a, &name);
                if let Some(n) = line.filter(|_| !st(a).mini.open) {
                    with_doc(a, |_, d| match cmd::search_offset(d.buf.text(), &n) {
                        Some(p) => {
                            d.buf.set_caret(p, false);
                            Out::Moved
                        }
                        None => Out::None,
                    });
                }
            }
            return;
        }
        Act::Fold(k) => {
            crate::grimacsorg::evil_fold(a, k);
            return;
        }
        Act::BrowseUrl => {
            // (browse-url-at-point: the link's web address, or the address the cursor is on, opened as C-c C-o
            // opens one: on a computer by its browser; on a reader it says where)
            let to = cmd::link_here(a).map(|l| l.to).filter(|t| matches!(t, crate::notelink::LinkTo::Web(_)));
            let to = to.or_else(|| {
                let d = &cur(a).doc;
                let tx = d.buf.text();
                let p = d.buf.caret().min(tx.len());
                let (s, e) = (ls(tx, p), le(tx, p));
                let stop = |c: char| c.is_whitespace() || "\"'<>()[]{}".contains(c);
                let x = tx[s..p].rfind(stop).map_or(s, |k| s + k + 1);
                let y = tx[p..e].find(stop).map_or(e, |k| p + k);
                let w = &tx[x..y];
                (w.starts_with("http://") || w.starts_with("https://")).then(|| crate::notelink::LinkTo::Web(w.to_string()))
            });
            if let Some(to) = to {
                cmd::follow(a, to);
            }
            return;
        }
        Act::SubstAgain(all) => return evil_ex(a, if all { "%&&" } else { "&" }),
        _ => {}
    }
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
    if matches!(c.act, Act::Paste(..) | Act::Repeat | Act::VisPaste(_)) {
        cmd::interprogram_paste(a);
        st(a).evil.clip = keyboard_clipboard();
    }
    let name = cur(a).name.clone();
    st(a).evil.regs.insert('%', (name, false));
    let was_visual = st(a).evil.state == State::Visual;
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
    ev.repeat = (again && ev.state == State::Normal && matches!(out, Out::Moved | Out::Edited | Out::Undone)).then_some(c);
    // (C-o's one command done: insert state again)
    if ev.once && ev.state == State::Normal && !matches!(out, Out::Search(_) | Out::Ex) {
        ev.once = false;
        ev.state = State::Insert;
        state_shown(a);
    }
    match out {
        Out::NotFound => {
            let q = st(a).evil.search.as_ref().map_or(String::new(), |s| s.0.clone());
            not_found(a, &q);
        }
        Out::Search(back) => {
            let start = cur(a).doc.buf.caret();
            cmd::open_mini(a, Ask::EvilSearch(back, start), if back { "?" } else { "/" }, "", Vec::new(), false);
        }
        Out::Ex => ex_open(a, was_visual),
        _ => {}
    }
}

/// q and a register: a macro recorded to it (kmacro's recording, said as Emacs says it); q again ends it.
fn macro_start(a: &mut App, r: char) {
    if crate::grimacsedit::evil_record_start(a) {
        st(a).evil.recording = Some(r);
    }
}

fn macro_end(a: &mut App) {
    let keys = crate::grimacsedit::evil_record_end(a);
    let ev = &mut st(a).evil;
    if let Some(r) = ev.recording.take() {
        let r = r.to_ascii_lowercase();
        ev.macros.insert(r, keys);
        ev.recorded = Some(r);
    }
}

/// @ and a register (`@` the last played, `:` the last `:` line): its macro played `n` times.
fn macro_play(a: &mut App, r: char, n: usize) {
    let r = if r == '@' { st(a).evil.played.unwrap_or('@') } else { r.to_ascii_lowercase() };
    if r == ':' {
        st(a).evil.played = Some(':');
        if let Some((s, _)) = st(a).evil.regs.get(&':').cloned() {
            for _ in 0..n.clamp(1, 999) {
                evil_ex(a, &s);
            }
        }
        return;
    }
    let Some(keys) = st(a).evil.macros.get(&r).cloned() else { return };
    st(a).evil.played = Some(r);
    crate::grimacsedit::evil_play(a, &keys, n);
}

fn not_found(a: &mut App, q: &str) {
    // TRANSLATORS: Grimacs's echo area when evil mode's / ? n N * # find nothing (vim's words): %s is what was
    // searched for. One line of about 1000 px at 44 px.
    echo(a, &cformat!(tr("Pattern not found: %s"), q));
}

/// The leader key typed: a prefix as C-x is (which-key after the pause), its keys looked up as `<leader>`'s.
fn leader(a: &mut App, key: &str) {
    let s = st(a);
    s.evil.keys.clear();
    s.prefix = key.to_string();
    s.prefix_at = now_ms() | 1;
    s.echo = format!("{key}-");
}

/// The `:` line; from visual state with the selection's lines, '<,'>, as Evil's.
fn ex_open(a: &mut App, visual: bool) {
    st(a).evil.ex_cands = 0;
    cmd::open_mini(a, Ask::Ex, ":", if visual { "'<,'>" } else { "" }, Vec::new(), false);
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

/// Every buffer with edits not yet written saved (:wa), the buffer in front again after.
fn save_all(a: &mut App) {
    let was = st(a).cur;
    let dirty: Vec<usize> = (0..st(a).bufs.len()).filter(|&i| st(a).bufs[i].dirty && st(a).bufs[i].kind == Kind::File).collect();
    for i in dirty {
        st(a).cur = i;
        cmd::run(a, Cmd::Save);
        if st(a).mini.open {
            return;
        }
    }
    if st(a).cur != was {
        let n = st(a).bufs.len();
        cmd::show(a, was.min(n.saturating_sub(1)));
    }
}

/// The `:` line's answer.
pub(crate) fn evil_ex(a: &mut App, text: &str) {
    if !text.trim().is_empty() {
        st(a).evil.regs.insert(':', (text.trim().to_string(), false));
    }
    match ex_parse(text) {
        Ex::Nothing | Ex::NoHighlight => {}
        Ex::Write => cmd::run(a, Cmd::Save),
        Ex::Update => {
            if cur(a).dirty {
                cmd::run(a, Cmd::Save);
            }
        }
        Ex::WriteAll => save_all(a),
        Ex::Quit | Ex::QuitAll => g::grimacs_back(a),
        Ex::WriteQuitAll => {
            save_all(a);
            if !st(a).mini.open {
                g::grimacs_back(a);
            }
        }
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
        Ex::Revert => {
            let i = st(a).cur;
            cmd::revert(a, i);
        }
        Ex::Edit(f) if f.is_empty() => cmd::run(a, Cmd::FindFile),
        Ex::Edit(f) => cmd::find_file_answer(a, &f),
        Ex::Buffer(b) if b.is_empty() => cmd::run(a, Cmd::SwitchBuffer),
        Ex::Buffers => cmd::run(a, Cmd::SwitchBuffer),
        Ex::Buffer(b) => {
            let at = g::buf_index(a, &b).or_else(|| st(a).bufs.iter().position(|x| x.name.starts_with(b.as_str())));
            match at {
                Some(i) => cmd::show(a, i),
                // TRANSLATORS: Grimacs's echo area when evil mode's :b names no buffer (vim's words): %s is what was
                // typed. One line of about 1000 px at 44 px.
                None => echo(a, &cformat!(tr("No matching buffer for %s"), b.as_str())),
            }
        }
        Ex::BufferStep(on) => {
            let n = st(a).bufs.len();
            if n > 1 {
                let i = st(a).cur;
                cmd::show(a, if on { (i + 1) % n } else { (i + n - 1) % n });
            }
        }
        Ex::BufferKill(b) => {
            let i = if b.is_empty() { Some(st(a).cur) } else { g::buf_index(a, &b) };
            match i {
                Some(i) => cmd::kill_buffer(a, i),
                None => echo(a, &cformat!(tr("No matching buffer for %s"), b.as_str())),
            }
        }
        Ex::Line(n) => {
            if cur(a).kind == Kind::Dashboard {
                return;
            }
            with_doc(a, |ev, d| {
                let t = d.buf.text();
                let p0 = d.buf.caret();
                let p = fnb(t, line_at(t, n.saturating_sub(1)));
                if p != p0 {
                    jump_from(ev, d, p0);
                }
                if put(d, p) {
                    Out::Moved
                } else {
                    Out::None
                }
            });
        }
        Ex::Range(r, name, bang, arg) => ex_range(a, r, &name, bang, &arg),
        // TRANSLATORS: Grimacs's echo area for an evil mode `:` command it does not have (vim's words): %s is what
        // was typed. One line of about 1000 px at 44 px.
        Ex::Unknown(s) => echo(a, &cformat!(tr("Not an editor command: %s"), s.as_str())),
    }
}

/// A `:` command on lines: d, y, j, >, <, m, t, s, &, &&, sor, u, red, or an address alone (the cursor there).
fn ex_range(a: &mut App, r: Option<(Addr, Addr)>, name: &str, bang: bool, arg: &str) {
    if cur(a).kind == Kind::Dashboard {
        return;
    }
    let changes = !matches!(name, "" | "y");
    if changes {
        if cur(a).doc.readonly {
            echo(a, tr("Buffer is read-only"));
            return;
        }
        if !g::may_edit(a) {
            return;
        }
    }
    let t0 = now_ms();
    let last_search = st(a).evil.search.as_ref().map(|s| s.0.clone()).unwrap_or_default();
    let mut said: Option<String> = None;
    with_doc(a, |ev, d| {
        let p = d.buf.caret();
        let all = matches!(name, "sor" | "&&") && r.is_none() && name == "sor";
        let (l1, l2) = match r {
            Some((x, y)) => match (addr_line(d, x, p), addr_line(d, y, p)) {
                (Some(x), Some(y)) => (x.min(y), x.max(y)),
                _ => return Out::None,
            },
            None if all => (0, max_line(d.buf.text())),
            None => {
                let l = line_no(d.buf.text(), p);
                (l, l)
            }
        };
        let mark = d.hist.stamp();
        let text = d.buf.text();
        let (s, e) = (line_at(text, l1), le_nl(text, line_at(text, l2)));
        let reg = arg.chars().next().filter(|c| reg_name(*c));
        let out = match name {
            "" => {
                let q = fnb(text, s);
                if q != p {
                    jump_from(ev, d, p);
                }
                put(d, q);
                Out::Moved
            }
            "d" | "y" => apply_op(ev, d, if name == "d" { Op::Delete } else { Op::Yank }, s, e, true, s, mark, Some(Command { count: None, act: Act::Undo, reg }), None, t0),
            "j" => {
                let n = (l2 - l1).max(1);
                let mut did = false;
                for _ in 0..n {
                    did |= join_at(d, s, !bang, t0).is_some();
                }
                put(d, clamp(d.buf.text(), s));
                if did {
                    Out::Edited
                } else {
                    Out::None
                }
            }
            ">" | ">>" | ">>>" | "<" | "<<" | "<<<" => {
                let n = name.len() as i64 * if name.starts_with('<') { -1 } else { 1 };
                let (edits, _) = shift_edits(text, s, line_at(text, l2), n, ev.want.shift, false);
                let did = !edits.is_empty() && textdoc_edits(d, &edits, t0);
                let q = fnb(d.buf.text(), line_at(d.buf.text(), l2));
                put(d, q);
                if did {
                    Out::Edited
                } else {
                    Out::None
                }
            }
            "m" | "t" => {
                // (m and t: the lines after line N, 0 the text's start)
                let to = match arg.trim() {
                    "0" => None,
                    x => match addr_at(x).and_then(|(ad, _)| addr_line(d, ad, p)) {
                        Some(l) => Some(l),
                        None => return Out::None,
                    },
                };
                if name == "m" && to.is_some_and(|l| l >= l1 && l < l2) {
                    return Out::None;
                }
                let mut body = text[s..e].to_string();
                if !body.ends_with('\n') {
                    body.push('\n');
                }
                let at = match to {
                    None => 0,
                    Some(l) => le_nl(text, line_at(text, l)),
                };
                let mut new = text.to_string();
                let tail_nl = !text.ends_with('\n');
                if name == "m" {
                    let (cut_s, cut_e) = if e == text.len() && tail_nl && s > 0 { (s - 1, e) } else { (s, e) };
                    new.replace_range(cut_s..cut_e, "");
                    let at = if at > s { at - (cut_e - cut_s) } else { at };
                    let ins = if at >= new.len() && !new.ends_with('\n') && !new.is_empty() { format!("\n{}", body.trim_end_matches('\n')) } else { body.clone() };
                    new.insert_str(at.min(new.len()), &ins);
                } else {
                    let ins = if at >= new.len() && tail_nl { format!("\n{}", body.trim_end_matches('\n')) } else { body.clone() };
                    new.insert_str(at.min(new.len()), &ins);
                }
                let len = d.buf.len();
                let did = textdoc_replace(d, 0, len, &new, t0);
                let q = fnb(d.buf.text(), line_at(d.buf.text(), to.map_or(0, |l| l + 1)));
                put(d, clamp(d.buf.text(), q));
                if did {
                    Out::Edited
                } else {
                    Out::None
                }
            }
            "s" | "&" | "&&" => {
                let (pat, rep, flags) = if name == "s" && !arg.is_empty() {
                    match subst_parts(arg) {
                        Some(x) => x,
                        None => return Out::None,
                    }
                } else {
                    match ev.subst.clone() {
                        Some((x, y, f)) => (x, y, if name == "&&" { f } else { arg.trim().to_string() }),
                        None => return Out::None,
                    }
                };
                let pat = if pat.is_empty() { ev.subst.as_ref().map(|x| x.0.clone()).filter(|x| !x.is_empty()).unwrap_or_else(|| last_search.clone()) } else { pat };
                ev.subst = Some((pat.clone(), rep.clone(), flags.clone()));
                let (n, last) = subst_lines(d, l1, l2, &pat, &rep, &flags, t0);
                if n == 0 {
                    said = Some(pat);
                    return Out::None;
                }
                let q = fnb(d.buf.text(), last.min(d.buf.len()));
                put(d, q);
                Out::Edited
            }
            "sor" => {
                let body = text[s..e].strip_suffix('\n').unwrap_or(&text[s..e]);
                let mut v: Vec<&str> = body.split('\n').collect();
                let fold = arg.contains('i');
                if arg.contains('n') {
                    let num = |x: &str| -> i64 { x.split(|c: char| !c.is_ascii_digit() && c != '-').find(|w| !w.is_empty() && *w != "-").and_then(|w| w.parse().ok()).unwrap_or(i64::MIN) };
                    v.sort_by_key(|x| num(x));
                } else if fold {
                    v.sort_by_key(|x| x.to_lowercase());
                } else {
                    v.sort();
                }
                if bang {
                    v.reverse();
                }
                if arg.contains('u') {
                    v.dedup_by(|x, y| if fold { x.to_lowercase() == y.to_lowercase() } else { x == y });
                }
                let mut out = v.join("\n");
                if text[s..e].ends_with('\n') {
                    out.push('\n');
                }
                let did = out != text[s..e] && textdoc_replace(d, s, e, &out, t0);
                put(d, clamp(d.buf.text(), s));
                if did {
                    Out::Edited
                } else {
                    Out::None
                }
            }
            "u" | "red" => {
                let c = Command { count: None, act: if name == "u" { Act::Undo } else { Act::Redo }, reg: None };
                normal_exec(ev, d, c, View::default(), mark, t0)
            }
            _ => Out::None,
        };
        if !matches!(name, "u" | "red") {
            d.hist.join_since(mark);
        }
        out
    });
    if let Some(p) = said {
        not_found(a, &p);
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
    st(a).evil.regs.insert('/', (q.clone(), false));
    let out = with_doc(a, |ev, d| {
        let p = start.min(d.buf.len());
        match motion(ev, d, Motion::SearchNext(false), p, None, View::default(), false) {
            Some((m, _)) => {
                jump_from(ev, d, p);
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

/// C-g (keyboard-quit, its key and chip): what was pending dropped, visual state left (keyboard-quit takes the
/// region away, and Evil's visual state with it); insert, replace and Emacs state stay, as in Evil.
pub(crate) fn evil_quit(a: &mut App) {
    if !st(a).evil.on {
        return;
    }
    let ev = &mut st(a).evil;
    ev.keys.clear();
    ev.comp = None;
    if ev.once {
        ev.once = false;
        ev.state = State::Insert;
        state_shown(a);
        return;
    }
    if st(a).evil.state == State::Visual && cur(a).kind != Kind::Dashboard {
        with_doc(a, |ev, d| {
            leave_visual(ev, d);
            Out::Moved
        });
    }
}

/// The state chip: normal to insert at the cursor (refused in a read-only buffer), any other state back to normal.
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
            if matches!(ev.state, State::Insert | State::Replace) {
                let key = match k {
                    "SPC" => EditKey::Kb(KbInput::Char(' ' as u32)),
                    "RET" => EditKey::Kb(KbInput::Done),
                    "DEL" => EditKey::Kb(KbInput::Backspace),
                    _ => EditKey::Kb(KbInput::Char(k.chars().next().unwrap() as u32)),
                };
                if ev.state == State::Replace {
                    replace_key(ev, d, key, 1);
                    continue;
                }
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
        // (G and gg keep the column, as Evil's evil-goto-line with evil-start-of-line nil; Doom's first non-blank was
        // vim's startofline)
        assert_eq!(caret(t, 40, "g g"), 4);
        assert_eq!(caret(t, 0, "2 G"), 23);
        assert_eq!(caret(t, 0, "2 g g"), 23);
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
        // (Y is evil-yank-line, the whole line, as Evil has it; Doom's to the line's end is evil-want-Y-yank-to-eol)
        run(&mut ev, &mut d, "G Y");
        assert_eq!((ev.reg.as_str(), ev.reg_lines), ("c\n", true), "Y yanks the line");
        // (>> shifts by evil-shift-width, 4, to a multiple of it (evil-shift-round): two spaces become four, where
        // Doom's Markdown level added four)
        assert_eq!(after(t, 0, "> >"), "    a\nb\nc\n", "to the next multiple of four");
        assert_eq!(after(t, 0, "< <"), "a\nb\nc\n");
        assert_eq!(after(t, 0, "2 > >"), "    a\n    b\nc\n");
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
        // (SPC is evil-forward-char, as Evil's motion map has it, not Doom's leader: d SPC takes a character)
        assert_eq!(after(t, 0, "d SPC"), "at dog catalog cat", "d SPC is dl");
        let (mut ev, _) = doc(t, 0);
        assert_eq!(evil_push(&mut ev, "/"), Some(Command { count: None, act: Act::Search(false), reg: None }));
        assert_eq!(evil_push(&mut ev, "?"), Some(Command { count: None, act: Act::Search(true), reg: None }));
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
        assert_eq!(evil_parse(&k("g z"), false), Parse::Bad);
        assert_eq!(evil_parse(&k("Z x"), false), Parse::Bad);
        assert_eq!(evil_parse(&k("1 2 j"), false), Parse::Done(Command { count: Some(12), act: Act::Move(Motion::Down), reg: None }));
        assert_eq!(evil_parse(&k("2 d 3 w"), false), Parse::Done(Command { count: Some(6), act: Act::Operate(Op::Delete, Target::Motion(Motion::Word(false))), reg: None }));
        assert_eq!(evil_parse(&k("0"), false), Parse::Done(Command { count: None, act: Act::Move(Motion::LineStart), reg: None }));
        assert_eq!(evil_parse(&k("1 0 l"), false), Parse::Done(Command { count: Some(10), act: Act::Move(Motion::Right), reg: None }));
        assert_eq!(evil_parse(&k(":"), false), Parse::Done(Command { count: None, act: Act::Ex, reg: None }));
        // (SPC moves right, in visual state too: the leader is evil-set-leader's, the host's)
        assert_eq!(evil_parse(&k("SPC"), true), Parse::Done(Command { count: None, act: Act::Move(Motion::Right), reg: None }));
        assert_eq!(evil_parse(&k("d"), true), Parse::Done(Command { count: None, act: Act::VisOp(Op::Delete, false), reg: None }));
        assert_eq!(evil_parse(&k("C-d"), false), Parse::Done(Command { count: None, act: Act::Move(Motion::HalfDown), reg: None }));
        assert_eq!(evil_parse(&k("c a ("), false), Parse::Done(Command { count: None, act: Act::Operate(Op::Change, Target::Around(Obj::Pair('(', ')'))), reg: None }));
        assert_eq!(evil_parse(&k("r SPC"), false), Parse::Done(Command { count: None, act: Act::Replace(' '), reg: None }));
        let mut ev = Evil::default();
        assert_eq!(evil_push(&mut ev, "d"), None);
        assert_eq!(ev.keys, ["d"]);
        assert_eq!(evil_push(&mut ev, "z"), None);
        assert!(ev.keys.is_empty(), "a bad key drops what was pending");
        assert!(evil_changes(&Command { count: None, act: Act::Insert(b'i'), reg: None }));
        assert!(!evil_changes(&Command { count: None, act: Act::Operate(Op::Yank, Target::Lines), reg: None }));
        assert!(!evil_changes(&Command { count: None, act: Act::Move(Motion::Down), reg: None }));
        // C-d and C-u (with evil-want-C-u-scroll; else C-u is universal-argument) half the screen's rows, H M L its
        // lines
        let t = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
        let (mut ev, mut d) = doc(t, 0);
        ev.want.cu_scroll = true;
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

    // The leader's table: Doom's keys, which `<leader>` runs once the init file's evil-set-leader sets a key (Grimacs's
    // table writes `<leader>` as SPC); which-key's rows and its groups.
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

    /// `keys` from `at` in `text` with the init file's `w`: the text and the caret after.
    fn with(w: Want, text: &str, at: usize, keys: &str) -> (String, usize, Evil) {
        let (mut ev, mut d) = doc(text, at);
        ev.want = w;
        run(&mut ev, &mut d, keys);
        (d.buf.text().to_string(), d.buf.caret(), ev)
    }

    // Issue #607, the four the issue names. SPC is evil-forward-char (on the line, as l) and DEL evil-backward-char;
    // Y is evil-yank-line (evil-want-Y-yank-to-eol: to the line's end); C-u is universal-argument, a count of 4 (C-u
    // C-u 16, C-u and digits those), and scrolls up only with evil-want-C-u-scroll. (C-g and the leader are the
    // host's: grimacs.rs's evil_standard_keys.)
    #[test]
    fn spc_y_and_c_u_as_evil_has_them() {
        assert_eq!(caret("abc\ndef", 0, "SPC SPC"), 2);
        assert_eq!(caret("abc\ndef", 2, "SPC"), 2, "SPC stays on the line");
        assert_eq!(caret("abc", 2, "DEL DEL"), 0);
        assert_eq!(after("abc", 0, "d SPC"), "bc");
        let (mut ev, mut d) = doc("one\ntwo\nthree\n", 4);
        run(&mut ev, &mut d, "Y");
        assert_eq!((ev.reg.as_str(), ev.reg_lines, d.buf.caret()), ("two\n", true, 4));
        run(&mut ev, &mut d, "2 Y");
        assert_eq!(ev.reg, "two\nthree\n");
        let (_, _, ev) = with(Want { y_eol: true, ..Want::default() }, "one\ntwo\n", 5, "Y");
        assert_eq!((ev.reg.as_str(), ev.reg_lines), ("wo", false));
        let k = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let cmd = |n, act| Parse::Done(Command { count: Some(n), act, reg: None });
        assert_eq!(evil_parse(&k("C-u"), false), Parse::Wait);
        assert_eq!(evil_parse(&k("C-u j"), false), cmd(4, Act::Move(Motion::Down)));
        assert_eq!(evil_parse(&k("C-u C-u j"), false), cmd(16, Act::Move(Motion::Down)));
        assert_eq!(evil_parse(&k("C-u 3 j"), false), cmd(3, Act::Move(Motion::Down)));
        assert_eq!(evil_parse(&k("C-u d"), true), cmd(4, Act::VisOp(Op::Delete, false)));
        assert_eq!(after("abcdefg", 0, "C-u x"), "efg");
        let scroll = Want { cu_scroll: true, ..Want::default() };
        assert_eq!(parse_with(&k("C-u"), false, scroll), Parse::Done(Command { count: None, act: Act::Move(Motion::HalfUp), reg: None }));
        let t = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
        let (_, at, _) = with(scroll, t, 14, "C-u");
        assert_eq!(at, 0, "half the screen up");
        assert!(!evil_binds("C-x", false) && evil_binds("SPC", true) && evil_binds("C-u", false) && !evil_binds("C-SPC", true));
        // (evil-want-C-d-scroll nil: C-d is none of Evil's, so Emacs's)
        assert_eq!(parse_with(&k("C-d"), false, Want { cd_scroll: false, ..Want::default() }), Parse::Bad);
        // (evil-want-C-u-delete: insert state's C-u back to the indentation, then the line's start, then the line break)
        let (mut ev, mut d) = doc("ab\n  cd ef", 8);
        run(&mut ev, &mut d, "i");
        assert!(ins_delete_indent(&mut ev, &mut d, 1));
        assert_eq!((d.buf.text(), d.buf.caret()), ("ab\n  ef", 5));
        assert!(ins_delete_indent(&mut ev, &mut d, 1));
        assert_eq!((d.buf.text(), d.buf.caret()), ("ab\nef", 3));
        assert!(ins_delete_indent(&mut ev, &mut d, 1));
        assert_eq!(d.buf.text(), "abef");
    }

    // Registers: "a, "A appends, "_ keeps nothing, "0 the last yank, "1 to "9 the kill ring, "- a small delete.
    #[test]
    fn registers_as_evil_has_them() {
        let (mut ev, mut d) = doc("one\ntwo\n", 0);
        run(&mut ev, &mut d, "\" a y y j \" A y y");
        assert_eq!(ev.regs.get(&'a').map(|r| r.0.as_str()), Some("one\ntwo\n"));
        run(&mut ev, &mut d, "\" _ d d");
        assert_eq!((d.buf.text(), ev.reg.as_str()), ("one\n", "two\n"), "the black hole keeps nothing");
        run(&mut ev, &mut d, "x");
        assert_eq!((ev.regs.get(&'-').map(|r| r.0.as_str()), ev.regs.get(&'0')), (Some("o"), None), "\"0 only for a yank with no register named");
        assert_eq!(after("ab", 0, "y l x \" 0 p"), "ba", "\"0 still the yank after x");
        run(&mut ev, &mut d, "\" a p");
        assert_eq!(d.buf.text(), "ne\none\ntwo\n");
        run(&mut ev, &mut d, "\" 2 P");
        assert_eq!(d.buf.text(), "ne\ntwo\none\ntwo\n", "\"2 the kill before the last");
        assert_eq!(after("ab", 0, "y l \" 1 p"), "aab");
    }

    // Marks and jumps: m and ` ' to a mark; G a jump, C-o back and C-i on; `` and '' the place before the last jump;
    // g; the last change.
    #[test]
    fn marks_and_jumps() {
        let t = "one\n  two\nthree\nfour";
        assert_eq!(caret(t, 1, "m a G ` a"), 1);
        assert_eq!(caret(t, 7, "m b g g ' b"), 6);
        assert_eq!(caret(t, 1, "G ` `"), 1);
        assert_eq!(caret(t, 1, "G C-o"), 1);
        assert_eq!(caret(t, 1, "G C-o C-i"), 17, "G keeps the column");
        assert_eq!(caret(t, 1, "TAB"), 1, "C-i past the list's end: nothing");
        let (mut ev, mut d) = doc("ab cd", 0);
        run(&mut ev, &mut d, "w x 0 g ;");
        assert_eq!(d.buf.caret(), 3);
        // (the marks move with the text before them)
        let (mut ev, mut d) = doc("ab cd", 3);
        run(&mut ev, &mut d, "m a 0 i X X ESC ` a");
        assert_eq!(d.buf.caret(), 5);
    }

    // Replace state (R): each character takes one's place, DEL gives it back, Esc leaves; `.` again.
    #[test]
    fn replace_state() {
        assert_eq!(after("abcd", 0, "R x y ESC"), "xycd");
        assert_eq!(after("ab", 0, "R x y z ESC"), "xyz");
        assert_eq!(after("abcd", 0, "R x y DEL ESC"), "xbcd");
        assert_eq!(after("abcd", 0, "R x ESC l ."), "xxcd");
        let (mut ev, mut d) = doc("ab", 0);
        run(&mut ev, &mut d, "R");
        assert_eq!((evil_tag(&ev), evil_probe(&ev, "")), ("<R> ", "replace".into()));
    }

    // The g keys and the rest of Evil's motions: g~ gu gU g? (doubled: the line), gJ, gI, ge gE, g_, |, _, N%, [( ]).
    #[test]
    fn g_keys_and_more_motions() {
        assert_eq!(after("ab Cd", 0, "g ~ w"), "AB Cd");
        assert_eq!(after("ab Cd", 0, "g U U"), "AB CD");
        assert_eq!(after("AB Cd", 0, "g u g u"), "ab cd");
        assert_eq!(after("abc", 0, "g ? ?"), "nop");
        assert_eq!(after("ab\n  cd", 0, "g J"), "ab  cd");
        assert_eq!(after("ab  \n  cd", 0, "J"), "ab cd", "J takes the blanks either side (fixup-whitespace)");
        assert_eq!(after("  ab", 3, "g I x ESC"), "x  ab");
        assert_eq!(caret("one two", 5, "g e"), 2);
        assert_eq!(caret("a.b c", 4, "g E"), 2);
        assert_eq!(caret("ab  ", 0, "g _"), 1);
        assert_eq!(caret("abcdef", 0, "4 |"), 3);
        assert_eq!(caret("a\n  b", 0, "2 _"), 4);
        assert_eq!(caret("0\n1\n2\n3\n4\n5\n6\n7\n8\n9", 0, "5 0 %"), 8);
        assert_eq!(caret("f(a, (b) c)", 9, "[ ("), 1);
        assert_eq!(caret("f(a, (b) c)", 3, "] )"), 10);
        assert_eq!(after("a\nb\nc\nd", 0, "d 2 j"), "d", "Vi's line delete");
        assert_eq!(after("ab\ncd\nef", 0, "d / X"), "ab\ncd\nef", "no search here: nothing");
    }

    // Visual state's own keys: r, u, U, J, p (the selection's place, what it held kept), i w, I, A, gv, O.
    #[test]
    fn visual_keys() {
        assert_eq!(after("abc def", 0, "v e r x"), "xxx def");
        assert_eq!(after("abc def", 0, "v e U"), "ABC def");
        assert_eq!(after("a\nb\nc", 0, "V j J"), "a b\nc");
        let (mut ev, mut d) = doc("abc def", 4);
        ev.reg = "XY".into();
        run(&mut ev, &mut d, "v e p");
        assert_eq!((d.buf.text(), ev.reg.as_str()), ("abc XY", "def"));
        let (mut ev, mut d) = doc("abc def", 4);
        ev.reg = "XY".into();
        run(&mut ev, &mut d, "v e P");
        assert_eq!((d.buf.text(), ev.reg.as_str()), ("abc XY", "XY"), "P keeps the register");
        let (mut ev, mut d) = doc("abc def", 5);
        run(&mut ev, &mut d, "v i w");
        assert_eq!(d.buf.selected(), "def");
        run(&mut ev, &mut d, "ESC g v");
        assert_eq!((ev.state, d.buf.selected()), (State::Visual, "def"));
        assert_eq!(after("abc def", 4, "v e I x ESC"), "abc xdef");
        assert_eq!(after("abc def", 0, "v e A x ESC"), "abcx def");
    }

    // Insert state's own keys (the pure part): C-w, C-t and C-d, C-y and C-e, C-n and C-p, C-a's text.
    #[test]
    fn insert_state_keys() {
        let (mut ev, mut d) = doc("one two\nthree", 7);
        run(&mut ev, &mut d, "a");
        assert!(ins_delete_word(&mut ev, &mut d, 1));
        assert_eq!(d.buf.text(), "one \nthree");
        assert!(ins_shift(&mut ev, &mut d, false, 1));
        assert_eq!((d.buf.text(), d.buf.caret()), ("    one \nthree", 8));
        assert!(ins_shift(&mut ev, &mut d, true, 1));
        assert_eq!(d.buf.text(), "one \nthree");
        let (mut ev, mut d) = doc("abc\n\nx", 4);
        run(&mut ev, &mut d, "i");
        assert!(ins_copy_line(&mut ev, &mut d, false, 1));
        assert_eq!(d.buf.text(), "abc\na\nx");
        let (mut ev, mut d) = doc("apple apricot\nap", 16);
        run(&mut ev, &mut d, "a");
        assert!(ins_complete(&mut ev, &mut d, true, 1));
        assert_eq!(d.buf.text(), "apple apricot\napricot", "the nearest before first");
        assert!(ins_complete(&mut ev, &mut d, true, 1));
        assert_eq!(d.buf.text(), "apple apricot\napple");
        run(&mut ev, &mut d, "ESC");
        assert_eq!(ev.regs.get(&'.').map(|r| r.0.as_str()), Some(""));
        assert_eq!(crate::grimacsdigraph::digraph('a', ':'), Some('\u{e4}'));
        assert_eq!(crate::grimacsdigraph::digraph(':', 'a'), Some('\u{e4}'), "either order");
        assert_eq!(crate::grimacsdigraph::digraph('E', 'u'), Some('\u{20ac}'));
    }

    // The `:` line's ranges and its commands of lines.
    #[test]
    fn ex_ranges() {
        let one = |n| Addr { base: Base::Num(n), off: 0 };
        let last = Addr { base: Base::Last, off: 0 };
        assert_eq!(ex_parse("%s/a/b/g"), Ex::Range(Some((one(1), last)), "s".into(), false, "/a/b/g".into()));
        let vis = (Addr { base: Base::Mark('<'), off: 0 }, Addr { base: Base::Mark('>'), off: 0 });
        assert_eq!(ex_parse("'<,'>d"), Ex::Range(Some(vis), "d".into(), false, String::new()));
        assert_eq!(ex_parse("2,3y a"), Ex::Range(Some((one(2), one(3))), "y".into(), false, "a".into()));
        assert_eq!(ex_parse(".+1>"), Ex::Range(Some((Addr { base: Base::Dot, off: 1 }, Addr { base: Base::Dot, off: 1 })), ">".into(), false, String::new()));
        assert_eq!(ex_parse("sort!"), Ex::Range(None, "sor".into(), true, String::new()));
        assert_eq!(ex_parse("m0"), Ex::Range(None, "m".into(), false, "0".into()));
        assert_eq!(ex_parse("bn"), Ex::BufferStep(true));
        assert_eq!(ex_parse("wqa"), Ex::WriteQuitAll);
        assert_eq!(ex_parse("e!"), Ex::Revert);
        assert_eq!(ex_parse("vsplit"), Ex::Unknown("vsplit".into()), "no windows in Grimacs");
        assert_eq!(subst_parts("/a\\/b/c/gi"), Some(("a/b".into(), "c".into(), "gi".into())));
        let (_, mut d) = doc("a a\nb a\na", 0);
        assert_eq!(subst_lines(&mut d, 0, 1, "a", "x", "g", 1), (2, 4));
        assert_eq!(d.buf.text(), "x x\nb x\na");
    }
}
