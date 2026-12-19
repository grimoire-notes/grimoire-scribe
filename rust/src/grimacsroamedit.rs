//! Grimacs's org-roam node commands (Rust only, Grimacs, issue #612; docs/GRIMACS.md, section 2.3): M-x
//! org-roam-extract-subtree, org-roam-refile, org-roam-ref-find, org-roam-promote-entire-buffer and
//! org-roam-demote-entire-buffer, as org-roam does them (its maps bind none of them to a key).
//!
//! - extract-subtree: the heading at point becomes a note of its own. Its path is asked ("Extract node to: ", in
//!   Notes, org-roam-extract-new-file-path filled in: `%<%Y%m%d%H%M%S>-${slug}.org`); the subtree, given an id when
//!   it has none, is cut, made a top heading and then the file's node as promote-entire-buffer makes it, written
//!   (never over a file) and indexed at once. The source is saved; one undo there takes the cut back.
//! - refile: the subtree at point (before the first heading the whole note, demoted first) or the region (a tree)
//!   goes last under the node picked (node-find's rows, the nodes alone), a level below it, in that node's buffer
//!   (made, not shown, when none visits it): undo works in both. A note left empty is deleted and its buffer
//!   killed, without a question, as org-roam does: after the target is written, and not when it cannot be.
//! - ref-find: "Ref: " over every node's refs as org-roam's refs table keeps them, each node's title beside its ref;
//!   the node picked is visited.
//! - promote-entire-buffer and demote-entire-buffer: one undo step each; the headings' tags aligned again as Org's
//!   promote and demote align them (column 77).

use std::rc::Rc;

use crate::grimacs::{self as g, cur, echo, st, Ask, Kind};
use crate::grimacscmd as cmd;
use crate::grimacskeys::Cmd;
use crate::grimacsmini::{mini_set_cands, Cand, MiniEnd};
use crate::grimacsorg::{headings, subtree_at};
use crate::notelink::LinkTo;
use crate::prelude::*;
use crate::roam::CandidateKind;
use crate::textview::*;

/// Org's org-tags-column (-77): a heading's tags end at column 77, a space before them at least.
const TAGS_COLUMN: usize = 77;

/// What a command asked in the minibuffer, and what it carries on with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RoamAsk {
    /// extract-subtree's path: the buffer, its text when asked, the subtree and its level, and the edits that give
    /// it its id
    Extract { buf: String, text: String, s: usize, e: usize, level: usize, ids: Vec<TextEdit> },
    /// refile's node: the buffer, its text when asked, and the region (None: the node at point)
    Refile { buf: String, text: String, region: Option<(usize, usize)> },
    /// ref-find's ref: each row's ref and node
    RefFind(Vec<(String, String)>),
}

// ---- Org's outline, as text ----

/// A line's heading level (its stars, a space after them), 0 for a line that is no heading.
fn level_of(line: &str) -> usize {
    let n = line.bytes().take_while(|&c| c == b'*').count();
    if n > 0 && line.as_bytes().get(n) == Some(&b' ') {
        n
    } else {
        0
    }
}

/// A heading line's tags (`:a:b:` last on it) and the line before them; no tags: the line as it is.
fn split_tags(line: &str) -> (&str, Vec<String>) {
    let t = line.trim_end();
    match t.rsplit_once([' ', '\t']) {
        Some((h, last)) if last.len() > 1 && last.starts_with(':') && last.ends_with(':') => {
            (h.trim_end(), last[1..last.len() - 1].split(':').filter(|x| !x.is_empty()).map(String::from).collect())
        }
        _ => (line, Vec::new()),
    }
}

/// Org's tags string: `:a:b:` ("" for none).
fn tag_string(tags: &[String]) -> String {
    if tags.is_empty() {
        String::new()
    } else {
        format!(":{}:", tags.join(":"))
    }
}

/// A heading's text with its tags after it, ending at column 77 (org-align-tags).
fn with_tags(head: &str, tags: &[String]) -> String {
    if tags.is_empty() {
        return head.to_string();
    }
    let tg = tag_string(tags);
    let pad = TAGS_COLUMN.saturating_sub(head.chars().count() + tg.chars().count()).max(1);
    format!("{head}{}{tg}", " ".repeat(pad))
}

/// A heading line with its tags aligned again (no tags: as it is).
fn aligned(line: &str) -> String {
    let (h, tags) = split_tags(line);
    with_tags(h, &tags)
}

/// Each line of `t` with its start: (start, the line without its line break, the next line's start).
fn lines(t: &str) -> impl Iterator<Item = (usize, &str, usize)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= t.len() {
            return None;
        }
        let end = t[at..].find('\n').map_or(t.len(), |k| at + k);
        let next = (end + 1).min(t.len());
        let r = (at, &t[at..end], if end < t.len() { next } else { t.len() });
        at = if end < t.len() { end + 1 } else { t.len() };
        Some(r)
    })
}

/// The edits that move every heading of `t` from `from` on `by` levels (Org's promote or demote of each: level 1 at
/// least), its tags aligned again.
fn shift_edits(t: &str, from: usize, by: isize) -> Vec<TextEdit> {
    let mut out = Vec::new();
    if by == 0 {
        return out;
    }
    for (ls, line, _) in lines(t) {
        let n = level_of(line);
        if ls < from || n == 0 {
            continue;
        }
        let l = (n as isize + by).max(1) as usize;
        if l != n {
            out.push(TextEdit { at: ls, del: line.len(), ins: aligned(&format!("{}{}", "*".repeat(l), &line[n..])) });
        }
    }
    out
}

/// Edits sorted from the text's end to its start, a replacement before an insertion at the same place (the
/// insertion then goes before what replaced).
fn sorted(mut e: Vec<TextEdit>) -> Vec<TextEdit> {
    e.retain(|x| x.del > 0 || !x.ins.is_empty());
    e.sort_by(|x, y| y.at.cmp(&x.at).then(y.del.cmp(&x.del)));
    e
}

/// A text with its edits made (end to start, as sorted gives them).
fn apply_str(t: &str, e: &[TextEdit]) -> String {
    let mut s = t.to_string();
    for x in e {
        s.replace_range(x.at..x.at + x.del, &x.ins);
    }
    s
}

/// Whether a line is Org's planning line (SCHEDULED, DEADLINE, CLOSED).
fn planning(line: &str) -> bool {
    let l = line.trim_start();
    l.starts_with("SCHEDULED:") || l.starts_with("DEADLINE:") || l.starts_with("CLOSED:")
}

/// A drawer's first line's name (`:NAME:`), word characters, `-` and `_`.
fn drawer_name(line: &str) -> Option<&str> {
    let l = line.trim();
    let n = l.strip_prefix(':')?.strip_suffix(':')?;
    (!n.is_empty() && n.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')).then_some(n)
}

/// Whether a line is a keyword (`#+NAME: value`).
fn keyword(line: &str) -> bool {
    line.strip_prefix("#+").and_then(|r| r.find(':').map(|k| k > 0 && !r[..k].contains([' ', '\t']))).unwrap_or(false)
}

/// Where org-roam-end-of-meta-data leaves point from the start of `t` (the text after a heading, or a file's):
/// past a planning line, the property drawer, then (FULL) blank and clock lines and drawers, and keywords too when
/// `keywords`.
fn meta_end(t: &str, keywords: bool) -> usize {
    let mut ls: Vec<(usize, &str, usize)> = lines(t).collect();
    ls.push((t.len(), "", t.len()));
    let mut i = 0;
    if i + 1 < ls.len() && planning(ls[i].1) {
        i += 1;
    }
    if i + 1 < ls.len() && ls[i].1.trim() == ":PROPERTIES:" {
        let mut j = i + 1;
        while j + 1 < ls.len() && ls[j].1.trim() != ":END:" && ls[j].1.trim_start().starts_with(':') {
            j += 1;
        }
        if j + 1 < ls.len() && ls[j].1.trim() == ":END:" {
            i = j + 1;
        }
    }
    if level_of(ls[i].1) > 0 {
        return ls[i].0;
    }
    while i + 1 < ls.len() {
        let l = ls[i].1;
        if l.trim().is_empty() || l.trim_start().starts_with("CLOCK:") {
            i += 1;
        } else if drawer_name(l).is_some() {
            // (to its :END: before the next heading; none: here)
            let mut j = i + 1;
            while j + 1 < ls.len() && level_of(ls[j].1) == 0 && ls[j].1.trim() != ":END:" {
                j += 1;
            }
            if j + 1 < ls.len() && ls[j].1.trim() == ":END:" {
                i = j + 1;
            } else {
                break;
            }
        } else if keywords && keyword(l) {
            i += 1;
        } else {
            break;
        }
    }
    ls[i].0
}

/// The first `#+NAME:` line (any case): its start, its end (with its line break) and its value (org-roam's
/// `[ \t]*\([^\n]+\)`: None when there is none).
fn keyword_line(t: &str, name: &str) -> Option<(usize, usize, Option<String>)> {
    let key = format!("#+{name}:");
    lines(t).find(|(_, l, _)| l.len() >= key.len() && l.is_char_boundary(key.len()) && l[..key.len()].eq_ignore_ascii_case(&key)).map(|(ls, l, next)| {
        let v = l[key.len()..].trim_start_matches([' ', '\t']);
        (ls, next, (!v.is_empty()).then(|| v.to_string()))
    })
}

// ---- promote and demote ----

/// org-roam-promote-entire-buffer's edits: the note's one top heading made its file's node (its line taken out,
/// `#+title:` and its tags as `#+filetags:` put after its drawer, the other headings a level up). Org's own words
/// when it cannot be.
pub(crate) fn promote_edits(t: &str) -> Result<Vec<TextEdit>, &'static str> {
    let hs = headings(t, Dialect::Org);
    if hs.iter().filter(|h| h.level == 1).count() != 1 || hs.first().is_none_or(|h| h.at != 0) {
        // TRANSLATORS: Grimacs's echo area (org-roam's own words) for M-x org-roam-promote-entire-buffer when the
        // note has more than one top heading or text before its first. One line of about 1900 px at 44 px.
        return Err(tr("Cannot promote: multiple root headings or there is extra file-level text"));
    }
    let eol = t.find('\n').map_or(t.len(), |k| k + 1);
    let (_, tags) = split_tags(t[..eol].trim_end_matches('\n'));
    let mut e = vec![TextEdit { at: 0, del: eol, ins: String::new() }];
    // (a planning line goes after the keywords: the drawer first, as a file's node has it)
    let mut at = eol;
    let mut plan = String::new();
    if let Some((_, l, next)) = lines(&t[eol..]).next() {
        if planning(l) {
            plan = t[eol..eol + next].to_string();
            if !plan.ends_with('\n') {
                plan.push('\n');
            }
            e.push(TextEdit { at: eol, del: next, ins: String::new() });
            at = eol + next;
        }
    }
    let m = at + meta_end(&t[at..], true);
    let mut ins = format!("#+title: {}\n", hs[0].title);
    if !tags.is_empty() {
        match keyword_line(t, "filetags") {
            // (org-roam-tag-add: the heading's tags first, then the note's)
            Some((ls, le, v)) => {
                let mut all = tags.clone();
                for x in v.unwrap_or_default().split([':', ' ', '\t']).filter(|x| !x.is_empty()) {
                    if !all.iter().any(|y| y == x) {
                        all.push(x.to_string());
                    }
                }
                let key = &t[ls..ls + "#+filetags:".len()];
                let nl = if t[..le].ends_with('\n') { "\n" } else { "" };
                e.push(TextEdit { at: ls, del: le - ls, ins: format!("{key} {}{nl}", tag_string(&all)) });
            }
            None => ins.push_str(&format!("#+filetags: {}\n", tag_string(&tags))),
        }
    }
    ins.push_str(&plan);
    // (a note of the heading alone: its line break)
    if m == t.len() && !t.ends_with('\n') && m > eol {
        ins.insert(0, '\n');
    }
    e.push(TextEdit { at: m, del: 0, ins });
    e.extend(shift_edits(t, eol, -1));
    Ok(sorted(e))
}

/// org-roam-demote-entire-buffer's edits: every heading a level down, `#+title:` made the top heading with
/// `#+filetags:` as its tags, both keywords taken out. A note with no `#+title:` takes `fallback` (its name).
pub(crate) fn demote_edits(t: &str, fallback: &str) -> Vec<TextEdit> {
    let title = keyword_line(t, "title").and_then(|x| x.2).unwrap_or_else(|| fallback.to_string());
    let tags: Vec<String> = keyword_line(t, "filetags").and_then(|x| x.2).unwrap_or_default().split([':', ' ', '\t']).filter(|x| !x.is_empty()).map(String::from).collect();
    let mut e = shift_edits(t, 0, 1);
    for k in ["title", "filetags"] {
        if let Some((ls, le, _)) = keyword_line(t, k) {
            e.push(TextEdit { at: ls, del: le - ls, ins: String::new() });
        }
    }
    e.push(TextEdit { at: 0, del: 0, ins: format!("{}\n", with_tags(&format!("* {title}"), &tags)) });
    sorted(e)
}

/// A note's name without its folders and its extension (org-roam's title for a file with no `#+title:`).
fn name_title(rel: &str) -> String {
    let b = rel.rsplit('/').next().unwrap_or(rel);
    b.rsplit_once('.').map_or(b, |x| x.0).to_string()
}

// ---- refile's tree ----

/// org-kill-is-subtree-p: the text starts with a heading (blank lines before it at most) and none after it is
/// above its level.
fn is_tree(t: &str) -> bool {
    let mut first = 0;
    for (_, l, _) in lines(t) {
        let n = level_of(l);
        if first == 0 {
            if n > 0 {
                first = n;
            } else if !l.trim().is_empty() {
                return false;
            }
        } else if n > 0 && n < first {
            return false;
        }
    }
    first > 0
}

/// org-paste-subtree's text for a tree put at `level`: its headings moved so its first is at `level`, a line break
/// at its end, its first heading's tags aligned (org-align-tags).
fn pasted(tree: &str, level: usize) -> String {
    let mut t = tree.to_string();
    if !t.ends_with('\n') {
        t.push('\n');
    }
    let old = lines(&t).map(|(_, l, _)| level_of(l)).find(|&n| n > 0).unwrap_or(level);
    let mut out = apply_str(&t, &sorted(shift_edits(&t, 0, level as isize - old as isize)));
    let first = lines(&out).find(|(_, l, _)| level_of(l) > 0).map(|(ls, l, _)| (ls, l.len(), aligned(l)));
    if let Some((ls, n, a)) = first {
        out.replace_range(ls..ls + n, &a);
    }
    out
}

// ---- the commands ----

/// The buffer in front as an Org buffer whose text may change: its text. None (nothing said, as Org's commands in
/// another mode) for any other.
fn org_text(a: &mut App, note: bool) -> Option<String> {
    let b = cur(a);
    if b.kind != Kind::File || b.doc.dialect != Dialect::Org || (note && b.rel().is_empty()) {
        return None;
    }
    if !g::may_edit(a) {
        return None;
    }
    Some(cur(a).doc.buf.text().to_string())
}

/// M-x org-roam-promote-entire-buffer.
fn promote(a: &mut App) {
    let Some(t) = org_text(a, false) else { return };
    match promote_edits(&t) {
        Ok(e) => cmd::apply_edits(a, &e, None),
        Err(m) => echo(a, m),
    }
}

/// M-x org-roam-demote-entire-buffer.
fn demote(a: &mut App) {
    let Some(t) = org_text(a, false) else { return };
    let b = cur(a);
    let name = name_title(if b.rel().is_empty() { &b.name } else { b.rel() });
    cmd::apply_edits(a, &demote_edits(&t, &name), None);
}

/// org-roam-extract-new-file-path filled in for a node: `%<format>` as format-time-string writes the time,
/// `${slug}`, `${title}` and `${id}` the node's (any other `${...}` left as it is), trimmed.
fn fill_path(tpl: &str, title: &str, id: &str, t: i64) -> String {
    let mut out = String::new();
    let mut r = tpl;
    while let Some(c) = r.chars().next() {
        if let Some(x) = r.strip_prefix("%<") {
            if let Some(k) = x.find('>') {
                out.push_str(&crate::grimacsinit::format_time(&x[..k], t));
                r = &x[k + 1..];
                continue;
            }
        }
        if let Some(x) = r.strip_prefix("${") {
            if let Some(k) = x.find('}') {
                let key = x[..k].split_once('=').map_or(&x[..k], |p| p.0);
                match key {
                    "slug" => out.push_str(&crate::roam::roam_slug(title)),
                    "title" => out.push_str(title),
                    "id" => out.push_str(id),
                    _ => out.push_str(&r[..k + 3]),
                }
                r = &x[k + 1..];
                continue;
            }
        }
        out.push(c);
        r = &r[c.len_utf8()..];
    }
    out.trim().to_string()
}

/// M-x org-roam-extract-subtree: the new note's path asked for.
fn extract(a: &mut App) {
    let Some(t) = org_text(a, true) else { return };
    let caret = cur(a).doc.buf.caret();
    let sub = subtree_at(&t, Dialect::Org, caret).filter(|x| x.0 > 0);
    let Some((s, e, level)) = sub else {
        // TRANSLATORS: Grimacs's echo area (org-roam's own words) for M-x org-roam-extract-subtree before the note's
        // first heading (or on a heading at its very start). One line of about 800 px at 44 px.
        echo(a, tr("Already a top-level node"));
        return;
    };
    let (ids, id) = crate::roam::roam_ensure_id(&t, Dialect::Org, s);
    let title = headings(&t, Dialect::Org).into_iter().find(|h| h.at == s).map(|h| h.title).unwrap_or_default();
    let tpl = st(a).config.vars.extract_path.clone();
    let path = fill_path(&tpl, &title, &id, sys_wall_clock());
    let buf = cur(a).name.clone();
    let ask = Ask::Roam(RoamAsk::Extract { buf, text: t, s, e, level, ids });
    // TRANSLATORS: Grimacs's prompt (org-roam's own words) for M-x org-roam-extract-subtree: the new note's path
    // in Notes, its time and title's slug filled in. About 500 px at 44 px.
    cmd::open_mini(a, ask, tr("Extract node to: "), &path, Vec::new(), false);
}

/// The buffer a question was asked in, in front and as it was: its index.
fn asked_in(a: &mut App, buf: &str, text: &str) -> Option<usize> {
    let i = g::buf_index(a, buf)?;
    (st(a).cur == i && cur(a).doc.buf.text() == text).then_some(i)
}

/// extract-subtree's path answered: the note written, the subtree cut from its source (one undo step), the source
/// saved.
#[allow(clippy::too_many_arguments)]
fn extract_answer(a: &mut App, buf: &str, text: &str, s: usize, e: usize, level: usize, ids: &[TextEdit], typed: &str) {
    let Some(i) = asked_in(a, buf, text) else { return };
    let rel = typed.trim().trim_start_matches("./").to_string();
    if rel.is_empty() {
        return;
    }
    if !crate::roam::roam_rel_ok(&rel, true) || !crate::roam::roam_name_saves(&rel) {
        echo(a, cmd::note_refusal(&rel));
        return;
    }
    let exists = |a: &mut App| {
        // TRANSLATORS: Grimacs's echo area (org-roam's own words) when M-x org-roam-extract-subtree's path names a
        // file that is there already: %s the path in Notes. One line of about 1500 px at 44 px.
        echo(a, &cformat!(tr("%s exists. Aborting"), rel.as_str()));
    };
    if crate::roam::roam_abs_of(&rel).is_some_and(|p| std::fs::symlink_metadata(p).is_ok()) {
        exists(a);
        return;
    }
    // (the subtree with its id, a top heading, then the file's node)
    let t2 = apply_str(text, &sorted(ids.to_vec()));
    let delta: isize = ids.iter().map(|x| x.ins.len() as isize - x.del as isize).sum();
    let mut sub = t2[s..(e as isize + delta) as usize].to_string();
    if !sub.ends_with('\n') {
        sub.push('\n');
    }
    let top = apply_str(&sub, &sorted(shift_edits(&sub, 0, 1 - level as isize)));
    let new = match promote_edits(&top) {
        Ok(pe) => apply_str(&top, &pe),
        Err(m) => {
            echo(a, m);
            return;
        }
    };
    match crate::roamid::write_new(&rel, &new) {
        Ok(_) => crate::roam::roam_note_saved(&rel, &new),
        Err(crate::roam::RoamErr::Exists) => {
            exists(a);
            return;
        }
        Err(crate::roam::RoamErr::BadName) => {
            echo(a, cmd::note_refusal(&rel));
            return;
        }
        Err(_) => {
            // TRANSLATORS: (also) when M-x org-roam-extract-subtree cannot write the new note: %s its path in Notes.
            echo(a, &cformat!(tr("Cannot write %s"), rel.as_str()));
            return;
        }
    }
    // (the source: the subtree cut, its id with it, as one undo step; then saved, as org-roam saves it)
    cmd::apply_edits(a, &[TextEdit { at: s, del: e - s, ins: String::new() }], Some(s));
    cmd::save_quiet(a, i);
    g::sync_mode_now(a);
}

/// M-x org-roam-refile: the node asked for (node-find's rows, the nodes alone; org-roam-node-read's "Node: ").
fn refile(a: &mut App) {
    let Some(t) = org_text(a, true) else { return };
    let b = cur(a);
    let region = b.doc.buf.has_selection().then(|| b.doc.buf.selection());
    let buf = b.name.clone();
    // TRANSLATORS: (also) M-x org-roam-refile's prompt (org-roam's): the node the subtree goes under.
    cmd::open_mini(a, Ask::Roam(RoamAsk::Refile { buf, text: t, region }), tr("Node: "), "", Vec::new(), false);
    // (node-find's rows made without drawing them, the pages after the nodes left out, then drawn once)
    st(a).mini.open = false;
    cmd::node_cands(a);
    let s = st(a);
    s.mini.open = true;
    let n = s.cands.iter().take_while(|c| matches!(c.kind, CandidateKind::Node { .. })).count();
    if n < s.mini.cands.len() {
        let cands: Vec<Cand> = s.mini.cands[..n].to_vec();
        let keys = s.mini.keys.as_ref().map(|k| Rc::new(k.first(n)));
        mini_set_cands(&mut s.mini, cands, keys);
    }
    g::mini_refresh(a);
}

/// The node a node-read answer names: the row picked, or the input as a row's text.
fn node_answered(a: &mut App, e: &MiniEnd) -> Option<String> {
    let s = st(a);
    let k = match e {
        MiniEnd::Pick(i, _) => s.cands.get(*i).map(|c| c.kind.clone()),
        MiniEnd::Input(t) | MiniEnd::Create(t) => s.cands.iter().find(|c| c.text == t.trim()).map(|c| c.kind.clone()),
        _ => return None,
    };
    match k {
        Some(CandidateKind::Node { id, .. }) => Some(id),
        _ => {
            // TRANSLATORS: (also) when M-x org-roam-refile's answer is no node.
            echo(a, tr("No matches"));
            None
        }
    }
}

/// refile's node answered: the tree put last under it, taken from where it was.
fn refile_answer(a: &mut App, buf: &str, text: &str, region: Option<(usize, usize)>, e: &MiniEnd) {
    let Some(id) = node_answered(a, e) else { return };
    let Some(_) = asked_in(a, buf, text) else { return };
    let rel = cur(a).rel().to_string();
    let caret = cur(a).doc.buf.caret();
    if crate::roamfile::node_at(text, Dialect::Org, &rel, caret, 0).is_some_and(|n| n.id == id) {
        // TRANSLATORS: Grimacs's echo area (org-roam's own words) when M-x org-roam-refile's node is the one at
        // point. One line of about 1100 px at 44 px.
        echo(a, tr("Target is the same as current node"));
        return;
    }
    let Some(node) = crate::roam::roam_node(&id) else {
        // TRANSLATORS: (also) when M-x org-roam-refile's node is gone from the index: %s its id.
        echo(a, &cformat!(tr("No node with ID %s"), id.as_str()));
        return;
    };
    if node.dialect != Dialect::Org {
        // TRANSLATORS: Grimacs's echo area when M-x org-roam-refile's node is in a Markdown note, which an Org
        // subtree cannot go in: %s the note's path in Notes. One line of about 1500 px at 44 px.
        echo(a, &cformat!(tr("Not an Org note: %s"), node.file.as_str()));
        return;
    }
    // (the tree, and what goes from the source: the region; the subtree at point; before the first heading the
    // whole note, demoted)
    let (tree, ds, de) = match region {
        Some((r0, r1)) => {
            if !is_tree(&text[r0..r1]) {
                // TRANSLATORS: Grimacs's echo area (Org's own words, two spaces after the first sentence as Emacs
                // writes it) when M-x org-roam-refile's region does not start with a heading or holds one above
                // its first. C-y is a key (keep it). One line of about 1900 px at 44 px.
                echo(a, tr("The kill is not a (set of) tree(s).  Use ‘C-y’ to yank anyway"));
                return;
            }
            (text[r0..r1].to_string(), r0, r1)
        }
        None => match subtree_at(text, Dialect::Org, caret) {
            Some((s, e, _)) => (text[s..e].to_string(), s, e),
            None => (apply_str(text, &demote_edits(text, &name_title(&rel))), 0, text.len()),
        },
    };
    let same = node.file == rel;
    let ti = if same { st(a).cur } else {
        match cmd::note_buffer(a, &node.file) {
            Some(i) => i,
            None => return,
        }
    };
    let Some(si) = g::buf_index(a, buf) else { return };
    let tt = st(a).bufs[ti].doc.buf.text().to_string();
    // (the node where its buffer has it now)
    let Some(tn) = crate::roamfile::parse(&node.file, &tt, Dialect::Org, 0).nodes.into_iter().find(|n| n.id == id) else {
        echo(a, &cformat!(tr("No node with ID %s"), id.as_str()));
        return;
    };
    let level = tn.level as usize + 1;
    let at = if tn.level == 0 { tt.len() } else { headings(&tt, Dialect::Org).into_iter().find(|h| h.at == tn.pos).map_or(tt.len(), |h| h.end) };
    let lead = if at == tt.len() && !tt.is_empty() && !tt.ends_with('\n') { "\n" } else { "" };
    let ins = format!("{lead}{}", pasted(&tree, level));
    if same {
        if (ds..de).contains(&tn.pos) || (ds < at && at < de) {
            // TRANSLATORS: (also) when M-x org-roam-refile's node is inside the subtree or the region.
            echo(a, tr("Cannot refile to position inside the tree or region"));
            return;
        }
        let edits = sorted(vec![TextEdit { at, del: 0, ins: ins.clone() }, TextEdit { at: ds, del: de - ds, ins: String::new() }]);
        let c = if at <= ds { ds + ins.len() } else { ds };
        cmd::apply_edits(a, &edits, Some(c));
        return;
    }
    let (was_dirty, was_at) = (st(a).bufs[ti].dirty, st(a).bufs[ti].edited_at);
    if st(a).bufs[ti].doc.readonly || !textdoc_edits(&mut st(a).bufs[ti].doc, &[TextEdit { at, del: 0, ins }], now_ms()) {
        echo(a, &cformat!(tr("Cannot write %s"), node.file.as_str()));
        return;
    }
    let b = &mut st(a).bufs[ti];
    b.dirty = true;
    b.edited_at = now_ms() | 1;
    // (a note the move leaves empty is deleted, as org-roam deletes it: the target written first, by its own save,
    // and nothing moved when that fails, so a crash or a flat battery in between never loses the text; a note has no
    // auto-save file to fall back on)
    let empties = ds == 0 && de == text.len();
    if empties && (!cmd::save_quiet(a, ti) || st(a).bufs[ti].dirty) {
        let b = &mut st(a).bufs[ti];
        let d = &mut b.doc;
        d.hist.undo(&mut d.buf);
        (b.dirty, b.edited_at) = (was_dirty, was_at);
        echo(a, &cformat!(tr("Cannot write %s"), node.file.as_str()));
        return;
    }
    cmd::apply_edits(a, &[TextEdit { at: ds, del: de - ds, ins: String::new() }], Some(ds));
    // (its file deleted and its buffer killed, without a question)
    if empties && st(a).cur == si && cur(a).doc.buf.len() == 0 {
        if let Some(abs) = crate::roam::roam_abs_of(&rel) {
            let _ = std::fs::remove_file(abs);
        }
        crate::roam::roam_note_gone(&rel);
        st(a).bufs[si].dirty = false;
        cmd::kill_at(a, si);
        let c = st(a).cur;
        cmd::show(a, c);
    }
}

/// M-x org-roam-ref-find: "Ref: " over every node's refs, each node's title beside its ref.
fn ref_find(a: &mut App) {
    if !crate::roam::roam_complete() && !crate::roam::roam_warm() {
        crate::roam::roam_sync_now(300);
    }
    let refs = crate::roam::roam_refs();
    let cands = refs.iter().enumerate().map(|(i, (r, n))| Cand { text: r.clone(), note: n.title.clone(), arg: i }).collect();
    let rows = refs.into_iter().map(|(r, n)| (r, n.id)).collect();
    // TRANSLATORS: (also) M-x org-roam-ref-find's prompt (org-roam's): a ref, the node that has it visited.
    cmd::open_mini(a, Ask::Roam(RoamAsk::RefFind(rows)), tr("Ref: "), "", cands, false);
}

fn ref_find_answer(a: &mut App, rows: &[(String, String)], e: &MiniEnd) {
    let id = match e {
        MiniEnd::Pick(i, _) => rows.get(*i).map(|r| r.1.clone()),
        MiniEnd::Input(t) | MiniEnd::Create(t) => rows.iter().find(|r| r.0 == t.trim()).map(|r| r.1.clone()),
        _ => return,
    };
    match id {
        Some(id) => cmd::follow(a, LinkTo::Node(id)),
        // TRANSLATORS: (also) when M-x org-roam-ref-find's answer is no ref.
        None => echo(a, tr("No matches")),
    }
}

/// A question of this module answered.
pub(crate) fn answer(a: &mut App, q: RoamAsk, e: &MiniEnd) {
    match q {
        RoamAsk::Extract { buf, text, s, e: end, level, ids, .. } => {
            let typed = match e {
                MiniEnd::Input(t) | MiniEnd::Create(t) | MiniEnd::Pick(_, t) => t.clone(),
                _ => return,
            };
            extract_answer(a, &buf, &text, s, end, level, &ids, &typed);
        }
        RoamAsk::Refile { buf, text, region } => refile_answer(a, &buf, &text, region, e),
        RoamAsk::RefFind(rows) => ref_find_answer(a, &rows, e),
    }
}

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::RoamExtractSubtree => extract(a),
        Cmd::RoamRefile => refile(a),
        Cmd::RoamRefFind => ref_find(a),
        Cmd::RoamPromoteBuffer => promote(a),
        Cmd::RoamDemoteBuffer => demote(a),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn promoted(t: &str) -> String {
        apply_str(t, &promote_edits(t).unwrap())
    }

    /// org-roam-promote-entire-buffer and -demote-entire-buffer's texts as org-roam 20260425 left them (Emacs 30,
    /// Org 9.8.7).
    #[test]
    fn promote_and_demote_are_org_roams() {
        let p = "* TODO Only heading :x:y:\n:PROPERTIES:\n:ID:       P-1\n:END:\nBody.\n** Sub\nsub body\n";
        assert_eq!(promoted(p), ":PROPERTIES:\n:ID:       P-1\n:END:\n#+title: Only heading\n#+filetags: :x:y:\nBody.\n* Sub\nsub body\n");
        assert!(promote_edits("intro\n* A\n").is_err());
        assert!(promote_edits("* A\n* B\n").is_err());
        // (a planning line goes after the keywords: the drawer stays first)
        let q = "* A\nSCHEDULED: <2026-12-19 Sat>\n:PROPERTIES:\n:ID:       Q\n:END:\nText\n";
        assert_eq!(promoted(q), ":PROPERTIES:\n:ID:       Q\n:END:\n#+title: A\nSCHEDULED: <2026-12-19 Sat>\nText\n");
        assert_eq!(promoted("* Alone"), "#+title: Alone\n");
        let d = ":PROPERTIES:\n:ID:       D-1\n:ROAM_ALIASES: al\n:END:\n#+title: Demote me\n#+filetags: :f1:f2:\n\nTop text.\n* H1\nh1 body\n** H2\n";
        let head = format!("* Demote me{}:f1:f2:", " ".repeat(77 - 11 - 7));
        assert_eq!(apply_str(d, &demote_edits(d, "x")), format!("{head}\n:PROPERTIES:\n:ID:       D-1\n:ROAM_ALIASES: al\n:END:\n\nTop text.\n** H1\nh1 body\n*** H2\n"));
        assert_eq!(apply_str("#+title: Plain\nText only.\n", &demote_edits("#+title: Plain\nText only.\n", "x")), "* Plain\nText only.\n");
        assert_eq!(apply_str("* A\n", &demote_edits("* A\n", "name")), "* name\n** A\n");
        // (org-roam-end-of-meta-data: keywords passed over only for the title's place)
        assert_eq!(meta_end(":PROPERTIES:\n:ID: x\n:END:\n\n#+k: v\nBody\n", true), 34);
        assert_eq!(meta_end(":PROPERTIES:\n:ID: x\n:END:\n\n#+k: v\nBody\n", false), 27);
        // (tags aligned again on a heading that moves)
        let t = format!("* A{}:t:\n", " ".repeat(77 - 3 - 3));
        assert_eq!(apply_str(&t, &sorted(shift_edits(&t, 0, 1))), format!("** A{}:t:\n", " ".repeat(77 - 4 - 3)));
    }

    /// org-roam-extract-new-file-path filled in as org-roam fills it (org-capture-fill-template's `%<...>`, then
    /// org-roam-format-template's `${...}`).
    #[test]
    fn extract_paths_are_filled_in() {
        let p = fill_path("%<%Y>-${slug}.org", "Top heading!", "ID", 0);
        assert!(p.ends_with("-top_heading.org") && p.len() == "1970-top_heading.org".len(), "{p}");
        assert_eq!(fill_path(" ${title}/${id}-${other} ", "T", "I", 0), "T/I-${other}");
    }

    /// org-kill-is-subtree-p's trees, and org-paste-subtree's levels.
    #[test]
    fn refile_takes_trees() {
        assert!(is_tree("* A\nbody\n** B\n* C\n"));
        assert!(is_tree("\n  \n** A\n*** B\n"));
        assert!(!is_tree("line one\nline two\n"));
        assert!(!is_tree("** A\n* B\n"));
        assert_eq!(pasted("* A\nx\n** B", 3), "*** A\nx\n**** B\n");
    }
}
