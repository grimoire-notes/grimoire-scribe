//! roam: links made id: links on save (Rust only, Grimacs, issue #610): org-roam-link-auto-replace (t by default),
//! as org-roam 20260425.1623's org-roam-link-replace-all does it before a `.org` note is written.
//!
//! - Each `[[roam:Title]]` and `[[roam:Title][desc]]` that is a link where org-element-context finds one (a
//!   paragraph, a heading's title, a table's row, a verse block, a `#+caption:`, another drawer; not a comment, a
//!   fixed-width line, another keyword, a property drawer (after a heading, or first in the file), a src, example,
//!   export or comment block, nor `=verbatim=` or `~code~`)
//!   and names one node by its title or an alias (org-roam-node-from-title-or-alias: exactly, case kept) is made
//!   `[[id:X][Title]]` or `[[id:X][desc]]` (org-link-make-string). All of a save's links are one undo step.
//! - A name several nodes have is left as it is and said (org-roam's user-error, "Multiple nodes exist with title or
//!   alias"), and the note is written: org-roam's error would stop the save.
//! - The idle write (Grimacs's auto-save-visited) leaves the link the caret is inside, which is being typed; the
//!   next write after the caret leaves it makes it.
//! - Not in `.md` notes: md-roam turns org-roam's hook off there.

use crate::grimacs::{echo, st};
use crate::notelink::{link_at, link_text, LinkTo};
use crate::prelude::*;
use crate::textview::{textdoc_edits, Dialect, TextEdit};
use std::cell::Cell;

/// A roam: link found: its bytes, its title (the path, unescaped) and its description as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoamLink {
    pub start: usize,
    pub end: usize,
    pub title: String,
    pub desc: Option<String>,
}

thread_local! {
    /// a write made by the idle save (grimacscmd's tick): the caret's link left as it is
    static IDLE: Cell<bool> = const { Cell::new(false) };
}

/// `f` run as the idle save: a link the caret is inside is left for a later write.
pub(crate) fn roam_links_idle<R>(f: impl FnOnce() -> R) -> R {
    IDLE.with(|c| c.set(true));
    let r = f();
    IDLE.with(|c| c.set(false));
    r
}

/// Where `#+begin_NAME` (src, example, export or comment: the blocks whose text Org never reads for links) ends:
/// the line index of its `#+end_NAME`, when one comes before the next heading.
fn block_end(lines: &[&str], i: usize) -> Option<usize> {
    let l = lines[i].trim_start();
    let name = l.get(..8).filter(|p| p.eq_ignore_ascii_case("#+begin_")).map(|_| &l[8..])?;
    let name = name.split([' ', '\t']).next().unwrap_or("");
    if !["src", "example", "export", "comment"].iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return None;
    }
    let end = format!("#+end_{name}");
    for (k, line) in lines.iter().enumerate().skip(i + 1) {
        if heading(line) {
            return None;
        }
        let t = line.trim();
        if t.len() == end.len() && t.eq_ignore_ascii_case(&end) {
            return Some(k);
        }
    }
    None
}

fn heading(l: &str) -> bool {
    let n = l.bytes().take_while(|&c| c == b'*').count();
    n > 0 && l.as_bytes().get(n) == Some(&b' ')
}

/// Whether a line's text is read for links (org-element-context's paragraph, heading, table row, verse, caption).
fn line_has_objects(l: &str) -> bool {
    let t = l.trim_start();
    // (a comment, `#` alone or with a space; a fixed-width line)
    if t == "#" || t.starts_with("# ") || t.starts_with("#\t") || t == ":" || t.starts_with(": ") {
        return false;
    }
    if let Some(k) = t.strip_prefix("#+") {
        // (a keyword: only #+caption's value has objects, org-element-parsed-keywords)
        return k.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("caption:")) || !k.contains(':');
    }
    true
}

/// The byte ranges of a line's `=verbatim=` and `~code~` (Org's emphasis rules: a marker after the line's start, a
/// space or one of `-('"{`, its text neither starting nor ending with a space, the closing marker before the line's
/// end, a space or one of `-.,:!?;'")}\[`).
fn verbatim_spans(l: &str) -> Vec<(usize, usize)> {
    let b = l.as_bytes();
    let pre = |i: usize| i == 0 || b" \t-('\"{".contains(&b[i - 1]);
    let post = |j: usize| j + 1 >= b.len() || b" \t-.,:!?;'\")}\\[".contains(&b[j + 1]);
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let m = b[i];
        if (m == b'=' || m == b'~') && pre(i) && b.get(i + 1).is_some_and(|c| !c.is_ascii_whitespace()) {
            if let Some(j) = (i + 2..b.len()).find(|&j| b[j] == m && !b[j - 1].is_ascii_whitespace() && post(j)) {
                out.push((i, j + 1));
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// A property line (`:KEY: value` or `:KEY:`), org-property-drawer-re's.
fn property_line(l: &str) -> bool {
    let Some(r) = l.trim().strip_prefix(':') else { return false };
    r.find(':').is_some_and(|k| k > 0 && !r[..k].contains([' ', '\t']) && r[k + 1..].chars().next().is_none_or(|c| c == ' ' || c == '\t'))
}

/// A property drawer from line `i` (`:PROPERTIES:`, property lines, `:END:`): the line of its `:END:`. Org reads one
/// only right after a heading (and its planning line), or at the file's start after nothing but `#` comments.
fn property_drawer(lines: &[&str], i: usize) -> Option<usize> {
    if !lines[i].trim().eq_ignore_ascii_case(":properties:") {
        return None;
    }
    let comment = |l: &str| {
        let t = l.trim_start();
        t == "#" || t.starts_with("# ") || t.starts_with("#\t")
    };
    let planning = |l: &str| ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|k| l.trim_start().starts_with(k));
    let placed = lines[..i].iter().all(|l| comment(l))
        || (i >= 1 && heading(lines[i - 1]))
        || (i >= 2 && planning(lines[i - 1]) && heading(lines[i - 2]));
    if !placed {
        return None;
    }
    for (k, l) in lines.iter().enumerate().skip(i + 1) {
        if l.trim().eq_ignore_ascii_case(":end:") {
            return Some(k);
        }
        if !property_line(l) {
            return None;
        }
    }
    None
}

/// The roam: links of an Org text that org-roam-link-replace-all would look at, in order.
pub fn roam_links_in(text: &str) -> Vec<RoamLink> {
    let mut out = Vec::new();
    if !text.contains("[[roam:") {
        return out;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let mut at = 0;
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let start = at;
        // (a block whose text is never read for links, a property drawer: skipped whole)
        if let Some(k) = block_end(&lines, i).or_else(|| property_drawer(&lines, i)) {
            for skipped in &lines[i..=k] {
                at += skipped.len() + 1;
            }
            i = k + 1;
            continue;
        }
        at += l.len() + 1;
        i += 1;
        if !l.contains("[[roam:") || !line_has_objects(l) {
            continue;
        }
        let verb = verbatim_spans(l);
        let mut from = 0;
        while let Some(p) = l[from..].find("[[roam:").map(|p| p + from) {
            from = p + 2;
            if verb.iter().any(|&(a, b)| a <= p && p < b) {
                continue;
            }
            let Some(nl) = link_at(text, start + p + 2, Dialect::Org) else { continue };
            let LinkTo::Title(title) = nl.to else { continue };
            if nl.start != start + p || title.is_empty() {
                continue;
            }
            out.push(RoamLink { start: nl.start, end: nl.end, title, desc: nl.desc.map(|(a, b)| text[a..b].to_string()) });
            from = nl.end - start;
        }
    }
    out
}

/// The edits that make a text's roam: links id: links (end to start), given each link's title's node ids
/// (`ids[k]` for links[k]), and the titles several nodes have (left as they are).
pub fn roam_link_edits(links: &[RoamLink], ids: &[Vec<String>]) -> (Vec<TextEdit>, Vec<String>) {
    let mut edits = Vec::new();
    let mut many = Vec::new();
    for (l, ids) in links.iter().zip(ids).rev() {
        match ids.as_slice() {
            [] => {}
            [id] => {
                let desc = l.desc.as_deref().unwrap_or(&l.title);
                edits.push(TextEdit { at: l.start, del: l.end - l.start, ins: link_text(&LinkTo::Node(id.clone()), desc, Dialect::Org) });
            }
            _ => many.push(l.title.clone()),
        }
    }
    many.reverse();
    (edits, many)
}

/// Before buffer `i` (an Org note) is written: its roam: links made id: links as one undo step, the body drawn again
/// when it is in front.
pub(crate) fn roam_links_replace(a: &mut App, i: usize) {
    let idle = IDLE.with(Cell::get);
    let b = &st(a).bufs[i];
    let text = b.doc.buf.text();
    if b.doc.readonly || !text.contains("[[roam:") {
        return;
    }
    let caret = b.doc.buf.caret();
    let mut links = roam_links_in(text);
    // (the idle write: the link being typed in is left for later)
    if idle && st(a).cur == i {
        links.retain(|l| !(l.start < caret && caret < l.end));
    }
    if links.is_empty() {
        return;
    }
    let names: Vec<String> = links.iter().map(|l| l.title.clone()).collect();
    let ids = crate::roam::roam_ids_named(&names);
    let (edits, many) = roam_link_edits(&links, &ids);
    let front = a.scr == ScreenId::Grimacs && st(a).open && st(a).cur == i;
    if !edits.is_empty() && textdoc_edits(&mut st(a).bufs[i].doc, &edits, now_ms()) && front {
        crate::grimacs::paint_body(a, false, false);
    }
    if let Some(t) = many.first() {
        // TRANSLATORS: Grimacs's echo area when a note is saved with a roam: link whose title several notes have (the
        // link is left as it is; org-roam's own words). %s is the title. One line of about 1200 px at 44 px.
        echo(a, &cformat!(tr("Multiple nodes exist with title or alias \"%s\""), t));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(t: &str) -> Vec<String> {
        roam_links_in(t).into_iter().map(|l| l.title).collect()
    }

    // Where org-roam-link-replace-all finds links (org-element-context), as Emacs 31.1 with Org 9.8.7 and org-roam
    // 20260425.1623 replaced them: text, headings, tables, captions, quote blocks, drawers (a `:PROPERTIES:` that is
    // not a property drawer too); never comments, fixed-width lines, other keywords, property drawers, src, example,
    // export and comment blocks, verbatim or code.
    #[test]
    fn links_are_found_where_org_element_finds_them() {
        let t = "#+title: [[roam:K]]\n#+caption: [[roam:Cap]]\n:PROPERTIES:\n:ID: X\n:OTHER: [[roam:Prop]]\n:END:\n\
Text [[roam:A]] and [[roam:B][the b]] and =[[roam:V]]= ~[[roam:C]]~ x=[[roam:D]]\n# [[roam:Comment]]\n: [[roam:Fixed]]\n\
#+begin_src elisp\n[[roam:Src]]\n#+end_src\n#+BEGIN_EXAMPLE\n[[roam:Ex]]\n#+END_EXAMPLE\n#+begin_quote\n[[roam:Q]]\n#+end_quote\n\
| [[roam:T]] |\n* Heading [[roam:H]]\n:LOGBOOK:\n[[roam:L]]\n:END:\n#+begin_src\n* a heading ends an unclosed block\n[[roam:After]]\n\
[[Plain title]] [[id:I][d]] [[roam:]]\n";
        assert_eq!(titles(t), ["Cap", "Prop", "A", "B", "D", "Q", "T", "H", "L", "After"]);
        let l = &roam_links_in(t)[3];
        assert_eq!((&t[l.start..l.end], l.desc.as_deref()), ("[[roam:B][the b]]", Some("the b")));
        assert!(roam_links_in("no links [[id:x]]\n").is_empty());
        let d = "# comment\n:PROPERTIES:\n:ID: X\n:OTHER: [[roam:A1]]\n:END:\n* H [[roam:A]]\nSCHEDULED: <2026-12-19 Sat>\n\
:PROPERTIES:\n:OTHER: [[roam:B]]\n:END:\n* H2\n:PROPERTIES:\nnot a property [[roam:D]]\n:END:\n* H3\n\n:PROPERTIES:\n:X: [[roam:T]]\n:END:\n";
        assert_eq!(titles(d), ["A", "D", "T"]);
    }

    // The edits: [[id:X][Title]] or [[id:X][desc]] (org-link-make-string: the description trimmed, a blank one
    // left out), end to start; a title with no node left; one with several left and named.
    #[test]
    fn the_edits_are_org_roam_s() {
        let t = "[[roam:Garden plan]] [[roam:Plot][my  plot ]] [[roam:None]] [[roam:Twice]] [[roam:A\\[1\\]]] [[roam:Garden plan][ ]]";
        let links = roam_links_in(t);
        assert_eq!(links[4].title, "A[1]");
        let g = vec!["G1".to_string()];
        let ids = [g.clone(), g.clone(), vec![], vec!["X".into(), "Y".into()], vec!["Z".into()], g];
        let (edits, many) = roam_link_edits(&links, &ids);
        assert_eq!(many, ["Twice"]);
        let mut out = t.to_string();
        for e in &edits {
            out.replace_range(e.at..e.at + e.del, &e.ins);
        }
        // (a description may not end with `]`: org-link-make-string puts U+200B after it)
        assert_eq!(out, "[[id:G1][Garden plan]] [[id:G1][my  plot]] [[roam:None]] [[roam:Twice]] [[id:Z][A[1]\u{200B}]] [[id:G1]]");
    }
}
