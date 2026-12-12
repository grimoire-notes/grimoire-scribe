//! A note's nodes, todos and links read from its `.org` or `.md` text; its edits; the templates of new nodes; and
//! the generated buffers' texts (Rust only, Grimacs, issue #492; docs/GRIMACS.md section 4). Pure: text in, values
//! and TextEdits out. Never an AST rewrite: an edit replaces the bytes it changes and nothing else.
//!
//! `.org`, as org-roam reads it (org-roam-db.el; checked against org-roam in Emacs batch, tools/roam_emacs_check.sh):
//! - A heading is a line of `*`s and a space. A block (`#+begin_X` .. `#+end_X`, any case, indented or not) counts
//!   only when its end comes before the next heading; src, example, export and comment blocks are verbatim.
//! - The file's node is a property drawer before the first heading (only blank lines and `#` comment lines before
//!   it) holding `:ID:`; a heading's node is a drawer right after its heading line, or after its planning line. A
//!   drawer holds property lines only. `:ROAM_EXCLUDE:` (any value but `nil`) makes it no node. `KEY+` lines add to
//!   KEY. A heading with no title is no node.
//! - Titles: the file's is every `#+title:` joined by a space (none: the path without its extension); a heading's is
//!   its text without TODO keyword, priority and tags. Links in titles read as their descriptions.
//! - Aliases and refs as split-string-and-unquote splits them. Tags: `#+filetags:` for the file's node; a heading's
//!   own, its ancestors' and the file's for a heading's node.
//! - TODO keywords: the file's `#+TODO:`, `#+SEQ_TODO:` and `#+TYP_TODO:` lines, or TODO and DONE when it has none
//!   (a file's lines replace the defaults, as Org's do).
//! - Links (crate::notelink) everywhere but verbatim blocks, `#` comment lines, `:` fixed-width lines, `=..=` and
//!   `~..~`, `:ROAM_REFS:` and `#+transclude:`. A link's node is the nearest enclosing one; outside any it counts for
//!   nothing.
//!
//! `.md`, as md-roam reads it (md-roam.el, the commit docs/GRIMACS.md names): front matter between a first line
//! `---` and the next `---`; `id:`, `title:` (none: the path without its extension, as for `.org`),
//! `roam_aliases: ["a", "b"]`, `roam_refs:`; tags are `#tag` and `@tag` tokens in the front matter (but on the
//! roam_refs line) and `tags: [a, b]`. One node per file. Links outside fenced code; `[[name]]` is a title link.

use crate::notelink::{link_text, links_in_line, LinkTo};
use crate::roam::{NewNode, RoamErr, RoamKey, RoamNode, RoamTodo, Template, ROAM_PREVIEW_MAX};
use crate::roamid::is_alnum;
use crate::textview::{Dialect, TextEdit};

/// A link as the index keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileLink {
    /// where the link starts in the file's text
    pub pos: usize,
    /// `n` a node, `p` a notebook's page, `t` a title, `f` a file, `w` the web
    pub kind: u8,
    /// the node the link is in (None: outside any node)
    pub src: Option<String>,
    /// `n`: the id; `p`: `n:<nb>:p<pid>`; `t`: the title; `f`: the path and its `::search`; `w`: the address
    pub target: String,
}

/// A file's text read: its title, its nodes (the file's first, then its headings' in order), links and TODOs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parsed {
    pub title: String,
    pub nodes: Vec<RoamNode>,
    pub links: Vec<FileLink>,
    pub todos: Vec<RoamTodo>,
}

/// The most lines of a backlink's preview.
pub const PREVIEW_LINES: usize = 12;

// ---- lines ----

/// A line of a text: its content's bytes (without `\n` or `\r\n`) and where the next line starts.
#[derive(Clone, Copy, Debug)]
struct Ln {
    at: usize,
    end: usize,
    next: usize,
}

/// The text's lines. A final line break opens no line after it.
fn split_lines(t: &str) -> Vec<Ln> {
    let b = t.as_bytes();
    let mut out = Vec::new();
    // (a byte order mark is no part of the first line, as Emacs reads it)
    let mut at = if t.starts_with('\u{feff}') { 3 } else { 0 };
    while at < b.len() {
        let nl = b[at..].iter().position(|&c| c == b'\n').map(|i| at + i);
        let (end, next) = match nl {
            Some(i) if i > at && b[i - 1] == b'\r' => (i - 1, i + 1),
            Some(i) => (i, i + 1),
            None => (b.len(), b.len()),
        };
        out.push(Ln { at, end, next });
        at = next;
    }
    out
}

/// The line break the text writes: `\r\n` when it has one, else `\n`.
fn nl_of(t: &str) -> &'static str {
    if t.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

fn blank(s: &str) -> bool {
    s.chars().all(|c| c == ' ' || c == '\t')
}

/// `s` without spaces and tabs at its start.
fn lead(s: &str) -> &str {
    s.trim_start_matches([' ', '\t'])
}

fn indent_of(s: &str) -> &str {
    &s[..s.len() - lead(s).len()]
}

/// A `#` comment line (`#` alone, or `#` and a space), indented or not.
fn is_comment(s: &str) -> bool {
    let l = lead(s);
    l == "#" || l.starts_with("# ")
}

/// A fixed-width line (`:` alone, or `:` and a space).
fn is_fixed(s: &str) -> bool {
    let l = lead(s);
    l == ":" || l.starts_with(": ")
}

/// An Org keyword line `#+KEY: value` (the key up to the first `:`, no white space in it): the key and the value,
/// trimmed.
fn keyword(s: &str) -> Option<(&str, &str)> {
    let l = lead(s).strip_prefix("#+")?;
    let c = l.find(':')?;
    let key = &l[..c];
    if key.is_empty() || key.contains([' ', '\t']) {
        return None;
    }
    Some((key, l[c + 1..].trim_matches([' ', '\t'])))
}

fn eq_ic(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Whether `s` starts with the ASCII `prefix`, case ignored.
fn starts_ic(s: &str, prefix: &str) -> bool {
    s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes())
}

/// A heading line's level: its `*`s, when a space follows them.
fn heading_level(s: &str) -> Option<usize> {
    let n = s.bytes().take_while(|&c| c == b'*').count();
    (n > 0 && s.as_bytes().get(n) == Some(&b' ')).then_some(n)
}

/// A planning line (`SCHEDULED:`, `DEADLINE:`, `CLOSED:`).
fn is_planning(s: &str) -> bool {
    let l = lead(s);
    ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|k| l.starts_with(k))
}

/// A drawer's first line `:NAME:` (any name but END).
fn drawer_name(s: &str) -> Option<&str> {
    let l = lead(s).trim_end_matches([' ', '\t']);
    let n = l.strip_prefix(':')?.strip_suffix(':')?;
    (!n.is_empty() && !eq_ic(n, "END") && n.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')).then_some(n)
}

fn is_end(s: &str) -> bool {
    eq_ic(s.trim_matches([' ', '\t']), ":END:")
}

/// A property line `:KEY: value` (or `:KEY:` alone): the key and the value, trimmed.
fn property(s: &str) -> Option<(&str, &str)> {
    let l = lead(s).strip_prefix(':')?;
    let run = l.find([' ', '\t']).unwrap_or(l.len());
    let key = l[..run].strip_suffix(':')?;
    if key.is_empty() {
        return None;
    }
    Some((key, l[run..].trim_matches([' ', '\t'])))
}

// ---- splitting and quoting values (Emacs's split-string-and-unquote and combine-and-quote-strings) ----

/// split-string-and-unquote: words split at `sep` (white space when None), a word in double quotes read as a string
/// (its `\` escapes taken), empty words left out.
pub fn split_unquote(s: &str, comma: bool) -> Vec<String> {
    let split = |part: &str, out: &mut Vec<String>| {
        if comma {
            // (", *": a comma and the spaces after it)
            for w in part.split(',') {
                let w = w.trim_start_matches(' ');
                if !w.is_empty() {
                    out.push(w.to_string());
                }
            }
        } else {
            out.extend(part.split([' ', '\t', '\n', '\r', '\x0c']).filter(|w| !w.is_empty()).map(str::to_string));
        }
    };
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(q) = rest.find('"') {
        split(&rest[..q], &mut out);
        let mut v = String::new();
        let mut it = rest[q + 1..].char_indices();
        let mut end = rest.len();
        while let Some((i, c)) = it.next() {
            match c {
                '\\' => {
                    if let Some((_, e)) = it.next() {
                        v.push(e);
                    }
                }
                '"' => {
                    end = q + 1 + i + 1;
                    break;
                }
                _ => v.push(c),
            }
        }
        out.push(v);
        rest = &rest[end..];
    }
    split(rest, &mut out);
    out
}

/// combine-and-quote-strings: the values joined by a space, a value holding a space, a `"` or a `\` in double quotes
/// with its `"` and `\` escaped.
pub fn combine_quote(vals: &[String]) -> String {
    let mut out = String::new();
    for (i, v) in vals.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if v.contains([' ', '"', '\\']) {
            out.push('"');
            for c in v.chars() {
                if c == '"' || c == '\\' {
                    out.push('\\');
                }
                out.push(c);
            }
            out.push('"');
        } else {
            out.push_str(v);
        }
    }
    out
}

/// md-roam's YAML flow list (`[a, "b c", 'd']`): None when the text holds no `[`..`]`.
fn yaml_list(s: &str) -> Option<Vec<String>> {
    let a = s.find('[')?;
    let b = s.rfind(']').filter(|&b| b > a)?;
    let inner = s[a + 1..b].trim_start_matches(' ');
    Some(
        split_unquote(inner, true)
            .into_iter()
            .map(|v| match (v.find('\''), v.rfind('\'')) {
                // (md-roam--remove-single-quotes: what is between the first and the last single quote)
                (Some(i), Some(j)) if j > i => v[i + 1..j].to_string(),
                _ => v,
            })
            .collect(),
    )
}

fn uniq(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(v.len());
    for x in v {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// A value Grimacs may write: not blank, no line break or other control character.
fn value_ok(v: &str) -> bool {
    !v.trim().is_empty() && !v.chars().any(char::is_control)
}

// ---- org-link-display-format ----

/// A title as Org shows it: each bracket link replaced by its description, or by its target when it has none.
fn display(s: &str) -> String {
    let links = links_in_line(s, Dialect::Org);
    if links.is_empty() {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut at = 0;
    for l in links {
        if !s[l.start..].starts_with("[[") {
            continue;
        }
        out.push_str(&s[at..l.start]);
        let (a, b) = l.desc.unwrap_or(l.target);
        out.push_str(&s[a..b]);
        at = l.end;
    }
    out.push_str(&s[at..]);
    out
}

/// A heading's title as its outline path shows it: statistics cookies (`[1/3]`, `[50%]`) taken out, links as their
/// descriptions, trimmed.
fn olp_title(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'[' {
            if let Some(j) = s[i..].find(']').map(|j| i + j) {
                let inner = &s[i + 1..j];
                let digits = |d: &str| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit());
                let pct = inner.strip_suffix('%').is_some_and(digits);
                let frac = inner.split_once('/').is_some_and(|(x, y)| digits(x) && digits(y));
                if pct || frac {
                    i = j + 1;
                    continue;
                }
            }
        }
        let c = s[i..].chars().next().unwrap_or(' ');
        out.push(c);
        i += c.len_utf8();
    }
    display(&out).trim().to_string()
}

/// The title of a file with none: its path without the extension (DESIGN 2.2, for both dialects; md-roam would
/// keep the extension).
pub fn fallback_title(rel: &str, d: Dialect) -> String {
    let _ = d;
    rel.rsplit_once('.').filter(|(stem, _)| !stem.ends_with('/') && !stem.is_empty()).map_or(rel, |(stem, _)| stem).to_string()
}

fn link_of(to: &LinkTo) -> (u8, String) {
    match to {
        LinkTo::Node(id) => (b'n', id.clone()),
        LinkTo::Page(nb, pid) => (b'p', format!("n:{nb}:p{pid}")),
        LinkTo::Title(t) => (b't', t.clone()),
        LinkTo::File(p, None) => (b'f', p.clone()),
        LinkTo::File(p, Some(s)) => (b'f', format!("{p}::{s}")),
        LinkTo::Web(u) => (b'w', u.clone()),
    }
}

/// An id Grimacs indexes: not empty, no control character.
fn id_ok(id: &str) -> bool {
    !id.is_empty() && !id.chars().any(char::is_control)
}

// ---- Org's structure ----

#[derive(Clone, Debug, Default)]
struct Prop {
    line: usize,
    /// upper case, `+` taken off
    key: String,
    plus: bool,
    value: String,
}

#[derive(Clone, Debug, Default)]
struct Drawer {
    /// the `:PROPERTIES:` and `:END:` lines
    begin: usize,
    end: usize,
    props: Vec<Prop>,
}

impl Drawer {
    /// org-entry-get: every KEY and KEY+ line's value joined by a space; None when there is none (or it is `nil`).
    fn get(&self, key: &str) -> Option<String> {
        let vals: Vec<&str> = self.props.iter().filter(|p| p.key == key).map(|p| p.value.as_str()).collect();
        if vals.is_empty() || vals == ["nil"] {
            return None;
        }
        Some(vals.join(" "))
    }
    fn id(&self) -> Option<String> {
        self.get("ID").filter(|v| id_ok(v))
    }
    fn line_of(&self, key: &str) -> Option<usize> {
        self.props.iter().find(|p| p.key == key && !p.plus).map(|p| p.line)
    }
}

#[derive(Clone, Debug, Default)]
struct Seq {
    todo: Vec<String>,
    done: Vec<String>,
    typ: bool,
}

#[derive(Clone, Debug, Default)]
struct Head {
    line: usize,
    level: usize,
    parent: Option<usize>,
    planning: bool,
    drawer: Option<Drawer>,
    /// the TODO keyword's bytes in the text
    kw: Option<(usize, usize)>,
    /// where the keyword goes when there is none (right after the stars and a space)
    kw_at: usize,
    /// the title as written (None: none)
    title: Option<String>,
    /// where the title (and keyword, priority) ends, before the tags and the white space before them
    base_end: usize,
    tags: Vec<String>,
}

struct Org<'a> {
    t: &'a str,
    ln: Vec<Ln>,
    verb: Vec<bool>,
    heads: Vec<Head>,
    /// per line, the heading it belongs to
    owner: Vec<Option<usize>>,
    file_drawer: Option<Drawer>,
    seqs: Vec<Seq>,
    titles: Vec<String>,
    filetags: Vec<String>,
}

impl<'a> Org<'a> {
    fn s(&self, i: usize) -> &'a str {
        let l = self.ln[i];
        &self.t[l.at..l.end]
    }
}

/// The property drawer starting at line `i` (`:PROPERTIES:`, then property lines, then `:END:`), when it is one.
fn drawer_at(t: &str, ln: &[Ln], head: &[bool], i: usize) -> Option<Drawer> {
    let s = |k: usize| &t[ln[k].at..ln[k].end];
    if i >= ln.len() || head[i] || !eq_ic(s(i).trim_matches([' ', '\t']), ":PROPERTIES:") {
        return None;
    }
    let mut props = Vec::new();
    for k in i + 1..ln.len() {
        if head[k] {
            return None;
        }
        let l = s(k);
        if is_end(l) {
            return Some(Drawer { begin: i, end: k, props });
        }
        let (key, value) = property(l)?;
        let (key, plus) = match key.strip_suffix('+') {
            Some(k) if !k.is_empty() => (k, true),
            _ => (key, false),
        };
        props.push(Prop { line: k, key: key.to_ascii_uppercase(), plus, value: value.to_string() });
    }
    None
}

/// The TODO sequences of a `#+TODO:` value: `|` between the todo and the done keywords (none: the last is done),
/// fast-access keys (`(t)`) taken off.
fn seq_of(v: &str, typ: bool) -> Option<Seq> {
    let words: Vec<&str> = v.split_whitespace().collect();
    if words.is_empty() {
        return None;
    }
    let clean = |w: &&str| w.split('(').next().unwrap_or(w).to_string();
    let (todo, done): (Vec<String>, Vec<String>) = match words.iter().position(|w| *w == "|") {
        Some(p) => (words[..p].iter().map(clean).collect(), words[p + 1..].iter().map(clean).collect()),
        None => {
            let n = words.len();
            (words[..n - 1].iter().map(clean).collect(), words[n - 1..].iter().map(clean).collect())
        }
    };
    let todo: Vec<String> = todo.into_iter().filter(|w| !w.is_empty()).collect();
    let done: Vec<String> = done.into_iter().filter(|w| !w.is_empty()).collect();
    (!todo.is_empty() || !done.is_empty()).then_some(Seq { todo, done, typ })
}

/// org-complex-heading-regexp on a heading line: the keyword's bytes, where it would go, the title, where the title
/// ends and the tags.
fn head_parts(t: &str, l: Ln, level: usize, kws: &[&str]) -> (Option<(usize, usize)>, usize, Option<String>, usize, Vec<String>) {
    let s = &t[l.at..l.end];
    // (the tags: a last run `:a:b:` after white space)
    let body_end = s.trim_end_matches([' ', '\t']).len();
    let mut tags = Vec::new();
    let mut end = body_end;
    if let Some(ws) = s[..body_end].rfind([' ', '\t']) {
        let tok = &s[ws + 1..body_end];
        let ok = tok.len() >= 3
            && tok.starts_with(':')
            && tok.ends_with(':')
            && tok.chars().all(|c| c == ':' || c == '_' || c == '@' || c == '#' || c == '%' || is_alnum(c));
        if ok && ws >= level {
            tags = tok.split(':').filter(|x| !x.is_empty()).map(str::to_string).collect();
            end = s[..ws].trim_end_matches([' ', '\t']).len();
        }
    }
    let kw_at = l.at + level + 1;
    let mut p = level;
    let mut kw = None;
    let rest = |p: usize| &s[p.min(end)..end];
    let after_spaces = |p: usize| p + rest(p).len() - rest(p).trim_start_matches(' ').len();
    let q = after_spaces(p);
    if q > p {
        let word = rest(q).split(' ').next().unwrap_or("");
        if !word.is_empty() && kws.contains(&word) {
            kw = Some((l.at + q, l.at + q + word.len()));
            p = q + word.len();
        }
    }
    let q = after_spaces(p);
    if q > p {
        let r = rest(q).as_bytes();
        if r.len() >= 4 && r[0] == b'[' && r[1] == b'#' && r[3] == b']' && (r.len() == 4 || r[4] == b' ') {
            p = q + 4;
        } else if r.len() >= 4 && r[0] == b'[' && r[1] == b'#' && s.is_char_boundary(q + 2) {
            // (a priority of one character that is not ASCII)
            let c = rest(q)[2..].chars().next().unwrap_or(' ');
            let n = 2 + c.len_utf8();
            if rest(q).as_bytes().get(n) == Some(&b']') && matches!(rest(q).as_bytes().get(n + 1), None | Some(b' ')) {
                p = q + n + 1;
            }
        }
    }
    let q = after_spaces(p);
    let title = (q > p && q < end).then(|| s[q..end].to_string());
    let base_end = l.at + end.max(level);
    (kw, kw_at, title, base_end, tags)
}

fn org_of(t: &str) -> Org<'_> {
    let ln = split_lines(t);
    let n = ln.len();
    let s = |k: usize| &t[ln[k].at..ln[k].end];
    let head: Vec<bool> = (0..n).map(|k| heading_level(s(k)).is_some()).collect();
    // blocks: a #+begin_X whose #+end_X comes before the next heading
    let mut verb = vec![false; n];
    let mut k = 0;
    while k < n {
        let l = lead(s(k));
        if !head[k] && l.len() > 8 && starts_ic(l, "#+begin_") {
            let name: String = l[8..].chars().take_while(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
            let close = format!("#+end_{name}");
            let mut j = k + 1;
            let mut found = None;
            while j < n && !head[j] {
                let m = lead(s(j));
                if starts_ic(m, &close) && m[close.len()..].chars().next().is_none_or(char::is_whitespace) {
                    found = Some(j);
                    break;
                }
                j += 1;
            }
            if let Some(j) = found {
                if matches!(name.as_str(), "src" | "example" | "export" | "comment") {
                    verb[k..=j].iter_mut().for_each(|v| *v = true);
                    k = j + 1;
                    continue;
                }
            }
        }
        k += 1;
    }
    // keywords anywhere outside verbatim blocks
    let mut seqs = Vec::new();
    let mut titles = Vec::new();
    let mut filetags = Vec::new();
    for k in 0..n {
        if verb[k] || head[k] {
            continue;
        }
        let Some((key, v)) = keyword(s(k)) else { continue };
        if eq_ic(key, "title") {
            titles.push(v.to_string());
        } else if eq_ic(key, "filetags") {
            filetags.extend(v.split_whitespace().flat_map(|w| w.split(':')).filter(|x| !x.is_empty()).map(str::to_string));
        } else if eq_ic(key, "todo") || eq_ic(key, "seq_todo") || eq_ic(key, "typ_todo") {
            if let Some(q) = seq_of(v, eq_ic(key, "typ_todo")) {
                seqs.push(q);
            }
        }
    }
    if seqs.is_empty() {
        seqs.push(Seq { todo: vec!["TODO".into()], done: vec!["DONE".into()], typ: false });
    }
    let kws: Vec<&str> = seqs.iter().flat_map(|q| q.todo.iter().chain(&q.done)).map(String::as_str).collect();
    // the file's drawer: before the first heading, after blank and comment lines only
    let mut file_drawer = None;
    let mut k = 0;
    while k < n && !head[k] && (blank(s(k)) || is_comment(s(k))) {
        k += 1;
    }
    if k < n && !head[k] {
        file_drawer = drawer_at(t, &ln, &head, k);
    }
    // headings
    let mut heads: Vec<Head> = Vec::new();
    let mut owner = vec![None; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut cur = None;
    for k in 0..n {
        if let Some(level) = heading_level(s(k)).filter(|_| head[k]) {
            while stack.last().is_some_and(|&h| heads[h].level >= level) {
                stack.pop();
            }
            let planning = k + 1 < n && !head[k + 1] && is_planning(s(k + 1));
            let drawer = drawer_at(t, &ln, &head, k + 1 + planning as usize);
            let (kw, kw_at, title, base_end, tags) = head_parts(t, ln[k], level, &kws);
            heads.push(Head { line: k, level, parent: stack.last().copied(), planning, drawer, kw, kw_at, title, base_end, tags });
            stack.push(heads.len() - 1);
            cur = Some(heads.len() - 1);
        }
        owner[k] = cur;
    }
    Org { t, ln, verb, heads, owner, file_drawer, seqs, titles, filetags }
}

/// A drawer that makes a node: an id, and no ROAM_EXCLUDE.
fn node_id(d: &Option<Drawer>) -> Option<String> {
    let d = d.as_ref()?;
    if d.get("ROAM_EXCLUDE").is_some() {
        return None;
    }
    d.id()
}

fn head_node_id(h: &Head) -> Option<String> {
    h.title.as_ref()?;
    node_id(&h.drawer)
}

/// org-get-tags: the file's tags, each ancestor's (outermost first), then the heading's own; a tag met twice kept
/// where it comes last.
fn head_tags(o: &Org, h: usize) -> Vec<String> {
    let mut chain = Vec::new();
    let mut k = Some(h);
    while let Some(i) = k {
        chain.push(i);
        k = o.heads[i].parent;
    }
    let mut all: Vec<String> = o.filetags.clone();
    for &i in chain.iter().rev() {
        all.extend(o.heads[i].tags.iter().cloned());
    }
    let mut out: Vec<String> = Vec::new();
    for x in all.into_iter().rev() {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out.reverse();
    out
}

fn head_olp(o: &Org, h: usize, with_self: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut k = if with_self { Some(h) } else { o.heads[h].parent };
    while let Some(i) = k {
        out.push(olp_title(o.heads[i].title.as_deref().unwrap_or("")));
        k = o.heads[i].parent;
    }
    out.reverse();
    out
}

fn file_title(o: &Org, rel: &str) -> String {
    if o.titles.is_empty() {
        fallback_title(rel, Dialect::Org)
    } else {
        display(&o.titles.join(" "))
    }
}

/// The node a line is in: its heading's, or the nearest ancestor's that is a node, or the file's.
fn source_of(o: &Org, line: usize, file_id: &Option<String>) -> Option<String> {
    let mut k = o.owner[line];
    while let Some(i) = k {
        if let Some(id) = head_node_id(&o.heads[i]) {
            return Some(id);
        }
        k = o.heads[i].parent;
    }
    file_id.clone()
}

fn parse_org(rel: &str, t: &str, mtime: i64) -> Parsed {
    let o = org_of(t);
    let title = file_title(&o, rel);
    let mut nodes = Vec::new();
    let file_id = node_id(&o.file_drawer);
    if let (Some(id), Some(d)) = (&file_id, &o.file_drawer) {
        nodes.push(RoamNode {
            id: id.clone(),
            title: title.clone(),
            aliases: d.get("ROAM_ALIASES").map(|v| split_unquote(&v, false)).unwrap_or_default(),
            tags: uniq(o.filetags.clone()),
            refs: d.get("ROAM_REFS").map(|v| split_unquote(&v, false)).unwrap_or_default(),
            file: rel.to_string(),
            level: 0,
            pos: 0,
            olp: Vec::new(),
            mtime,
            dialect: Dialect::Org,
        });
    }
    let mut todos = Vec::new();
    for (i, h) in o.heads.iter().enumerate() {
        let tags = head_tags(&o, i);
        if let Some(id) = head_node_id(h) {
            let d = h.drawer.as_ref();
            nodes.push(RoamNode {
                id,
                title: display(h.title.as_deref().unwrap_or("")),
                aliases: d.and_then(|d| d.get("ROAM_ALIASES")).map(|v| split_unquote(&v, false)).unwrap_or_default(),
                tags: tags.clone(),
                refs: d.and_then(|d| d.get("ROAM_REFS")).map(|v| split_unquote(&v, false)).unwrap_or_default(),
                file: rel.to_string(),
                level: h.level.min(255) as u8,
                pos: o.ln[h.line].at,
                olp: head_olp(&o, i, false),
                mtime,
                dialect: Dialect::Org,
            });
        }
        if let Some((a, b)) = h.kw {
            let keyword = t[a..b].to_string();
            let done = o.seqs.iter().any(|q| q.done.contains(&keyword));
            todos.push(RoamTodo {
                file: rel.to_string(),
                file_title: title.clone(),
                pos: o.ln[h.line].at,
                line: h.line as u32 + 1,
                level: h.level.min(255) as u8,
                keyword,
                done,
                title: display(h.title.as_deref().unwrap_or("")),
                tags,
            });
        }
    }
    // links
    let mut links = Vec::new();
    let in_drawer = |k: usize| {
        let inside = |d: &Option<Drawer>| d.as_ref().is_some_and(|d| d.begin < k && k < d.end);
        inside(&o.file_drawer) || o.owner[k].is_some_and(|h| inside(&o.heads[h].drawer))
    };
    for k in 0..o.ln.len() {
        let s = o.s(k);
        if o.verb[k] || is_comment(s) || is_fixed(s) || !s.contains(['[', ':']) {
            continue;
        }
        if keyword(s).is_some_and(|(key, _)| eq_ic(key, "transclude")) {
            continue;
        }
        if in_drawer(k) && property(s).is_some_and(|(key, _)| eq_ic(key, "ROAM_REFS") || eq_ic(key, "ROAM_REFS+")) {
            continue;
        }
        let found = links_in_line(s, Dialect::Org);
        if found.is_empty() {
            continue;
        }
        let Some(src) = source_of(&o, k, &file_id) else { continue };
        for l in found {
            let (kind, target) = link_of(&l.to);
            links.push(FileLink { pos: o.ln[k].at + l.start, kind, src: Some(src.clone()), target });
        }
    }
    Parsed { title, nodes, links, todos }
}

// ---- Markdown (md-roam) ----

struct Md<'a> {
    t: &'a str,
    ln: Vec<Ln>,
    /// the closing `---` line of the front matter
    fm_end: Option<usize>,
}

impl<'a> Md<'a> {
    fn s(&self, i: usize) -> &'a str {
        let l = self.ln[i];
        &self.t[l.at..l.end]
    }
    /// The first front matter line (case ignored) starting `key` (`starts`) or holding it.
    fn line(&self, key: &str, starts: bool) -> Option<usize> {
        let end = self.fm_end?;
        (1..end).find(|&k| {
            let l = self.s(k).to_ascii_lowercase();
            if starts {
                l.starts_with(key)
            } else {
                l.contains(key)
            }
        })
    }
    fn value(&self, key: &str, starts: bool) -> Option<(usize, &'a str)> {
        let k = self.line(key, starts)?;
        let s = self.s(k);
        let at = s.to_ascii_lowercase().find(key)? + key.len();
        Some((k, s[at..].trim_matches([' ', '\t'])))
    }
}

fn md_of(t: &str) -> Md<'_> {
    let ln = split_lines(t);
    let s = |k: usize| &t[ln[k].at..ln[k].end];
    let fm_end = if !ln.is_empty() && s(0) == "---" { (1..ln.len()).find(|&k| s(k) == "---") } else { None };
    Md { t, ln, fm_end }
}

/// md-roam's tag tokens (`#tag`, `@tag`) of the front matter: a `#` or `@` after a character that is not `/` or `s`,
/// then letters, digits, `_` and `-`. The roam_refs line is left out (its `@citekey`s are refs, not tags).
fn md_tag_tokens(m: &Md) -> Vec<(usize, String)> {
    let Some(end) = m.fm_end else { return Vec::new() };
    let refs = m.line("roam_refs:", false);
    let mut out = Vec::new();
    for k in 1..end {
        if Some(k) == refs {
            continue;
        }
        let s = m.s(k);
        let cs: Vec<(usize, char)> = s.char_indices().collect();
        let mut i = 0;
        while i < cs.len() {
            let prev = if i == 0 { '\n' } else { cs[i - 1].1 };
            let (at, c) = cs[i];
            if (c == '#' || c == '@') && !matches!(prev, '/' | 's' | 'S') {
                let mut j = i + 1;
                while j < cs.len() && (is_alnum(cs[j].1) || cs[j].1 == '_' || cs[j].1 == '-') {
                    j += 1;
                }
                if j > i + 1 {
                    let e = cs.get(j).map_or(s.len(), |x| x.0);
                    out.push((m.ln[k].at + at, s[at + 1..e].to_string()));
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
    }
    out
}

fn md_tags(m: &Md) -> Vec<String> {
    let mut tags: Vec<String> = md_tag_tokens(m).into_iter().map(|(_, t)| t).collect();
    if let Some((_, v)) = m.value("tags:", true) {
        if v.starts_with('[') {
            tags.extend(yaml_list(v).unwrap_or_default());
        }
    }
    uniq(tags.into_iter().filter(|t| !t.is_empty()).collect())
}

fn md_id(m: &Md) -> Option<String> {
    m.value("id:", true).map(|(_, v)| v.to_string()).filter(|v| id_ok(v))
}

/// The front matter's aliases and refs.
fn md_aliases(m: &Md) -> Vec<String> {
    m.value("roam_aliases:", false).and_then(|(_, v)| yaml_list(v)).unwrap_or_default()
}

fn md_refs(m: &Md) -> Vec<String> {
    m.value("roam_refs:", false).map(|(_, v)| split_unquote(v, false)).unwrap_or_default()
}

/// The lines of a Markdown text that are not fenced code (``` or ~~~).
fn md_code_lines(m: &Md) -> Vec<bool> {
    let mut code = vec![false; m.ln.len()];
    let mut fence: Option<(char, usize)> = None;
    for (k, c) in code.iter_mut().enumerate() {
        let l = lead(m.s(k));
        let run = |ch: char| l.chars().take_while(|&x| x == ch).count();
        match fence {
            Some((ch, n)) => {
                *c = true;
                if run(ch) >= n && l[run(ch) * ch.len_utf8()..].trim().is_empty() {
                    fence = None;
                }
            }
            None => {
                for ch in ['`', '~'] {
                    if run(ch) >= 3 {
                        fence = Some((ch, run(ch)));
                        *c = true;
                    }
                }
            }
        }
    }
    code
}

fn parse_md(rel: &str, t: &str, mtime: i64) -> Parsed {
    let m = md_of(t);
    let title = m.value("title:", true).map(|(_, v)| v.to_string()).unwrap_or_else(|| fallback_title(rel, Dialect::Md));
    let id = md_id(&m);
    let mut nodes = Vec::new();
    let mut links = Vec::new();
    if let Some(id) = &id {
        nodes.push(RoamNode { id: id.clone(), title: title.clone(), aliases: md_aliases(&m), tags: md_tags(&m), refs: md_refs(&m), file: rel.to_string(), mtime, dialect: Dialect::Md, ..Default::default() });
        let code = md_code_lines(&m);
        let from = m.fm_end.map_or(0, |e| e + 1);
        for k in from..m.ln.len() {
            if code[k] {
                continue;
            }
            for l in links_in_line(m.s(k), Dialect::Md) {
                let (kind, target) = link_of(&l.to);
                links.push(FileLink { pos: m.ln[k].at + l.start, kind, src: Some(id.clone()), target });
            }
        }
    }
    Parsed { title, nodes, links, todos: Vec::new() }
}

/// A file's text read: its title, nodes, links and TODOs (`rel` its path inside notes, `mtime` its time).
pub fn parse(rel: &str, text: &str, d: Dialect, mtime: i64) -> Parsed {
    match d {
        Dialect::Org => parse_org(rel, text, mtime),
        Dialect::Md => parse_md(rel, text, mtime),
    }
}

// ---- where a link is: its preview and outline ----

/// The section around byte `pos` as org-roam's preview has it (org-roam-preview-default-function: the heading's
/// content after its planning line, drawers, blank lines and keywords, up to the next heading; trimmed; `#` comment
/// lines taken out), at most PREVIEW_LINES lines and ROAM_PREVIEW_MAX bytes; and the outline path of the heading
/// it is in, that heading included (empty: Top). Markdown: the paragraph around it.
pub fn link_context(text: &str, d: Dialect, pos: usize) -> (String, Vec<String>) {
    let (body, olp) = match d {
        Dialect::Org => {
            let o = org_of(text);
            let line = o.ln.iter().rposition(|l| l.at <= pos).unwrap_or(0);
            let h = o.owner.get(line).copied().flatten();
            let n = o.ln.len();
            let mut k = h.map_or(0, |h| o.heads[h].line + 1);
            if let Some(h) = h {
                if o.heads[h].planning {
                    k += 1;
                }
            }
            let head: Vec<bool> = (0..n).map(|i| heading_level(o.s(i)).is_some()).collect();
            if let Some(dr) = drawer_at(text, &o.ln, &head, k) {
                k = dr.end + 1;
            }
            while k < n && !head[k] {
                let s = o.s(k);
                if blank(s) || lead(s).starts_with("CLOCK:") || keyword(s).is_some() {
                    k += 1;
                } else if drawer_name(s).is_some() {
                    match (k + 1..n).take_while(|&j| !head[j]).find(|&j| is_end(o.s(j))) {
                        Some(j) => k = j + 1,
                        None => break,
                    }
                } else {
                    break;
                }
            }
            let end = (k..n).find(|&j| head[j]).unwrap_or(n);
            let lines: Vec<&str> = (k..end).map(|j| o.s(j)).filter(|s| !is_comment(s)).collect();
            (lines.join("\n"), h.map(|h| head_olp(&o, h, true)).unwrap_or_default())
        }
        Dialect::Md => {
            let ln = split_lines(text);
            let s = |k: usize| &text[ln[k].at..ln[k].end];
            let line = ln.iter().rposition(|l| l.at <= pos).unwrap_or(0);
            let mut a = line;
            while a > 0 && !blank(s(a - 1)) {
                a -= 1;
            }
            let mut b = line;
            while b < ln.len() && !blank(s(b)) {
                b += 1;
            }
            ((a..b).map(s).collect::<Vec<_>>().join("\n"), Vec::new())
        }
    };
    let lines: Vec<&str> = body.trim().split('\n').take(PREVIEW_LINES).collect();
    let mut out = lines.join("\n");
    if out.len() > ROAM_PREVIEW_MAX {
        let mut cut = ROAM_PREVIEW_MAX;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
    }
    (out, olp)
}

// ---- edits ----

/// What an edit works on: the file's level (before the first heading) or a heading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    File,
    Head(usize),
}

/// The entry byte `at` is in: the heading at or above it.
fn entry_at(o: &Org, at: usize) -> Entry {
    let line = o.ln.iter().rposition(|l| l.at <= at);
    match line.and_then(|k| o.owner[k]) {
        Some(h) => Entry::Head(h),
        None => Entry::File,
    }
}

/// The node byte `at` is in (org-roam-node-at-point): its heading's when that is a node, else the nearest ancestor's,
/// else the file's. None outside any node.
fn node_entry_at(o: &Org, at: usize) -> Option<Entry> {
    let mut e = entry_at(o, at);
    loop {
        match e {
            Entry::Head(h) => {
                if head_node_id(&o.heads[h]).is_some() {
                    return Some(e);
                }
                e = o.heads[h].parent.map_or(Entry::File, Entry::Head);
            }
            Entry::File => return node_id(&o.file_drawer).map(|_| Entry::File),
        }
    }
}

fn drawer_of<'b>(o: &'b Org, e: Entry) -> Option<&'b Drawer> {
    match e {
        Entry::File => o.file_drawer.as_ref(),
        Entry::Head(h) => o.heads[h].drawer.as_ref(),
    }
}

/// `%-10s %s` of `:KEY:` and the value (org-property-format).
fn prop_line(key: &str, value: &str) -> String {
    let k = format!(":{key}:");
    if value.is_empty() {
        k
    } else {
        format!("{k:<10} {value}")
    }
}

/// Where a new drawer of entry `e` goes: the line it goes before (the line count: at the end).
fn drawer_line(o: &Org, e: Entry) -> usize {
    match e {
        Entry::Head(h) => o.heads[h].line + 1 + o.heads[h].planning as usize,
        Entry::File => {
            let mut k = 0;
            while k < o.ln.len() && is_comment(o.s(k)) && heading_level(o.s(k)).is_none() {
                k += 1;
            }
            k
        }
    }
}

/// An edit putting `lines` (each a line's text) in before line `k` (at the end when k is the line count; a text
/// with no final line break gets one first).
fn insert_lines(o: &Org, k: usize, lines: &[String]) -> TextEdit {
    let nl = nl_of(o.t);
    let mut ins = String::new();
    for l in lines {
        ins.push_str(l);
        ins.push_str(nl);
    }
    if k < o.ln.len() {
        return TextEdit { at: o.ln[k].at, del: 0, ins };
    }
    let at = o.t.len();
    if at > 0 && !o.t.ends_with('\n') {
        ins.insert_str(0, nl);
    }
    TextEdit { at, del: 0, ins }
}

/// The edits giving entry `e` property KEY = value (a line replaced, or put before `:END:`, or a new drawer made
/// with an id), the id it then has, and whether it was given one.
fn org_put(o: &Org, e: Entry, key: Option<(&str, &str)>) -> (Vec<TextEdit>, String) {
    let nl = nl_of(o.t);
    match drawer_of(o, e) {
        Some(d) => {
            let id = d.id();
            let end_indent = indent_of(o.s(d.end)).to_string();
            let mut add: Vec<String> = Vec::new();
            let new_id = id.clone().unwrap_or_else(crate::roamid::new_id);
            if id.is_none() {
                add.push(format!("{end_indent}{}", prop_line("ID", &new_id)));
            }
            let mut edits = Vec::new();
            if let Some((k, v)) = key {
                match d.line_of(k) {
                    Some(li) => {
                        let s = o.s(li);
                        let l = o.ln[li];
                        edits.push(TextEdit { at: l.at, del: l.end - l.at, ins: format!("{}{}", indent_of(s), prop_line(k, v)) });
                    }
                    None => add.push(format!("{end_indent}{}", prop_line(k, v))),
                }
            }
            if !add.is_empty() {
                let ins: String = add.iter().map(|l| format!("{l}{nl}")).collect();
                edits.push(TextEdit { at: o.ln[d.end].at, del: 0, ins });
            }
            edits.sort_by(|a, b| b.at.cmp(&a.at));
            (edits, new_id)
        }
        None => {
            let id = crate::roamid::new_id();
            let mut lines = vec![":PROPERTIES:".to_string(), prop_line("ID", &id)];
            if let Some((k, v)) = key {
                lines.push(prop_line(k, v));
            }
            lines.push(":END:".to_string());
            (vec![insert_lines(o, drawer_line(o, e), &lines)], id)
        }
    }
}

/// The edits that give the node at `at` an id (org-id-get-create: the heading's, or the file's before the first
/// heading; md: the front matter's), and the id. No edits when it has one.
pub fn ensure_id(text: &str, d: Dialect, at: usize) -> (Vec<TextEdit>, String) {
    match d {
        Dialect::Org => {
            let o = org_of(text);
            let e = entry_at(&o, at);
            if let Some(id) = drawer_of(&o, e).and_then(|d| d.id()) {
                return (Vec::new(), id);
            }
            org_put(&o, e, None)
        }
        Dialect::Md => {
            let m = md_of(text);
            if let Some(id) = md_id(&m) {
                return (Vec::new(), id);
            }
            let id = crate::roamid::new_id();
            let nl = nl_of(text);
            let e = match m.fm_end {
                Some(_) => TextEdit { at: m.ln[0].next, del: 0, ins: format!("id: {id}{nl}") },
                None => TextEdit { at: 0, del: 0, ins: format!("---{nl}id: {id}{nl}---{nl}") },
            };
            (vec![e], id)
        }
    }
}

/// The entry a value edit works on: the node at `at`, else the entry at `at` (which an edit then gives an id).
fn value_entry(o: &Org, at: usize) -> Entry {
    node_entry_at(o, at).unwrap_or_else(|| entry_at(o, at))
}

fn org_key(key: RoamKey) -> &'static str {
    match key {
        RoamKey::Alias => "ROAM_ALIASES",
        RoamKey::Ref => "ROAM_REFS",
        RoamKey::Tag => "",
    }
}

/// The first `#+filetags:` line at the start of a line (any case), outside verbatim blocks.
fn filetags_line(o: &Org) -> Option<usize> {
    (0..o.ln.len()).find(|&k| !o.verb[k] && starts_ic(o.s(k), "#+filetags:"))
}

/// The values of the node at `at`: its aliases, its refs, or its tags (the file's `#+filetags:` first line's for the
/// file's node; a heading's own with the inherited ones before them, as org-get-tags gives them).
pub fn values(text: &str, d: Dialect, at: usize, key: RoamKey) -> Vec<String> {
    match d {
        Dialect::Org => {
            let o = org_of(text);
            let e = value_entry(&o, at);
            match (key, e) {
                (RoamKey::Tag, Entry::File) => file_tags_first(&o),
                (RoamKey::Tag, Entry::Head(h)) => head_tags(&o, h),
                _ => drawer_of(&o, e).and_then(|d| d.get(org_key(key))).map(|v| split_unquote(&v, false)).unwrap_or_default(),
            }
        }
        Dialect::Md => {
            let m = md_of(text);
            match key {
                RoamKey::Alias => md_aliases(&m),
                RoamKey::Ref => md_refs(&m),
                RoamKey::Tag => md_tags(&m),
            }
        }
    }
}

fn file_tags_first(o: &Org) -> Vec<String> {
    filetags_line(o).map(|k| o.s(k)[11..].trim().split(':').filter(|x| !x.is_empty()).map(str::to_string).collect()).unwrap_or_default()
}

fn tag_string(tags: &[String]) -> String {
    if tags.is_empty() {
        String::new()
    } else {
        format!(":{}:", tags.join(":"))
    }
}

/// A tag Org can hold: letters, digits, `_`, `@`, `#` and `%`.
fn tag_ok(t: &str) -> bool {
    !t.is_empty() && t.chars().all(|c| c == '_' || c == '@' || c == '#' || c == '%' || is_alnum(c))
}

/// A character's columns on a terminal: 2 for the wide East Asian ones, 0 for combining marks, else 1.
fn char_width(c: char) -> usize {
    let u = c as u32;
    if (0x300..=0x36F).contains(&u) || (0x20D0..=0x20FF).contains(&u) || (0xFE20..=0xFE2F).contains(&u) || u == 0x200B {
        return 0;
    }
    let wide = (0x1100..=0x115F).contains(&u)
        || (0x2E80..=0x303E).contains(&u)
        || (0x3041..=0x33FF).contains(&u)
        || (0x3400..=0x4DBF).contains(&u)
        || (0x4E00..=0x9FFF).contains(&u)
        || (0xA000..=0xA4CF).contains(&u)
        || (0xAC00..=0xD7A3).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFE30..=0xFE4F).contains(&u)
        || (0xFF00..=0xFF60).contains(&u)
        || (0xFFE0..=0xFFE6).contains(&u)
        || (0x1F300..=0x1F64F).contains(&u)
        || (0x1F900..=0x1F9FF).contains(&u)
        || (0x20000..=0x3FFFD).contains(&u);
    if wide {
        2
    } else {
        1
    }
}

fn width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// org-set-tags on heading `h`: its tags replaced by `tags` and aligned so they end at column 77 (org-tags-column
/// -77), one space before them when the heading is longer.
fn set_head_tags(o: &Org, h: usize, tags: &[String]) -> Vec<TextEdit> {
    let hd = &o.heads[h];
    let l = o.ln[hd.line];
    let tags = uniq(tags.to_vec());
    let ts = tag_string(&tags);
    let ins = if ts.is_empty() {
        String::new()
    } else {
        let col = width(&o.t[l.at..hd.base_end]);
        let to = (col + 1).max(77usize.saturating_sub(width(&ts)));
        format!("{}{ts}", " ".repeat(to - col))
    };
    if o.t[hd.base_end..l.end] == ins {
        return Vec::new();
    }
    vec![TextEdit { at: hd.base_end, del: l.end - hd.base_end, ins }]
}

/// org-roam-set-keyword "filetags": the first `#+filetags:` line's value replaced (the line taken out when blank), or
/// a new line put in after the file's drawer as org-roam puts it (one line past the drawer and the blank lines after
/// it).
fn set_filetags(o: &Org, tags: &[String]) -> Vec<TextEdit> {
    let v = tag_string(tags);
    let nl = nl_of(o.t);
    if let Some(k) = filetags_line(o) {
        let l = o.ln[k];
        if v.is_empty() {
            return vec![TextEdit { at: l.at, del: l.next - l.at, ins: String::new() }];
        }
        return vec![TextEdit { at: l.at + 11, del: l.end - l.at - 11, ins: format!(" {v}") }];
    }
    if v.is_empty() {
        return Vec::new();
    }
    let n = o.ln.len();
    let head: Vec<bool> = (0..n).map(|i| heading_level(o.s(i)).is_some()).collect();
    let mut k = 0;
    if k < n && head[k] {
        k += 1;
    }
    if k < n && is_planning(o.s(k)) {
        k += 1;
    }
    if let Some(d) = drawer_at(o.t, &o.ln, &head, k) {
        k = d.end + 1;
    }
    while k < n && !head[k] {
        let s = o.s(k);
        if blank(s) || lead(s).starts_with("CLOCK:") {
            k += 1;
        } else if drawer_name(s).is_some() {
            match (k + 1..n).take_while(|&j| !head[j]).find(|&j| is_end(o.s(j))) {
                Some(j) => k = j + 1,
                None => break,
            }
        } else {
            break;
        }
    }
    let line = format!("#+filetags: {v}{nl}");
    if k >= n {
        return vec![TextEdit { at: o.t.len(), del: 0, ins: format!("{nl}{line}") }];
    }
    if k + 1 == n {
        let pre = if o.t.ends_with('\n') { "" } else { nl };
        return vec![TextEdit { at: o.t.len(), del: 0, ins: format!("{pre}{line}") }];
    }
    vec![TextEdit { at: o.ln[k + 1].at, del: 0, ins: line }]
}

/// The new list after adding (`add`) or removing `value`: added first (an equal one taken from where it was), or every
/// equal one taken out. None when nothing changes.
fn changed_list(cur: &[String], value: &str, add: bool) -> Option<Vec<String>> {
    if add {
        let mut v = vec![value.to_string()];
        v.extend(cur.iter().filter(|x| *x != value).cloned());
        let v = uniq(v);
        (v != cur).then_some(v)
    } else {
        let v: Vec<String> = cur.iter().filter(|x| *x != value).cloned().collect();
        (v.len() != cur.len()).then_some(v)
    }
}

fn org_change(text: &str, at: usize, key: RoamKey, value: &str, add: bool) -> Vec<TextEdit> {
    let o = org_of(text);
    let e = value_entry(&o, at);
    if key == RoamKey::Tag {
        if !tag_ok(value) {
            return Vec::new();
        }
        return match e {
            Entry::File => {
                let cur = file_tags_first(&o);
                if !add && filetags_line(&o).is_none() {
                    return Vec::new();
                }
                match changed_list(&cur, value, add) {
                    Some(v) => {
                        let mut edits = set_filetags(&o, &v);
                        if drawer_of(&o, e).and_then(|d| d.id()).is_none() {
                            edits.extend(org_put(&o, e, None).0);
                        }
                        edits.sort_by(|a, b| b.at.cmp(&a.at));
                        edits
                    }
                    None => Vec::new(),
                }
            }
            Entry::Head(h) => match changed_list(&head_tags(&o, h), value, add) {
                Some(v) => {
                    let mut edits = set_head_tags(&o, h, &v);
                    if drawer_of(&o, e).and_then(|d| d.id()).is_none() {
                        edits.extend(org_put(&o, e, None).0);
                    }
                    edits.sort_by(|a, b| b.at.cmp(&a.at));
                    edits
                }
                None => Vec::new(),
            },
        };
    }
    let k = org_key(key);
    let cur = drawer_of(&o, e).and_then(|d| d.get(k)).map(|v| split_unquote(&v, false)).unwrap_or_default();
    let Some(v) = changed_list(&cur, value, add) else { return Vec::new() };
    if v.is_empty() {
        // (the last value gone: the line goes)
        let Some(li) = drawer_of(&o, e).and_then(|d| d.line_of(k)) else { return Vec::new() };
        let l = o.ln[li];
        return vec![TextEdit { at: l.at, del: l.next - l.at, ins: String::new() }];
    }
    org_put(&o, e, Some((k, &combine_quote(&v)))).0
}

/// md-roam's front matter list `["a", "b c"]`.
fn md_list(vals: &[String]) -> String {
    let items: Vec<String> = vals
        .iter()
        .map(|v| {
            let mut s = String::from("\"");
            for c in v.chars() {
                if c == '"' || c == '\\' {
                    s.push('\\');
                }
                s.push(c);
            }
            s.push('"');
            s
        })
        .collect();
    format!("[{}]", items.join(", "))
}

fn md_change(text: &str, key: RoamKey, value: &str, add: bool) -> Vec<TextEdit> {
    let m = md_of(text);
    let nl = nl_of(text);
    if key == RoamKey::Tag && !value.chars().all(|c| is_alnum(c) || c == '_' || c == '-') {
        return Vec::new();
    }
    let cur = match key {
        RoamKey::Alias => md_aliases(&m),
        RoamKey::Ref => md_refs(&m),
        RoamKey::Tag => md_tags(&m),
    };
    let Some(new) = changed_list(&cur, value, add) else { return Vec::new() };
    // the line written, and the line it replaces (None: a new one before the closing ---)
    let (line, old): (Option<String>, Option<usize>) = match key {
        RoamKey::Alias => (Some(format!("roam_aliases: {}", md_list(&new))).filter(|_| !new.is_empty()), m.line("roam_aliases:", false)),
        RoamKey::Ref => (Some(format!("roam_refs: {}", combine_quote(&new))).filter(|_| !new.is_empty()), m.line("roam_refs:", false)),
        RoamKey::Tag => {
            let tl = m.line("tags:", true);
            let list_form = tl.is_some() && m.value("tags:", true).is_some_and(|(_, v)| v.starts_with('['));
            if add {
                match tl {
                    Some(k) if list_form => {
                        let mut items = yaml_list(m.value("tags:", true).map_or("", |x| x.1)).unwrap_or_default();
                        items.push(value.to_string());
                        (Some(format!("tags: [{}]", items.join(", "))), Some(k))
                    }
                    Some(k) => (Some(format!("{} #{value}", m.s(k).trim_end())), Some(k)),
                    None => (Some(format!("tags: #{value}")), None),
                }
            } else {
                // (a tag is taken from the tags line; one only elsewhere in the front matter stays)
                let Some(k) = tl else { return Vec::new() };
                let s = m.s(k);
                let rest = if list_form {
                    let items: Vec<String> = yaml_list(&s[5..]).unwrap_or_default().into_iter().filter(|x| x != value).collect();
                    if items.is_empty() {
                        None
                    } else {
                        Some(format!("tags: [{}]", items.join(", ")))
                    }
                } else {
                    let all: Vec<&str> = s[5..].split_whitespace().collect();
                    let toks: Vec<&str> = all.iter().copied().filter(|w| *w != format!("#{value}") && *w != format!("@{value}")).collect();
                    if toks.len() == all.len() {
                        return Vec::new();
                    }
                    if toks.is_empty() {
                        None
                    } else {
                        Some(format!("tags: {}", toks.join(" ")))
                    }
                };
                if rest.as_deref() == Some(s) {
                    return Vec::new();
                }
                (rest, Some(k))
            }
        }
    };
    let mut edits = Vec::new();
    match (line, old) {
        (Some(l), Some(k)) => edits.push(TextEdit { at: m.ln[k].at, del: m.ln[k].end - m.ln[k].at, ins: l }),
        (None, Some(k)) => edits.push(TextEdit { at: m.ln[k].at, del: m.ln[k].next - m.ln[k].at, ins: String::new() }),
        (Some(l), None) => match m.fm_end {
            Some(e) => edits.push(TextEdit { at: m.ln[e].at, del: 0, ins: format!("{l}{nl}") }),
            None => {
                // (no front matter: one made, with an id, as org-id-get-create makes a drawer)
                let id = crate::roamid::new_id();
                return vec![TextEdit { at: 0, del: 0, ins: format!("---{nl}id: {id}{nl}{l}{nl}---{nl}") }];
            }
        },
        (None, None) => return Vec::new(),
    }
    if add && md_id(&m).is_none() {
        let id = crate::roamid::new_id();
        edits.push(TextEdit { at: m.ln[0].next, del: 0, ins: format!("id: {id}{nl}") });
    }
    edits.sort_by(|a, b| b.at.cmp(&a.at));
    edits
}

/// The edits that add `value` to the node at `at`'s aliases, tags or refs: added first (org-roam-property-add,
/// org-roam-tag-add), the drawer (front matter) and id made first when there is none. Empty when nothing changes or
/// the value cannot be written (blank, a line break, a tag Org or md-roam cannot hold).
pub fn add_value(text: &str, d: Dialect, at: usize, key: RoamKey, value: &str) -> Vec<TextEdit> {
    if !value_ok(value) {
        return Vec::new();
    }
    match d {
        Dialect::Org => org_change(text, at, key, value, true),
        Dialect::Md => md_change(text, key, value, true),
    }
}

/// The edits that take `value` (every equal one) from the node at `at`'s aliases, tags or refs; the property's line
/// goes with its last value.
pub fn remove_value(text: &str, d: Dialect, at: usize, key: RoamKey, value: &str) -> Vec<TextEdit> {
    if value.is_empty() {
        return Vec::new();
    }
    match d {
        Dialect::Org => org_change(text, at, key, value, false),
        Dialect::Md => md_change(text, key, value, false),
    }
}

/// org-todo on the heading at `at`: its keyword moved on (none, then the first of the file's first sequence; the next
/// of its sequence; none after the last; a `#+TYP_TODO:` keyword to its sequence's done one). Only the keyword is
/// rewritten. Empty above the first heading and in Markdown.
pub fn todo_cycle(text: &str, d: Dialect, at: usize) -> Vec<TextEdit> {
    if d != Dialect::Org {
        return Vec::new();
    }
    let o = org_of(text);
    let Entry::Head(h) = entry_at(&o, at) else { return Vec::new() };
    let hd = &o.heads[h];
    let next = |cur: Option<&str>| -> Option<String> {
        let Some(cur) = cur else { return o.seqs.first().and_then(|q| q.todo.first().or(q.done.first())).cloned() };
        let q = o.seqs.iter().find(|q| q.todo.iter().chain(&q.done).any(|k| k == cur))?;
        if q.typ && q.todo.iter().any(|k| k == cur) {
            return q.done.first().cloned();
        }
        let all: Vec<&String> = q.todo.iter().chain(&q.done).collect();
        let i = all.iter().position(|k| *k == cur)?;
        all.get(i + 1).map(|k| k.to_string())
    };
    match hd.kw {
        Some((a, b)) => {
            let cur = &text[a..b];
            match next(Some(cur)) {
                Some(k) => vec![TextEdit { at: a, del: b - a, ins: k }],
                None => {
                    let del = if text.as_bytes().get(b) == Some(&b' ') { b + 1 - a } else { b - a };
                    vec![TextEdit { at: a, del, ins: String::new() }]
                }
            }
        }
        None => match next(None) {
            Some(k) => {
                let l = o.ln[hd.line];
                let has_more = hd.kw_at < l.end;
                vec![TextEdit { at: hd.kw_at.min(l.end), del: 0, ins: if has_more { format!("{k} ") } else { k } }]
            }
            None => Vec::new(),
        },
    }
}

// ---- templates ----

/// The id drawer every new `.org` file starts with.
fn id_drawer(id: &str) -> String {
    format!(":PROPERTIES:\n{}\n:END:\n", prop_line("ID", id))
}

/// A new node's text (DESIGN 2.9's templates, the date `ymd` as `YYYY-MM-DD`), where typing starts in it, its title
/// and its file's extension. BadName for a title (or a chord chart's song and artist) that is blank or holds a line
/// break, or a page that is none.
pub fn template(n: &NewNode, id: &str, ymd: &str) -> Result<(String, usize, String, &'static str), RoamErr> {
    let field = |k: &str| n.fields.iter().find(|(f, _)| f == k).map_or("", |(_, v)| v.as_str()).trim();
    let title = match n.template {
        Template::ChordChart => {
            let (song, artist) = (field("song"), field("artist"));
            if song.is_empty() && artist.is_empty() {
                return Err(RoamErr::BadName);
            }
            format!("{artist} - {song}")
        }
        Template::Daily => ymd.to_string(),
        _ => n.title.trim().to_string(),
    };
    if title.is_empty() || title.chars().any(char::is_control) || n.fields.iter().any(|(_, v)| v.chars().any(char::is_control)) {
        return Err(RoamErr::BadName);
    }
    let head = id_drawer(id);
    Ok(match n.template {
        Template::Default => {
            let t = format!("{head}#+title: {title}\n#+date: {ymd}\n\n");
            let c = t.len();
            (t, c, title, "org")
        }
        Template::FromPage => {
            let Some((nb, pid, desc)) = &n.page else { return Err(RoamErr::BadName) };
            if nb.is_empty() || *pid == 0 || desc.chars().any(char::is_control) {
                return Err(RoamErr::BadName);
            }
            let link = link_text(&LinkTo::Page(nb.clone(), *pid), desc, Dialect::Org);
            let t = format!("{head}#+title: {title}\n#+date: {ymd}\n\n\nFrom {link}\n\n");
            let c = t.len();
            (t, c, title, "org")
        }
        Template::Markdown => {
            let t = format!("---\nid: {id}\ntitle: {title}\ndate: {ymd}\n---\n\n");
            let c = t.len();
            (t, c, title, "md")
        }
        Template::ChordChart => {
            let head = format!("{head}#+title: {title}\n#+CHART_NAME: {}\n#+COMPOSER: {}\n#+TRANSCRIBER: {}\n\n* Intro\n\n", field("song"), field("artist"), field("transcriber"));
            let c = head.len();
            (format!("{head}\n\n* A\n\n\n\n* B\n\n"), c, title, "org")
        }
        Template::Daily => {
            let t = format!("{head}#+title: {ymd}\n");
            let c = t.len();
            (t, c, title, "org")
        }
    })
}

// ---- generated buffers ----

/// One entry of a generated backlinks section: the source node, its outline at the link and the preview.
pub struct TextEntry<'b> {
    pub id: &'b str,
    pub title: &'b str,
    pub olp: &'b [String],
    pub preview: &'b str,
}

/// The `*org-roam*` buffer's text (org-roam-mode's sections as Org text, every entry a link): the node's title,
/// then "Backlinks:" (one entry per link: "<title> (<outline> or Top)" and its preview), "Reflinks:" and "Pages:"
/// (notebook pages, as (notebook id, page id, label)), each only when it has entries. English, as Emacs's are.
pub fn backlinks_text(title: &str, back: &[TextEntry], refl: &[TextEntry], pages: &[(String, u32, String)]) -> String {
    let mut out = format!("{title}\n");
    let section = |out: &mut String, name: &str, list: &[TextEntry]| {
        if list.is_empty() {
            return;
        }
        out.push_str(&format!("\n{name}\n"));
        for e in list {
            let olp = if e.olp.is_empty() { "Top".to_string() } else { e.olp.join(" > ") };
            out.push_str(&format!("\n{} ({olp})\n", link_text(&LinkTo::Node(e.id.to_string()), e.title, Dialect::Org)));
            if !e.preview.is_empty() {
                out.push_str(e.preview);
                out.push('\n');
            }
        }
    };
    section(&mut out, "Backlinks:", back);
    section(&mut out, "Reflinks:", refl);
    if !pages.is_empty() {
        out.push_str("\nPages:\n\n");
        for (nb, pid, label) in pages {
            out.push_str(&link_text(&LinkTo::Page(nb.clone(), *pid), label, Dialect::Org));
            out.push('\n');
        }
    }
    out
}

/// The `*Org Agenda*` buffer's text for `M-x org-todo-list`: its header line, then each TODO heading not done, in
/// file then position order: `  <file title>: [[file:<path>::<line>][<KEYWORD> <title>]]  :tags:`.
pub fn agenda_text(todos: &[RoamTodo]) -> String {
    let mut out = String::from("Global list of TODO items of type: ALL\n");
    for t in todos.iter().filter(|t| !t.done) {
        let desc = if t.title.is_empty() { t.keyword.clone() } else { format!("{} {}", t.keyword, t.title) };
        let link = link_text(&LinkTo::File(t.file.clone(), Some(t.line.to_string())), &desc, Dialect::Org);
        out.push_str(&format!("  {}: {link}", t.file_title));
        if !t.tags.is_empty() {
            out.push_str(&format!("  {}", tag_string(&t.tags)));
        }
        out.push('\n');
    }
    out
}

/// The node byte `at` of a file's text is in (the nearest enclosing one), as parse reads it.
pub fn node_at(text: &str, d: Dialect, rel: &str, at: usize, mtime: i64) -> Option<RoamNode> {
    let p = parse(rel, text, d, mtime);
    match d {
        Dialect::Md => p.nodes.into_iter().next(),
        Dialect::Org => {
            let o = org_of(text);
            match node_entry_at(&o, at)? {
                Entry::File => p.nodes.into_iter().find(|n| n.level == 0),
                Entry::Head(h) => {
                    let pos = o.ln[o.heads[h].line].at;
                    p.nodes.into_iter().find(|n| n.level > 0 && n.pos == pos)
                }
            }
        }
    }
}
