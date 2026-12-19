//! Grimacs's org-roam node commands (Rust only, Grimacs, issue #612; docs/GRIMACS.md, section 2.3): M-x
//! org-roam-ref-find, org-roam-promote-entire-buffer and
//! org-roam-demote-entire-buffer, as org-roam does them (its maps bind none of them to a key).
//!
//! - ref-find: "Ref: " over every node's refs as org-roam's refs table keeps them, each node's title beside its ref;
//!   the node picked is visited.
//! - promote-entire-buffer and demote-entire-buffer: one undo step each; the headings' tags aligned again as Org's
//!   promote and demote align them (column 77).

use crate::grimacs::{self as g, cur, echo, Ask, Kind};
use crate::grimacscmd as cmd;
use crate::grimacskeys::Cmd;
use crate::grimacsmini::{Cand, MiniEnd};
use crate::grimacsorg::headings;
use crate::notelink::LinkTo;
use crate::prelude::*;
use crate::textview::*;

/// Org's org-tags-column (-77): a heading's tags end at column 77, a space before them at least.
const TAGS_COLUMN: usize = 77;

/// What a command asked in the minibuffer, and what it carries on with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RoamAsk {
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
#[cfg(test)]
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
        RoamAsk::RefFind(rows) => ref_find_answer(a, &rows, e),
    }
}

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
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
}
