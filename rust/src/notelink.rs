//! Links in notes' text (Rust only, Grimacs, issue #492): the link grammar of both dialects, pure (no file, no
//! screen). docs/GRIMACS.md has the forms; in short:
//!
//! - Org: bracket links `[[target][description]]` and `[[target]]`, the target escaped as Org's own writer escapes
//!   it (a run of backslashes before `[`, `]` or the target's end doubled, and a backslash before that bracket), the
//!   description written trimmed with U+200B after a closing `]` and between two (so it never holds `]]`). Targets:
//!   `id:X` a node, `roam:Title` and a target with no scheme a node by its title, `grimoire:n:<notebook>:p<page>` a
//!   notebook's page, `file:path::search` (or a path starting `/`, `./`, `../`, `~`) a file, any other scheme the web.
//! - Markdown: inline links `[description](target)` (a target with no scheme is a file's path), wiki links
//!   `[[Title]]`, and `[[id:X]]` and `[[id:X][d]]` read as Org's are.
//! - Both: bare `http://`, `https://` and `mailto:` addresses; nothing inside code (Org `=..=` and `~..~`,
//!   Markdown backticks). A paragraph inside a code block is the caller's to skip.

use crate::nav::nav_external_target;
use crate::textview::Dialect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkTo {
    /// id:X
    Node(String),
    /// grimoire:n:<nb>:p<pid>
    Page(String, u32),
    /// [[Title]] (md and org), [[roam:Title]] (org-roam's title link)
    Title(String),
    /// file:x.org::search, or a relative .md/.org path (as written: never resolved here)
    File(String, Option<String>),
    /// any other scheme: https:, mailto:, ...
    Web(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteLink {
    /// the whole link, bytes of the line given
    pub start: usize,
    pub end: usize,
    /// the target's bytes (what is collapsed away from the caret)
    pub target: (usize, usize),
    /// the description's bytes; None for [[id:X]] and [[Title]]
    pub desc: Option<(usize, usize)>,
    pub to: LinkTo,
}

/// What Org's writer puts after a description's closing `]` and between two (`]]` would end the link).
const ZWSP: char = '\u{200B}';

/// ol.el's org-link-escape: every run of backslashes followed by `[`, `]` or the string's end doubled, and a
/// backslash added before that bracket. Backslashes elsewhere stay as they are.
pub fn org_link_escape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len() + 4);
    let mut i = 0;
    while i < b.len() {
        let j = i + b[i..].iter().take_while(|&&c| c == b'\\').count();
        let run = &b[i..j];
        match b.get(j) {
            None => {
                out.extend_from_slice(run);
                out.extend_from_slice(run);
                i = j;
            }
            Some(&c @ (b'[' | b']')) => {
                out.extend_from_slice(run);
                out.extend_from_slice(run);
                out.push(b'\\');
                out.push(c);
                i = j + 1;
            }
            Some(&c) => {
                out.extend_from_slice(run);
                out.push(c);
                i = j + 1;
            }
        }
    }
    // (only ASCII was added, and every other byte copied in order)
    String::from_utf8(out).unwrap_or_default()
}

/// ol.el's org-link-unescape: a run of backslashes before `[`, `]` or the string's end halved (org-link-escape
/// undone); backslashes elsewhere kept.
pub fn org_link_unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'\\' {
            out.push(b[i]);
            i += 1;
            continue;
        }
        let j = i + b[i..].iter().take_while(|&&c| c == b'\\').count();
        let n = j - i;
        let keep = if matches!(b.get(j), None | Some(b'[' | b']')) { n / 2 } else { n };
        out.extend(std::iter::repeat_n(b'\\', keep));
        i = j;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// org-trim: spaces, tabs and line breaks taken from both ends.
fn org_trim(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
}

/// The description as org-link-make-string writes it: trimmed, a trailing `]` and each `]]` guarded with U+200B.
/// None when blank after trimming.
pub fn org_desc_escape(s: &str) -> Option<String> {
    let t = org_trim(s);
    if t.is_empty() {
        return None;
    }
    // (as ol.el does it: the trailing `]` first, then every `]]`, left to right and not overlapping)
    let mut d = t.to_string();
    if d.ends_with(']') {
        d.push(ZWSP);
    }
    let mut out = String::with_capacity(d.len() + 6);
    let mut it = d.chars().peekable();
    while let Some(c) = it.next() {
        out.push(c);
        if c == ']' && it.peek() == Some(&']') {
            out.push(ZWSP);
            out.push(it.next().unwrap_or(']'));
        }
    }
    Some(out)
}

/// org-link-make-string: `[[link]]`, or `[[link][description]]` with a description not blank.
fn org_make(link: &str, desc: &str) -> String {
    match org_desc_escape(desc) {
        Some(d) => format!("[[{}][{d}]]", org_link_escape(link)),
        None => format!("[[{}]]", org_link_escape(link)),
    }
}

/// The target string a LinkTo is followed by, the form grimacs_open_target takes: "id:X", "roam:<Title>",
/// "grimoire:n:<nb>:p<pid>", "file:<path as written>[::search]", the URL.
pub fn link_target(to: &LinkTo) -> String {
    match to {
        LinkTo::Node(id) => format!("id:{id}"),
        LinkTo::Page(nb, pid) => format!("grimoire:n:{nb}:p{pid}"),
        LinkTo::Title(t) => format!("roam:{t}"),
        LinkTo::File(p, None) => format!("file:{p}"),
        LinkTo::File(p, Some(s)) => format!("file:{p}::{s}"),
        LinkTo::Web(u) => u.clone(),
    }
}

/// The link written for a dialect (org-link-make-string's escaping, the description trimmed and left out when
/// blank), escaped. Page targets are `grimoire:n:<nb>:p<pid>`. Markdown writes `[description](target)` (its `[` and
/// `]` backslash-escaped; a blank one becomes the title, or the target), a file without a search as its bare path,
/// and a title as a wiki link `[[Title]]`.
pub fn link_text(to: &LinkTo, desc: &str, d: Dialect) -> String {
    if d == Dialect::Org {
        return org_make(&link_target(to), desc);
    }
    let target = match to {
        LinkTo::Title(t) => return format!("[[{t}]]"),
        LinkTo::File(p, None) => p.clone(),
        _ => link_target(to),
    };
    let t = org_trim(desc);
    let shown = if !t.is_empty() {
        t.to_string()
    } else {
        match to {
            LinkTo::Node(id) => id.clone(),
            LinkTo::File(p, _) => p.clone(),
            _ => target.clone(),
        }
    };
    let mut esc = String::with_capacity(shown.len() + 4);
    for c in shown.chars() {
        if c == '[' || c == ']' {
            esc.push('\\');
        }
        esc.push(c);
    }
    format!("[{esc}]({target})")
}

/// Whether `t` starts with a URL scheme: a letter, then at least one more letter, digit, `+`, `.` or `-`, a colon,
/// and right after it something that is not white space ("https://x", "mailto:a@b"; not "Note: a title", not a
/// drive's "C:").
fn has_scheme(t: &str) -> bool {
    let b = t.as_bytes();
    let Some(c) = t.find(':') else { return false };
    c >= 2
        && b[0].is_ascii_alphabetic()
        && b[1..c].iter().all(|&x| x.is_ascii_alphanumeric() || matches!(x, b'+' | b'.' | b'-'))
        && b.get(c + 1).is_some_and(|x| !x.is_ascii_whitespace())
}

/// A path and its `::search`.
fn file_of(p: &str) -> LinkTo {
    match p.split_once("::") {
        Some((path, s)) => LinkTo::File(path.to_string(), Some(s.to_string())),
        None => LinkTo::File(p.to_string(), None),
    }
}

/// What a target (unescaped) links to. `bracket`: a bracket link's (Org's, or a wiki link), where a target with no
/// scheme is a title unless it is a path; else Markdown's inline link, where it is a file's path.
fn classify(t: &str, bracket: bool) -> LinkTo {
    if let Some(x) = t.strip_prefix("id:") {
        return LinkTo::Node(x.to_string());
    }
    if let Some(x) = t.strip_prefix("roam:") {
        return LinkTo::Title(x.to_string());
    }
    if let Some(x) = t.strip_prefix("file:") {
        return file_of(x);
    }
    if let Some((nb, pid)) = t.strip_prefix("grimoire:").and_then(nav_external_target) {
        return LinkTo::Page(nb.to_string(), pid);
    }
    if has_scheme(t) {
        return LinkTo::Web(t.to_string());
    }
    if !bracket {
        return LinkTo::File(t.to_string(), None);
    }
    if t.starts_with('/') || t.starts_with("./") || t.starts_with("../") || t.starts_with('~') {
        return file_of(t);
    }
    LinkTo::Title(t.to_string())
}

/// A bracket link starting at `i` (`[[`): its end, its target's bytes and its description's. `escapes`: Org's, where
/// an odd run of backslashes before a bracket makes it part of the target; a wiki link's target holds no bracket.
fn bracket_at(b: &[u8], i: usize, escapes: bool) -> Option<(usize, (usize, usize), Option<(usize, usize)>)> {
    if b.get(i) != Some(&b'[') || b.get(i + 1) != Some(&b'[') {
        return None;
    }
    let t0 = i + 2;
    let mut j = t0;
    loop {
        match *b.get(j)? {
            b'\\' if escapes => {
                let k = j + b[j..].iter().take_while(|&&c| c == b'\\').count();
                j = if matches!(b.get(k), Some(b'[' | b']')) && (k - j) % 2 == 1 { k + 1 } else { k };
            }
            b'[' => return None,
            b']' => break,
            _ => j += 1,
        }
    }
    if j == t0 {
        return None;
    }
    match *b.get(j + 1)? {
        b']' => Some((j + 2, (t0, j), None)),
        b'[' => {
            // (the description: at least one byte, up to the first `]]` after it)
            let d0 = j + 2;
            let d1 = (d0 + 1..b.len().saturating_sub(1)).find(|&p| b[p] == b']' && b[p + 1] == b']')?;
            Some((d1 + 2, (t0, j), Some((d0, d1))))
        }
        _ => None,
    }
}

/// A Markdown inline link starting at `i` (`[`): its end, its target's bytes and its description's (None when
/// empty). The description holds balanced brackets and backslash escapes; the target no white space, balanced
/// parentheses.
fn md_inline_at(b: &[u8], i: usize) -> Option<(usize, (usize, usize), Option<(usize, usize)>)> {
    if b.get(i) != Some(&b'[') {
        return None;
    }
    let mut j = i + 1;
    let mut depth = 0;
    loop {
        match *b.get(j)? {
            b'\\' if b.get(j + 1).is_some_and(|c| c.is_ascii_punctuation()) => j += 2,
            b'[' => {
                depth += 1;
                j += 1;
            }
            b']' if depth == 0 => break,
            b']' => {
                depth -= 1;
                j += 1;
            }
            _ => j += 1,
        }
    }
    if b.get(j + 1) != Some(&b'(') {
        return None;
    }
    let t0 = j + 2;
    let mut k = t0;
    let mut paren = 0;
    loop {
        match *b.get(k)? {
            b'\\' if b.get(k + 1).is_some_and(|c| c.is_ascii_punctuation()) => k += 2,
            b'(' => {
                paren += 1;
                k += 1;
            }
            b')' if paren == 0 => break,
            b')' => {
                paren -= 1;
                k += 1;
            }
            c if c.is_ascii_whitespace() => return None,
            _ => k += 1,
        }
    }
    if k == t0 {
        return None;
    }
    let desc = (j > i + 1).then_some((i + 1, j));
    Some((k + 1, (t0, k), desc))
}

/// Org's verbatim or code span (`=..=`, `~..~`) starting at `i`: its end. As Org's emphasis rules have it: the
/// marker at the line's start or after white space or one of `-('"{`, not followed by white space; the closing marker
/// after something that is not white space, at the line's end or before white space or one of `-.,:!?;'")}\[`.
fn org_code_at(b: &[u8], i: usize) -> Option<usize> {
    let m = *b.get(i)?;
    if m != b'=' && m != b'~' {
        return None;
    }
    if i > 0 && !(b[i - 1].is_ascii_whitespace() || b"-('\"{".contains(&b[i - 1])) {
        return None;
    }
    if b.get(i + 1).is_none_or(|c| c.is_ascii_whitespace()) {
        return None;
    }
    (i + 2..b.len()).find(|&k| b[k] == m && !b[k - 1].is_ascii_whitespace() && b.get(k + 1).is_none_or(|&c| c.is_ascii_whitespace() || b"-.,:!?;'\")}\\[".contains(&c))).map(|k| k + 1)
}

/// A Markdown code span starting at `i` (a run of backticks): its end, at the next run of as many. A run with none
/// after it is no span (None: its backticks are plain text).
fn md_code_at(b: &[u8], i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'`') || (i > 0 && b[i - 1] == b'`') {
        return None;
    }
    let n = b[i..].iter().take_while(|&&c| c == b'`').count();
    let mut k = i + n;
    while k < b.len() {
        if b[k] == b'`' {
            let r = b[k..].iter().take_while(|&&c| c == b'`').count();
            if r == n {
                return Some(k + r);
            }
            k += r;
        } else {
            k += 1;
        }
    }
    None
}

/// A bare web address starting at `i` (`http://`, `https://` or `mailto:`, not inside a word): its end, before white
/// space, `<`, `>`, `"`, a bracket, and the punctuation that ends a sentence (a `)` only when it closes no `(` of
/// the address).
fn bare_at(line: &str, i: usize) -> Option<usize> {
    let b = line.as_bytes();
    let rest = &line[i..];
    let head = ["https://", "http://", "mailto:"].into_iter().find(|h| rest.starts_with(h))?;
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        return None;
    }
    let mut e = i + rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '[' | ']')).unwrap_or(rest.len());
    loop {
        let last = b[e - 1];
        let unbalanced = || b[i..e].iter().filter(|&&c| c == b')').count() > b[i..e].iter().filter(|&&c| c == b'(').count();
        if matches!(last, b'.' | b',' | b';' | b':' | b'!' | b'?' | b'\'' | b'"') || (last == b')' && unbalanced()) {
            e -= 1;
        } else {
            break;
        }
    }
    (e > i + head.len()).then_some(e)
}

/// The links of one paragraph (no '\n'), left to right, not overlapping, none inside a code span
/// (Org =..= and ~..~, Md backticks). The caller skips paragraphs inside code blocks.
pub fn links_in_line(line: &str, d: Dialect) -> Vec<NoteLink> {
    let b = line.as_bytes();
    let org = d == Dialect::Org;
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'[' {
            let found = bracket_at(b, i, org).map(|f| (f, true)).or_else(|| if org { None } else { md_inline_at(b, i).filter(|_| i == 0 || b[i - 1] != b'!').map(|f| (f, false)) });
            if let Some(((end, (t0, t1), desc), bracket)) = found {
                let raw = &line[t0..t1];
                let to = if org { classify(&org_link_unescape(raw), true) } else { classify(raw, bracket) };
                out.push(NoteLink { start: i, end, target: (t0, t1), desc, to });
                i = end;
                continue;
            }
        }
        let code = if org { org_code_at(b, i) } else { md_code_at(b, i) };
        if let Some(end) = code {
            i = end;
            continue;
        }
        if !org && c == b'\\' && b.get(i + 1).is_some_and(|c| c.is_ascii_punctuation()) {
            i += 2;
            continue;
        }
        if !org && c == b'`' {
            // (a run of backticks no span closes: plain text, all of it)
            i += b[i..].iter().take_while(|&&c| c == b'`').count();
            continue;
        }
        if let Some(end) = bare_at(line, i).filter(|_| matches!(c, b'h' | b'm')) {
            out.push(NoteLink { start: i, end, target: (i, end), desc: None, to: LinkTo::Web(line[i..end].to_string()) });
            i = end;
            continue;
        }
        i += 1;
        while i < b.len() && !line.is_char_boundary(i) {
            i += 1;
        }
    }
    out
}

/// The link around byte `at` of `text` (its paragraph read with links_in_line), offsets in `text`'s terms.
pub fn link_at(text: &str, at: usize, d: Dialect) -> Option<NoteLink> {
    if at > text.len() || !text.is_char_boundary(at) {
        return None;
    }
    let ps = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let pe = text[at..].find('\n').map_or(text.len(), |i| at + i);
    let rel = at - ps;
    let l = links_in_line(&text[ps..pe], d).into_iter().find(|l| l.start <= rel && rel < l.end)?;
    Some(NoteLink { start: l.start + ps, end: l.end + ps, target: (l.target.0 + ps, l.target.1 + ps), desc: l.desc.map(|(a, b)| (a + ps, b + ps)), to: l.to })
}

#[cfg(test)]
mod tests {
    use super::*;
    use Dialect::{Md, Org};

    const Z: &str = "\u{200B}";

    fn one(line: &str, d: Dialect) -> NoteLink {
        let l = links_in_line(line, d);
        assert_eq!(l.len(), 1, "{line:?}: {l:?}");
        l.into_iter().next().unwrap()
    }

    fn part(line: &str, r: (usize, usize)) -> &str {
        &line[r.0..r.1]
    }

    // Org's escaping, from Emacs's own ol.el (Org 9.8.7): a run of backslashes before a bracket or the end doubled,
    // a backslash put before the bracket; a backslash anywhere else kept.
    #[test]
    fn org_escape_goldens() {
        assert_eq!(org_link_escape("a\\b"), "a\\b");
        assert_eq!(org_link_escape("file:x\\"), "file:x\\\\");
        assert_eq!(org_link_escape("file:a\\[b"), "file:a\\\\\\[b");
        assert_eq!(org_link_escape("file:a[b]c"), "file:a\\[b\\]c");
        assert_eq!(org_link_escape("id:F1E2D3C4"), "id:F1E2D3C4");
        assert_eq!(org_link_escape(""), "");
        assert_eq!(org_link_escape("é[ü]"), "é\\[ü\\]");
    }

    // Unescaping halves a run before a bracket or the end, and gives back whatever was escaped.
    #[test]
    fn org_unescape_round_trips() {
        assert_eq!(org_link_unescape("file:a\\\\\\[b"), "file:a\\[b");
        assert_eq!(org_link_unescape("file:x\\\\"), "file:x\\");
        assert_eq!(org_link_unescape("a\\b"), "a\\b");
        assert_eq!(org_link_unescape("\\[x\\]"), "[x]");
        for s in ["", "a", "\\", "\\\\", "[", "]]", "a\\[b", "a\\\\]b\\", "x\\\\\\", "\\b\\[\\\\]", "ブ\\[ラ]"] {
            assert_eq!(org_link_unescape(&org_link_escape(s)), s, "{s:?}");
        }
    }

    // The description as org-link-make-string writes it: trimmed (spaces, tabs, line breaks), none when blank, and
    // guarded with U+200B after a closing `]` and between two.
    #[test]
    fn org_description_goldens() {
        assert_eq!(org_desc_escape("  Waves "), Some("Waves".into()));
        assert_eq!(org_desc_escape(" \t\n "), None);
        assert_eq!(org_desc_escape(""), None);
        assert_eq!(org_desc_escape("x]]y]"), Some(format!("x]{Z}]y]{Z}")));
        assert_eq!(org_desc_escape("a]"), Some(format!("a]{Z}")));
        assert_eq!(org_desc_escape("[a] b"), Some("[a] b".into()));
    }

    // link_text in Org is org-link-make-string: the goldens from Emacs.
    #[test]
    fn org_link_text_goldens() {
        let node = LinkTo::Node("ABC".into());
        assert_eq!(link_text(&node, "  Waves ", Org), "[[id:ABC][Waves]]");
        assert_eq!(link_text(&node, "   ", Org), "[[id:ABC]]");
        assert_eq!(link_text(&LinkTo::File("x\\".into(), None), "d", Org), "[[file:x\\\\][d]]");
        assert_eq!(link_text(&LinkTo::File("a\\[b".into(), None), "d", Org), "[[file:a\\\\\\[b][d]]");
        assert_eq!(link_text(&LinkTo::File("a[b]c".into(), None), "x]]y]", Org), format!("[[file:a\\[b\\]c][x]{Z}]y]{Z}]]"));
        assert_eq!(link_text(&LinkTo::Page("0a1b2c3d".into(), 12), "Physics / Waves", Org), "[[grimoire:n:0a1b2c3d:p12][Physics / Waves]]");
        assert_eq!(link_text(&LinkTo::Title("Waves".into()), "", Org), "[[roam:Waves]]");
        assert_eq!(link_text(&LinkTo::File("x.org".into(), Some("12".into())), "d", Org), "[[file:x.org::12][d]]");
    }

    // Org's id links, with and without a description: the whole, the target and the description's bytes.
    #[test]
    fn org_id_links() {
        let line = "See [[id:F1E2-D3][Oscillations]] and [[id:AB12]].";
        let l = links_in_line(line, Org);
        assert_eq!(l.len(), 2);
        assert_eq!(part(line, (l[0].start, l[0].end)), "[[id:F1E2-D3][Oscillations]]");
        assert_eq!(part(line, l[0].target), "id:F1E2-D3");
        assert_eq!(l[0].desc.map(|r| part(line, r)), Some("Oscillations"));
        assert_eq!(l[0].to, LinkTo::Node("F1E2-D3".into()));
        assert_eq!(part(line, (l[1].start, l[1].end)), "[[id:AB12]]");
        assert_eq!((l[1].desc, l[1].to.clone()), (None, LinkTo::Node("AB12".into())));
    }

    // Org's title links: org-roam's `roam:` and a target with no scheme; a title with a colon and a space is a title.
    #[test]
    fn org_title_links() {
        assert_eq!(one("[[roam:Standing waves]]", Org).to, LinkTo::Title("Standing waves".into()));
        assert_eq!(one("x [[Standing waves]] y", Org).to, LinkTo::Title("Standing waves".into()));
        assert_eq!(one("[[Note: the first]]", Org).to, LinkTo::Title("Note: the first".into()));
        let l = one("[[roam:Waves][the waves]]", Org);
        assert_eq!((l.to, l.desc.is_some()), (LinkTo::Title("Waves".into()), true));
    }

    // Org's file links: the path and its search (a line or a heading), and a path with no `file:`.
    #[test]
    fn org_file_links() {
        let line = "[[file:x.org::12][line twelve]]";
        let l = one(line, Org);
        assert_eq!(l.to, LinkTo::File("x.org".into(), Some("12".into())));
        assert_eq!(part(line, l.target), "file:x.org::12");
        assert_eq!(one("[[file:posts/a b.org::*Intro]]", Org).to, LinkTo::File("posts/a b.org".into(), Some("*Intro".into())));
        assert_eq!(one("[[file:../b.org]]", Org).to, LinkTo::File("../b.org".into(), None));
        assert_eq!(one("[[./b.org][b]]", Org).to, LinkTo::File("./b.org".into(), None));
        assert_eq!(one("[[~/notes/x.org]]", Org).to, LinkTo::File("~/notes/x.org".into(), None));
        // an escaped target is read unescaped
        assert_eq!(one("[[file:a\\[b\\]c][d]]", Org).to, LinkTo::File("a[b]c".into(), None));
        assert_eq!(one("[[file:x\\\\][d]]", Org).to, LinkTo::File("x\\".into(), None));
    }

    // A notebook's page (`grimoire:n:<nb>:p<pid>`, the address links.ini uses between notebooks) and the web.
    #[test]
    fn org_page_and_web_links() {
        assert_eq!(one("[[grimoire:n:0a1b2c3d:p12][Physics / Waves]]", Org).to, LinkTo::Page("0a1b2c3d".into(), 12));
        // (not an address nav_external_target takes: page 0, no page, a bad id; then just another scheme)
        for t in ["grimoire:n:0a1b:p0", "grimoire:n:0a1b", "grimoire:n:a/b:p3"] {
            assert_eq!(one(&format!("[[{t}]]"), Org).to, LinkTo::Web(t.into()), "{t}");
        }
        assert_eq!(one("[[https://orgmode.org/manual][the manual]]", Org).to, LinkTo::Web("https://orgmode.org/manual".into()));
        assert_eq!(one("[[mailto:a@b.c]]", Org).to, LinkTo::Web("mailto:a@b.c".into()));
    }

    // Org: no link inside `=..=` or `~..~`; a `=` that opens no span hides nothing; a span inside a description does
    // not stop the link.
    #[test]
    fn org_code_spans_hide_links() {
        assert!(links_in_line("=[[id:X]]= and ~[[id:Y]]~", Org).is_empty());
        assert!(links_in_line("a =code [[id:X]] here= b", Org).is_empty());
        assert_eq!(links_in_line("a=b [[id:X]] c=d", Org).len(), 1);
        assert_eq!(links_in_line("= [[id:X]] =", Org).len(), 1);
        assert_eq!(one("[[id:X][a =b= c]]", Org).to, LinkTo::Node("X".into()));
        // (a closing marker needs something after it that ends a word)
        assert_eq!(links_in_line("=a [[id:X]] b=c", Org).len(), 1);
    }

    // Not links: an unclosed bracket, a bracket in an Org target, an empty target, a description never closed.
    #[test]
    fn broken_brackets_are_no_links() {
        for line in ["[[id:X", "[[id:X]", "[[a[b]]", "[[]]", "[[id:X][desc", "[[id:X][]]", "[id:X]"] {
            assert!(links_in_line(line, Org).is_empty(), "{line:?}");
        }
        // (a description that is one `]`: the first `]]` after its first byte ends it)
        assert_eq!(one("[[id:X][]]]]", Org).desc.map(|r| part("[[id:X][]]]]", r)), Some("]"));
    }

    // Markdown's inline links: md-roam's `[Title](id:X)`, a page, a relative file and the web.
    #[test]
    fn md_inline_links() {
        let line = "See [Oscillations](id:F1E2) now";
        let l = one(line, Md);
        assert_eq!(part(line, (l.start, l.end)), "[Oscillations](id:F1E2)");
        assert_eq!(part(line, l.target), "id:F1E2");
        assert_eq!(l.desc.map(|r| part(line, r)), Some("Oscillations"));
        assert_eq!(l.to, LinkTo::Node("F1E2".into()));
        assert_eq!(one("[P / W](grimoire:n:0a1b:p7)", Md).to, LinkTo::Page("0a1b".into(), 7));
        assert_eq!(one("[b](posts/b.md)", Md).to, LinkTo::File("posts/b.md".into(), None));
        assert_eq!(one("[b](file:b.org::3)", Md).to, LinkTo::File("b.org".into(), Some("3".into())));
        assert_eq!(one("[w](https://en.wikipedia.org/wiki/Wave_(physics))", Md).to, LinkTo::Web("https://en.wikipedia.org/wiki/Wave_(physics)".into()));
        assert_eq!(one("[](x.md)", Md).desc, None);
    }

    // Markdown's wiki links and the Org forms it reads: `[[Title]]`, `[[id:X]]`, `[[id:X][T]]`, `[[roam:T]]`.
    #[test]
    fn md_bracket_links() {
        assert_eq!(one("[[Standing waves]]", Md).to, LinkTo::Title("Standing waves".into()));
        assert_eq!(one("[[id:AB12]]", Md).to, LinkTo::Node("AB12".into()));
        let line = "[[id:AB12][Waves]]";
        let l = one(line, Md);
        assert_eq!((l.to, l.desc.map(|r| part(line, r))), (LinkTo::Node("AB12".into()), Some("Waves")));
        assert_eq!(one("[[roam:Waves]]", Md).to, LinkTo::Title("Waves".into()));
        // (no escapes in a wiki link: its backslash is its title's)
        assert_eq!(one("[[a\\b]]", Md).to, LinkTo::Title("a\\b".into()));
    }

    // Markdown: no link inside backticks (as long a run closes the span), an escaped bracket starts none, and an
    // image is no link; a backtick run no span closes is plain text.
    #[test]
    fn md_code_and_escapes_hide_links() {
        assert!(links_in_line("`[a](id:X)` and ``x [[T]] ` y``", Md).is_empty());
        assert!(links_in_line("\\[not](id:X) and ![pic](p.png)", Md).is_empty());
        assert_eq!(links_in_line("a ` b [c](id:X)", Md).len(), 1);
        assert_eq!(links_in_line("``code`` then [[T]]", Md).len(), 1);
        // (white space in an inline target: not a link)
        assert!(links_in_line("[a](x y)", Md).is_empty());
    }

    // Bare web addresses in both dialects: inside a word they are not, and a sentence's last punctuation is not
    // theirs (a closing parenthesis only when they hold an opening one).
    #[test]
    fn bare_addresses() {
        for d in [Org, Md] {
            let line = "Read https://orgmode.org/manual. (see http://x.org/a_(b)) or mailto:a@b.c, xhttps://no";
            let l = links_in_line(line, d);
            let urls: Vec<&str> = l.iter().map(|l| part(line, (l.start, l.end))).collect();
            assert_eq!(urls, ["https://orgmode.org/manual", "http://x.org/a_(b)", "mailto:a@b.c"], "{d:?}");
            assert!(l.iter().all(|l| l.desc.is_none() && matches!(l.to, LinkTo::Web(_))));
        }
        assert!(links_in_line("https:// alone", Org).is_empty());
    }

    // Several links on a line come left to right and never overlap; a bracket link's target is never read again as
    // a bare address.
    #[test]
    fn links_come_in_order() {
        let line = "[[https://a.org][A]] then [b](id:B) and [[C]] then é https://d.org";
        let l = links_in_line(line, Md);
        assert_eq!(l.len(), 4);
        assert!(l.windows(2).all(|w| w[0].end <= w[1].start));
        assert_eq!(l[0].to, LinkTo::Web("https://a.org".into()));
        assert_eq!(l[3].to, LinkTo::Web("https://d.org".into()));
    }

    // link_at: the link around a byte of a text of several paragraphs, in the text's terms; none at its end or
    // outside every link.
    #[test]
    fn link_at_offsets() {
        let text = "* Head\nSee [[id:X][Waves]] here\nand [[roam:T]]";
        let at = text.find("Waves").unwrap();
        let l = link_at(text, at, Org).unwrap();
        assert_eq!(&text[l.start..l.end], "[[id:X][Waves]]");
        assert_eq!(&text[l.target.0..l.target.1], "id:X");
        assert_eq!(l.desc.map(|(a, b)| &text[a..b]), Some("Waves"));
        assert_eq!(link_at(text, l.start, Org).map(|x| x.start), Some(l.start));
        assert!(link_at(text, l.end, Org).is_none());
        assert!(link_at(text, 2, Org).is_none());
        let last = link_at(text, text.len() - 3, Org).unwrap();
        assert_eq!(last.to, LinkTo::Title("T".into()));
        assert!(link_at(text, text.len(), Org).is_none());
        assert!(link_at(text, text.len() + 5, Org).is_none());
        let md = "x\n[Waves](id:X)";
        assert_eq!(link_at(md, 4, Md).map(|l| (l.start, l.end)), Some((2, md.len())));
    }

    // A description Org's writer guarded (a `]` before U+200B) reads back whole, its link's end the real `]]`; one
    // with a raw `]]` in it ends there, as Org reads it.
    #[test]
    fn guarded_descriptions_read_back() {
        let line = link_text(&LinkTo::Node("X".into()), "x]]y]", Org);
        let l = one(&line, Org);
        assert_eq!((l.start, l.end), (0, line.len()));
        assert_eq!(l.desc.map(|r| part(&line, r)), Some(format!("x]{Z}]y]{Z}").as_str()));
        let raw = "[[id:X][a]]b]] c";
        let l = one(raw, Org);
        assert_eq!((part(raw, (l.start, l.end)), l.desc.map(|r| part(raw, r))), ("[[id:X][a]]", Some("a")));
    }

    // What each target is followed by.
    #[test]
    fn link_targets() {
        assert_eq!(link_target(&LinkTo::Node("X".into())), "id:X");
        assert_eq!(link_target(&LinkTo::Title("Standing waves".into())), "roam:Standing waves");
        assert_eq!(link_target(&LinkTo::Page("0a1b".into(), 7)), "grimoire:n:0a1b:p7");
        assert_eq!(link_target(&LinkTo::File("x.org".into(), None)), "file:x.org");
        assert_eq!(link_target(&LinkTo::File("x.org".into(), Some("*Intro".into()))), "file:x.org::*Intro");
        assert_eq!(link_target(&LinkTo::Web("https://a.org".into())), "https://a.org");
        // and a page's address is nav's
        let t = link_target(&LinkTo::Page("0a1b".into(), 7));
        assert_eq!(nav_external_target(t.strip_prefix("grimoire:").unwrap()), Some(("0a1b", 7)));
    }

    // Markdown's written links: `[Title](id:X)`, its brackets escaped, a blank description the target's own name.
    #[test]
    fn md_link_text() {
        let node = LinkTo::Node("F1E2".into());
        assert_eq!(link_text(&node, " Waves ", Md), "[Waves](id:F1E2)");
        assert_eq!(link_text(&node, "a [b] c", Md), "[a \\[b\\] c](id:F1E2)");
        assert_eq!(link_text(&node, "", Md), "[F1E2](id:F1E2)");
        assert_eq!(link_text(&LinkTo::Title("Waves".into()), "x", Md), "[[Waves]]");
        assert_eq!(link_text(&LinkTo::File("b.md".into(), None), "", Md), "[b.md](b.md)");
        assert_eq!(link_text(&LinkTo::Page("0a1b".into(), 7), "P / W", Md), "[P / W](grimoire:n:0a1b:p7)");
        let line = link_text(&node, "a [b] c", Md);
        assert_eq!(one(&line, Md).desc.map(|r| part(&line, r)), Some("a \\[b\\] c"));
    }

    // Written, then read: every kind of target gives back the same LinkTo in both dialects, and the description
    // written is the description read.
    #[test]
    fn written_links_read_back() {
        let tos = [
            LinkTo::Node("F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9".into()),
            LinkTo::Node("20261212T120000".into()),
            LinkTo::Page("0a1b2c3d".into(), 4_000_000_000),
            LinkTo::Title("Standing waves".into()),
            LinkTo::File("posts/b.org".into(), None),
            LinkTo::File("a[b]c\\".into(), Some("*Intro".into())),
            LinkTo::File("x.md".into(), Some("12".into())),
            LinkTo::Web("https://orgmode.org/manual".into()),
        ];
        for to in &tos {
            for d in [Org, Md] {
                if d == Md && matches!(to, LinkTo::File(p, _) if p.contains('[')) {
                    continue; // (a Markdown target holds no brackets)
                }
                let line = format!("before {} after", link_text(to, " The note ", d));
                let l = one(&line, d);
                assert_eq!(&l.to, to, "{line}");
                if !matches!((to, d), (LinkTo::Title(_), Md)) {
                    assert_eq!(l.desc.map(|r| part(&line, r)), Some("The note"), "{line}");
                }
            }
        }
    }
}
