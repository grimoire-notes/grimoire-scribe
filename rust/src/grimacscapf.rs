//! completion-at-point (Rust only, Grimacs, issue #610): org-roam 20260425.1623's completion functions (md-roam's in
//! a `.md` note), their titles in a popup at the caret as corfu 20260725.1734 shows and takes them.
//!
//! - The field (org-roam-complete-link-at-point, org-roam-bracket-completion-re): the title between `[[` (or
//!   `[[roam:`) and `]]` on the caret's line, the caret from the title's start to its end, not in a src block. The
//!   title taken makes the link `[[id:X][Title]]` from its `[[`, the caret after its `]]`; a title two nodes have is
//!   put in as it is and said ("Multiple nodes exist with title or alias"), as org-roam's user-error leaves it. In a
//!   `.md` note md-roam's: `[[Title]]`, the caret after the `]]`. With org-roam-completion-everywhere, the word at
//!   the caret (not in a link or a src block) completes too, and is made the link (`[[Title]]` in `.md`).
//! - The candidates: every title and alias once (org-roam--get-titles), by length then alphabetically
//!   (corfu-sort-length-alpha); those the field's input finds by Emacs's completion styles (complstyle.rs: the first
//!   style that finds any, Grimoire's folding on top), the ones that start with the input's first word first, the
//!   input itself first of all (corfu--compute). Made once for each generation of the index.
//! - M-TAB (completion-at-point; C-M-i is Ctrl with Alt, which Grimacs never reads): nothing found says "No match";
//!   an input that is a whole title no other one starts with says "Sole match" and is taken; one title found is
//!   taken at once; otherwise the part all of them start with is put in and the popup opens.
//! - The popup (corfu-map): C-n, C-p, M-n, M-p and the arrows move the selection (never round, corfu-cycle nil),
//!   <next> and <prior> (C-v, M-v) a page, M-< and M-> the first and the last; TAB and RET take it; M-TAB puts in the
//!   part the titles share (corfu-expand); C-g and Esc close it; a tap on a row takes it, a press anywhere else closes
//!   it. Typing, deleting and moving along the line do their own and keep it while the caret stays in the same field
//!   (found again once typing pauses; an input with a space that finds nothing shows "No match"); any other key
//!   closes it first.
//! - corfu-auto, with global-corfu-mode: a typed character or a delete, then corfu-auto-delay with no other key, with
//!   corfu-auto-prefix characters of the field before the caret, opens the popup; not when its one title is the
//!   input as it is.
//! - E-ink: it opens in one gray refresh of its own rect; as it narrows or its selection moves, what changed is
//!   refreshed fast and settled in grays; closed, the lines it covered are drawn again and only its rect refreshed.

use crate::complstyle::{style_class, style_query};
use crate::grimacs::{self as g, cur, echo, st, Kind, Loc, H_CORFU};
use crate::grimacskeys::Cmd;
use crate::grimacsmini::FoldKeys;
use crate::prelude::*;
use crate::textview::{textdoc_replace, textview_place_at, Dialect, Did};
use std::rc::Rc;

/// corfu-count, corfu-min-width, corfu-max-width and corfu-scroll-margin's defaults.
const COUNT: usize = 10;
const MIN_W: usize = 15;
const MAX_W: usize = 100;
const SCROLL_MARGIN: usize = 2;

/// What a field completes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// a title in `[[...]]` (org-roam-complete-link-at-point; md-roam-complete-wiki-link-at-point)
    Link,
    /// the word at the caret (org-roam-complete-everywhere; md-roam-complete-everywhere)
    Word,
}

/// A completion field: its kind, the bytes it completes (the title, the word), the whole link's bytes (from its
/// `[[` to after its `]]`; the word's own for a word), and whether it is md-roam's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub kind: FieldKind,
    pub beg: usize,
    pub end: usize,
    pub link: (usize, usize),
    pub md: bool,
}

/// Where the title of a link starting at `s` (its `[[`) on `line` is and where it ends (before its `]]`), as
/// org-roam-bracket-completion-re matches: an optional `roam:`, then anything but `[`, `]` and `\` (a backslash run
/// odd before a bracket escapes it), then `]]`.
fn bracket_at(line: &[u8], s: usize) -> Option<(usize, usize)> {
    let mut j = s + 2;
    if line[j..].starts_with(b"roam:") {
        j += 5;
    }
    let mut k = j;
    loop {
        match line.get(k)? {
            b'[' => return None,
            b']' => return (line.get(k + 1) == Some(&b']')).then_some((j, k)),
            b'\\' => {
                let n = line[k..].iter().take_while(|&&c| c == b'\\').count();
                k += n;
                if n % 2 == 1 && matches!(line.get(k), Some(b'[') | Some(b']')) {
                    k += 1;
                } else if line.get(k) == Some(&b'[') {
                    return None;
                }
            }
            _ => k += 1,
        }
    }
}

fn heading(l: &str) -> bool {
    let n = l.bytes().take_while(|&c| c == b'*').count();
    n > 0 && l.as_bytes().get(n) == Some(&b' ')
}

fn starts_ci(l: &str, p: &str) -> bool {
    l.trim_start().get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p))
}

/// Whether `at` is in a src block (org-in-src-block-p: its `#+begin_src` and `#+end_src` lines too; a begin with no
/// end before the next heading is no block).
fn in_src_block(text: &str, at: usize) -> bool {
    let ls = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let mut lines = text[..ls].lines().rev();
    let own = text[ls..].lines().next().unwrap_or("");
    if starts_ci(own, "#+end_src") {
        return true;
    }
    let begin = if starts_ci(own, "#+begin_src") {
        true
    } else {
        loop {
            match lines.next() {
                None => return false,
                Some(l) if starts_ci(l, "#+end_src") || heading(l) => return false,
                Some(l) if starts_ci(l, "#+begin_src") => break true,
                _ => {}
            }
        }
    };
    begin && text[ls..].lines().skip(usize::from(starts_ci(own, "#+begin_src"))).take_while(|l| !heading(l)).any(|l| starts_ci(l, "#+end_src"))
}

/// A word's character as Org's syntax table has them (letters, digits, and `'`).
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\''
}

/// The completion field at `caret` in a note's text (`md`: a `.md` note, md-roam's), as org-roam's completion
/// functions find it: the title of the `[[...]]` the caret is in (none when the caret is in its brackets, or in a
/// src block), else with `everywhere` the word at the caret when it is in no link and no src block.
pub fn field_at(text: &str, caret: usize, md: bool, everywhere: bool) -> Option<Field> {
    if caret > text.len() || !text.is_char_boundary(caret) {
        return None;
    }
    let ls = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let le = text[caret..].find('\n').map_or(text.len(), |i| caret + i);
    let line = &text.as_bytes()[ls..le];
    // (org-in-regexp: the matches on the line from its start, the first one the caret is in, its ends included)
    let mut i = 0;
    while let Some(k) = line[i..].windows(2).position(|w| w == b"[[") {
        let s = i + k;
        if ls + s > caret {
            break;
        }
        match bracket_at(line, s) {
            Some((tb, te)) => {
                if caret <= ls + te + 2 {
                    let (beg, end) = (ls + tb, ls + te);
                    if caret < beg || caret > end || (!md && in_src_block(text, caret)) {
                        return None;
                    }
                    return Some(Field { kind: FieldKind::Link, beg, end, link: (ls + s, ls + te + 2), md });
                }
                i = te + 2;
            }
            None => i = s + 1,
        }
    }
    if !everywhere {
        return None;
    }
    let before = text[..caret].chars().rev().take_while(|&c| word_char(c)).map(char::len_utf8).sum::<usize>();
    let after = text[caret..].chars().take_while(|&c| word_char(c)).map(char::len_utf8).sum::<usize>();
    if before + after == 0 {
        return None;
    }
    let d = if md { Dialect::Md } else { Dialect::Org };
    let prev = text[..caret].chars().next_back().map_or(caret, |c| caret - c.len_utf8());
    if crate::notelink::link_at(text, caret, d).is_some() || (prev < caret && crate::notelink::link_at(text, prev, d).is_some()) {
        return None;
    }
    if !md && in_src_block(text, caret) {
        return None;
    }
    let (beg, end) = (caret - before, caret + after);
    Some(Field { kind: FieldKind::Word, beg, end, link: (beg, end), md })
}

// ---- the candidates ----

/// Every title and alias once, by length then alphabetically, folded as typing is matched; the index's generation
/// they are of.
#[derive(Debug, Default)]
pub struct Names {
    gen: u32,
    pub texts: Vec<String>,
    keys: FoldKeys,
}

impl Names {
    /// `texts` once each, sorted as corfu-sort-length-alpha sorts (length in characters, then string<).
    pub fn of(texts: impl IntoIterator<Item = String>, gen: u32) -> Names {
        let mut seen = std::collections::HashSet::new();
        let mut v: Vec<(usize, String)> = texts.into_iter().filter(|t| seen.insert(t.clone())).map(|t| (t.chars().count(), t)).collect();
        v.sort();
        let texts: Vec<String> = v.into_iter().map(|(_, t)| t).collect();
        let keys = FoldKeys::of(texts.iter().map(String::as_str));
        Names { gen, texts, keys }
    }

    /// The index's titles and aliases now.
    pub fn of_index() -> Names {
        let mut all = Vec::new();
        crate::roam::roam_each_node_text(&mut |_, t| all.push(t.to_string()));
        Names::of(all, crate::roam::roam_generation())
    }
}

/// What an input found: the candidates in corfu's order, every one any style found (what a longer input searches),
/// and the input before the caret folded (what it was found for).
#[derive(Debug, Default)]
pub struct Found {
    pub shown: Vec<u32>,
    pool: Vec<u32>,
    last: Vec<u8>,
}

fn fold(s: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len() + 4);
    i18n_fold_into(s.as_bytes(), &mut v);
    v
}

/// What a field's input (`before` and `after` the caret) finds among `n` (module docs). `prev`: what the input
/// before it found; an input that only grew at its end searches those alone.
pub fn find(n: &Names, before: &str, after: &str, prev: Option<&Found>) -> Found {
    let fb = fold(before);
    let fa = fold(after);
    let q = style_query(&fb, &fa);
    let at_end = after.trim().is_empty();
    if q.is_empty() {
        return Found { shown: (0..n.texts.len() as u32).collect(), pool: Vec::new(), last: Vec::new() };
    }
    let narrow = prev.filter(|p| at_end && !p.last.is_empty() && fb.starts_with(&p.last));
    let (mut basic, mut pcm, mut pool) = (Vec::new(), Vec::new(), Vec::new());
    let mut each = |i: u32| {
        let c = style_class(n.keys.get(i as usize), &q);
        if c > 0 {
            pool.push(i);
            if c >= 4 {
                basic.push(i);
            } else {
                pcm.push(i);
            }
        }
    };
    match narrow {
        Some(p) => p.pool.iter().for_each(|&i| each(i)),
        None => (0..n.texts.len() as u32).for_each(&mut each),
    }
    // (the first style that finds any: basic, then partial-completion, then with the caret inside emacs22)
    let mut shown = if !basic.is_empty() { basic } else { pcm };
    if shown.is_empty() && !at_end {
        shown = (0..n.texts.len() as u32).filter(|&i| q.emacs22_class(n.keys.get(i as usize)).is_some_and(|c| c > 0)).collect();
    }
    // (corfu--move-prefix-candidates-to-front: the input's first word, then corfu--move-to-front: the input itself)
    let field = format!("{before}{after}");
    let word = fold(field.split(' ').next().unwrap_or(""));
    let (mut front, back): (Vec<u32>, Vec<u32>) = shown.into_iter().partition(|&i| n.keys.get(i as usize).starts_with(&word));
    front.extend(back);
    if let Some(k) = front.iter().position(|&i| n.texts[i as usize] == field) {
        let i = front.remove(k);
        front.insert(0, i);
    }
    Found { shown: front, pool, last: if at_end { fb } else { Vec::new() } }
}

/// The part the candidates in `shown` that start with `input` (folded) all start with, when it is longer than
/// `input`: basic's completion-try-completion, which finds those alone, in the first one's own letters.
fn common_part(n: &Names, shown: &[u32], input: &str) -> Option<String> {
    let fi = fold(input);
    let starts: Vec<u32> = shown.iter().copied().filter(|&i| n.keys.get(i as usize).starts_with(&fi)).collect();
    let first = &n.texts[*starts.first()? as usize];
    let low = |s: &str| s.chars().flat_map(char::to_lowercase).collect::<Vec<char>>();
    let f = low(first);
    let mut len = f.len();
    for &i in &starts[1..] {
        let o = low(&n.texts[i as usize]);
        len = len.min(f.iter().zip(&o).take_while(|(x, y)| x == y).count());
    }
    // (the first one's characters, as many as the lowercased ones that agree: a title that lowercases into more than
    // one character keeps its own count)
    let part: String = first.chars().take(len).collect();
    (part.chars().count() > input.chars().count()).then_some(part)
}

// ---- the state ----

/// The popup while it is up.
#[derive(Debug, Default)]
pub struct Pop {
    /// the titles its candidates are of (the index may change while it is up)
    names: Rc<Names>,
    /// the buffer it is in, its field as last found, the field's input then
    buf: usize,
    field: Option<Field>,
    input: String,
    found: Found,
    /// the selected candidate (corfu--index) and the first one shown (corfu--scroll)
    sel: usize,
    scroll: usize,
    /// the buffer's edits and caret it was found at, and whether it is to be found again (at the tick)
    edits: u64,
    caret: usize,
    stale: bool,
    /// its rect as drawn (empty: not drawn yet)
    rect: Rect,
}

/// completion-at-point's popup, its titles, and corfu-auto's timer: when it is due, with the buffer's edits and
/// caret it was armed at.
#[derive(Debug, Default)]
pub struct Capf {
    pub(crate) pop: Option<Pop>,
    names: Option<Rc<Names>>,
    auto: Option<(u32, u64, usize)>,
}

/// The titles, made again when the index changed.
fn names(a: &mut App) -> Rc<Names> {
    let gen = crate::roam::roam_generation();
    let s = st(a);
    match &s.capf.names {
        Some(n) if n.gen == gen => n.clone(),
        _ => {
            let n = Rc::new(Names::of_index());
            s.capf.names = Some(n.clone());
            n
        }
    }
}

/// The field at the caret of the buffer in front: an Org or Markdown note, writable.
fn field_here(a: &mut App) -> Option<Field> {
    let everywhere = st(a).config.vars.completion_everywhere;
    let b = cur(a);
    if b.kind != Kind::File || !matches!(b.loc, Loc::Note(_)) || b.doc.readonly {
        return None;
    }
    let md = match b.doc.dialect {
        Dialect::Org => false,
        Dialect::Md => true,
        _ => return None,
    };
    field_at(b.doc.buf.text(), b.doc.buf.caret(), md, everywhere)
}

/// The field's input split at the caret.
fn input_of(a: &mut App, f: &Field) -> (String, String) {
    let b = &cur(a).doc.buf;
    let (t, c) = (b.text(), b.caret().clamp(f.beg, f.end));
    (t[f.beg..c].to_string(), t[c..f.end].to_string())
}

// ---- the commands ----

/// completion-at-point's command (M-TAB): true for it (cmd::run's chain).
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    if c != Cmd::CompletionAtPoint {
        return false;
    }
    complete(a);
    true
}

/// M-TAB: the field's titles (module docs).
fn complete(a: &mut App) {
    pop_close(a);
    let Some(f) = field_here(a) else { return };
    if !g::may_edit(a) {
        return;
    }
    if !crate::roam::roam_complete() && !crate::roam::roam_warm() {
        crate::roam::roam_sync_now(300);
    }
    let n = names(a);
    let (before, after) = input_of(a, &f);
    let found = find(&n, &before, &after, None);
    let input = format!("{before}{after}");
    match found.shown.len() {
        0 => {
            // TRANSLATORS: Grimacs's echo area (Emacs's words) when completion-at-point (M-TAB) finds no note title
            // for what is typed; also the popup's one row when what is typed has a space and finds nothing. A few
            // words.
            echo(a, tr("No match"));
            return;
        }
        1 if n.texts[found.shown[0] as usize] == input => {
            // TRANSLATORS: Grimacs's echo area (Emacs's words) when what is typed is already a whole note title and
            // no other title starts with it: completion-at-point takes it. A few words.
            echo(a, tr("Sole match"));
            take(a, &f, &input);
            return;
        }
        1 => {
            let t = n.texts[found.shown[0] as usize].clone();
            take(a, &f, &t);
            return;
        }
        _ => {}
    }
    // (the part they all start with put in, the caret after it; then one title left that is it is taken, as
    // corfu--in-region-1 does)
    let mut f = f;
    if after.is_empty() {
        if let Some(part) = common_part(&n, &found.shown, &input) {
            let t = now_ms();
            if textdoc_replace(&mut cur(a).doc, f.beg, f.end, &part, t) {
                g::after(a, Did::Edited);
                match field_here(a) {
                    Some(nf) if nf.beg == f.beg => f = nf,
                    _ => return,
                }
                let left = find(&n, &part, "", None);
                if left.shown.len() == 1 && n.texts[left.shown[0] as usize] == part {
                    take(a, &f, &part);
                    return;
                }
            }
        }
    }
    pop_open(a, f);
}

/// The popup opened on field `f` (found now, drawn at once).
fn pop_open(a: &mut App, f: Field) {
    let n = names(a);
    let (before, after) = input_of(a, &f);
    let found = find(&n, &before, &after, None);
    if found.shown.is_empty() {
        return;
    }
    let i = st(a).cur;
    let b = &cur(a).doc.buf;
    let (edits, caret) = (b.edits, b.caret());
    st(a).capf.pop = Some(Pop { names: n, buf: i, field: Some(f), input: format!("{before}{after}"), found, edits, caret, ..Default::default() });
    pop_show(a, false);
}

/// The title `text` taken in field `f`: the field's exit (module docs), one undo step.
fn take(a: &mut App, f: &Field, text: &str) {
    if !g::may_edit(a) {
        return;
    }
    let t = now_ms();
    let ids = if f.md { Vec::new() } else { crate::roam::roam_ids_named(&[text.to_string()]).pop().unwrap_or_default() };
    let (from, to, ins, caret) = match (f.kind, f.md, ids.len()) {
        // (md-roam: the title, the caret moved past the `]]`; its word made `[[Title]]`)
        (FieldKind::Link, true, _) => (f.beg, f.end, text.to_string(), Some(f.beg + text.len() + 2)),
        (FieldKind::Word, true, _) => (f.beg, f.end, format!("[[{text}]]"), None),
        // (org-roam: the link made an id link from its `[[`, the caret after its `]]`)
        (FieldKind::Link, false, 1) => (f.link.0, f.link.1, format!("[[id:{}][{text}]]", ids[0]), None),
        (FieldKind::Word, false, 1) => (f.beg, f.end, format!("[[id:{}][{text}]]", ids[0]), None),
        // (no node, or several: the title put in as corfu puts it; org-roam's exit stops there)
        _ => (f.beg, f.end, text.to_string(), None),
    };
    if !textdoc_replace(&mut cur(a).doc, from, to, &ins, t) {
        return;
    }
    if let Some(c) = caret {
        let b = &mut cur(a).doc.buf;
        b.set_caret(c.min(b.len()), false);
    }
    g::after(a, Did::Edited);
    if !f.md && ids.len() > 1 {
        // TRANSLATORS: (also) when completion-at-point (M-TAB) takes a title several notes have: the title is put in
        // as it is.
        echo(a, &cformat!(tr("Multiple nodes exist with title or alias \"%s\""), text));
    }
}

/// The selected candidate taken (TAB, RET, a tap's row).
fn take_selected(a: &mut App) {
    let Some(p) = st(a).capf.pop.as_ref() else { return };
    let (Some(&i), Some(f)) = (p.found.shown.get(p.sel), p.field.clone()) else {
        pop_close(a);
        return;
    };
    let text = p.names.texts[i as usize].clone();
    pop_close(a);
    take(a, &f, &text);
}

/// The popup's own keys (corfu-map): true when it took the key. Another key closes it first unless it types,
/// deletes or moves along the line (capf_after finds the field again after it).
pub(crate) fn capf_key(a: &mut App, chord: Option<&str>) -> bool {
    if st(a).capf.pop.is_none() {
        return false;
    }
    if st(a).mini.open || a.scr != ScreenId::Grimacs {
        st(a).capf.pop = None;
        return false;
    }
    let Some(ch) = chord else { return false };
    if evil_takes(a, ch) {
        pop_close(a);
        return false;
    }
    let page = COUNT as i64;
    match ch {
        "C-n" | "<down>" | "M-n" => pop_move(a, 1),
        "C-p" | "<up>" | "M-p" => pop_move(a, -1),
        "<next>" | "C-v" => pop_move(a, page),
        "<prior>" | "M-v" => pop_move(a, -page),
        "M->" => pop_move(a, i64::MAX / 2),
        "M-<" => pop_move(a, -(i64::MAX / 2)),
        "TAB" | "RET" => take_selected(a),
        "M-TAB" => expand(a),
        "C-g" | "ESC" => pop_close(a),
        _ if keeps(ch) => return false,
        _ => {
            pop_close(a);
            return false;
        }
    }
    true
}

/// Under Evil, a key Evil's state map takes before the popup (#610). corfu's map is completion-in-region-mode's, in
/// minor-mode-overriding-map-alist, and Evil's state maps are in emulation-mode-map-alists, which Emacs looks in
/// first: a key Evil binds is Evil's with the popup up, and corfu's `<remap>`s never see it. In insert state that is
/// Esc (evil-normal-state) and, of the keys corfu reaches through a remap or the popup stays up for, C-n and C-p
/// (evil-complete-next, -previous), C-v (evil-quoted-insert), C-a (evil-paste-last-insertion), C-e
/// (evil-copy-from-below) and C-d (evil-shift-left-line); corfu's own keys (C-g, RET, TAB, M-TAB, the arrows, M-n,
/// M-p) are bound by no insert-state key and stay the popup's. In normal and visual state Evil's motion map also
/// binds <down>, <up>, RET (evil-ret), TAB (C-i, evil-jump-forward), C-v, C-e, C-d, C-f and C-b, and normal state's
/// C-n and C-p (evil-paste-pop-next, evil-paste-pop); a key pending in normal state is Evil's too. The init file's
/// own evil bindings count first: a key bound in the state's map is Evil's, one unbound there (nil) the popup's.
/// Such a key closes the popup and goes on. evil-collection's corfu keys are not read here (#612).
fn evil_takes(a: &mut App, ch: &str) -> bool {
    use crate::grimacsevil::State as E;
    let (on, state, pending) = {
        let e = &st(a).evil;
        (e.on, e.state, !e.keys.is_empty())
    };
    if !on || ch == "C-g" {
        return false;
    }
    // (Emacs state binds only its toggle key: Esc there is no Evil key)
    if (ch == "ESC" && state != E::Emacs) || (!matches!(state, E::Insert | E::Replace | E::Emacs) && pending) {
        return true;
    }
    let ctx = crate::grimacsrun::ctx_of(a);
    if let Some(bound) = crate::grimacsinit::evil_state_bind(&st(a).config, ctx, ch) {
        return bound;
    }
    match state {
        // (replace state has insert state's bindings: evil-maps.el's evil-insert-state-bindings in both)
        E::Insert | E::Replace => matches!(ch, "C-n" | "C-p" | "C-v" | "C-a" | "C-e" | "C-d"),
        // (evil-emacs-state-map: evil-toggle-key alone)
        E::Emacs => ch == "C-z",
        E::Normal => matches!(ch, "C-n" | "C-p" | "C-v" | "<down>" | "<up>" | "RET" | "TAB" | "C-e" | "C-d" | "C-f" | "C-b"),
        E::Visual => matches!(ch, "C-v" | "<down>" | "<up>" | "RET" | "TAB" | "C-e" | "C-d" | "C-f" | "C-b"),
    }
}

/// A key the popup stays up for: it types, deletes, undoes, or moves along the line (the field found again after).
fn keeps(ch: &str) -> bool {
    ch.chars().count() == 1
        || matches!(
            ch,
            "SPC" | "DEL" | "C-d" | "<deletechar>" | "C-f" | "C-b" | "<left>" | "<right>" | "C-a" | "C-e" | "<home>" | "<end>" | "M-f" | "M-b" | "M-DEL" | "M-d" | "C-/" | "C-_" | "s-z"
        )
}

/// corfu-expand (M-TAB in the popup): with the selection moved, the selected one taken; otherwise the part every
/// candidate starts with put in, and taken when it is one of them that no other one starts with.
fn expand(a: &mut App) {
    let Some(p) = st(a).capf.pop.as_ref() else { return };
    if p.sel != 0 {
        take_selected(a);
        return;
    }
    let Some(f) = field_here(a) else {
        pop_close(a);
        return;
    };
    let (before, after) = input_of(a, &f);
    let input = format!("{before}{after}");
    let Some(p) = st(a).capf.pop.as_ref() else { return };
    let (n, shown) = (p.names.clone(), p.found.shown.clone());
    if after.is_empty() {
        if let Some(part) = common_part(&n, &shown, &input) {
            if textdoc_replace(&mut cur(a).doc, f.beg, f.end, &part, now_ms()) {
                g::after(a, Did::Edited);
            }
            let left = find(&n, &part, "", None);
            if left.shown.len() == 1 && n.texts[left.shown[0] as usize] == part {
                pop_close(a);
                if let Some(nf) = field_here(a) {
                    take(a, &nf, &part);
                }
                return;
            }
            if let Some(p) = st(a).capf.pop.as_mut() {
                p.stale = true;
            }
            refind(a);
        }
    }
}

/// After a key the popup let through: its field found again (closed when the caret left it, or when the field
/// emptied), the rest when input pauses; corfu-auto's timer armed after a typed character or a delete.
pub(crate) fn capf_after(a: &mut App, chord: Option<&str>) {
    if st(a).capf.pop.is_some() {
        let s = st(a);
        let same = !s.mini.open && s.wk.is_none() && s.prefix.is_empty() && s.capf.pop.as_ref().is_some_and(|p| p.buf == s.cur);
        let f = if same { field_here(a) } else { None };
        let p = st(a).capf.pop.as_ref().unwrap();
        let keep = match (&f, &p.field) {
            (Some(nf), Some(of)) => nf.beg == of.beg && !(nf.beg == nf.end && !p.input.is_empty()),
            _ => false,
        };
        // (kept: found again at the tick once input pauses, when the text or the caret changed)
        if !keep {
            pop_close(a);
        }
        return;
    }
    let v = &st(a).config.vars;
    let (on, delay) = (v.corfu && v.corfu_auto, v.corfu_auto_delay_ms);
    // (self-insert-command and delete-backward-char: in evil mode, in insert state only)
    let ev = &st(a).evil;
    let inserting = !ev.on || ev.state == crate::grimacsevil::State::Insert;
    let typed = inserting && chord.is_some_and(|c| c.chars().count() == 1 || c == "SPC" || c == "DEL");
    if !on || !typed || st(a).mini.open {
        st(a).capf.auto = None;
        return;
    }
    let b = &cur(a).doc.buf;
    let (edits, caret) = (b.edits, b.caret());
    st(a).capf.auto = Some((now_ms().wrapping_add(delay) | 1, edits, caret));
}

/// The tick: the popup found again once input pauses; corfu-auto's popup opened when its delay is up with nothing
/// typed since.
pub(crate) fn tick(a: &mut App, now: u32) {
    let quiet = a.input_drained;
    if let Some(p) = st(a).capf.pop.as_ref() {
        let (edits, caret, stale) = (p.edits, p.caret, p.stale);
        let b = &cur(a).doc.buf;
        let moved = edits != b.edits || caret != b.caret();
        if quiet && (stale || moved) {
            refind(a);
        }
        return;
    }
    let Some((due, edits, caret)) = st(a).capf.auto else { return };
    if !quiet || (now.wrapping_sub(due) as i32) < 0 {
        return;
    }
    st(a).capf.auto = None;
    let b = &cur(a).doc.buf;
    if b.edits != edits || b.caret() != caret || st(a).mini.open || !st(a).prefix.is_empty() || st(a).wk.is_some() {
        return;
    }
    let Some(f) = field_here(a) else { return };
    let (before, after) = input_of(a, &f);
    if before.chars().count() < st(a).config.vars.corfu_auto_prefix {
        return;
    }
    let n = names(a);
    let found = find(&n, &before, &after, None);
    // (corfu-auto--complete-deferred: nothing, or only the input itself, opens nothing)
    let input = format!("{before}{after}");
    if found.shown.is_empty() || (found.shown.len() == 1 && n.texts[found.shown[0] as usize] == input) {
        return;
    }
    pop_open(a, f);
}

/// The popup's field and candidates found again (after keys, once input paused): closed when the field is gone;
/// with an input that has a space and finds nothing, the "No match" row (corfu-quit-no-match's separator).
fn refind(a: &mut App) {
    let Some(f) = field_here(a) else {
        pop_close(a);
        return;
    };
    let n = names(a);
    let (before, after) = input_of(a, &f);
    let input = format!("{before}{after}");
    let b = &cur(a).doc.buf;
    let (edits, caret) = (b.edits, b.caret());
    let Some(p) = st(a).capf.pop.as_mut() else { return };
    if p.field.as_ref().is_none_or(|o| o.beg != f.beg) {
        pop_close(a);
        return;
    }
    // (the index changed since: found afresh among its titles now)
    let fresh = !Rc::ptr_eq(&n, &p.names);
    let found = find(&n, &before, &after, (!fresh).then_some(&p.found));
    if found.shown.is_empty() && !input.contains(' ') {
        pop_close(a);
        return;
    }
    // (corfu--index kept on the candidate it was on, when it was moved and is still found)
    let was = (p.sel != 0 && !fresh).then(|| p.found.shown.get(p.sel).copied()).flatten();
    let sel = was.and_then(|i| found.shown.iter().position(|&k| k == i)).unwrap_or(0);
    let same = !fresh && found.shown == p.found.shown && sel == p.sel;
    p.names = n.clone();
    p.sel = sel;
    p.found = found;
    p.field = Some(f);
    p.input = input;
    (p.edits, p.caret, p.stale) = (edits, caret, false);
    if !same {
        p.scroll = 0;
    }
    // (drawn again only when its rows or its place changed)
    let p = st(a).capf.pop.take().unwrap();
    let r = pop_rect(a, &n, &p);
    let moved = r.is_none_or(|r| r != p.rect);
    st(a).capf.pop = Some(p);
    if !same || moved {
        pop_show(a, true);
    }
}

/// The selection moved by `d` (corfu-next, corfu-previous, a page, the first, the last), never round.
fn pop_move(a: &mut App, d: i64) {
    let Some(p) = st(a).capf.pop.as_mut() else { return };
    let total = p.found.shown.len() as i64;
    if total == 0 {
        return;
    }
    let to = (p.sel as i64).saturating_add(d).clamp(0, total - 1) as usize;
    if to == p.sel {
        return;
    }
    p.sel = to;
    pop_show(a, true);
}

/// A tap on the popup's visible row `k`: that candidate taken.
pub(crate) fn pop_tap(a: &mut App, k: usize) {
    let Some(p) = st(a).capf.pop.as_mut() else { return };
    let i = p.scroll + k;
    if i >= p.found.shown.len() {
        return;
    }
    p.sel = i;
    take_selected(a);
}

// ---- drawing ----

/// corfu--compute-scroll: the first candidate shown, the selection kept SCROLL_MARGIN rows from the edges.
fn scroll_of(sel: usize, scroll: usize, total: usize) -> usize {
    let off = SCROLL_MARGIN.min(COUNT / 2);
    let corr = if SCROLL_MARGIN == COUNT / 2 { 1 - COUNT % 2 } else { 0 };
    let hi = (sel + off + 1).saturating_sub(COUNT);
    let lo = sel.saturating_sub(off + corr).min(scroll);
    total.saturating_sub(COUNT).min(hi.max(lo))
}

/// The scroll bar's rows (corfu--candidates-popup): its first row and how many, when there are more than COUNT.
fn bar_of(scroll: usize, total: usize) -> Option<(usize, usize)> {
    if total <= COUNT {
        return None;
    }
    let bar = (COUNT * COUNT).div_ceil(total);
    let mut lo = (COUNT - bar - 1).min(COUNT * scroll / total);
    if scroll != 0 {
        lo = lo.max(1);
    }
    if (scroll + COUNT).min(total) != total {
        lo = lo.min(COUNT.saturating_sub(bar + 2));
    }
    Some((lo, bar))
}

/// The popup's rows' height and its border.
fn row_h() -> i32 {
    (ui_text_size() * 1.45) as i32
}

fn border() -> i32 {
    ui_px(3.0).max(2)
}

/// Where the popup goes (corfu--popup-show): under the field's start, its text lined up with the field's, inside
/// the body; above the field's line when there is no room under it. None when the field is not on screen.
fn pop_rect(a: &mut App, n: &Names, p: &Pop) -> Option<Rect> {
    let f = p.field.as_ref()?;
    let at = textview_place_at(&cur(a).doc, f.beg)?;
    let body = st(a).frame.body;
    let px = ui_text_size();
    let cw = font_measure(FontFace::Fixed, px, "M").max(1);
    let rows = p.found.shown.len().clamp(1, COUNT);
    let first = scroll_of(p.sel, p.scroll, p.found.shown.len());
    let widest = p.found.shown.iter().skip(first).take(COUNT).map(|&i| font_measure(FontFace::Fixed, px, &n.texts[i as usize])).max().unwrap_or(0);
    let text_w = widest.clamp(MIN_W as i32 * cw, MAX_W as i32 * cw);
    let (bw, m) = (border(), cw / 2);
    let w = (2 * bw + 2 * m + text_w).min(body.w);
    let h = 2 * bw + rows as i32 * row_h();
    let x = (at.x - bw - m).clamp(body.x, body.x + body.w - w);
    let below = at.y + at.h;
    let y = if below + h <= body.y + body.h {
        below
    } else if at.y - h >= body.y {
        at.y - h
    } else {
        (body.y + body.h - h).max(body.y)
    };
    Some(Rect::new(x, y, w, h.min(body.h)))
}

/// The popup drawn in `r`: its border, its rows (the selected one inverted, corfu-current), its scroll bar, or the
/// "No match" row. Returns the rows' rects.
fn paint(c: &mut Canvas, r: Rect, n: &Names, p: &Pop) -> Vec<(Rect, i32)> {
    canvas_fill(c, r, 255);
    let bw = border();
    canvas_rect_outline(c, r, bw, 0);
    let px = ui_text_size();
    let cw = font_measure(FontFace::Fixed, px, "M").max(1);
    let m = cw / 2;
    let rh = row_h();
    let inner = Rect::new(r.x + bw, r.y + bw, r.w - 2 * bw, r.h - 2 * bw);
    canvas_set_clip(c, inner);
    let mut rows = Vec::new();
    let total = p.found.shown.len();
    if total == 0 {
        let row = Rect::new(inner.x, inner.y, inner.w, rh);
        font_draw_left_name(c, FontFace::Fixed, px, Rect::new(row.x + m, row.y, row.w - 2 * m, rh), tr("No match"), 0x70);
    }
    for (k, &i) in p.found.shown.iter().skip(p.scroll).take(COUNT).enumerate() {
        let row = Rect::new(inner.x, inner.y + k as i32 * rh, inner.w, rh);
        font_draw_left_name(c, FontFace::Fixed, px, Rect::new(row.x + m, row.y, row.w - 2 * m, rh), &n.texts[i as usize], 0);
        if p.scroll + k == p.sel {
            canvas_invert(c, row);
        }
        rows.push((row, k as i32));
    }
    if let Some((lo, bar)) = bar_of(p.scroll, total) {
        let bwid = (cw / 4).max(2);
        let br = Rect::new(inner.x + inner.w - bwid - ui_px(2.0), inner.y + lo as i32 * rh, bwid, bar as i32 * rh);
        canvas_fill(c, br, 0x50);
    }
    canvas_reset_clip(c);
    rows
}

/// The popup drawn where it goes (draw_all's overlays), its rows' hits made; dropped when it is not of the buffer in
/// front any more.
pub(crate) fn pop_draw(a: &mut App) -> Rect {
    let Some(p) = st(a).capf.pop.as_ref() else {
        g::hits_set(a, H_CORFU, &[]);
        return RECT_EMPTY;
    };
    if p.buf != st(a).cur || a.scr != ScreenId::Grimacs {
        st(a).capf.pop = None;
        g::hits_set(a, H_CORFU, &[]);
        return RECT_EMPTY;
    }
    let mut p = st(a).capf.pop.take().unwrap();
    let n = p.names.clone();
    p.scroll = scroll_of(p.sel, p.scroll, p.found.shown.len());
    let r = pop_rect(a, &n, &p).unwrap_or(RECT_EMPTY);
    let rows = if rect_is_empty(r) { Vec::new() } else { paint(&mut a.screen, r, &n, &p) };
    p.rect = r;
    st(a).capf.pop = Some(p);
    g::hits_set(a, H_CORFU, &rows);
    r
}

/// The popup shown as it is now: opened in one gray refresh of its rect (`changed` false); changed, what it covers
/// and covered refreshed fast and settled (what it no longer covers drawn again first).
fn pop_show(a: &mut App, changed: bool) {
    if a.scr != ScreenId::Grimacs {
        return;
    }
    let old = st(a).capf.pop.as_ref().map_or(RECT_EMPTY, |p| p.rect);
    let r = pop_draw(a);
    if !rect_is_empty(old) && old != r {
        // (what it covered and does not now: the lines there drawn again, then it over them)
        g::body_under(a, old);
        pop_draw(a);
    }
    let u = rect_union(old, r);
    if changed && !rect_is_empty(old) {
        g::refresh_settled(a, u);
    } else if !rect_is_empty(u) {
        app_invalidate(a, u, RefreshMode::Ui);
    }
}

/// Lines drawn again under the popup (paint_body's): it drawn again over them, in their own refresh.
pub(crate) fn pop_over(a: &mut App, rects: &[Rect]) {
    let Some(p) = st(a).capf.pop.as_ref() else { return };
    if rect_is_empty(p.rect) || !rects.iter().any(|&r| !rect_is_empty(rect_intersect(r, p.rect))) {
        return;
    }
    pop_draw(a);
}

/// The popup closed: the lines under it drawn again and only its rect refreshed, in grays.
pub(crate) fn pop_close(a: &mut App) {
    let Some(p) = st(a).capf.pop.take() else { return };
    g::hits_set(a, H_CORFU, &[]);
    if a.scr != ScreenId::Grimacs || rect_is_empty(p.rect) {
        return;
    }
    g::body_under(a, p.rect);
    app_invalidate(a, p.rect, RefreshMode::Ui);
}

/// The runner's probes: `corfu` (how many candidates, empty while closed), `corfu.sel` (the selected one's place,
/// from 1), `corfu.row.N` (visible row N's title, from 1), `corfu.rect` (x y w h as drawn).
pub(crate) fn capf_probe(c: &Capf, key: &str) -> Option<String> {
    let p = c.pop.as_ref();
    let n = p.map(|p| &*p.names);
    Some(match key {
        "corfu" => p.map_or(String::new(), |p| p.found.shown.len().to_string()),
        "corfu.sel" => p.map_or(0, |p| p.sel + 1).to_string(),
        "corfu.rect" => p.map_or(String::new(), |p| format!("{} {} {} {}", p.rect.x, p.rect.y, p.rect.w, p.rect.h)),
        _ => {
            let k: usize = key.strip_prefix("corfu.row.")?.parse().ok()?;
            match (p, n) {
                (Some(p), Some(n)) => k.checked_sub(1).and_then(|k| p.found.shown.get(p.scroll + k)).map_or(String::new(), |&i| n.texts[i as usize].clone()),
                _ => String::new(),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text with `|` where the caret is, and the field found there (`everywhere` as given).
    fn at(s: &str, md: bool, everywhere: bool) -> Option<(String, FieldKind, String)> {
        let c = s.find('|').unwrap();
        let t = s.replacen('|', "", 1);
        field_at(&t, c, md, everywhere).map(|f| (t[f.beg..f.end].to_string(), f.kind, t[f.link.0..f.link.1].to_string()))
    }

    /// org-roam-bracket-completion-re's fields: `[[...]]` and `[[roam:...]]` with the caret from the title's start to
    /// its end (none in the brackets), empty ones, escapes, the second of two links, not without `]]`, not in a src
    /// block; the word everywhere, but not in a link.
    #[test]
    fn fields_are_org_roam_s() {
        use FieldKind::*;
        let link = |t: &str, l: &str| Some((t.to_string(), Link, l.to_string()));
        assert_eq!(at("See [[Gar|]] here", false, false), link("Gar", "[[Gar]]"));
        assert_eq!(at("See [[|Gar]]", false, false), link("Gar", "[[Gar]]"));
        assert_eq!(at("[[roam:Ga|rden]]", false, false), link("Garden", "[[roam:Garden]]"));
        assert_eq!(at("[[|]]", false, false), link("", "[[]]"));
        assert_eq!(at("[[a\\]b|]]", false, false), link("a\\]b", "[[a\\]b]]"));
        assert_eq!(at("[[one]] and [[tw|o]]", false, false), link("two", "[[two]]"));
        for s in ["[|[Gar]]", "[[Gar]|]", "[[Gar]]|", "[[Gar|", "[[a]b|]]", "[[id:X][Gar|]]"] {
            assert_eq!(at(s, false, false), None, "{s}");
        }
        assert_eq!(at("#+begin_src elisp\n[[Gar|]]\n#+end_src\n", false, false), None);
        assert_eq!(at("#+begin_src elisp\n#+end_src\n[[Gar|]]\n", false, false), link("Gar", "[[Gar]]"));
        assert_eq!(at("#+begin_src elisp\n* H\n[[Gar|]]\n", false, false), link("Gar", "[[Gar]]"), "no end before the heading: no block");
        assert_eq!(at("```\n[[Gar|]]\n```\n", true, false), link("Gar", "[[Gar]]"));
        // everywhere: the word at the caret (Org's word: letters, digits, '), not in a link
        assert_eq!(at("a gar|den b", false, false), None);
        assert_eq!(at("a gar|den b", false, true), Some(("garden".into(), Word, "garden".into())));
        assert_eq!(at("a don|'t b", false, true).map(|f| f.0), Some("don't".into()));
        assert_eq!(at("a |b", false, true).map(|f| f.0), Some("b".into()));
        assert_eq!(at("a | b", false, true), None);
        assert_eq!(at("[[id:X][gar|den]]", false, true), None);
        assert_eq!(at("[[id:X][garden]]|", false, true), None);
    }

    fn names(list: &[&str]) -> Names {
        Names::of(list.iter().map(|s| s.to_string()), 1)
    }

    fn shown(n: &Names, f: &Found) -> Vec<String> {
        f.shown.iter().map(|&i| n.texts[i as usize].clone()).collect()
    }

    /// corfu's order: by length then alphabetically, the first word's prefix matches first, the input itself first
    /// of all; the first style that finds any (basic, then partial-completion); a grown input searches what the one
    /// before it found; the common part.
    #[test]
    fn candidates_in_corfu_s_order() {
        let n = names(&["Garden plan", "Plot", "Vegetable garden", "Gar", "garage", "Plot", "Café", "Gardening"]);
        assert_eq!(n.texts, ["Gar", "Café", "Plot", "garage", "Gardening", "Garden plan", "Vegetable garden"]);
        let f = find(&n, "gar", "", None);
        assert_eq!(shown(&n, &f), ["Gar", "garage", "Gardening", "Garden plan", "Vegetable garden"]);
        let f = find(&n, "Garden plan", "", None);
        assert_eq!(shown(&n, &f), ["Garden plan"]);
        let f = find(&n, "Gar", "", None);
        assert_eq!(shown(&n, &f)[0], "Gar", "the input itself first");
        // (no basic match: partial-completion's)
        let f = find(&n, "gar pl", "", None);
        assert_eq!(shown(&n, &f), ["Garden plan"]);
        let f = find(&n, "cafe", "", None);
        assert_eq!(shown(&n, &f), ["Café"]);
        assert!(find(&n, "zz", "", None).shown.is_empty());
        assert_eq!(find(&n, "", "", None).shown.len(), 7);
        // a grown input: the same as found afresh
        let mut prev = find(&n, "g", "", None);
        for q in ["ga", "gar", "gard", "garden", "garden ", "garden p"] {
            let grown = find(&n, q, "", Some(&prev));
            assert_eq!(shown(&n, &grown), shown(&n, &find(&n, q, "", None)), "{q}");
            prev = grown;
        }
        let f = find(&n, "gard", "", None);
        assert_eq!(common_part(&n, &f.shown, "gard"), Some("Garden".into()));
        let f = find(&n, "gar", "", None);
        assert_eq!(common_part(&n, &f.shown, "gar"), None, "Gar is all they share");
        let f = find(&n, "gardening", "", None);
        assert_eq!(common_part(&n, &f.shown, "gardening"), None);
    }

    /// corfu--compute-scroll and the bar: the selection kept two rows from the edges, the bar's rows.
    #[test]
    fn the_scroll_and_its_bar() {
        assert_eq!(scroll_of(0, 0, 50), 0);
        assert_eq!(scroll_of(7, 0, 50), 0);
        assert_eq!(scroll_of(8, 0, 50), 1);
        assert_eq!(scroll_of(49, 0, 50), 40);
        assert_eq!(scroll_of(41, 40, 50), 39);
        assert_eq!(scroll_of(3, 5, 8), 0);
        assert_eq!(bar_of(0, 8), None);
        assert_eq!(bar_of(0, 50), Some((0, 2)));
        assert_eq!(bar_of(40, 50), Some((7, 2)));
        assert_eq!(bar_of(10, 50), Some((2, 2)));
    }
}
