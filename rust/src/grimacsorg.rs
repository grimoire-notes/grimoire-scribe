//! Grimacs's Org structure (Rust only, Grimacs, issue #552; docs/GRIMACS.md, section 2): folding (TAB on a heading,
//! S-TAB), a subtree moved or its level changed (M-Up, M-Down, M-S-Left, M-S-Right), priorities and TODO keywords by
//! the shifted arrows on a heading, statistics cookies (`[2/5]`, `[40%]`) and narrowing (C-x n s, C-x n n, C-x n w).
//! Markdown's `#` headings fold, move and narrow as Org's do (markdown-mode's own keys).
//!
//! - The view leaves out whole lines (TextBuf::set_hidden, TextBuf::set_narrow; textview.rs): a fold hides the lines
//!   of a subtree after its heading, which then ends in `...`; the narrowing hides the lines outside it. The file is
//!   written whole either way.
//! - The caret never rests in a hidden line (caret_shown, before each paint): a move into a fold from the line beside
//!   it goes on past it, as Emacs moves point out of invisible text; a search or a jump that lands in one opens it
//!   (org-reveal). Narrowed, the caret stays inside the narrowing.

use std::collections::HashMap;

use crate::grimacs::{self as g, cur, echo, st, Ask, Kind};
use crate::grimacskeys::Cmd;
use crate::notelink::{links_in_line, NoteLink};
use crate::prelude::*;
use crate::textedit::ranges_merged;
use crate::textview::*;

/// A line: where it starts and where it ends (its line break, or the text's end). A final line break opens an empty
/// last line, as the view's paragraphs do.
type Line = (usize, usize);

fn lines_of(t: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut s = 0;
    loop {
        let e = t[s..].find('\n').map_or(t.len(), |k| s + k);
        out.push((s, e));
        if e >= t.len() {
            return out;
        }
        s = e + 1;
    }
}

/// Each line's heading level (0: none): Org's stars and a space; Markdown's 1 to 6 `#` and a space, outside its code
/// fences and its front matter.
fn levels(t: &str, ls: &[Line], d: Dialect) -> Vec<usize> {
    let mut fence = false;
    let mut front = d == Dialect::Md && ls.len() > 1 && t[ls[0].0..ls[0].1].trim_end() == "---";
    let mut out = Vec::with_capacity(ls.len());
    for (k, &(a, b)) in ls.iter().enumerate() {
        let l = &t[a..b];
        let lev = match d {
            Dialect::Org => {
                let n = l.bytes().take_while(|&c| c == b'*').count();
                if n > 0 && l.as_bytes().get(n) == Some(&b' ') { n } else { 0 }
            }
            Dialect::Md if front => {
                if k > 0 && l.trim_end() == "---" {
                    front = false;
                }
                0
            }
            Dialect::Md => {
                let tl = l.trim_start();
                if tl.starts_with("```") || tl.starts_with("~~~") {
                    fence = !fence;
                    0
                } else {
                    let n = l.bytes().take_while(|&c| c == b'#').count();
                    if !fence && (1..=6).contains(&n) && l.as_bytes().get(n) == Some(&b' ') { n } else { 0 }
                }
            }
            Dialect::Fixed => 0,
        };
        out.push(lev);
    }
    out
}

/// A text's lines and their heading levels.
struct Outline {
    ls: Vec<Line>,
    lev: Vec<usize>,
    /// the lines a subtree or a moved block may take: all but an empty last line after the final line break
    last: usize,
}

impl Outline {
    fn of(t: &str, d: Dialect) -> Outline {
        let ls = lines_of(t);
        let lev = levels(t, &ls, d);
        let n = ls.len();
        let last = if n > 1 && ls[n - 1].0 == ls[n - 1].1 { n - 1 } else { n };
        Outline { ls, lev, last }
    }

    /// The line holding byte `at` (a line's break is its own).
    fn line_at(&self, at: usize) -> usize {
        self.ls.partition_point(|l| l.1 < at).min(self.ls.len() - 1)
    }

    /// The line after heading `i`'s subtree: the next heading of its level or above, or the end.
    fn end_of(&self, i: usize) -> usize {
        let l = self.lev[i];
        (i + 1..self.last).find(|&k| self.lev[k] > 0 && self.lev[k] <= l).unwrap_or(self.last.max(i + 1))
    }

    /// The heading at or above line `k`.
    fn head_above(&self, k: usize) -> Option<usize> {
        (0..=k).rev().find(|&i| self.lev[i] > 0)
    }

    /// Lines from..to as bytes: from the first's start to the last's end. None for no lines.
    fn span(&self, from: usize, to: usize) -> Option<(usize, usize)> {
        (from < to).then(|| (self.ls[from].0, self.ls[to - 1].1))
    }

    /// What heading `i`'s fold hides: its subtree's lines after it. None when there are none, or only blank ones.
    fn body(&self, t: &str, i: usize) -> Option<(usize, usize)> {
        self.span(i + 1, self.end_of(i)).filter(|r| !t[r.0..r.1].trim().is_empty())
    }

    /// Heading `i`'s own text: its lines up to the next heading of any level (None: none, or only blank ones).
    fn entry(&self, t: &str, i: usize) -> Option<(usize, usize)> {
        let j = (i + 1..self.last).find(|&k| self.lev[k] > 0).unwrap_or(self.last.max(i + 1));
        self.span(i + 1, j).filter(|r| !t[r.0..r.1].trim().is_empty())
    }
}

/// Whether an Org text starts with org-indent on (#560): its `#+STARTUP:` lines' `indent` or `noindent`, the last one
/// saying (case ignored, the line's leading blanks too); else `default` (the init file's org-startup-indented).
pub(crate) fn startup_indented(t: &str, default: bool) -> bool {
    let mut on = default;
    for line in t.lines() {
        let l = line.trim_start();
        if l.len() < 10 || !l.as_bytes()[..10].eq_ignore_ascii_case(b"#+startup:") {
            continue;
        }
        for w in l[10..].split_whitespace() {
            if w.eq_ignore_ascii_case("indent") {
                on = true;
            } else if w.eq_ignore_ascii_case("noindent") {
                on = false;
            }
        }
    }
    on
}

/// The subtree at or above `at` in `t`: its bytes (its heading's line start to its last line's end, with the line
/// break after it when there is one) and its level. None above the first heading.
pub(crate) fn subtree_at(t: &str, d: Dialect, at: usize) -> Option<(usize, usize, usize)> {
    let o = Outline::of(t, d);
    let i = o.head_above(o.line_at(at))?;
    let (s, e) = o.span(i, o.end_of(i))?;
    Some((s, if e < t.len() { e + 1 } else { e }, o.lev[i]))
}

/// A heading as the refile and archive commands see it: where its line starts, its level, its subtree's end (as
/// subtree_at), its title (no stars, TODO keyword, priority or tags) and its outline path (the titles from the top,
/// `/` between).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Head {
    pub at: usize,
    pub level: usize,
    pub end: usize,
    pub title: String,
    pub path: String,
}

/// A heading line's title: the stars, a TODO keyword (`kw`: it has one), a priority cookie and the tags left out.
pub(crate) fn title_of(line: &str, kw: bool) -> String {
    let mut r = line.trim_start_matches(['*', '#']).trim();
    if kw {
        r = r.split_once(' ').map_or("", |x| x.1).trim_start();
    }
    if r.starts_with("[#") && r.as_bytes().get(3) == Some(&b']') {
        r = r[4..].trim_start();
    }
    if let Some((head, last)) = r.rsplit_once([' ', '\t']) {
        if last.len() > 1 && last.starts_with(':') && last.ends_with(':') && !last.contains(' ') {
            r = head.trim_end();
        }
    }
    r.to_string()
}

/// Every heading of `t`, in order.
pub(crate) fn headings(t: &str, d: Dialect) -> Vec<Head> {
    let o = Outline::of(t, d);
    let kw: std::collections::HashMap<usize, Option<bool>> = if d == Dialect::Org { crate::roamfile::heads_todo(t).into_iter().collect() } else { Default::default() };
    let mut out: Vec<Head> = Vec::new();
    let mut stack: Vec<(usize, String)> = Vec::new();
    for i in 0..o.last {
        let l = o.lev[i];
        if l == 0 {
            continue;
        }
        let (s, e) = o.ls[i];
        let title = title_of(&t[s..e], kw.get(&s).is_some_and(|k| k.is_some()));
        while stack.last().is_some_and(|x| x.0 >= l) {
            stack.pop();
        }
        stack.push((l, title.clone()));
        let path = stack.iter().map(|x| x.1.as_str()).collect::<Vec<_>>().join("/");
        let (_, se) = o.span(i, o.end_of(i)).unwrap_or((s, e));
        out.push(Head { at: s, level: l, end: if se < t.len() { se + 1 } else { se }, title, path });
    }
    out
}

/// The buffer in front: its text, dialect and caret.
fn here(a: &mut App) -> (String, Dialect, usize) {
    let d = &cur(a).doc;
    (d.buf.text().to_string(), d.dialect, d.buf.caret())
}

// ---- folding ----

/// Whether the caret is on a heading's line (Org's or Markdown's).
pub(crate) fn heading_here(a: &mut App) -> bool {
    let (t, d, at) = here(a);
    let ls = t[..at].rfind('\n').map_or(0, |k| k + 1);
    let le = t[at..].find('\n').map_or(t.len(), |k| at + k);
    // (the line read alone: a Markdown fence or front matter around it is not looked for)
    levels(&t[ls..le], &[(0, le - ls)], d)[0] > 0
}

/// The links of the entry whose heading's line holds byte `at` (C-c C-o off a link, org-offer-links-in-entry): from
/// the heading's line to the next heading of any level, in order, each link's text once (org-uniquify), none in a
/// code span or a block that is not a comment (a source, an example; a Markdown fence). None when `at` is not on a
/// heading's line. Each with its text as written.
pub(crate) fn entry_links(t: &str, d: Dialect, at: usize) -> Option<Vec<(NoteLink, String)>> {
    let o = Outline::of(t, d);
    let i = o.line_at(at);
    if o.lev[i] == 0 {
        return None;
    }
    let end = (i + 1..o.ls.len()).find(|&k| o.lev[k] > 0).unwrap_or(o.ls.len());
    let mut out: Vec<(NoteLink, String)> = Vec::new();
    let mut block = false;
    for &(s, e) in &o.ls[i..end] {
        let line = &t[s..e];
        let lt = line.trim_start().to_ascii_lowercase();
        if d == Dialect::Org && lt.starts_with("#+begin_") {
            block = !lt.starts_with("#+begin_comment");
            continue;
        }
        if d == Dialect::Org && lt.starts_with("#+end_") {
            block = false;
            continue;
        }
        if d == Dialect::Md && (lt.starts_with("```") || lt.starts_with("~~~")) {
            block = !block;
            continue;
        }
        if block {
            continue;
        }
        for l in links_in_line(line, d) {
            let text = line[l.start..l.end].to_string();
            if !out.iter().any(|(_, x)| *x == text) {
                let to = (s + l.start, s + l.end);
                out.push((NoteLink { start: to.0, end: to.1, target: (l.target.0 + s, l.target.1 + s), desc: l.desc.map(|(a, b)| (a + s, b + s)), to: l.to }, text));
            }
        }
    }
    Some(out)
}

/// Whether a hidden range holds all of r.
fn covered(h: &[(usize, usize)], r: (usize, usize)) -> bool {
    h.iter().any(|&(a, b)| a <= r.0 && r.1 <= b)
}

/// Whether a hidden range holds any of r.
fn touched(h: &[(usize, usize)], r: (usize, usize)) -> bool {
    h.iter().any(|&(a, b)| a <= r.1 && r.0 <= b)
}

/// The hidden ranges with r's lines shown again: what is left before r ends at the line break before it, what is left
/// after it starts on the line after it.
fn without(h: &[(usize, usize)], r: (usize, usize)) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for &(a, b) in h {
        if b < r.0 || a > r.1 {
            out.push((a, b));
            continue;
        }
        if a < r.0 {
            out.push((a, r.0 - 1));
        }
        if b > r.1 {
            out.push((r.1 + 1, b));
        }
    }
    out
}

fn shown_again(a: &mut App, h: Vec<(usize, usize)>, said: &str) {
    let b = &mut cur(a).doc.buf;
    // (a fold closed over the caret, as S-TAB's OVERVIEW from deep in a subtree: the caret goes to the end of the
    // heading line the fold hangs from, where Emacs's point is drawn after org-global-cycle, and the fold stays shut.
    // Left inside, caret_shown would take it for a jump into the fold and open it again)
    let c = b.caret();
    if let Some(&(x, _)) = h.iter().find(|&&(x, y)| x <= c && c <= y) {
        let (s0, s1) = b.selection();
        b.set_caret(x.saturating_sub(1), s0 != s1);
    }
    b.set_hidden(h);
    let c = b.caret();
    cur(a).shown_at = c;
    g::after(a, Did::Moved);
    echo(a, said);
}

/// TAB on a heading (org-cycle, markdown-cycle): its subtree folded, then its own text and its children shown (each
/// folded), then all of it, then folded again. False off a heading.
pub(crate) fn cycle(a: &mut App) -> bool {
    let (t, d, at) = here(a);
    let o = Outline::of(&t, d);
    let i = o.line_at(at);
    if o.lev[i] == 0 {
        return false;
    }
    let Some(body) = o.body(&t, i) else {
        // TRANSLATORS: Grimacs's echo area (Org's own words, in capitals) for TAB on a heading with nothing under it.
        // About 400 px at 44 px.
        echo(a, tr("EMPTY ENTRY"));
        return true;
    };
    let h = cur(a).doc.buf.hidden().to_vec();
    if covered(&h, body) {
        let mut v = without(&h, body);
        let j = o.end_of(i);
        match (i + 1..j).filter(|&k| o.lev[k] > 0).map(|k| o.lev[k]).min() {
            Some(top) => {
                v.extend((i + 1..j).filter(|&k| o.lev[k] == top).filter_map(|k| o.body(&t, k)));
                // TRANSLATORS: Grimacs's echo area (Org's own word, in capitals): a heading's children shown, each
                // folded. About 300 px at 44 px.
                shown_again(a, v, tr("CHILDREN"));
            }
            // TRANSLATORS: Grimacs's echo area (Org's own word, in capitals): a heading's whole subtree shown. About
            // 300 px at 44 px.
            None => shown_again(a, v, tr("SUBTREE")),
        }
    } else if touched(&h, body) {
        shown_again(a, without(&h, body), tr("SUBTREE"));
    } else {
        let mut v = h;
        v.push(body);
        // TRANSLATORS: Grimacs's echo area (Org's own word, in capitals): a heading's subtree folded. About 300 px at
        // 44 px.
        shown_again(a, v, tr("FOLDED"));
    }
    true
}

/// S-TAB (org-global-cycle, markdown-shifttab): the top headings only (OVERVIEW), every heading (CONTENTS), everything
/// (SHOW ALL), then the top headings again. False with no heading.
pub(crate) fn global_cycle(a: &mut App) -> bool {
    let (t, d, _) = here(a);
    let o = Outline::of(&t, d);
    let heads: Vec<usize> = (0..o.ls.len()).filter(|&k| o.lev[k] > 0).collect();
    let Some(top) = heads.iter().map(|&k| o.lev[k]).min() else { return false };
    let n = t.len();
    let overview = ranges_merged(heads.iter().filter(|&&k| o.lev[k] == top).filter_map(|&k| o.body(&t, k)).collect(), n);
    let contents = ranges_merged(heads.iter().filter_map(|&k| o.entry(&t, k)).collect(), n);
    let now = ranges_merged(cur(a).doc.buf.hidden().to_vec(), n);
    if now == overview && overview != contents {
        // TRANSLATORS: Grimacs's echo area (Org's own words, in capitals): every heading shown, their text folded.
        // About 400 px at 44 px.
        shown_again(a, contents, tr("CONTENTS..."));
    } else if now == contents && !now.is_empty() {
        // TRANSLATORS: Grimacs's echo area (Org's own words, in capitals): everything shown. About 300 px at 44 px.
        shown_again(a, Vec::new(), tr("SHOW ALL"));
    } else {
        // TRANSLATORS: Grimacs's echo area (Org's own word, in capitals): only the top headings shown. About 300 px at
        // 44 px.
        shown_again(a, overview, tr("OVERVIEW"));
    }
    true
}

/// M-x outline-show-all: every fold opened.
fn show_all(a: &mut App) {
    shown_again(a, Vec::new(), tr("SHOW ALL"));
}

/// Evil's fold keys on Org and Markdown (evil-fold-list's outline entry), on the heading the caret is under: zo its
/// text and its children's headings shown (show-entry, show-children), zO all of it (show-subtree), zc folded
/// (hide-subtree), za either (outline-toggle-children), zr every fold opened (show-all), zm the top headings only
/// (hide-sublevels). Nothing said, as Evil says nothing. False when there is no heading to act on.
pub(crate) fn evil_fold(a: &mut App, k: u8) -> bool {
    let (t, d, at) = here(a);
    let o = Outline::of(&t, d);
    let h = cur(a).doc.buf.hidden().to_vec();
    if k == b'r' {
        shown_again(a, Vec::new(), "");
        return true;
    }
    if k == b'm' {
        let heads: Vec<usize> = (0..o.ls.len()).filter(|&i| o.lev[i] > 0).collect();
        let Some(top) = heads.iter().map(|&i| o.lev[i]).min() else { return false };
        let v = ranges_merged(heads.iter().filter(|&&i| o.lev[i] == top).filter_map(|&i| o.body(&t, i)).collect(), t.len());
        shown_again(a, v, "");
        return true;
    }
    let Some(i) = o.head_above(o.line_at(at)) else { return false };
    let Some(body) = o.body(&t, i) else { return true };
    let open = touched(&h, body);
    let v = match k {
        b'c' => {
            let mut v = h;
            v.push(body);
            v
        }
        b'O' => without(&h, body),
        b'a' if !open => {
            let mut v = h;
            v.push(body);
            v
        }
        _ => {
            let mut v = without(&h, body);
            let j = o.end_of(i);
            if let Some(top) = (i + 1..j).filter(|&x| o.lev[x] > 0).map(|x| o.lev[x]).min() {
                v.extend((i + 1..j).filter(|&x| o.lev[x] == top).filter_map(|x| o.body(&t, x)));
            }
            v
        }
    };
    let v = ranges_merged(v, t.len());
    shown_again(a, v, "");
    true
}

/// Before a paint: the caret moved out of a hidden line. Narrowed, it is kept inside the narrowing. In a fold, after a
/// move from the line just before it (or just after it) it goes on past the fold, as Emacs's point does past invisible
/// text; landing there any other way (a search, a jump) opens the fold. Then where the caret is drawn is kept, for
/// the next.
pub(crate) fn caret_shown(a: &mut App) {
    let searching = st(a).mini.open && matches!(st(a).ask, Ask::Isearch(..) | Ask::EvilSearch(..));
    let before = cur(a).shown_at;
    let b = &mut cur(a).doc.buf;
    let c = b.caret();
    if b.hidden().is_empty() && b.narrow().is_none() {
        cur(a).shown_at = c;
        return;
    }
    let n = b.len();
    let inside = |p: usize, nr: Option<(usize, usize)>| nr.is_none_or(|(x, y)| x <= p && p <= y);
    let nr = b.narrow();
    let mut to = nr.map_or(c, |(x, y)| c.clamp(x, y));
    let h = b.hidden().to_vec();
    if let Some(&(x, y)) = h.iter().find(|&&(x, y)| x <= to && to <= y) {
        let text = b.text();
        // (the line just before the fold, and the line just after it)
        let near_before = x > 0 && text[..x - 1].rfind('\n').map_or(0, |k| k + 1) <= before && before < x;
        let near_after = y < n && y < before && before <= text[y + 1..].find('\n').map_or(n, |k| y + 1 + k);
        let past = (y < n && inside(y + 1, nr)).then_some(y + 1);
        let back = (x > 0 && inside(x - 1, nr)).then(|| x - 1);
        let hop = if searching {
            None
        } else if near_before && to > before {
            past.or(back)
        } else if near_after && to < before {
            back.or(past)
        } else {
            None
        };
        match hop {
            Some(p) => to = p,
            None => b.set_hidden(without(&h, (x, y))),
        }
    }
    if to != c {
        let (s0, s1) = b.selection();
        b.set_caret(to, s0 != s1);
    }
    cur(a).shown_at = to;
}

// ---- moving and levels ----

/// "Cannot move past superior level or buffer limit" (Org's words).
fn cannot(a: &mut App) {
    // TRANSLATORS: Grimacs's echo area (Org's own words) for M-Up or M-Down with nothing to move past. About 1200 px at
    // 44 px.
    echo(a, tr("Cannot move past superior level or buffer limit"));
}

/// M-Up and M-Down (org-metaup, org-metadown; markdown-move-up, markdown-move-down): a heading's subtree moved past
/// the subtree of the same level before or after it; elsewhere the line moved past the line before or after it. The
/// caret and the folds go with their lines; one undo step.
/// With `line_only` (M-S-Up, M-S-Down outside a table: org-drag-line-backward, -forward) the line, on a heading too.
pub(crate) fn move_block(a: &mut App, up: bool, line_only: bool) {
    let (t, d, at) = here(a);
    let o = Outline::of(&t, d);
    let i = o.line_at(at);
    // (two blocks of lines swapped: p..q and q..r)
    let (p, q, r) = if o.lev[i] > 0 && i < o.last && !line_only {
        let l = o.lev[i];
        let j = o.end_of(i);
        if up {
            match (0..i).rev().find(|&k| o.lev[k] > 0 && o.lev[k] <= l) {
                Some(k) if o.lev[k] == l => (k, i, j),
                _ => return cannot(a),
            }
        } else if j < o.last && o.lev[j] == l {
            (i, j, o.end_of(j))
        } else {
            return cannot(a);
        }
    } else if up {
        if i == 0 || i >= o.last {
            return cannot(a);
        }
        (i - 1, i, i + 1)
    } else {
        if i + 1 >= o.last {
            return cannot(a);
        }
        (i, i + 1, i + 2)
    };
    let (b0, mid, e) = (o.ls[p].0, o.ls[q].0, o.ls[r - 1].1);
    let (first, second) = (&t[b0..mid], &t[mid..e]);
    let new = format!("{second}\n{}", &first[..first.len() - 1]);
    // (where each block's bytes go: the second to b0, the first after it and a line break)
    let to = |x: usize| if x >= mid { x - (mid - b0) } else { x + (e - mid) + 1 };
    let h = cur(a).doc.buf.hidden().to_vec();
    let mut kept: Vec<(usize, usize)> = h.iter().filter(|r| r.1 < b0 || r.0 > e).copied().collect();
    kept.extend(h.iter().filter(|r| r.0 >= b0 && r.1 <= e).map(|&(x, y)| (to(x), to(y))));
    if crate::grimacsedit::replace(a, b0, e, &new, to(at)) {
        cur(a).doc.buf.set_hidden(kept);
    }
}

/// M-S-Left and M-S-Right (org-promote-subtree, org-demote-subtree; markdown-mode's too): every heading of the subtree
/// at the caret a level up or down.
pub(crate) fn subtree_level(a: &mut App, out: bool) {
    let (t, d, at) = here(a);
    let o = Outline::of(&t, d);
    let Some(i) = o.head_above(o.line_at(at)) else {
        // TRANSLATORS: Grimacs's echo area (Org's own words) for a subtree command above the first heading. About
        // 700 px at 44 px.
        echo(a, tr("Before first headline"));
        return;
    };
    let j = o.end_of(i);
    if out && o.lev[i] == 1 {
        // TRANSLATORS: Grimacs's echo area (Org's own words) for M-S-Left on a top heading. About 700 px at 44 px.
        echo(a, tr("Cannot promote to level 0"));
        return;
    }
    if !out && d == Dialect::Md && (i..j).any(|k| o.lev[k] >= 6) {
        // TRANSLATORS: Grimacs's echo area for M-S-Right on Markdown headings already at its deepest level (######).
        // About 700 px at 44 px.
        echo(a, tr("Cannot demote past level 6"));
        return;
    }
    let mark = if d == Dialect::Org { "*" } else { "#" };
    let mut e: Vec<TextEdit> = (i..j).filter(|&k| o.lev[k] > 0).map(|k| TextEdit { at: o.ls[k].0, del: usize::from(out), ins: if out { String::new() } else { mark.into() } }).collect();
    e.reverse();
    crate::grimacscmd::apply_edits(a, &e, None);
}

// ---- priorities, TODO keywords, cookies ----

/// Whether the caret is on an Org heading's line.
fn on_org_heading(t: &str, d: Dialect, at: usize) -> bool {
    let ls = t[..at].rfind('\n').map_or(0, |k| k + 1);
    let l = &t[ls..];
    d == Dialect::Org && l.starts_with('*') && l.trim_start_matches('*').starts_with(' ')
}

/// The priority after `cur` one step up or down (org-priority-up, org-priority-down, from A to C): none goes to B, and
/// past A or C to none.
pub(crate) fn priority_step(cur: Option<char>, up: bool) -> Option<char> {
    match cur {
        None => Some('B'),
        Some(c) => {
            let n = if up { (c as u8).wrapping_sub(1) } else { c as u8 + 1 };
            (b'A'..=b'C').contains(&n).then_some(n as char)
        }
    }
}

/// S-Up and S-Down on an Org heading: its priority cookie stepped. False off one.
pub(crate) fn priority(a: &mut App, up: bool) -> bool {
    let (t, d, at) = here(a);
    if !on_org_heading(&t, d, at) {
        return false;
    }
    let Some(p) = crate::roamfile::priority_at(&t, at) else { return false };
    let cookie = t[p..].strip_prefix("[#").and_then(|r| r.chars().next().filter(|c| c.is_ascii_uppercase() && r[1..].starts_with(']')));
    let e = match (cookie, priority_step(cookie, up)) {
        (None, Some(c)) => {
            let space = if t[p..].starts_with('\n') || p == t.len() { "" } else { " " };
            TextEdit { at: p, del: 0, ins: format!("[#{c}]{space}") }
        }
        (Some(_), Some(c)) => TextEdit { at: p + 2, del: 1, ins: c.to_string() },
        (Some(_), None) => TextEdit { at: p, del: 4 + usize::from(t[p + 4..].starts_with(' ')), ins: String::new() },
        (None, None) => return true,
    };
    crate::grimacscmd::apply_edits(a, &[e], None);
    true
}

/// S-Right and S-Left on an Org heading (org-shiftright, org-shiftleft): its TODO keyword a step on or back, the
/// cookies counted again. False off one.
pub(crate) fn todo_shift(a: &mut App, back: bool) -> bool {
    let (t, d, at) = here(a);
    if !on_org_heading(&t, d, at) {
        return false;
    }
    let e = crate::roamfile::todo_step(&t, d, at, back);
    crate::grimacscmd::apply_edits(a, &e, None);
    cookies(a);
    true
}

/// A list item's indent, its checkbox's state (None: no checkbox; Some(true): checked), and where its text starts:
/// `- `, `+ `, `* ` (indented), `1. ` or `1) `.
fn item_of(line: &str) -> Option<(usize, Option<bool>)> {
    let ind = line.len() - line.trim_start_matches(' ').len();
    let t = &line[ind..];
    let m = if t.starts_with("- ") || t.starts_with("+ ") || (ind > 0 && t.starts_with("* ")) {
        2
    } else {
        let n = t.bytes().take_while(u8::is_ascii_digit).count();
        if n > 0 && (t[n..].starts_with(". ") || t[n..].starts_with(") ")) { n + 2 } else { return None }
    };
    let rest = &t[m..];
    let boxed = match rest.get(..3) {
        Some("[X]") | Some("[x]") => Some(true),
        Some("[ ]") | Some("[-]") => Some(false),
        _ => None,
    };
    Some((ind, boxed))
}

/// The statistics cookies in a line: `[d/n]`, `[d%]`, `[/]`, `[%]`, as byte ranges in it.
fn cookie_spans(line: &str) -> Vec<(usize, usize)> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    for (s, _) in line.match_indices('[') {
        let Some(len) = line[s + 1..].find(']') else { continue };
        let inner = &line[s + 1..s + 1 + len];
        let digits = |x: &str| x.bytes().all(|c| c.is_ascii_digit());
        let ok = match inner.split_once('/') {
            Some((x, y)) => digits(x) && digits(y),
            None => inner.strip_suffix('%').is_some_and(digits),
        };
        if ok && b.get(s + 1) != Some(&b'#') {
            out.push((s, s + len + 2));
        }
    }
    out
}

/// The checkboxes of the top items among lines `from..to` (those with the least indent): how many are checked, and
/// how many there are.
fn box_counts(t: &str, o: &Outline, from: usize, to: usize) -> (usize, usize) {
    let items: Vec<(usize, Option<bool>)> = (from..to).filter_map(|k| item_of(&t[o.ls[k].0..o.ls[k].1])).collect();
    let Some(top) = items.iter().map(|i| i.0).min() else { return (0, 0) };
    let boxes: Vec<bool> = items.iter().filter(|i| i.0 == top).filter_map(|i| i.1).collect();
    (boxes.iter().filter(|&&x| x).count(), boxes.len())
}

/// The cookies of an Org text counted again (org-update-statistics-cookies with Org's defaults): a heading's counts
/// the checkboxes of its own text's top items, or, with none, its child headings' TODO keywords (those with one, and
/// how many are done); an item's counts its child items' checkboxes. The edits, end to start.
pub(crate) fn cookie_edits(t: &str) -> Vec<TextEdit> {
    if !t.contains('[') {
        return Vec::new();
    }
    let o = Outline::of(t, Dialect::Org);
    let todo: HashMap<usize, Option<bool>> = crate::roamfile::heads_todo(t).into_iter().collect();
    let mut out = Vec::new();
    for (k, &(s, e)) in o.ls.iter().enumerate() {
        let line = &t[s..e];
        let spans = cookie_spans(line);
        if spans.is_empty() {
            continue;
        }
        let (done, all) = if o.lev[k] > 0 {
            let j = (k + 1..o.ls.len()).find(|&x| o.lev[x] > 0).unwrap_or(o.ls.len());
            let (d, n) = box_counts(t, &o, k + 1, j);
            if n > 0 {
                (d, n)
            } else {
                let end = o.end_of(k);
                let kids: Vec<usize> = (k + 1..end).filter(|&x| o.lev[x] > 0).collect();
                let top = kids.iter().map(|&x| o.lev[x]).min().unwrap_or(0);
                let kw: Vec<bool> = kids.iter().filter(|&&x| o.lev[x] == top).filter_map(|&x| todo.get(&o.ls[x].0).copied().flatten()).collect();
                (kw.iter().filter(|&&x| x).count(), kw.len())
            }
        } else if let Some((ind, _)) = item_of(line) {
            // (the item's own lines: those after it more indented, or blank, up to a heading)
            let j = (k + 1..o.ls.len())
                .find(|&x| {
                    let l = &t[o.ls[x].0..o.ls[x].1];
                    o.lev[x] > 0 || (!l.trim().is_empty() && l.len() - l.trim_start_matches(' ').len() <= ind)
                })
                .unwrap_or(o.ls.len());
            box_counts(t, &o, k + 1, j)
        } else {
            continue;
        };
        for (cs, ce) in spans {
            let new = if line[cs..ce].contains('%') { format!("[{}%]", if all == 0 { 0 } else { done * 100 / all }) } else { format!("[{done}/{all}]") };
            if line[cs..ce] != new {
                out.push(TextEdit { at: s + cs, del: ce - cs, ins: new });
            }
        }
    }
    out.reverse();
    out
}

/// The buffer's cookies counted again (after C-c C-c, C-c C-t, S-Left, S-Right; C-c #).
pub(crate) fn cookies(a: &mut App) {
    let (t, d, _) = here(a);
    if d != Dialect::Org || cur(a).doc.readonly {
        return;
    }
    let e = cookie_edits(&t);
    crate::grimacscmd::apply_edits(a, &e, None);
}

// ---- narrowing ----

/// C-x n s (org-narrow-to-subtree): the subtree at the caret all that is shown.
fn narrow_subtree(a: &mut App) {
    let (t, d, at) = here(a);
    let o = Outline::of(&t, d);
    let Some(i) = o.head_above(o.line_at(at)) else {
        echo(a, tr("Before first headline"));
        return;
    };
    let r = o.span(i, o.end_of(i));
    cur(a).doc.buf.set_narrow(r);
    g::after(a, Did::Moved);
}

/// C-x n n (narrow-to-region): the lines of the region all that is shown.
fn narrow_region(a: &mut App) {
    let (s0, s1) = cur(a).doc.buf.selection();
    if s0 == s1 {
        echo(a, tr("The mark is not set now, so there is no region"));
        return;
    }
    let (t, d, _) = here(a);
    let o = Outline::of(&t, d);
    let (i, k) = (o.line_at(s0), o.line_at(s1));
    let b = &mut cur(a).doc.buf;
    b.set_narrow(Some((o.ls[i].0, o.ls[k].1)));
    let c = b.caret();
    b.set_caret(c, false);
    st(a).mark = false;
    g::after(a, Did::Moved);
}

/// C-x n w (widen): all shown again.
fn widen(a: &mut App) {
    cur(a).doc.buf.set_narrow(None);
    g::after(a, Did::Moved);
}

// ---- keys ----

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::OrgCycle => {
            cycle(a);
        }
        Cmd::GlobalCycle => {
            global_cycle(a);
        }
        Cmd::ShowAll => show_all(a),
        Cmd::MetaUp => move_block(a, true, false),
        Cmd::MetaDown => move_block(a, false, false),
        Cmd::PromoteSubtree => subtree_level(a, true),
        Cmd::DemoteSubtree => subtree_level(a, false),
        Cmd::PriorityUp => {
            priority(a, true);
        }
        Cmd::PriorityDown => {
            priority(a, false);
        }
        Cmd::TodoPrev => {
            todo_shift(a, true);
        }
        Cmd::TodoNext => {
            todo_shift(a, false);
        }
        Cmd::UpdateCookies => cookies(a),
        Cmd::NarrowSubtree => narrow_subtree(a),
        Cmd::NarrowRegion => narrow_region(a),
        Cmd::Widen => widen(a),
        _ => return false,
    }
    true
}

/// A plain key on an Org or Markdown buffer: TAB on a heading folds, S-TAB folds them all, the shifted arrows on an
/// Org heading step its priority and TODO keyword. False for any other (the key does what it does).
pub(crate) fn org_key(a: &mut App, ch: &str) -> bool {
    if cur(a).doc.dialect == Dialect::Fixed || cur(a).kind == Kind::Dashboard {
        return false;
    }
    // (on a table's line TAB, S-TAB and RET go between its cells: grimacstable.rs)
    if crate::grimacstable::table_key(a, ch) {
        return true;
    }
    match ch {
        "TAB" => cycle(a),
        "<backtab>" => global_cycle(a),
        // (on a timestamp the shifted arrows change it, before a heading's priority or keyword: grimacsagenda.rs)
        "S-<up>" | "S-<down>" | "S-<left>" | "S-<right>" if crate::grimacsagenda::stamp_shift(a, ch) => true,
        "S-<up>" => priority(a, true),
        "S-<down>" => priority(a, false),
        "S-<left>" => todo_shift(a, true),
        "S-<right>" => todo_shift(a, false),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_reads_org_and_markdown_headings() {
        let t = "#+title: T\n* A\ntext\n** A1\n*** deep\n** A2\n* B\n";
        let o = Outline::of(t, Dialect::Org);
        assert_eq!(o.lev, [0, 1, 0, 2, 3, 2, 1, 0]);
        assert_eq!((o.end_of(1), o.end_of(3), o.end_of(5), o.end_of(6)), (6, 5, 6, 7));
        assert_eq!(o.body(t, 1), Some((15, 40)));
        assert_eq!(&t[15..40], "text\n** A1\n*** deep\n** A2");
        assert_eq!(o.entry(t, 1), Some((15, 19)));
        assert_eq!(o.body(t, 6), None, "the empty last line is no body");
        let m = "---\ntitle: x\n# not a heading\n---\n# One\n```\n# code\n```\n## Two\n####### seven\n";
        assert_eq!(Outline::of(m, Dialect::Md).lev, [0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0]);
    }

    #[test]
    fn without_shows_lines_again_from_a_hidden_range() {
        assert_eq!(without(&[(4, 20)], (8, 12)), [(4, 7), (13, 20)]);
        assert_eq!(without(&[(4, 20), (30, 40)], (4, 20)), [(30, 40)]);
        assert!(covered(&[(4, 20)], (8, 12)) && !covered(&[(4, 20)], (8, 22)));
        assert!(touched(&[(4, 20)], (18, 22)) && !touched(&[(4, 20)], (21, 22)));
    }

    #[test]
    fn priorities_step_from_b_and_wrap_to_none() {
        assert_eq!(priority_step(None, true), Some('B'));
        assert_eq!(priority_step(Some('B'), true), Some('A'));
        assert_eq!(priority_step(Some('A'), true), None);
        assert_eq!(priority_step(None, false), Some('B'));
        assert_eq!(priority_step(Some('C'), false), None);
    }

    #[test]
    fn cookies_count_checkboxes_and_child_todos() {
        let t = "* Shop [/]\n- [X] milk\n- [ ] eggs\n  - [X] not counted\n- no box\n* Work [%]\n** TODO one\n** DONE two\n** three\n*** DONE deeper\n- [ ] Parent [0/0]\n  - [X] a\n  - [X] b\n";
        let mut s = t.to_string();
        for e in cookie_edits(t) {
            s.replace_range(e.at..e.at + e.del, &e.ins);
        }
        assert!(s.starts_with("* Shop [1/2]\n"), "{s}");
        assert!(s.contains("* Work [50%]\n"), "{s}");
        assert!(s.contains("- [ ] Parent [2/2]\n"), "{s}");
        assert_eq!(cookie_spans("* x [#A] [1/2] [33%] [[link]] [ ]"), [(9, 14), (15, 20)]);
    }
}
