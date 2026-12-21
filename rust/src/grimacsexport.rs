//! Grimacs's export (Rust only, Grimacs, issue #555; docs/GRIMACS.md, section 2): Org's export dispatcher (C-c C-e
//! in an Org buffer) with three of its back ends: Markdown (ox-md: `m m` a file, `m M` a buffer), HTML (ox-html:
//! `h h`, `h H`) and plain text (ox-ascii: `t a`, `t A`). A file goes beside the note: `plan.org` to `plan.md`,
//! `plan.html`, `plan.txt` (written over, as Org writes over it).
//!
//! What goes out, as Org's defaults have it: the title (`#+title:`), headings with their TODO keywords (not their
//! priorities, tags or planning lines), paragraphs, lists (checkboxes too), tables (the rows before the first rule
//! its header), src, example and quote blocks, fixed-width lines, rules, and the inline markup and links. What does
//! not: comments, keywords, drawers. Unlike Org's defaults there is no table of contents and no section numbers (as
//! `#+OPTIONS: toc:nil num:nil`); a title, when there is one, is the top heading and the note's headings come below it.

use crate::grimacs::{cur, echo, st, Kind};
use crate::grimacskeys::Cmd;
use crate::prelude::*;
use crate::textview::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fmt {
    Md,
    Html,
    Text,
}

/// C-c C-e's keys so far: none, or the back end picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Pending {
    #[default]
    None,
    Dispatch,
    Back(Fmt),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ExportState {
    pending: Pending,
}

/// A list item: its depth, ordered or not, its checkbox (' ', 'X', '-'), its text.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    depth: usize,
    ordered: bool,
    check: Option<char>,
    text: String,
}

#[derive(Clone, Debug, PartialEq)]
enum Blk {
    Head { level: usize, todo: Option<String>, text: String },
    Para(String),
    List(Vec<Item>),
    Table(Vec<Option<Vec<String>>>),
    Code { lang: String, text: String },
    Quote(String),
    Rule,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Doc {
    title: Option<String>,
    blocks: Vec<Blk>,
}

/// A list item's line: its indentation, ordered or not, its checkbox, its text. Org's `*` bullet only indented.
fn item_of(line: &str) -> Option<(usize, bool, Option<char>, String)> {
    let ind = line.len() - line.trim_start().len();
    let r = &line[ind..];
    let (ordered, rest) = if let Some(x) = r.strip_prefix("- ").or_else(|| r.strip_prefix("+ ")).or_else(|| if ind > 0 { r.strip_prefix("* ") } else { None }) {
        (false, x)
    } else {
        let d = r.bytes().take_while(|c| c.is_ascii_digit()).count();
        if d == 0 || !(r[d..].starts_with(". ") || r[d..].starts_with(") ")) {
            return None;
        }
        (true, &r[d + 2..])
    };
    let rest = rest.trim_start();
    let (check, text) = match rest.get(..3) {
        Some("[ ]") => (Some(' '), &rest[3..]),
        Some("[X]") | Some("[x]") => (Some('X'), &rest[3..]),
        Some("[-]") => (Some('-'), &rest[3..]),
        _ => (None, rest),
    };
    Some((ind, ordered, check, text.trim().to_string()))
}

fn is_drawer_start(l: &str) -> bool {
    let t = l.trim();
    t.len() > 2 && t.starts_with(':') && t.ends_with(':') && !t.eq_ignore_ascii_case(":END:") && t[1..t.len() - 1].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

/// An Org text read into the blocks export writes.
fn parse(t: &str) -> Doc {
    let todo: std::collections::HashMap<usize, bool> = crate::roamfile::heads_todo(t).into_iter().filter_map(|(p, k)| k.map(|_| (p, true))).collect();
    let mut doc = Doc::default();
    let lines: Vec<(usize, &str)> = {
        let mut at = 0;
        t.split('\n').map(|l| {
            let s = at;
            at += l.len() + 1;
            (s, l)
        }).collect()
    };
    let mut para: Vec<&str> = Vec::new();
    let mut list: Vec<Item> = Vec::new();
    let mut table: Vec<Option<Vec<String>>> = Vec::new();
    let mut fixed: Vec<&str> = Vec::new();
    let flush = |doc: &mut Doc, para: &mut Vec<&str>, list: &mut Vec<Item>, table: &mut Vec<Option<Vec<String>>>, fixed: &mut Vec<&str>| {
        if !para.is_empty() {
            doc.blocks.push(Blk::Para(para.join("\n")));
            para.clear();
        }
        if !list.is_empty() {
            doc.blocks.push(Blk::List(std::mem::take(list)));
        }
        if !table.is_empty() {
            doc.blocks.push(Blk::Table(std::mem::take(table)));
        }
        if !fixed.is_empty() {
            doc.blocks.push(Blk::Code { lang: String::new(), text: fixed.join("\n") });
            fixed.clear();
        }
    };
    let mut i = 0;
    let mut list_ind: Vec<usize> = Vec::new();
    while i < lines.len() {
        let (at, l) = lines[i];
        let tl = l.trim_start();
        let low = tl.to_ascii_lowercase();
        i += 1;
        if let Some(rest) = low.strip_prefix("#+begin_") {
            flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            let kind = rest.split_whitespace().next().unwrap_or("").to_string();
            let arg = tl.split_whitespace().nth(1).unwrap_or("").to_string();
            let end = format!("#+end_{kind}");
            let mut body = Vec::new();
            while i < lines.len() && !lines[i].1.trim_start().to_ascii_lowercase().starts_with(&end) {
                body.push(lines[i].1);
                i += 1;
            }
            i += 1;
            let text = body.join("\n");
            match kind.as_str() {
                "src" => doc.blocks.push(Blk::Code { lang: arg, text }),
                "example" => doc.blocks.push(Blk::Code { lang: String::new(), text }),
                "quote" | "verse" | "center" => doc.blocks.push(if kind == "quote" { Blk::Quote(text) } else { Blk::Para(text) }),
                _ => {}
            }
            continue;
        }
        if let Some(v) = low.strip_prefix("#+title:") {
            let _ = v;
            doc.title = Some(tl[8..].trim().to_string()).filter(|x| !x.is_empty());
            continue;
        }
        if tl.starts_with("#+") || tl == "#" || tl.starts_with("# ") {
            continue;
        }
        if is_drawer_start(l) {
            while i < lines.len() && !lines[i].1.trim().eq_ignore_ascii_case(":END:") {
                i += 1;
            }
            i += 1;
            continue;
        }
        if ["SCHEDULED:", "DEADLINE:", "CLOSED:"].iter().any(|p| tl.starts_with(p)) {
            continue;
        }
        let stars = l.bytes().take_while(|&c| c == b'*').count();
        if stars > 0 && l.as_bytes().get(stars) == Some(&b' ') {
            flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            list_ind.clear();
            let kw = todo.contains_key(&at);
            let todo_word = kw.then(|| l[stars..].trim_start().split(' ').next().unwrap_or("").to_string());
            doc.blocks.push(Blk::Head { level: stars, todo: todo_word, text: crate::grimacsorg::title_of(l, kw) });
            continue;
        }
        if tl.starts_with('|') {
            if table.is_empty() {
                flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            }
            table.push(crate::grimacstable::cells_of(l));
            continue;
        }
        if tl == ":" || tl.starts_with(": ") {
            if fixed.is_empty() {
                flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            }
            fixed.push(tl.get(2..).unwrap_or(""));
            continue;
        }
        if tl.len() >= 5 && tl.bytes().all(|c| c == b'-') {
            flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            doc.blocks.push(Blk::Rule);
            continue;
        }
        if tl.is_empty() {
            if !list.is_empty() && lines.get(i).is_some_and(|n| item_of(n.1).is_some()) {
                continue;
            }
            flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            list_ind.clear();
            continue;
        }
        if let Some((ind, ordered, check, text)) = item_of(l) {
            if list.is_empty() {
                flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            }
            while list_ind.last().is_some_and(|&x| x > ind) {
                list_ind.pop();
            }
            if list_ind.last() != Some(&ind) {
                list_ind.push(ind);
            }
            list.push(Item { depth: list_ind.len() - 1, ordered, check, text });
            continue;
        }
        // (a line under an item, indented: more of its text)
        if let Some(last) = list.last_mut() {
            if l.len() - tl.len() > 0 {
                last.text.push(' ');
                last.text.push_str(tl.trim_end());
                continue;
            }
        }
        if !list.is_empty() || !table.is_empty() || !fixed.is_empty() {
            flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
            list_ind.clear();
        }
        para.push(tl.trim_end());
    }
    flush(&mut doc, &mut para, &mut list, &mut table, &mut fixed);
    doc
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A link's target as the exported note points to it: an `id:` link to the note holding the node, a `file:` link to
/// a note, both with the export's extension; a web address as it is. With the node's title when it has no words.
fn link_target(target: &str, f: Fmt) -> (String, Option<String>) {
    let ext = match f {
        Fmt::Md => ".md",
        Fmt::Html => ".html",
        Fmt::Text => ".txt",
    };
    let retarget = |rel: &str| {
        let stem = rel.strip_suffix(".org").or_else(|| rel.strip_suffix(".md")).unwrap_or(rel);
        format!("{stem}{ext}")
    };
    if let Some(id) = target.strip_prefix("id:") {
        return match crate::roam::roam_node(id) {
            Some(n) => (retarget(&n.file), Some(n.title)),
            None => (String::new(), None),
        };
    }
    if let Some(p) = target.strip_prefix("file:") {
        let p = p.split("::").next().unwrap_or(p);
        return (if p.ends_with(".org") { retarget(p) } else { p.to_string() }, None);
    }
    (target.to_string(), None)
}

/// Org's emphasis markers around `s[i]`: where the closing one is, when `s[i]` opens one.
fn emphasis_end(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    let m = b[i];
    if i > 0 && !b" \t('\"{-\n".contains(&b[i - 1]) {
        return None;
    }
    if b.get(i + 1).is_none_or(|c| c.is_ascii_whitespace() || *c == m) {
        return None;
    }
    let mut j = i + 2;
    while j < b.len() {
        if b[j] == b'\n' {
            return None;
        }
        if b[j] == m && !b[j - 1].is_ascii_whitespace() && b.get(j + 1).is_none_or(|c| b" \t-.,:!?;'\")}[\n".contains(c)) {
            return Some(j);
        }
        j += 1;
    }
    None
}

/// A paragraph's inline markup and links in the export's own terms.
fn inline(s: &str, f: Fmt) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let mut i = 0;
    let b = s.as_bytes();
    while i < s.len() {
        if s[i..].starts_with("[[") {
            if let Some(close) = s[i..].find("]]") {
                let inner = &s[i + 2..i + close];
                let (target, desc) = match inner.split_once("][") {
                    Some((t, d)) => (t, Some(d.to_string())),
                    None => (inner, None),
                };
                let (url, title) = link_target(target, f);
                let words = desc.or(title).unwrap_or_else(|| target.to_string());
                let words = inline(&words, f);
                out.push_str(&match f {
                    _ if url.is_empty() => words,
                    Fmt::Md => format!("[{words}]({url})"),
                    Fmt::Html => format!("<a href=\"{}\">{words}</a>", esc(&url)),
                    Fmt::Text if words == url => format!("<{url}>"),
                    Fmt::Text => format!("{words} <{url}>"),
                });
                i += close + 2;
                continue;
            }
        }
        let c = b[i];
        if b"*/_=~+".contains(&c) {
            if let Some(j) = emphasis_end(s, i) {
                let body = &s[i + 1..j];
                let verbatim = c == b'=' || c == b'~';
                let inner = if verbatim {
                    if f == Fmt::Html { esc(body) } else { body.to_string() }
                } else {
                    inline(body, f)
                };
                out.push_str(&match (f, c) {
                    (Fmt::Md, b'*') => format!("**{inner}**"),
                    (Fmt::Md, b'/') => format!("*{inner}*"),
                    (Fmt::Md, b'_') => format!("_{inner}_"),
                    (Fmt::Md, b'+') => format!("~~{inner}~~"),
                    (Fmt::Md, _) => format!("`{inner}`"),
                    (Fmt::Html, b'*') => format!("<b>{inner}</b>"),
                    (Fmt::Html, b'/') => format!("<i>{inner}</i>"),
                    (Fmt::Html, b'_') => format!("<span class=\"underline\">{inner}</span>"),
                    (Fmt::Html, b'+') => format!("<del>{inner}</del>"),
                    (Fmt::Html, _) => format!("<code>{inner}</code>"),
                    (Fmt::Text, b'=' | b'~') => format!("`{inner}'"),
                    (Fmt::Text, _) => format!("{}{inner}{}", c as char, c as char),
                });
                i = j + 1;
                continue;
            }
        }
        let ch = s[i..].chars().next().unwrap();
        match (f, ch) {
            (Fmt::Html, '&') => out.push_str("&amp;"),
            (Fmt::Html, '<') => out.push_str("&lt;"),
            (Fmt::Html, '>') => out.push_str("&gt;"),
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }
    out
}

/// The rows of a table before its first rule (the header), and the rest; rules left out.
fn split_table(rows: &[Option<Vec<String>>]) -> (Vec<Vec<String>>, Vec<Vec<String>>) {
    let first_rule = rows.iter().position(|r| r.is_none());
    let data = |r: &[Option<Vec<String>>]| r.iter().flatten().cloned().collect::<Vec<_>>();
    match first_rule {
        Some(k) if k > 0 => (data(&rows[..k]), data(&rows[k..])),
        _ => (Vec::new(), data(rows)),
    }
}

/// A document written in the export's own terms.
fn write(d: &Doc, f: Fmt) -> String {
    let shift = d.title.is_some() as usize;
    let mut parts: Vec<String> = Vec::new();
    if let Some(t) = &d.title {
        parts.push(match f {
            Fmt::Md => format!("# {}", inline(t, f)),
            Fmt::Html => format!("<h1 class=\"title\">{}</h1>", inline(t, f)),
            Fmt::Text => format!("{t}\n{}", "=".repeat(t.chars().count().max(1))),
        });
    }
    for blk in &d.blocks {
        parts.push(match blk {
            Blk::Head { level, todo, text } => {
                let lv = (level + shift).min(6);
                let words = match todo {
                    Some(k) if f == Fmt::Html => format!("<span class=\"todo {k}\">{k}</span> {}", inline(text, f)),
                    Some(k) => format!("{k} {}", inline(text, f)),
                    None => inline(text, f),
                };
                match f {
                    Fmt::Md => format!("{} {words}", "#".repeat(lv)),
                    Fmt::Html => format!("<h{lv}>{words}</h{lv}>"),
                    Fmt::Text if lv <= 2 => {
                        let n = words.chars().count().max(1);
                        format!("{words}\n{}", if lv == 1 { "=" } else { "-" }.repeat(n))
                    }
                    Fmt::Text => format!("{}* {words}", "  ".repeat(lv - 3)),
                }
            }
            Blk::Para(p) => match f {
                Fmt::Html => format!("<p>\n{}\n</p>", inline(p, f)),
                _ => inline(p, f),
            },
            Blk::List(items) => match f {
                Fmt::Html => html_list(items),
                _ => items
                    .iter()
                    .map(|it| {
                        let box_ = match it.check {
                            Some(' ') => "[ ] ",
                            Some('-') => "[-] ",
                            Some(_) => if f == Fmt::Md { "[x] " } else { "[X] " },
                            None => "",
                        };
                        format!("{}{} {box_}{}", "    ".repeat(it.depth), if it.ordered { "1." } else { "-" }, inline(&it.text, f))
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            },
            Blk::Table(rows) => match f {
                Fmt::Text => crate::grimacstable::render_rows(rows),
                Fmt::Md => {
                    let (head, body) = split_table(rows);
                    let (head, body) = if head.is_empty() && !body.is_empty() { (vec![body[0].clone()], body[1..].to_vec()) } else { (head, body) };
                    let n = head.iter().chain(body.iter()).map(|r| r.len()).max().unwrap_or(1);
                    let row = |r: &Vec<String>| format!("| {} |", (0..n).map(|c| inline(r.get(c).map_or("", |x| x.as_str()), f)).collect::<Vec<_>>().join(" | "));
                    let mut out: Vec<String> = head.iter().map(row).collect();
                    out.push(format!("|{}|", vec!["---"; n].join("|")));
                    out.extend(body.iter().map(row));
                    out.join("\n")
                }
                Fmt::Html => {
                    let (head, body) = split_table(rows);
                    let cells = |r: &Vec<String>, tag: &str| format!("<tr>{}</tr>", r.iter().map(|c| format!("<{tag}>{}</{tag}>", inline(c, f))).collect::<String>());
                    let mut out = String::from("<table>\n");
                    if !head.is_empty() {
                        out.push_str(&format!("<thead>\n{}\n</thead>\n", head.iter().map(|r| cells(r, "th")).collect::<Vec<_>>().join("\n")));
                    }
                    out.push_str(&format!("<tbody>\n{}\n</tbody>\n</table>", body.iter().map(|r| cells(r, "td")).collect::<Vec<_>>().join("\n")));
                    out
                }
            },
            Blk::Code { lang, text } => match f {
                Fmt::Md => format!("```{lang}\n{text}\n```"),
                Fmt::Html if lang.is_empty() => format!("<pre class=\"example\">\n{}\n</pre>", esc(text)),
                Fmt::Html => format!("<pre class=\"src src-{}\">\n{}\n</pre>", esc(lang), esc(text)),
                Fmt::Text => text.lines().map(|l| format!("  {l}")).collect::<Vec<_>>().join("\n"),
            },
            Blk::Quote(q) => match f {
                Fmt::Md => q.lines().map(|l| if l.trim().is_empty() { ">".to_string() } else { format!("> {}", inline(l.trim(), f)) }).collect::<Vec<_>>().join("\n"),
                Fmt::Html => format!("<blockquote>\n<p>\n{}\n</p>\n</blockquote>", inline(q.trim(), f)),
                Fmt::Text => q.lines().map(|l| format!("  {}", inline(l.trim(), f))).collect::<Vec<_>>().join("\n"),
            },
            Blk::Rule => match f {
                Fmt::Md => "---".to_string(),
                Fmt::Html => "<hr>".to_string(),
                Fmt::Text => "-".repeat(40),
            },
        });
    }
    let body = parts.join("\n\n");
    match f {
        Fmt::Html => {
            let title = d.title.as_deref().map_or(String::new(), esc);
            format!("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n</head>\n<body>\n{body}\n</body>\n</html>\n")
        }
        _ => format!("{body}\n"),
    }
}

/// HTML's nested lists for a list's items.
fn html_list(items: &[Item]) -> String {
    let mut out = String::new();
    // (the open lists: each depth's ordered or not)
    let mut open: Vec<bool> = Vec::new();
    for (k, it) in items.iter().enumerate() {
        while open.len() > it.depth + 1 {
            out.push_str(&format!("</li>\n</{}>\n", if open.pop().unwrap() { "ol" } else { "ul" }));
        }
        if open.len() == it.depth + 1 {
            out.push_str("</li>\n");
        }
        while open.len() < it.depth + 1 {
            if k > 0 && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(if it.ordered { "<ol>\n" } else { "<ul>\n" });
            open.push(it.ordered);
        }
        let box_ = match it.check {
            Some(' ') => "<code>[&#xa0;]</code> ",
            Some('-') => "<code>[-]</code> ",
            Some(_) => "<code>[X]</code> ",
            None => "",
        };
        out.push_str(&format!("<li>{box_}{}", inline(&it.text, Fmt::Html)));
    }
    while let Some(o) = open.pop() {
        out.push_str(&format!("</li>\n</{}>", if o { "ol" } else { "ul" }));
        if !open.is_empty() {
            out.push('\n');
        }
    }
    out
}

/// An Org text exported.
pub(crate) fn export(t: &str, f: Fmt) -> String {
    write(&parse(t), f)
}

/// The note exported, to a buffer or to a file beside it.
fn export_now(a: &mut App, f: Fmt, file: bool) {
    if cur(a).doc.dialect != Dialect::Org {
        return;
    }
    let out = export(cur(a).doc.buf.text(), f);
    let (ext, name, d) = match f {
        Fmt::Md => (".md", "*Org MD Export*", Dialect::Md),
        Fmt::Html => (".html", "*Org HTML Export*", Dialect::Fixed),
        Fmt::Text => (".txt", "*Org ASCII Export*", Dialect::Fixed),
    };
    if !file {
        crate::grimacscmd::special(a, Kind::Export, name, &out, d);
        return;
    }
    let rel = cur(a).rel().to_string();
    if rel.is_empty() {
        // TRANSLATORS: Grimacs's echo area when C-c C-e is asked for a file from a buffer that is no note.
        echo(a, tr("Only a note can be exported to a file"));
        return;
    }
    let stem = rel.strip_suffix(".org").or_else(|| rel.strip_suffix(".ORG")).unwrap_or(&rel);
    let to = format!("{stem}{ext}");
    let ok = if f == Fmt::Md {
        crate::grimacsrefile::note_edit(a, &to, |t| vec![TextEdit { at: 0, del: t.len(), ins: out.clone() }])
    } else {
        // (no note: its path is the note's own, in the same folder, with the export's extension)
        crate::roam::roam_abs_of(&rel).is_some_and(|abs| {
            let stem = abs.strip_suffix(".org").or_else(|| abs.strip_suffix(".ORG")).unwrap_or(&abs);
            write_file_atomic(&format!("{stem}{ext}"), out.as_bytes()) == 0
        })
    };
    let shown = to.rsplit('/').next().unwrap_or(&to).to_string();
    if ok {
        // TRANSLATORS: Grimacs's echo area after C-c C-e wrote a file: %s its name (plan.md).
        echo(a, &cformat!(tr("Exported to %s"), shown.as_str()));
    } else {
        echo(a, &cformat!(tr("Cannot write %s"), shown.as_str()));
    }
}

fn ex(a: &mut App) -> &mut ExportState {
    &mut st(a).export
}

/// The keys after C-c C-e: a back end (m, h, t), then what of it (the letter again a file; capital, a buffer). False
/// with nothing pending.
pub(crate) fn pending_key(a: &mut App, ch: &str) -> bool {
    match std::mem::take(&mut ex(a).pending) {
        Pending::None => false,
        Pending::Dispatch => {
            let f = match ch {
                "m" => Fmt::Md,
                "h" => Fmt::Html,
                "t" => Fmt::Text,
                _ => {
                    echo(a, tr("Quit"));
                    return true;
                }
            };
            ex(a).pending = Pending::Back(f);
            echo(a, match f {
                // TRANSLATORS: Grimacs's echo area after C-c C-e m: `m` and `M` are keys (keep them).
                Fmt::Md => tr("Markdown: m to a file, M to a buffer"),
                // TRANSLATORS: Grimacs's echo area after C-c C-e h: `h` and `H` are keys (keep them).
                Fmt::Html => tr("HTML: h to a file, H to a buffer"),
                // TRANSLATORS: Grimacs's echo area after C-c C-e t: `a` and `A` are keys (keep them).
                Fmt::Text => tr("Plain text: a to a file, A to a buffer"),
            });
            true
        }
        Pending::Back(f) => {
            let file = match (f, ch) {
                (Fmt::Md, "m") | (Fmt::Html, "h") | (Fmt::Text, "a" | "u" | "l") => true,
                (Fmt::Md, "M") | (Fmt::Html, "H") | (Fmt::Text, "A" | "U" | "L") => false,
                _ => {
                    echo(a, tr("Quit"));
                    return true;
                }
            };
            export_now(a, f, file);
            true
        }
    }
}

/// The commands of this module, by Cmd. False for any other.
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::Export => {
            if cur(a).doc.dialect == Dialect::Org {
                ex(a).pending = Pending::Dispatch;
                // TRANSLATORS: Grimacs's echo area after C-c C-e (Org's export dispatcher): `m`, `h` and `t` are keys
                // (keep them). About 900 px at 44 px.
                echo(a, tr("Export: m Markdown, h HTML, t plain text"));
            }
        }
        Cmd::ExportMdFile => export_now(a, Fmt::Md, true),
        Cmd::ExportMdBuffer => export_now(a, Fmt::Md, false),
        Cmd::ExportHtmlFile => export_now(a, Fmt::Html, true),
        Cmd::ExportHtmlBuffer => export_now(a, Fmt::Html, false),
        Cmd::ExportTextFile => export_now(a, Fmt::Text, true),
        Cmd::ExportTextBuffer => export_now(a, Fmt::Text, false),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTE: &str = "#+title: Plan\n#+filetags: :x:\n:PROPERTIES:\n:ID: 1\n:END:\n* TODO [#A] Shop :errand:\nSCHEDULED: <2026-12-16 Wed>\nBuy *milk* and /bread/, see [[https://example.org][the list]].\n- [ ] eggs\n  - small\n- [X] tea\n\n# a comment\n** Table\n| a | b |\n|---+---|\n| 1 | 2 |\n#+begin_src rust\nfn main() {}\n#+end_src\n: fixed <x>\n-----\n";

    #[test]
    fn org_reads_into_blocks() {
        let d = parse(NOTE);
        assert_eq!(d.title.as_deref(), Some("Plan"));
        assert_eq!(d.blocks[0], Blk::Head { level: 1, todo: Some("TODO".into()), text: "Shop".into() });
        assert!(matches!(&d.blocks[1], Blk::Para(p) if p.starts_with("Buy *milk*")));
        assert_eq!(d.blocks[2], Blk::List(vec![Item { depth: 0, ordered: false, check: Some(' '), text: "eggs".into() }, Item { depth: 1, ordered: false, check: None, text: "small".into() }, Item { depth: 0, ordered: false, check: Some('X'), text: "tea".into() }]));
        assert!(matches!(&d.blocks[4], Blk::Table(r) if r.len() == 3 && r[1].is_none()));
        assert_eq!(d.blocks[5], Blk::Code { lang: "rust".into(), text: "fn main() {}".into() });
        assert_eq!(d.blocks[6], Blk::Code { lang: String::new(), text: "fixed <x>".into() });
        assert_eq!(d.blocks[7], Blk::Rule);
        assert_eq!(d.blocks.len(), 8);
    }

    #[test]
    fn markdown_html_and_text_out() {
        let md = export(NOTE, Fmt::Md);
        assert_eq!(md, "# Plan\n\n## TODO Shop\n\nBuy **milk** and *bread*, see [the list](https://example.org).\n\n- [ ] eggs\n    - small\n- [x] tea\n\n### Table\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn main() {}\n```\n\n```\nfixed <x>\n```\n\n---\n");
        let html = export(NOTE, Fmt::Html);
        assert!(html.contains("<title>Plan</title>") && html.contains("<h1 class=\"title\">Plan</h1>"));
        assert!(html.contains("<h2><span class=\"todo TODO\">TODO</span> Shop</h2>"));
        assert!(html.contains("Buy <b>milk</b> and <i>bread</i>, see <a href=\"https://example.org\">the list</a>."));
        assert!(html.contains("<ul>\n<li><code>[&#xa0;]</code> eggs\n<ul>\n<li>small</li>\n</ul>\n</li>\n<li><code>[X]</code> tea</li>\n</ul>"), "{html}");
        assert!(html.contains("<thead>\n<tr><th>a</th><th>b</th></tr>\n</thead>") && html.contains("<pre class=\"example\">\nfixed &lt;x&gt;\n</pre>"));
        let txt = export(NOTE, Fmt::Text);
        assert!(txt.starts_with("Plan\n====\n\nTODO Shop\n---------\n\nBuy *milk* and /bread/, see the list <https://example.org>.\n"), "{txt}");
        assert!(txt.contains("| a | b |\n|---+---|\n| 1 | 2 |"));
        assert_eq!(inline("a=b= and x = y = z", Fmt::Md), "a=b= and x = y = z", "no markup inside words or around spaces");
        assert_eq!(inline("~code~ +gone+ _u_", Fmt::Md), "`code` ~~gone~~ _u_");
    }
}
