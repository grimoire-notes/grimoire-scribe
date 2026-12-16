//! Grimacs's refile and archive (Rust only, Grimacs, issue #555; docs/GRIMACS.md, section 2): Org's org-refile
//! (C-c C-w; C-c M-w copies) and its archive commands (C-c $, C-c C-x C-s; C-c C-x a; C-c C-x A).
//!
//! - The refile targets are every heading of the `.org` notes the index holds, shown as Org shows them with
//!   org-refile-use-outline-path set to `file`: `plan.org/Projects/Garden`; a note's name alone puts the subtree at
//!   its end, as a top heading. The subtree goes last under its target, a level below it.
//! - The archive note of `plan.org` is `plan_archive.org` beside it (Org's default `plan.org_archive` is no note
//!   Grimoire keeps): it starts with Org's line `Archived entries from file plan.org`; each subtree goes to its end
//!   as a top heading, with Org's ARCHIVE_TIME, ARCHIVE_FILE, ARCHIVE_OLPATH, ARCHIVE_CATEGORY and ARCHIVE_TODO
//!   properties, and the archive note is written.
//! - Another note is changed in its buffer when one visits it (then written, unless it had edits of its own), else
//!   in its file.

use crate::grimacs::{self as g, cur, echo, st, Ask};
use crate::grimacskeys::Cmd;
use crate::grimacsorg::{headings, subtree_at, Head};
use crate::prelude::*;
use crate::textview::*;

/// The bytes of other notes the refile targets read at most.
const TARGET_BYTES_MAX: usize = 8 << 20;

/// A refile target: its note, and the heading (None: the note's end).
#[derive(Clone, Debug, Default)]
pub(crate) struct Target {
    name: String,
    rel: String,
    head: Option<Head>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct RefileState {
    targets: Vec<Target>,
}

fn here(a: &mut App) -> (String, Dialect, usize) {
    let d = &cur(a).doc;
    (d.buf.text().to_string(), d.dialect, d.buf.caret())
}

fn base(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

/// A subtree's text with every heading `by` levels deeper (or shallower), ending in a line break.
pub(crate) fn shifted(sub: &str, by: isize) -> String {
    let mut out = String::with_capacity(sub.len() + 16);
    for line in sub.split_inclusive('\n') {
        let n = line.bytes().take_while(|&c| c == b'*').count();
        if n > 0 && line.as_bytes().get(n).is_some_and(|&c| c == b' ' || c == b'\n') {
            out.push_str(&"*".repeat((n as isize + by).max(1) as usize));
            out.push_str(&line[n..]);
        } else {
            out.push_str(line);
        }
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// What goes in at the end of a text so that `ins` starts a line of its own.
fn at_end(t: &str, ins: &str) -> TextEdit {
    let lead = if t.is_empty() || t.ends_with('\n') { "" } else { "\n" };
    TextEdit { at: t.len(), del: 0, ins: format!("{lead}{ins}") }
}

/// Another note changed by `f` (given its text, the edits to make, end to start): in its buffer when one visits it
/// (then written, unless it had edits of its own), else in its file (written, the index told). False when it cannot
/// be: a name no note may have, a buffer read only, a read or a write failing.
pub(crate) fn note_edit(a: &mut App, rel: &str, f: impl FnOnce(&str) -> Vec<TextEdit>) -> bool {
    if !crate::roam::roam_rel_ok(rel, true) {
        return false;
    }
    if let Some(i) = crate::grimacscmd::buffer_of_rel(a, rel) {
        if !crate::grimacscmd::loaded(a, i) || st(a).bufs[i].doc.readonly {
            return false;
        }
        let had = st(a).bufs[i].dirty;
        let e = f(st(a).bufs[i].doc.buf.text());
        if !textdoc_edits(&mut st(a).bufs[i].doc, &e, now_ms()) {
            return e.is_empty();
        }
        let b = &mut st(a).bufs[i];
        b.dirty = true;
        b.edited_at = now_ms() | 1;
        return had || crate::grimacscmd::save_quiet(a, i);
    }
    let Some((abs, missing)) = crate::roam::roam_abs_planned(rel) else { return false };
    if missing > 0 {
        return false;
    }
    let old = match std::fs::read(&abs) {
        Ok(b) => match String::from_utf8(b) {
            Ok(s) => s,
            Err(_) => return false,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return false,
    };
    let mut t = old;
    for e in f(&t) {
        if e.at + e.del > t.len() || !t.is_char_boundary(e.at) || !t.is_char_boundary(e.at + e.del) {
            return false;
        }
        t.replace_range(e.at..e.at + e.del, &e.ins);
    }
    if write_file_atomic(&abs, t.as_bytes()) != 0 {
        return false;
    }
    crate::roam::roam_note_saved(rel, &t);
    true
}

/// The text of each `.org` note the index holds (an open buffer's in place of its file's), and this buffer's first.
fn org_notes(a: &mut App, this: &str) -> Vec<(String, String)> {
    if !crate::roam::roam_complete() {
        crate::roam::roam_sync_now(300);
    }
    let mut out = vec![(this.to_string(), cur(a).doc.buf.text().to_string())];
    let mut files = crate::roam::roam_files();
    files.sort();
    let mut bytes = 0;
    for (rel, _) in files {
        if rel == this || !rel.ends_with(".org") {
            continue;
        }
        let text = match crate::grimacscmd::buffer_of_rel(a, &rel) {
            Some(i) if !st(a).bufs[i].lazy => st(a).bufs[i].doc.buf.text().to_string(),
            _ => match crate::roam::roam_abs_of(&rel).and_then(|p| std::fs::read_to_string(p).ok()) {
                Some(t) => t,
                None => continue,
            },
        };
        bytes += text.len();
        if bytes > TARGET_BYTES_MAX {
            break;
        }
        out.push((rel, text));
    }
    out
}

/// The subtree at the caret, or the words for why there is none.
fn source(a: &mut App) -> Option<(String, usize, usize, usize)> {
    let (t, d, at) = here(a);
    if d != Dialect::Org || cur(a).rel().is_empty() {
        return None;
    }
    if !g::may_edit(a) {
        return None;
    }
    match subtree_at(&t, d, at) {
        Some((s, e, l)) => Some((t, s, e, l)),
        None => {
            echo(a, tr("Before first headline"));
            None
        }
    }
}

/// C-c C-w and C-c M-w: the target asked for.
fn refile_ask(a: &mut App, copy: bool) {
    let Some((_, s, e, _)) = source(a) else { return };
    let this = cur(a).rel().to_string();
    let mut targets = Vec::new();
    for (rel, t) in org_notes(a, &this) {
        let name = base(&rel).to_string();
        targets.push(Target { name: name.clone(), rel: rel.clone(), head: None });
        for h in headings(&t, Dialect::Org) {
            // (not into the subtree itself)
            if rel == this && (s..e).contains(&h.at) {
                continue;
            }
            targets.push(Target { name: format!("{name}/{}", h.path), rel: rel.clone(), head: Some(h) });
        }
    }
    let cands = targets.iter().enumerate().map(|(i, t)| crate::grimacsmini::Cand { text: t.name.clone(), note: String::new(), arg: i }).collect();
    st(a).refile.targets = targets;
    let p = if copy {
        // TRANSLATORS: Grimacs's prompt (Org's own words) for C-c M-w, the heading a subtree is copied under.
        tr("Copy to: ")
    } else {
        // TRANSLATORS: Grimacs's prompt (Org's own words) for C-c C-w, the heading a subtree is moved under.
        tr("Refile to: ")
    };
    crate::grimacscmd::open_mini(a, Ask::Refile(copy), p, "", cands, false);
}

/// The refile target answered: picked, or typed whole.
pub(crate) fn answer(a: &mut App, copy: bool, pick: Option<usize>, text: &str) {
    let targets = std::mem::take(&mut st(a).refile.targets);
    let Some(tg) = pick.and_then(|i| targets.get(i)).or_else(|| targets.iter().find(|t| t.name == text.trim())).cloned() else {
        // TRANSLATORS: Grimacs's echo area when C-c C-w's answer is no heading of the list. About 700 px at 44 px.
        echo(a, tr("No such target"));
        return;
    };
    let Some((t, s, e, lev)) = source(a) else { return };
    let this = cur(a).rel().to_string();
    let to_level = tg.head.as_ref().map_or(1, |h| h.level + 1);
    let sub = shifted(&t[s..e], to_level as isize - lev as isize);
    if tg.rel == this {
        let at = tg.head.as_ref().map_or(t.len(), |h| h.end);
        if (s..e).contains(&at) && at != e {
            // TRANSLATORS: Grimacs's echo area (Org's own words) for refiling a subtree into itself.
            echo(a, tr("Cannot refile to position inside the tree or region"));
            return;
        }
        let ins = if at == t.len() { at_end(&t, &sub) } else { TextEdit { at, del: 0, ins: sub.clone() } };
        let del = TextEdit { at: s, del: if copy { 0 } else { e - s }, ins: String::new() };
        let mut edits = vec![ins, del];
        edits.sort_by(|x, y| y.at.cmp(&x.at));
        edits.retain(|x| x.del > 0 || !x.ins.is_empty());
        crate::grimacscmd::apply_edits(a, &edits, None);
        let caret = if copy || at > s { s } else { s + edits.iter().find(|x| !x.ins.is_empty()).map_or(0, |x| x.ins.len()) };
        let n = cur(a).doc.buf.len();
        cur(a).doc.buf.set_caret(caret.min(n), false);
        g::after(a, Did::Moved);
    } else {
        let head = tg.head.clone();
        let ok = note_edit(a, &tg.rel, |text| match &head {
            Some(h) if text.get(h.at..h.end).is_some() => vec![TextEdit { at: h.end, del: 0, ins: if h.end == text.len() && !text.ends_with('\n') { format!("\n{sub}") } else { sub.clone() } }],
            _ => vec![at_end(text, &sub)],
        });
        if !ok {
            // TRANSLATORS: Grimacs's echo area when C-c C-w or C-c $ cannot change the other note: %s its name.
            echo(a, &cformat!(tr("Cannot write %s"), tg.rel.as_str()));
            return;
        }
        if !copy {
            crate::grimacsedit::replace(a, s, e, "", s);
        }
    }
    // TRANSLATORS: Grimacs's echo area after C-c C-w: %s the target as the list showed it (plan.org/Projects).
    echo(a, &cformat!(tr("Refiled to %s"), tg.name.as_str()));
}

/// Org's time for ARCHIVE_TIME: `2026-12-16 Wed 17:02`.
fn archive_time() -> String {
    let tm = local_tm(sys_wall_clock());
    let d = crate::calendar::CivilDate { y: tm.tm_year + 1900, m: (tm.tm_mon + 1) as u8, d: tm.tm_mday as u8 };
    let s = crate::grimacsagenda::stamp_text(&crate::grimacsagenda::Stamp { date: d, time: Some((tm.tm_hour as u8, tm.tm_min as u8)), active: false });
    s[1..s.len() - 1].to_string()
}

/// Properties put in a subtree's drawer (made after its heading and its planning line when it has none).
pub(crate) fn with_props(sub: &str, props: &[(&str, String)]) -> String {
    let lines: Vec<&str> = sub.split_inclusive('\n').collect();
    let mut k = 1;
    if lines.get(k).is_some_and(|l| ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|p| l.trim_start().starts_with(p))) {
        k += 1;
    }
    let add: String = props.iter().map(|(n, v)| format!(":{n}: {v}\n")).collect();
    let mut out: String = lines[..k.min(lines.len())].concat();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if lines.get(k).is_some_and(|l| l.trim() == ":PROPERTIES:") {
        let end = (k + 1..lines.len()).find(|&j| lines[j].trim() == ":END:");
        if let Some(end) = end {
            out.push_str(&lines[k..end].concat());
            out.push_str(&add);
            out.push_str(&lines[end..].concat());
            return out;
        }
    }
    out.push_str(":PROPERTIES:\n");
    out.push_str(&add);
    out.push_str(":END:\n");
    out.push_str(&lines[k.min(lines.len())..].concat());
    out
}

/// The note `rel`'s archive note: `plan_archive.org` beside `plan.org`.
pub(crate) fn archive_of(rel: &str) -> String {
    let stem = rel.strip_suffix(".org").or_else(|| rel.strip_suffix(".ORG")).unwrap_or(rel);
    format!("{stem}_archive.org")
}

/// C-c $ and C-c C-x C-s: the subtree at the caret to the archive note.
fn archive(a: &mut App) {
    let Some((t, s, e, lev)) = source(a) else { return };
    let rel = cur(a).rel().to_string();
    let heads = headings(&t, Dialect::Org);
    let Some(h) = heads.iter().find(|h| h.at == s) else { return };
    let olpath = h.path.rsplit_once('/').map_or(String::new(), |x| x.0.to_string());
    let kw = crate::roamfile::heads_todo(&t).into_iter().find(|x| x.0 == s).and_then(|x| x.1.map(|_| ()));
    let todo = kw.map(|_| t[s..].trim_start_matches('*').trim_start().split(' ').next().unwrap_or("").to_string());
    let cat = {
        let key = |k: &str| t.lines().take(64).find_map(|l| l.get(..k.len()).filter(|p| p.eq_ignore_ascii_case(k)).map(|_| l[k.len()..].trim().to_string())).filter(|v| !v.is_empty());
        key("#+CATEGORY:").unwrap_or_else(|| base(&rel).trim_end_matches(".org").to_string())
    };
    let mut props = vec![("ARCHIVE_TIME", archive_time()), ("ARCHIVE_FILE", rel.clone())];
    if !olpath.is_empty() {
        props.push(("ARCHIVE_OLPATH", olpath));
    }
    props.push(("ARCHIVE_CATEGORY", cat));
    if let Some(k) = todo.filter(|k| !k.is_empty()) {
        props.push(("ARCHIVE_TODO", k));
    }
    let sub = with_props(&shifted(&t[s..e], 1 - lev as isize), &props);
    let to = archive_of(&rel);
    let ok = note_edit(a, &to, |text| {
        let head = if text.trim().is_empty() { format!("\nArchived entries from file {}\n\n", base(&rel)) } else { String::new() };
        vec![at_end(text, &format!("{head}{sub}"))]
    });
    if !ok {
        echo(a, &cformat!(tr("Cannot write %s"), to.as_str()));
        return;
    }
    crate::grimacsedit::replace(a, s, e, "", s);
    // TRANSLATORS: Grimacs's echo area (Org's own words) after C-c $: %s the archive note's name.
    echo(a, &cformat!(tr("Subtree archived in file: %s"), base(&to)));
}

/// A heading line with `tag` among its tags or not (toggled), the tags ending at column 77 as Org puts them
/// (org-tags-column -77), a space before them at least.
pub(crate) fn toggle_tag(line: &str, tag: &str) -> String {
    let t = line.trim_end();
    let (head, mut tags): (&str, Vec<String>) = match t.rsplit_once([' ', '\t']) {
        Some((h, last)) if last.len() > 1 && last.starts_with(':') && last.ends_with(':') => (h.trim_end(), last[1..last.len() - 1].split(':').filter(|x| !x.is_empty()).map(String::from).collect()),
        _ => (t, Vec::new()),
    };
    match tags.iter().position(|x| x == tag) {
        Some(i) => {
            tags.remove(i);
        }
        None => tags.push(tag.to_string()),
    }
    if tags.is_empty() {
        return head.to_string();
    }
    let tg = format!(":{}:", tags.join(":"));
    let pad = 77usize.saturating_sub(head.chars().count() + tg.chars().count()).max(1);
    format!("{head}{}{tg}", " ".repeat(pad))
}

/// C-c C-x a: the heading's ARCHIVE tag on or off.
fn archive_tag(a: &mut App) {
    let Some((t, s, _, _)) = source(a) else { return };
    let le = t[s..].find('\n').map_or(t.len(), |k| s + k);
    let new = toggle_tag(&t[s..le], "ARCHIVE");
    crate::grimacscmd::apply_edits(a, &[TextEdit { at: s, del: le - s, ins: new }], None);
}

/// C-c C-x A: the subtree moved under its sibling `Archive` (made, tagged ARCHIVE, when there is none), with its
/// ARCHIVE_TIME.
fn archive_sibling(a: &mut App) {
    let Some((t, s, e, lev)) = source(a) else { return };
    let heads = headings(&t, Dialect::Org);
    let Some(k) = heads.iter().position(|h| h.at == s) else { return };
    let parent = heads[..k].iter().rev().find(|h| h.level < lev).cloned();
    let (lo, hi) = parent.as_ref().map_or((0, t.len()), |p| (p.at, p.end));
    let sib = heads.iter().find(|h| h.level == lev && h.title == "Archive" && h.at >= lo && h.at < hi && h.at != s).cloned();
    if sib.as_ref().is_some_and(|x| x.at < s && s < x.end) {
        return;
    }
    let sub = with_props(&shifted(&t[s..e], 1), &[("ARCHIVE_TIME", archive_time())]);
    let ins = match &sib {
        Some(x) => TextEdit { at: x.end, del: 0, ins: if x.end == t.len() && !t.ends_with('\n') { format!("\n{sub}") } else { sub } },
        None => {
            let head = format!("{} Archive :ARCHIVE:\n{sub}", "*".repeat(lev));
            if hi == t.len() { at_end(&t, &head) } else { TextEdit { at: hi, del: 0, ins: head } }
        }
    };
    let mut edits = vec![ins, TextEdit { at: s, del: e - s, ins: String::new() }];
    edits.sort_by(|x, y| y.at.cmp(&x.at));
    crate::grimacscmd::apply_edits(a, &edits, Some(s));
    // TRANSLATORS: Grimacs's echo area after C-c C-x A. About 700 px at 44 px.
    echo(a, tr("Subtree archived in sibling Archive"));
}

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::Refile => refile_ask(a, false),
        Cmd::RefileCopy => refile_ask(a, true),
        Cmd::ArchiveSubtree => archive(a),
        Cmd::ArchiveTag => archive_tag(a),
        Cmd::ArchiveSibling => archive_sibling(a),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtrees_change_level_and_take_properties() {
        assert_eq!(shifted("** A\ntext\n*** B\n", -1), "* A\ntext\n** B\n");
        assert_eq!(shifted("* A\n** B", 1), "** A\n*** B\n");
        assert_eq!(shifted("* A\n**bold** line\n", 1), "** A\n**bold** line\n", "a line of bold is no heading");
        let p = [("ARCHIVE_TIME", "2026-12-16 Wed 17:02".to_string())];
        assert_eq!(with_props("* A\nbody\n", &p), "* A\n:PROPERTIES:\n:ARCHIVE_TIME: 2026-12-16 Wed 17:02\n:END:\nbody\n");
        assert_eq!(with_props("* A\nSCHEDULED: <2026-12-16 Wed>\n:PROPERTIES:\n:ID: x\n:END:\n", &p), "* A\nSCHEDULED: <2026-12-16 Wed>\n:PROPERTIES:\n:ID: x\n:ARCHIVE_TIME: 2026-12-16 Wed 17:02\n:END:\n");
        assert_eq!(with_props("* A", &p), "* A\n:PROPERTIES:\n:ARCHIVE_TIME: 2026-12-16 Wed 17:02\n:END:\n");
        assert_eq!(archive_of("dir/plan.org"), "dir/plan_archive.org");
        let on = toggle_tag("* Box", "ARCHIVE");
        assert_eq!((on.len(), on.ends_with(" :ARCHIVE:")), (77, true));
        assert_eq!(toggle_tag(&on, "ARCHIVE"), "* Box");
        assert_eq!(toggle_tag("** Plan :work:", "ARCHIVE").trim_start_matches("** Plan").trim_start(), ":work:ARCHIVE:");
    }

    #[test]
    fn headings_carry_their_paths() {
        let t = "#+title: x\n* TODO [#A] Projects :work:\n** Garden\ntext\n* Later\n";
        let h = headings(t, Dialect::Org);
        let p: Vec<(&str, usize)> = h.iter().map(|h| (h.path.as_str(), h.level)).collect();
        assert_eq!(p, [("Projects", 1), ("Projects/Garden", 2), ("Later", 1)]);
        assert_eq!((h[0].at, h[0].end), (11, t.find("* Later").unwrap()));
        assert_eq!(h[2].end, t.len());
    }
}
