//! Grimacs's vanilla Emacs editing commands (Rust only, Grimacs, issue #551; docs/GRIMACS.md, section 2):
//! query-replace and replace-string, fill-paragraph, transpose-chars and transpose-words, the word case commands,
//! occur, keyboard macros recorded as they are typed, registers and rectangles.
//!
//! - Every edit goes through textdoc_replace: one undo step each (replace-string's, `!`'s and a rectangle's whole
//!   change is one).
//! - Matching is by the text as typed, not a regexp; a search string with no capital matches any case
//!   (case-fold-search), and the replacement then follows the case of what it replaces (case-replace).
//! - A column is a character's place on its line (a tab counts as one).
//! - The keys a macro records are the keyboard's, as Grimacs takes them (grimacs_key): what an init file's macro
//!   plays is not recorded again.

use std::collections::BTreeMap;

use crate::grimacs::{self as g, cur, echo, st, Ask, Kind};
use crate::grimacskeys::Cmd;
use crate::prelude::*;
use crate::textedit::{word_left, word_right};
use crate::textview::*;

/// The questions this module asks in the minibuffer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum EditAsk {
    #[default]
    None,
    /// query-replace (true) or replace-string: the text to replace
    From(bool),
    /// then what it is replaced with
    To(bool, String),
    /// occur's text
    Occur,
    /// string-rectangle's text
    StringRect,
}

/// A key a keyboard macro recorded: its chord as Grimacs names it, the key's code and modifiers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MacroKey {
    pub chord: Option<String>,
    pub code: i32,
    pub mods: u32,
}

/// What a register holds: text (copy-to-register) or a place in a buffer (point-to-register: its name and offset).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Register {
    Text(String),
    Pos(String, usize),
}

/// What the next key is read as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pending {
    #[default]
    None,
    /// right after C-x e: `e` alone plays the macro again
    MacroAgain,
    /// a register's name, for C-x r s, i, SPC or j
    Register(RegOp),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RegOp {
    Copy,
    Insert,
    Point,
    Jump,
}

/// A query-replace going on: what, with what, the match shown, where the search ends, and how many were replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Qr {
    from: String,
    to: String,
    fold: bool,
    at: usize,
    end: usize,
    n: usize,
}

/// This module's part of Grimacs's state.
#[derive(Clone, Debug, Default)]
pub(crate) struct EditState {
    qr: Option<Qr>,
    /// where the next replace works: the region, else from the caret to the end
    range: (usize, usize),
    /// the last replacement's two texts, offered again as the default
    last: Option<(String, String)>,
    pending: Pending,
    registers: BTreeMap<char, Register>,
    /// the last rectangle killed
    rect: Vec<String>,
    /// string-rectangle's region, kept while its question is open
    rect_region: (usize, usize),
    /// a macro being recorded; the last one; whether one is playing; F3's counter
    recording: Option<Vec<MacroKey>>,
    last_macro: Vec<MacroKey>,
    playing: bool,
    counter: i64,
    /// the buffer *Occur* lists
    occur_src: String,
}

impl EditState {
    /// Whether a keyboard macro is being recorded (the mode line's "Def").
    pub(crate) fn defining(&self) -> bool {
        self.recording.is_some()
    }
}

fn es(a: &mut App) -> &mut EditState {
    &mut st(a).edit
}

/// The buffer in front: its text and its caret.
fn here(a: &mut App) -> (String, usize) {
    let d = &cur(a).doc;
    (d.buf.text().to_string(), d.buf.caret())
}

/// The text from `from` to `to` replaced by `with`, the caret put at `caret`: one undo step. False when the buffer may
/// not be edited (may_edit says why).
pub(crate) fn replace(a: &mut App, from: usize, to: usize, with: &str, caret: usize) -> bool {
    if !g::may_edit(a) {
        return false;
    }
    if !textdoc_replace(&mut cur(a).doc, from, to, with, now_ms()) {
        return false;
    }
    let n = cur(a).doc.buf.len();
    cur(a).doc.buf.set_caret(caret.min(n), false);
    g::after(a, Did::Edited);
    true
}

/// The region's ends, or None (with Emacs's words in the echo area) when there is none.
fn region(a: &mut App) -> Option<(usize, usize)> {
    let (s0, s1) = cur(a).doc.buf.selection();
    if s0 == s1 {
        // TRANSLATORS: Grimacs's echo area (Emacs's words) when a command needs a region and none is selected. One
        // line of about 1300 px at 44 px.
        echo(a, tr("The mark is not set now, so there is no region"));
        return None;
    }
    Some((s0, s1))
}

// ---- the commands ----

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::QueryReplace | Cmd::ReplaceString => replace_ask(a, c == Cmd::QueryReplace),
        Cmd::FillParagraph => fill_paragraph(a),
        Cmd::TransposeChars => transpose_chars(a),
        Cmd::TransposeWords => transpose_words(a),
        Cmd::UpcaseWord => case_word(a, Case::Up),
        Cmd::DowncaseWord => case_word(a, Case::Down),
        Cmd::CapitalizeWord => case_word(a, Case::Capital),
        Cmd::Occur => occur_ask(a),
        Cmd::KmacroStart => macro_start(a),
        Cmd::KmacroEnd => macro_end(a, 2),
        Cmd::KmacroEndAndCall => {
            if es(a).recording.is_some() {
                macro_end(a, 2);
            }
            macro_call(a);
            es(a).pending = Pending::MacroAgain;
        }
        Cmd::KmacroStartOrCounter => {
            // (while a macro is recorded or plays: the counter put in and counted up; otherwise recording begins
            // with the counter at 0)
            if es(a).recording.is_some() || es(a).playing {
                let n = es(a).counter;
                es(a).counter += 1;
                let at = cur(a).doc.buf.caret();
                let s = n.to_string();
                replace(a, at, at, &s, at + s.len());
            } else {
                es(a).counter = 0;
                macro_start(a);
            }
        }
        Cmd::KmacroEndOrCall => {
            if es(a).recording.is_some() {
                macro_end(a, 1);
            } else {
                macro_call(a);
            }
        }
        Cmd::CopyToRegister => register_ask(a, RegOp::Copy),
        Cmd::InsertRegister => register_ask(a, RegOp::Insert),
        Cmd::PointToRegister => register_ask(a, RegOp::Point),
        Cmd::JumpToRegister => register_ask(a, RegOp::Jump),
        Cmd::KillRectangle => rect_kill(a),
        Cmd::YankRectangle => rect_yank(a),
        Cmd::OpenRectangle => rect_open(a),
        Cmd::StringRectangle => {
            let Some(r) = region(a) else { return true };
            es(a).rect_region = r;
            // TRANSLATORS: Grimacs's string-rectangle prompt (Emacs's words): the text that replaces each line's part
            // of the rectangle. About 500 px at 44 px.
            crate::grimacscmd::open_mini(a, Ask::Edit(EditAsk::StringRect), tr("String rectangle: "), "", Vec::new(), false);
        }
        _ => return false,
    }
    true
}

/// A question of this module answered with `text`.
pub(crate) fn answer(a: &mut App, q: EditAsk, text: &str) {
    match q {
        EditAsk::None => {}
        EditAsk::From(query) => {
            if text.is_empty() {
                // (nothing typed: the last replacement again)
                if let Some((f, t)) = es(a).last.clone() {
                    replace_go(a, query, f, t);
                }
                return;
            }
            let p = if query {
                // TRANSLATORS: Grimacs's query-replace prompt (Emacs's words): %s what is replaced. About 900 px at 44 px.
                cformat!(tr("Query replace %s with: "), text)
            } else {
                // TRANSLATORS: Grimacs's replace-string prompt (Emacs's words): %s what is replaced. About 900 px at 44 px.
                cformat!(tr("Replace string %s with: "), text)
            };
            crate::grimacscmd::open_mini(a, Ask::Edit(EditAsk::To(query, text.to_string())), &p, "", Vec::new(), false);
        }
        EditAsk::To(query, from) => replace_go(a, query, from, text.to_string()),
        EditAsk::Occur => occur(a, text),
        EditAsk::StringRect => {
            let (s0, s1) = es(a).rect_region;
            rect_edit(a, s0, s1, RectEdit::String(text.to_string()));
        }
    }
}

// ---- query-replace, replace-string ----

/// M-% and M-x replace-string: what to replace, the last replacement offered as the default; the region, when there
/// is one, is where it works, else from the caret to the end.
fn replace_ask(a: &mut App, query: bool) {
    let (s0, s1) = cur(a).doc.buf.selection();
    let n = cur(a).doc.buf.len();
    // (narrowed: inside the narrowing only)
    let (lo, hi) = cur(a).doc.buf.narrow().unwrap_or((0, n));
    es(a).range = if s0 < s1 { (s0.max(lo), s1.min(hi)) } else { (s1.max(lo), hi) };
    let p = match (es(a).last.clone(), query) {
        // TRANSLATORS: Grimacs's query-replace prompt with the last replacement as its default (Emacs's words): %s
        // what was replaced, %s with what. About 1200 px at 44 px.
        (Some((f, t)), true) => cformat!(tr("Query replace (default %s -> %s): "), f.as_str(), t.as_str()),
        // TRANSLATORS: Grimacs's replace-string prompt with the last replacement as its default (Emacs's words): %s
        // what was replaced, %s with what. About 1200 px at 44 px.
        (Some((f, t)), false) => cformat!(tr("Replace string (default %s -> %s): "), f.as_str(), t.as_str()),
        // TRANSLATORS: Grimacs's query-replace prompt (Emacs's words, M-%). About 500 px at 44 px.
        (None, true) => tr("Query replace: ").to_string(),
        // TRANSLATORS: Grimacs's replace-string prompt (Emacs's words). About 500 px at 44 px.
        (None, false) => tr("Replace string: ").to_string(),
    };
    crate::grimacscmd::open_mini(a, Ask::Edit(EditAsk::From(query)), &p, "", Vec::new(), false);
}

/// Where `from` is next found in `text` at or after `at` and ending by `end`: by its bytes, or with ASCII letters in
/// any case when `fold`.
pub(crate) fn find(text: &str, from: &str, at: usize, end: usize, fold: bool) -> Option<usize> {
    if from.is_empty() {
        return None;
    }
    let (t, f) = (text.as_bytes(), from.as_bytes());
    let end = end.min(t.len());
    let mut i = at;
    while i + f.len() <= end {
        if text.is_char_boundary(i) && (if fold { t[i..i + f.len()].eq_ignore_ascii_case(f) } else { &t[i..i + f.len()] == f }) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The replacement for `matched` (case-replace): when the search folds case, all capitals put it in capitals, and a
/// capital first letter gives it one; otherwise it is as typed.
pub(crate) fn cased(matched: &str, to: &str, fold: bool) -> String {
    if !fold || to.chars().any(char::is_uppercase) {
        return to.to_string();
    }
    let letters: Vec<char> = matched.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return to.to_uppercase();
    }
    if letters.first().is_some_and(|c| c.is_uppercase()) {
        let mut cs = to.chars();
        return cs.next().map(|c| c.to_uppercase().collect::<String>() + cs.as_str()).unwrap_or_default();
    }
    to.to_string()
}

/// Every match in `range` replaced at once: the new text of the range, how many, and where the last replacement ends
/// in it (from the range's start).
pub(crate) fn replace_all(text: &str, from: &str, to: &str, range: (usize, usize), fold: bool) -> (String, usize, usize) {
    let (mut out, mut n, mut at, mut last) = (String::new(), 0, range.0, 0);
    while let Some(m) = find(text, from, at, range.1, fold) {
        out.push_str(&text[at..m]);
        out.push_str(&cased(&text[m..m + from.len()], to, fold));
        last = out.len();
        n += 1;
        at = m + from.len();
    }
    out.push_str(&text[at..range.1]);
    (out, n, last)
}

/// The replacing begun: replace-string at once; query-replace from its first match, which is shown selected.
fn replace_go(a: &mut App, query: bool, from: String, to: String) {
    if from.is_empty() {
        return;
    }
    es(a).last = Some((from.clone(), to.clone()));
    let fold = !from.chars().any(char::is_uppercase);
    let (s0, s1) = es(a).range;
    let (text, _) = here(a);
    let (s0, s1) = (s0.min(text.len()), s1.min(text.len()));
    if !query {
        let (new, n, last) = replace_all(&text, &from, &to, (s0, s1), fold);
        if n > 0 {
            replace(a, s0, s1, &new, s0 + last);
        }
        replaced(a, n);
        return;
    }
    es(a).qr = Some(Qr { from, to, fold, at: s0, end: s1, n: 0 });
    qr_next(a, s0);
}

/// "Replaced %d occurrences".
fn replaced(a: &mut App, n: usize) {
    // TRANSLATORS: Grimacs's echo area after query-replace or replace-string (Emacs's words): %d how many. About 700 px
    // at 44 px.
    let f = ng_("Replaced %d occurrence", "Replaced %d occurrences", n as i64);
    echo(a, &cformat!(f, n as i32));
}

/// The next match at or after `at` shown (selected) and asked about; none: the end, with how many were replaced.
fn qr_next(a: &mut App, at: usize) {
    let Some(q) = es(a).qr.clone() else { return };
    let (text, _) = here(a);
    match find(&text, &q.from, at, q.end, q.fold) {
        Some(m) => {
            es(a).qr.as_mut().unwrap().at = m;
            let b = &mut cur(a).doc.buf;
            b.set_caret(m, false);
            b.set_caret(m + q.from.len(), true);
            g::after(a, Did::Moved);
            // TRANSLATORS: Grimacs's echo area while query-replace asks about a match (Emacs's words): %s what is
            // replaced, %s with what; `?` is a key (keep it). About 1300 px at 44 px.
            echo(a, &cformat!(tr("Query replacing %s with %s: (? for help)"), q.from.as_str(), q.to.as_str()));
        }
        None => qr_done(a, false),
    }
}

/// The query-replace ended: the selection let go, how many were replaced said (Quit for C-g).
fn qr_done(a: &mut App, quit: bool) {
    let Some(q) = es(a).qr.take() else { return };
    let b = &mut cur(a).doc.buf;
    let k = b.caret();
    b.set_caret(k, false);
    g::after(a, Did::Moved);
    if quit {
        // TRANSLATORS: (also) Grimacs's echo area after C-g.
        echo(a, tr("Quit"));
    } else {
        replaced(a, q.n);
    }
}

/// A key while query-replace asks: y or SPC replaces, n or DEL skips, `!` replaces the rest, `.` replaces this one
/// and ends, q, RET or Esc end, C-g quits, `?` says the keys. False for any other key: the query-replace ends and
/// the key does what it does (as in Emacs).
fn qr_key(a: &mut App, ch: &str) -> bool {
    let Some(q) = es(a).qr.clone() else { return false };
    let len = q.from.len();
    let one = |a: &mut App| -> usize {
        let (text, _) = here(a);
        let rep = cased(&text[q.at..q.at + len], &q.to, q.fold);
        if replace(a, q.at, q.at + len, &rep, q.at + rep.len()) {
            let e = es(a).qr.as_mut().unwrap();
            e.n += 1;
            e.end = (e.end + rep.len()).saturating_sub(len);
        }
        q.at + rep.len()
    };
    match ch {
        "y" | "SPC" => {
            let next = one(a);
            qr_next(a, next);
        }
        "n" | "DEL" => qr_next(a, q.at + len),
        "." => {
            one(a);
            qr_done(a, false);
        }
        "!" => {
            let (text, _) = here(a);
            let (new, n, last) = replace_all(&text, &q.from, &q.to, (q.at, q.end), q.fold);
            if n > 0 && replace(a, q.at, q.end, &new, q.at + last) {
                es(a).qr.as_mut().unwrap().n += n;
            }
            qr_done(a, false);
        }
        "q" | "RET" | "ESC" => qr_done(a, false),
        "C-g" => qr_done(a, true),
        "?" => {
            // TRANSLATORS: Grimacs's query-replace help (Emacs's keys): y, SPC, n, DEL, !, ., q and RET are keys (keep
            // them). One line of about 1700 px at 44 px.
            echo(a, tr("y or SPC: replace, n or DEL: skip, !: all the rest, .: this one and stop, q or RET: stop"));
        }
        _ => {
            qr_done(a, false);
            return false;
        }
    }
    true
}

// ---- fill-paragraph ----

/// A line fill-paragraph may join: not blank, nor a heading, keyword, drawer, table or comment line.
fn fillable(line: &str, d: Dialect) -> bool {
    let t = line.trim_start();
    if t.is_empty() || t.starts_with('|') || t.starts_with("#+") {
        return false;
    }
    match d {
        Dialect::Org => !(line.starts_with('*') && line.trim_start_matches('*').starts_with(' ')) && !t.starts_with("# ") && !(t.starts_with(':') && t.ends_with(':')),
        Dialect::Md => !t.starts_with('#') && !t.starts_with("```") && !t.starts_with("---"),
        Dialect::Fixed => false,
    }
}

/// A list item's marker with its space (`- `, `+ `, `1. `, `1) `, `* ` indented) after the line's indent: its width.
fn item_marker(line: &str) -> Option<usize> {
    let indent = line.len() - line.trim_start().len();
    let t = &line[indent..];
    if t.starts_with("- ") || t.starts_with("+ ") || (indent > 0 && t.starts_with("* ")) {
        return Some(indent + 2);
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && (t[digits..].starts_with(". ") || t[digits..].starts_with(") ")) {
        return Some(indent + digits + 2);
    }
    None
}

/// The paragraph `lines` filled to `width` characters: the first line keeps its own start (its indent, an item's
/// marker), the others start with as many spaces as the first's text does (an item's hanging indent) or with its
/// indent.
pub(crate) fn fill_lines(lines: &[&str], width: usize) -> String {
    let first = lines[0];
    let head = item_marker(first).unwrap_or(first.len() - first.trim_start().len());
    let lead = &first[..head];
    let hang = if item_marker(first).is_some() { " ".repeat(lead.chars().count()) } else { lead.to_string() };
    let words: Vec<&str> = std::iter::once(&first[head..]).chain(lines[1..].iter().copied()).flat_map(str::split_whitespace).collect();
    let mut out = String::new();
    let mut line = lead.to_string();
    let mut empty = true;
    for w in words {
        let wide = line.chars().count() + usize::from(!empty) + w.chars().count();
        if !empty && wide > width {
            out.push_str(&line);
            out.push('\n');
            line = hang.clone();
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        line.push_str(w);
        empty = false;
    }
    out.push_str(&line);
    out
}

/// M-q: the paragraph at the caret filled to fill-column (the init file's, else 70), the caret kept by the
/// characters before it that are not blanks.
fn fill_paragraph(a: &mut App) {
    let (text, at) = here(a);
    let d = cur(a).doc.dialect;
    let width = crate::grimacsinit::fill_column(&st(a).config);
    // (the lines, by their starts)
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).filter(|&s| s <= text.len()).collect();
    let line_end = |s: usize| text[s..].find('\n').map_or(text.len(), |k| s + k);
    let k = starts.iter().rposition(|&s| s <= at).unwrap_or(0);
    let line = |i: usize| &text[starts[i]..line_end(starts[i])];
    if !fillable(line(k), d) {
        return;
    }
    // (up while the line above may be joined and this one starts no list item; down while the next may be joined and
    // starts none)
    let mut top = k;
    while top > 0 && item_marker(line(top)).is_none() && fillable(line(top - 1), d) {
        top -= 1;
    }
    let mut bot = k;
    while bot + 1 < starts.len() && fillable(line(bot + 1), d) && item_marker(line(bot + 1)).is_none() {
        bot += 1;
    }
    let (from, to) = (starts[top], line_end(starts[bot]));
    let lines: Vec<&str> = (top..=bot).map(line).collect();
    let filled = fill_lines(&lines, width);
    if filled == text[from..to] {
        return;
    }
    // (the caret after as many non-blank characters as before)
    let before = text[from..at.max(from)].chars().filter(|c| !c.is_whitespace()).count();
    let mut seen = 0;
    let mut caret = from + filled.len();
    for (i, c) in filled.char_indices() {
        if seen == before {
            caret = from + i;
            break;
        }
        if !c.is_whitespace() {
            seen += 1;
        }
    }
    replace(a, from, to, &filled, caret);
}

// ---- transpose, case ----

fn prev(s: &str, p: usize) -> usize {
    s[..p].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next(s: &str, p: usize) -> usize {
    s[p..].chars().next().map_or(p, |c| p + c.len_utf8())
}

/// C-t: the characters before and at the caret swapped, the caret after both; at a line's end the two before it.
fn transpose_chars(a: &mut App) {
    let (text, p) = here(a);
    let at_end = p == text.len() || text[p..].starts_with('\n');
    let (x, y, z) = if at_end {
        let y = prev(&text, p);
        (prev(&text, y), y, p)
    } else {
        (prev(&text, p), p, next(&text, p))
    };
    if p == 0 || x == y {
        // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-t at the buffer's start. About 600 px at 44 px.
        echo(a, tr("Beginning of buffer"));
        return;
    }
    let swapped = format!("{}{}", &text[y..z], &text[x..y]);
    replace(a, x, z, &swapped, z);
}

/// M-t: the word at or before the caret and the word after it swapped, the caret after both (Emacs's transpose-subr
/// with forward-word: back a word, forward a word; forward again, back again).
fn transpose_words(a: &mut App) {
    let (text, p) = here(a);
    let w1s = word_left(&text, p);
    let w1e = word_right(&text, w1s);
    let w2e = word_right(&text, w1e);
    let w2s = word_left(&text, w2e);
    if w1e <= w1s || w2e <= w1e || w2s < w1e {
        // TRANSLATORS: Grimacs's echo area (Emacs's words) for M-t with fewer than two words. About 800 px at 44 px.
        echo(a, tr("Don't have two things to transpose"));
        return;
    }
    let swapped = format!("{}{}{}", &text[w2s..w2e], &text[w1e..w2s], &text[w1s..w1e]);
    replace(a, w1s, w2e, &swapped, w2e);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Up,
    Down,
    Capital,
}

/// `s` in capitals, small letters, or each word with a capital first and small letters after.
fn recase(s: &str, c: Case) -> String {
    match c {
        Case::Up => s.to_uppercase(),
        Case::Down => s.to_lowercase(),
        Case::Capital => {
            let mut out = String::new();
            let mut start = true;
            for ch in s.chars() {
                let w = ch.is_alphanumeric() || ch == '_';
                if w && start {
                    out.extend(ch.to_uppercase());
                } else if w {
                    out.extend(ch.to_lowercase());
                } else {
                    out.push(ch);
                }
                start = !w;
            }
            out
        }
    }
}

/// M-u, M-l, M-c: from the caret to the end of the word, the caret after it.
fn case_word(a: &mut App, c: Case) {
    let (text, p) = here(a);
    let e = word_right(&text, p);
    if e <= p {
        return;
    }
    let new = recase(&text[p..e], c);
    replace(a, p, e, &new, p + new.len());
}

// ---- occur ----

/// M-s o: the text to list the lines of.
fn occur_ask(a: &mut App) {
    // TRANSLATORS: Grimacs's occur prompt: the text whose lines are listed (as typed, not a regexp). About 600 px at
    // 44 px.
    crate::grimacscmd::open_mini(a, Ask::Edit(EditAsk::Occur), tr("List lines matching: "), "", Vec::new(), false);
}

/// *Occur*'s text for `what` in `text` (named `name`): its first line says how many, then each matching line with its
/// number. None when no line matches.
pub(crate) fn occur_text(text: &str, what: &str, name: &str, within: Option<(usize, usize)>) -> Option<String> {
    let fold = !what.chars().any(char::is_uppercase);
    let mut rows = String::new();
    let mut n = 0;
    let mut at = 0;
    for (i, line) in text.split('\n').enumerate() {
        let start = at;
        at += line.len() + 1;
        // (narrowed: the lines inside the narrowing only)
        if within.is_some_and(|(x, y)| start < x || start > y) {
            continue;
        }
        if find(line, what, 0, line.len(), fold).is_some() {
            n += 1;
            rows.push_str(&format!("{:>7}:{line}\n", i + 1));
        }
    }
    if n == 0 {
        return None;
    }
    // TRANSLATORS: *Occur*'s first line (Emacs's words): %d how many lines, %s the text looked for, %s the buffer's
    // name. About 1200 px at 44 px.
    let f = ng_("%d match for “%s” in buffer: %s", "%d matches for “%s” in buffer: %s", n as i64);
    Some(format!("{}\n{rows}", cformat!(f, n as i32, what, name)))
}

fn occur(a: &mut App, what: &str) {
    if what.is_empty() {
        return;
    }
    let (text, _) = here(a);
    let name = cur(a).name.clone();
    let within = cur(a).doc.buf.narrow();
    match occur_text(&text, what, &name, within) {
        Some(t) => {
            es(a).occur_src = name;
            crate::grimacscmd::special(a, Kind::Occur, "*Occur*", &t, Dialect::Fixed);
        }
        // TRANSLATORS: Grimacs's echo area (Emacs's words) when occur finds nothing: %s the text looked for. About
        // 1000 px at 44 px.
        None => echo(a, &cformat!(tr("Searched 1 buffer; no matches for ‘%s’"), what)),
    }
}

/// A key in *Occur*: RET (or `o`) goes to the line the caret is on in the buffer it lists; `n` and `p` move a line.
/// False for any other.
pub(crate) fn occur_key(a: &mut App, ch: &str) -> bool {
    match ch {
        "RET" | "o" => {
            let (text, at) = here(a);
            let s = text[..at].rfind('\n').map_or(0, |k| k + 1);
            let line = &text[s..text[s..].find('\n').map_or(text.len(), |k| s + k)];
            let Some(n) = line.trim_start().split(':').next().and_then(|d| d.parse::<usize>().ok()) else { return true };
            let src = es(a).occur_src.clone();
            let Some(i) = g::buf_index(a, &src) else { return true };
            crate::grimacscmd::show(a, i);
            let (t, _) = here(a);
            let off = t.split('\n').take(n.saturating_sub(1)).map(|l| l.len() + 1).sum::<usize>().min(t.len());
            cur(a).doc.buf.set_caret(off, false);
            g::after(a, Did::Moved);
            true
        }
        "n" | "p" => {
            let key = if ch == "n" { EditKey::Down(false) } else { EditKey::Up(false) };
            g::edit(a, key, now_ms());
            true
        }
        _ => false,
    }
}

// ---- keyboard macros ----

/// A key the keyboard gave (grimacs_key) put in the macro being recorded; nothing while one plays.
pub(crate) fn record(a: &mut App, chord: Option<&str>, code: i32, mods: u32) {
    let e = es(a);
    if e.playing {
        return;
    }
    if let Some(r) = e.recording.as_mut() {
        r.push(MacroKey { chord: chord.map(str::to_string), code, mods });
    }
}

/// C-x ( and F3: recording begins.
fn macro_start(a: &mut App) {
    if es(a).recording.is_some() {
        // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-x ( while a macro is recorded already. About 800 px at
        // 44 px.
        echo(a, tr("Already defining keyboard macro"));
        return;
    }
    es(a).recording = Some(Vec::new());
    // TRANSLATORS: Grimacs's echo area (Emacs's words) when a keyboard macro begins to be recorded. About 600 px at
    // 44 px.
    echo(a, tr("Defining kbd macro..."));
}

/// C-x ) and F4: recording ends, the `keys` that ended it (C-x and `)`, or F4) left out.
fn macro_end(a: &mut App, keys: usize) {
    let Some(mut r) = es(a).recording.take() else {
        // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-x ) with no macro being recorded. About 600 px at
        // 44 px.
        echo(a, tr("Not defining kbd macro"));
        return;
    };
    r.truncate(r.len().saturating_sub(keys));
    es(a).last_macro = r;
    // TRANSLATORS: Grimacs's echo area (Emacs's words) when a keyboard macro has been recorded. About 600 px at 44 px.
    echo(a, tr("Keyboard macro defined"));
}

/// Evil's `q` and a register: recording begins (kmacro's, as Evil's evil-record-macro). False when one is being
/// recorded already (said).
pub(crate) fn evil_record_start(a: &mut App) -> bool {
    let was = es(a).recording.is_some();
    macro_start(a);
    !was
}

/// Evil's `q` again: recording ends, that `q` left out; the keys recorded (C-x e plays them too, as Emacs's
/// last-kbd-macro).
pub(crate) fn evil_record_end(a: &mut App) -> Vec<MacroKey> {
    macro_end(a, 1);
    es(a).last_macro.clone()
}

/// Evil's `@`: `keys` played `n` times, each key through Grimacs's keys as typed; nothing while a macro plays.
pub(crate) fn evil_play(a: &mut App, keys: &[MacroKey], n: usize) {
    if es(a).playing || keys.is_empty() {
        return;
    }
    es(a).playing = true;
    for _ in 0..n.clamp(1, 999) {
        for k in keys {
            g::key_chord(a, k.chord.clone(), k.code, k.mods, now_ms());
        }
    }
    es(a).playing = false;
}

/// C-x e and F4: the last macro played, each key through Grimacs's keys as typed.
fn macro_call(a: &mut App) {
    let keys = es(a).last_macro.clone();
    if keys.is_empty() {
        // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-x e before any macro is recorded. About 800 px at 44 px.
        echo(a, tr("No kbd macro has been defined"));
        return;
    }
    if es(a).playing {
        return;
    }
    es(a).playing = true;
    for k in keys {
        g::key_chord(a, k.chord, k.code, k.mods, now_ms());
    }
    es(a).playing = false;
}

// ---- registers ----

/// C-x r s, i, SPC, j: the register's name, read from the next key.
fn register_ask(a: &mut App, op: RegOp) {
    if op == RegOp::Copy && region(a).is_none() {
        return;
    }
    es(a).pending = Pending::Register(op);
    let p = match op {
        // TRANSLATORS: Grimacs's echo area (Emacs's words): the next key names the register the region is copied to.
        // About 500 px at 44 px.
        RegOp::Copy => tr("Copy to register: "),
        // TRANSLATORS: Grimacs's echo area (Emacs's words): the next key names the register whose text is inserted.
        // About 500 px at 44 px.
        RegOp::Insert => tr("Insert register: "),
        // TRANSLATORS: Grimacs's echo area (Emacs's words): the next key names the register the caret's place is
        // kept in. About 500 px at 44 px.
        RegOp::Point => tr("Point to register: "),
        // TRANSLATORS: Grimacs's echo area (Emacs's words): the next key names the register whose place is gone to.
        // About 500 px at 44 px.
        RegOp::Jump => tr("Jump to register: "),
    };
    echo(a, p);
}

/// The register named `r` used for `op`.
fn register_do(a: &mut App, op: RegOp, r: char) {
    match op {
        RegOp::Copy => {
            let Some((s0, s1)) = region(a) else { return };
            let t = cur(a).doc.buf.text()[s0..s1].to_string();
            es(a).registers.insert(r, Register::Text(t));
            let b = &mut cur(a).doc.buf;
            let k = b.caret();
            b.set_caret(k, false);
            st(a).mark = false;
            g::after(a, Did::Moved);
        }
        RegOp::Point => {
            let (name, at) = (cur(a).name.clone(), cur(a).doc.buf.caret());
            es(a).registers.insert(r, Register::Pos(name, at));
        }
        RegOp::Insert => match es(a).registers.get(&r).cloned() {
            Some(Register::Text(t)) => {
                let at = cur(a).doc.buf.caret();
                replace(a, at, at, &t, at);
            }
            // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-x r i on a register holding a place. About 700 px
            // at 44 px.
            Some(Register::Pos(..)) => echo(a, tr("Register does not contain text")),
            None => register_empty(a, r),
        },
        RegOp::Jump => match es(a).registers.get(&r).cloned() {
            Some(Register::Pos(name, at)) => match g::buf_index(a, &name) {
                Some(i) => {
                    crate::grimacscmd::show(a, i);
                    let n = cur(a).doc.buf.len();
                    cur(a).doc.buf.set_caret(at.min(n), false);
                    g::after(a, Did::Moved);
                }
                // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-x r j when the register's buffer was killed.
                // About 900 px at 44 px.
                None => echo(a, tr("That register's buffer no longer exists")),
            },
            // TRANSLATORS: Grimacs's echo area (Emacs's words) for C-x r j on a register holding text. About 1000 px
            // at 44 px.
            Some(Register::Text(_)) => echo(a, tr("Register doesn't contain a buffer position")),
            None => register_empty(a, r),
        },
    }
}

fn register_empty(a: &mut App, r: char) {
    // TRANSLATORS: Grimacs's echo area (Emacs's words): %s the register's name, one character. About 600 px at 44 px.
    echo(a, &cformat!(tr("Register ‘%s’ is empty"), r.to_string().as_str()));
}

// ---- rectangles ----

/// What a rectangle command does to each line's part between the rectangle's columns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RectEdit {
    Kill,
    Open,
    String(String),
}

/// A line's `col`th character's offset in it (the line's length past its end).
fn col_off(line: &str, col: usize) -> usize {
    line.char_indices().nth(col).map_or(line.len(), |(i, _)| i)
}

/// The rectangle between offsets `s0` and `s1` of `text` edited: the first line's start and the last's end (the range
/// replaced), the new text of that range, what was between the columns on each line (spaces past a short line's
/// end), and the left column.
pub(crate) fn rect_apply(text: &str, s0: usize, s1: usize, how: &RectEdit) -> (usize, usize, String, Vec<String>, usize) {
    let line_start = |p: usize| text[..p].rfind('\n').map_or(0, |k| k + 1);
    let (l0, l1) = (line_start(s0), line_start(s1));
    let c0 = text[l0..s0].chars().count();
    let c1 = text[l1..s1].chars().count();
    let (left, right) = (c0.min(c1), c0.max(c1));
    let end = text[l1..].find('\n').map_or(text.len(), |k| l1 + k);
    let mut out = String::new();
    let mut cut = Vec::new();
    for (i, line) in text[l0..end].split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let n = line.chars().count();
        let (a, b) = (col_off(line, left), col_off(line, right));
        let part: String = line[a..b].to_string() + &" ".repeat(right.saturating_sub(n.max(left)));
        cut.push(part);
        let pad = " ".repeat(left.saturating_sub(n));
        match how {
            RectEdit::Kill => {
                out.push_str(&line[..a]);
                out.push_str(&line[b..]);
            }
            RectEdit::Open => {
                out.push_str(line);
                if n >= left {
                    out.truncate(out.len() - line.len() + a);
                    out.push_str(&" ".repeat(right - left));
                    out.push_str(&line[a..]);
                } else if right > left {
                    out.push_str(&pad);
                    out.push_str(&" ".repeat(right - left));
                }
            }
            RectEdit::String(s) => {
                out.push_str(&line[..a]);
                out.push_str(&pad);
                out.push_str(s);
                out.push_str(&line[b..]);
            }
        }
    }
    (l0, end, out, cut, left)
}

/// C-x r k, C-x r o, and string-rectangle's answer: the rectangle of the region edited in one step, the caret at its
/// top left; what C-x r k takes is kept for C-x r y.
fn rect_edit(a: &mut App, s0: usize, s1: usize, how: RectEdit) {
    let (text, _) = here(a);
    let (s0, s1) = (s0.min(text.len()), s1.min(text.len()));
    let (from, to, new, cut, left) = rect_apply(&text, s0, s1, &how);
    let first = new.split('\n').next().unwrap_or("");
    let caret = from + col_off(first, left);
    if replace(a, from, to, &new, caret) && how == RectEdit::Kill {
        es(a).rect = cut;
    }
    st(a).mark = false;
}

fn rect_kill(a: &mut App) {
    if let Some((s0, s1)) = region(a) {
        rect_edit(a, s0, s1, RectEdit::Kill);
    }
}

fn rect_open(a: &mut App) {
    if let Some((s0, s1)) = region(a) {
        rect_edit(a, s0, s1, RectEdit::Open);
    }
}

/// `rect` put into `text` with its top left at offset `at`: each of its lines at that column of a line below (spaces
/// out to it on a short line, new lines past the end); the range replaced, its new text, and where the last line's
/// part ends in it.
pub(crate) fn rect_insert(text: &str, at: usize, rect: &[String]) -> (usize, usize, String, usize) {
    let l0 = text[..at].rfind('\n').map_or(0, |k| k + 1);
    let col = text[l0..at].chars().count();
    let lines: Vec<&str> = text[l0..].split('\n').collect();
    let take = rect.len().min(lines.len());
    let end = l0 + lines[..take].iter().map(|l| l.len()).sum::<usize>() + take.saturating_sub(1);
    let mut out = String::new();
    let mut last = 0;
    for (i, r) in rect.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let line = lines.get(i).copied().filter(|_| i < take).unwrap_or("");
        let n = line.chars().count();
        let o = col_off(line, col);
        out.push_str(&line[..o]);
        out.push_str(&" ".repeat(col.saturating_sub(n)));
        out.push_str(r);
        last = out.len();
        out.push_str(&line[o..]);
    }
    (l0, end, out, last)
}

/// C-x r y: the rectangle last killed put in at the caret, the caret at the end of its last line's part.
fn rect_yank(a: &mut App) {
    let rect = es(a).rect.clone();
    if rect.is_empty() {
        return;
    }
    let (text, at) = here(a);
    let (from, to, new, last) = rect_insert(&text, at, &rect);
    replace(a, from, to, &new, from + last);
}

// ---- keys ----

/// A key this module takes before the keymaps: query-replace's answers, a register's name, `e` after C-x e. False for
/// any other (and for one that ends what was pending: it then does what it does).
pub(crate) fn edit_key(a: &mut App, ch: &str) -> bool {
    if es(a).qr.is_some() {
        return qr_key(a, ch);
    }
    match std::mem::take(&mut es(a).pending) {
        Pending::None => false,
        Pending::MacroAgain => {
            if ch == "e" {
                macro_call(a);
                es(a).pending = Pending::MacroAgain;
                return true;
            }
            false
        }
        Pending::Register(op) => {
            let mut cs = ch.chars();
            match (cs.next(), cs.next()) {
                (Some(r), None) => register_do(a, op, r),
                _ if ch == "SPC" => register_do(a, op, ' '),
                // TRANSLATORS: (also) Grimacs's echo area after C-g.
                _ => echo(a, tr("Quit")),
            }
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_folds_case_only_for_a_small_letter_search() {
        assert_eq!(find("a Foo foo", "foo", 0, 9, true), Some(2));
        assert_eq!(find("a Foo foo", "foo", 0, 9, false), Some(6));
        assert_eq!(find("a Foo foo", "foo", 3, 9, true), Some(6));
        assert_eq!(find("a Foo foo", "foo", 0, 8, false), None, "past the end");
        assert_eq!(find("é foo", "foo", 0, 7, true), Some(3));
    }

    #[test]
    fn the_replacement_follows_the_case_it_replaces() {
        assert_eq!(cased("foo", "bar", true), "bar");
        assert_eq!(cased("Foo", "bar", true), "Bar");
        assert_eq!(cased("FOO", "bar", true), "BAR");
        assert_eq!(cased("Foo", "baR", true), "baR", "a capital in the replacement: as typed");
        assert_eq!(cased("Foo", "bar", false), "bar", "a search with a capital does not fold");
        assert_eq!(replace_all("one Foo two foo", "foo", "bar", (0, 15), true), ("one Bar two bar".into(), 2, 15));
        assert_eq!(replace_all("foo foo foo", "foo", "x", (4, 11), true), ("x x".into(), 2, 3));
    }

    #[test]
    fn fill_joins_and_wraps_keeping_a_list_items_hang() {
        assert_eq!(fill_lines(&["one two", "three four five"], 9), "one two\nthree\nfour five");
        assert_eq!(fill_lines(&["- an item that", "  goes on and on"], 14), "- an item that\n  goes on and\n  on");
        assert_eq!(fill_lines(&["  indented text", "  here"], 70), "  indented text here");
        assert_eq!(fill_lines(&["1. first point", "goes"], 70), "1. first point goes");
        assert_eq!(fill_lines(&["averyveryverylongword short"], 5), "averyveryverylongword\nshort");
    }

    #[test]
    fn recase_up_down_and_capital() {
        assert_eq!(recase("hello wORLD", Case::Up), "HELLO WORLD");
        assert_eq!(recase("Hello WORLD", Case::Down), "hello world");
        assert_eq!(recase("hello wORLD-x", Case::Capital), "Hello World-X");
    }

    #[test]
    fn occur_lists_matching_lines_with_their_numbers() {
        let t = occur_text("alpha\nbeta\nAlphabet\n", "alpha", "n.org", None).unwrap();
        assert_eq!(t, "2 matches for “alpha” in buffer: n.org\n      1:alpha\n      3:Alphabet\n");
        assert_eq!(occur_text("a\n", "zz", "n.org", None), None);
        let t = occur_text("alpha\nbeta\nAlphabet\n", "alpha", "n.org", Some((6, 19))).unwrap();
        assert_eq!(t, "1 match for “alpha” in buffer: n.org\n      3:Alphabet\n", "narrowed: its lines only");
    }

    #[test]
    fn rectangles_kill_open_string_and_insert() {
        let t = "abcdef\nghijkl\nmn\n";
        // (the region from column 4 of the first line to column 1 of the third: columns 1 to 3, the third line short)
        let (from, to, new, cut, left) = rect_apply(t, 4, 15, &RectEdit::Kill);
        assert_eq!((from, to, left), (0, 16, 1));
        assert_eq!(new, "aef\ngkl\nm");
        assert_eq!(cut, ["bcd", "hij", "n  "]);
        let (_, _, open, _, _) = rect_apply(t, 1, 10, &RectEdit::Open);
        assert_eq!(open, "a  bcdef\ng  hijkl");
        let (_, _, s, _, _) = rect_apply(t, 1, 10, &RectEdit::String("XY".into()));
        assert_eq!(s, "aXYdef\ngXYjkl");
        let (from, to, ins, last) = rect_insert("ab\ncd", 1, &["12".into(), "34".into(), "56".into()]);
        assert_eq!((from, to, ins.as_str()), (0, 5, "a12b\nc34d\n 56"));
        assert_eq!(&ins[..last], "a12b\nc34d\n 56");
    }
}
