//! Org lines (Rust only, Grimacs, issue #492): what a line of an `.org` text is, beside notemd.rs's Markdown, in
//! notemd's own shape (MdLine, its parts as Span), so the text view lays out and draws both the same way; what Enter,
//! a box's tap, Ctrl+B and Ctrl+I change in Org; and the edit helpers Grimacs's keys call (M-RET, M-Left, M-Right).
//! The text stays as it is: every marker is kept on screen in a lighter gray, so what the caret edits is what is seen.
//!
//! The subset read (docs/GRIMACS.md, section 3): headings (`*`s at the line's start, then a space; `*bold*` is no
//! heading) with a TODO or DONE keyword, a priority cookie and tags at the end; `#+title:` and other `#+key:` lines;
//! blocks `#+begin_<kind>` .. `#+end_<kind>` in any case (src, example, export and comment ones verbatim: nothing in
//! them read as Org); drawers `:NAME:` .. `:END:` (a heading ends one too, as none holds one); `# ` comments;
//! fixed-width `: ` lines; table rows; rules of five or more dashes; list items (`-`, `+`, `1.`, `1)`, and `*` only
//! indented) with a box `[ ]`, `[X]` (`[x]` read too) or `[-]`; and the emphasis `*bold*`, `/italic/`, `_underline_`,
//! `+strike+`, `=verbatim=` and `~code~` with Org's own rules for what may stand around a marker (notelink's
//! org_pre and org_post). Each line is read with only what the line above left open (Carry): a block or a drawer
//! never closed runs to the text's end (Org would read its first line as text), as a code fence does in Markdown.

use crate::notelink::{links_in_line, org_post, org_pre, NoteLink};
use crate::notemd::{lines_touched, Block, Carry, Edit, Edits, Enter, MdLine, OrgBlock, Span};
use crate::textview::{Dialect, TextEdit};

/// One level of an Org list's indent (Tab, M-Right), and what Shift+Tab and M-Left take away at most.
pub const ORG_INDENT: &str = "  ";

/// The emphasis markers, in the order Closers keeps them.
const MARKS: &[u8; 6] = b"*/_+=~";

/// How deep emphasis is read inside emphasis (deeper is plain text).
const EMPH_DEPTH: u8 = 8;

/// After `#+<which>` (`begin_` or `end_`, any case) at the start of `rest`: the block's kind (up to white space)
/// and what follows it.
fn block_word<'a>(rest: &'a str, which: &str) -> Option<(&'a str, &'a str)> {
    let head = 2 + which.len();
    if rest.len() <= head || !rest.starts_with("#+") || !rest.as_bytes()[2..head].eq_ignore_ascii_case(which.as_bytes()) {
        return None;
    }
    let tail = &rest[head..];
    let n = tail.find([' ', '\t']).unwrap_or(tail.len());
    (n > 0).then(|| (&tail[..n], &tail[n..]))
}

/// The heading's level when s is one: one or more `*` at its very start, then a space or a tab.
fn heading_level(s: &str) -> Option<usize> {
    let n = s.bytes().take_while(|&c| c == b'*').count();
    (n > 0 && matches!(s.as_bytes().get(n), Some(b' ' | b'\t'))).then_some(n)
}

/// Where an Org list item's marker ends at `lead` in s (its white space after included): `-` or `+`, `*` only when
/// indented, or one to nine digits and `.` or `)`; then white space or the line's end.
fn item_marker(s: &str, lead: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut j = lead;
    match b.get(j) {
        Some(b'-' | b'+') => j += 1,
        Some(b'*') if lead > 0 => j += 1,
        Some(c) if c.is_ascii_digit() => {
            while j < b.len() && j - lead < 9 && b[j].is_ascii_digit() {
                j += 1;
            }
            if !matches!(b.get(j), Some(b'.' | b')')) {
                return None;
            }
            j += 1;
        }
        _ => return None,
    }
    match b.get(j) {
        None => Some(j),
        Some(b' ' | b'\t') => Some(j + 1),
        _ => None,
    }
}

/// A `#+key:` line at the start of `rest`: where its colon is (the key: no white space, the colon before a space, a
/// tab or the line's end).
fn keyword_colon(rest: &str) -> Option<usize> {
    let b = rest.as_bytes();
    if !rest.starts_with("#+") {
        return None;
    }
    for (k, &c) in b.iter().enumerate().skip(2) {
        if c.is_ascii_whitespace() {
            return None;
        }
        if c == b':' && k > 2 && matches!(b.get(k + 1), None | Some(b' ' | b'\t')) {
            return Some(k);
        }
    }
    None
}

/// Whether `rest` (a line without its leading white space) is a drawer's line `:NAME:` alone: the name, if so.
fn drawer_name(rest: &str) -> Option<&str> {
    let t = rest.trim_end();
    let name = t.strip_prefix(':')?.strip_suffix(':')?;
    (!name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')).then_some(name)
}

/// What a line is, its markers and what it leaves open, without its emphasis (org_line_after adds that).
fn classify(s: &str, carried: Carry) -> MdLine {
    let whole = |block: Block, carry: Carry| MdLine { block, marker_end: s.len(), carry, ..Default::default() };
    let lead = s.len() - s.trim_start_matches([' ', '\t']).len();
    let rest = &s[lead..];
    let mut in_block = None;
    match carried {
        Carry::Block(k) => {
            if block_word(rest, "end_").is_some_and(|(kind, after)| after.trim().is_empty() && k.closed_by(kind)) {
                return whole(Block::Fence, Carry::None);
            }
            if k.verbatim {
                return whole(Block::Code, carried);
            }
            in_block = Some(carried);
        }
        Carry::Drawer => {
            if rest.trim_end().eq_ignore_ascii_case(":END:") {
                return whole(Block::Drawer, Carry::None);
            }
            if heading_level(s).is_none() {
                return whole(Block::Drawer, Carry::Drawer);
            }
        }
        _ => {}
    }
    // (inside a quote, center, verse or other block: what it holds is read, a heading's stars not; it stays open)
    let carry = in_block.unwrap_or(Carry::None);
    if in_block.is_none() {
        if let Some(n) = heading_level(s) {
            return MdLine { block: Block::Heading(n.min(255) as u8), marker_start: 0, marker_end: n + 1, ..Default::default() };
        }
    }
    if rest.starts_with("#+") {
        if in_block.is_none() {
            if let Some((kind, _)) = block_word(rest, "begin_") {
                return whole(Block::Fence, Carry::Block(OrgBlock::of(kind)));
            }
        }
        if let Some(c) = keyword_colon(rest) {
            if rest[2..c].eq_ignore_ascii_case("title") {
                let me = lead + c + 1 + rest[c + 1..].len() - rest[c + 1..].trim_start_matches([' ', '\t']).len();
                return MdLine { block: Block::Title, marker_start: lead, marker_end: me, carry, ..Default::default() };
            }
        }
        return whole(Block::Keyword, carry);
    }
    if rest == "#" || rest.starts_with("# ") || rest.starts_with("#\t") {
        return whole(Block::Comment, carry);
    }
    if let Some(name) = drawer_name(rest) {
        let opens = !name.eq_ignore_ascii_case("END") && in_block.is_none();
        return whole(Block::Drawer, if opens { Carry::Drawer } else { carry });
    }
    if rest == ":" || rest.starts_with(": ") {
        return whole(Block::Code, carry);
    }
    if rest.starts_with('|') {
        return MdLine { block: Block::Table, marker_start: lead, marker_end: lead, carry, ..Default::default() };
    }
    let t = rest.trim_end();
    if t.len() >= 5 && t.bytes().all(|c| c == b'-') {
        return MdLine { block: Block::Rule, marker_start: lead, marker_end: s.len(), carry, ..Default::default() };
    }
    let mut m = MdLine { marker_start: lead, marker_end: lead, carry, ..Default::default() };
    if let Some(e) = item_marker(s, lead) {
        m.block = Block::Item;
        m.marker_end = e;
        let r = &s.as_bytes()[e..];
        if r.len() >= 3 && r[0] == b'[' && r[2] == b']' && matches!(r[1], b' ' | b'X' | b'x' | b'-') && matches!(r.get(3), None | Some(b' ' | b'\t')) {
            m.block = match r[1] {
                b' ' => Block::Task(false),
                b'-' => Block::Partial,
                _ => Block::Task(true),
            };
            m.box_at = e;
            m.marker_end = (e + 4).min(s.len());
        }
    }
    m
}

/// A heading's parts after its stars: where its title starts (after the TODO keyword and the priority cookie), the
/// cookie's bytes (`[#A]`), and where its title ends (before its tags and the white space before them).
fn heading_title(s: &str, m: &MdLine) -> (usize, Option<(usize, usize)>, usize) {
    let b = s.as_bytes();
    let skip_ws = |mut i: usize| {
        while i < b.len() && matches!(b[i], b' ' | b'\t') {
            i += 1;
        }
        i
    };
    let mut t0 = m.todo.map_or(m.marker_end, |(_, e, _)| skip_ws(e));
    let mut prio = None;
    if s[t0..].starts_with("[#") {
        if let Some(c) = s[t0..].bytes().take(6).position(|c| c == b']').filter(|&c| c >= 3) {
            prio = Some((t0, t0 + c + 1));
            t0 = skip_ws(t0 + c + 1);
        }
    }
    let end = if m.tags > 0 { s[..m.tags].trim_end_matches([' ', '\t']).len().max(t0) } else { s.len() };
    (t0.min(end), prio, end)
}

/// Each marker's closing places on the line (Org's: after something that is not white space, at the line's end or
/// before org_post), made the first time a marker is asked for: an opening marker finds its closing one with a search,
/// so a line costs about its length, whatever it holds.
#[derive(Default)]
struct Closers {
    v: [Option<Vec<u32>>; 6],
}

impl Closers {
    fn first(&mut self, b: &[u8], mark: usize, from: usize) -> Option<usize> {
        let c = MARKS[mark];
        let v = self.v[mark].get_or_insert_with(|| {
            (1..b.len()).filter(|&k| b[k] == c && !b[k - 1].is_ascii_whitespace() && b.get(k + 1).is_none_or(|&x| org_post(x))).map(|k| k as u32).collect()
        });
        let k = v.partition_point(|&p| (p as usize) < from);
        v.get(k).map(|&p| p as usize)
    }
}

/// The emphasis of s[from..to] (a part read on its own: a line's text, a link's description, an emphasis's inside),
/// left to right, an inner one after the one that holds it: an opening marker at the part's start or after org_pre,
/// not before white space; its closing one the first after it that closes (Closers), or the part's last byte when
/// that closes there. Links are passed over, their descriptions read on their own; nothing inside `=..=` and `~..~`.
fn emph_scan(s: &str, from: usize, to: usize, links: &[NoteLink], cl: &mut Closers, depth: u8, out: &mut Vec<(usize, usize, u8)>) {
    let b = s.as_bytes();
    let mut i = from;
    let mut li = links.partition_point(|l| l.start < from);
    while i < to {
        while links.get(li).is_some_and(|l| l.start < i) {
            li += 1;
        }
        if let Some(l) = links.get(li).filter(|l| l.start == i && l.end <= to) {
            if let Some((d0, d1)) = l.desc.filter(|_| depth < EMPH_DEPTH) {
                emph_scan(s, d0, d1, links, cl, depth + 1, out);
            }
            i = l.end;
            li += 1;
            continue;
        }
        let c = b[i];
        if let Some(mi) = MARKS.iter().position(|&m| m == c) {
            if (i == from || org_pre(b[i - 1])) && i + 1 < to && !b[i + 1].is_ascii_whitespace() {
                let found = cl.first(b, mi, i + 2).filter(|&k| k < to);
                let at_end = (to >= i + 3 && b[to - 1] == c && !b[to - 2].is_ascii_whitespace()).then_some(to - 1);
                let k = match (found, at_end) {
                    (Some(x), Some(y)) => Some(x.min(y)),
                    (x, y) => x.or(y),
                };
                if let Some(k) = k {
                    out.push((i, k, c));
                    if c != b'=' && c != b'~' && depth < EMPH_DEPTH {
                        emph_scan(s, i + 1, k, links, cl, depth + 1, out);
                    }
                    i = k + 1;
                    continue;
                }
            }
        }
        i += 1;
        while i < to && !s.is_char_boundary(i) {
            i += 1;
        }
    }
}

/// What a line (no line break in it) is, as Org, with nothing open above it.
pub fn org_line(s: &str) -> MdLine {
    org_line_after(s, Carry::None)
}

/// What a line (no line break in it) is, as Org, with what the line above left open (`carried`: an Org block or a
/// drawer; Markdown's fence and front matter mean nothing here): its kind, markers, box, TODO keyword, tags and
/// emphasis, and what it leaves open for the line after it.
pub fn org_line_after(s: &str, carried: Carry) -> MdLine {
    let mut m = classify(s, carried);
    let text_from = match m.block {
        Block::Heading(_) => {
            let me = m.marker_end;
            for (kw, done) in [("TODO", false), ("DONE", true)] {
                if s[me..].starts_with(kw) && matches!(s.as_bytes().get(me + 4), None | Some(b' ' | b'\t')) {
                    m.todo = Some((me, me + 4, done));
                }
            }
            // tags: the line's last word, `:a:b:`, after white space
            let t = s.trim_end_matches([' ', '\t']);
            if let Some(ws) = t.rfind([' ', '\t']).filter(|&w| w + 1 >= me && t.ends_with(':')) {
                let tok = &t[ws + 1..];
                if tok.len() >= 3 && tok.starts_with(':') && tok.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '@' | '#' | '%' | ':')) && m.todo.is_none_or(|(_, e, _)| ws + 1 > e) {
                    m.tags = ws + 1;
                }
            }
            Some(heading_title(s, &m))
        }
        Block::Plain | Block::Item | Block::Task(_) | Block::Partial | Block::Title => Some((m.marker_end, None, s.len())),
        _ => None,
    };
    if let Some((from, _, to)) = text_from {
        if s[from..to].bytes().any(|c| MARKS.contains(&c)) {
            let links = links_in_line(s, Dialect::Org);
            emph_scan(s, from, to, &links, &mut Closers::default(), 0, &mut m.emph);
        }
    }
    m
}

/// A part of the line from `start` to `end` in the look of `base`, when it is not empty.
fn push(out: &mut Vec<Span>, start: usize, end: usize, base: Span) {
    if end > start {
        out.push(Span { start, end, ..base });
    }
}

/// s[from..to] with its emphasis (the list from `*k` on, an inner one after the one that holds it): each marker in
/// gray, what it holds in its look over `base`.
fn walk(emph: &[(usize, usize, u8)], k: &mut usize, from: usize, to: usize, base: Span, out: &mut Vec<Span>) {
    let mut at = from;
    while let Some(&(o, c, m)) = emph.get(*k) {
        if o >= to {
            break;
        }
        *k += 1;
        if o < at || c >= to {
            continue;
        }
        push(out, at, o, base);
        let code = m == b'=' || m == b'~';
        let mk = Span { marker: true, code: base.code || code, ..base };
        push(out, o, o + 1, mk);
        let mut inner = base;
        match m {
            b'*' => inner.bold = true,
            b'/' => inner.italic = true,
            b'_' => inner.underline = true,
            b'+' => inner.strike = true,
            b'=' | b'~' => inner.code = true,
            _ => {}
        }
        if code {
            push(out, o + 1, c, inner);
        } else {
            walk(emph, k, o + 1, c, inner, out);
        }
        push(out, c, c + 1, mk);
        at = c + 1;
    }
    push(out, at, to, base);
}

/// The line's parts in order, from its start to its end, as org_line_after read it: markers gray (a heading's stars,
/// a list's bullet, `#+title:`, a priority cookie, tags, emphasis markers), a box drawn as a box, a heading's and the
/// title's text bold, a TODO keyword a black badge and a DONE one a light gray one, emphasis in its look (`/italic/` marked `italic`,
/// which only org-pretty draws slanted: there is no italic face), keyword, comment and drawer lines gray throughout,
/// a block's begin and end lines gray in the
/// fixed face, what a verbatim block holds and a table's rows in the fixed face (the table's bars gray).
pub fn org_spans(m: &MdLine, s: &str) -> Vec<Span> {
    let len = s.len();
    let mut out = Vec::new();
    let plain = Span::default();
    let gray = Span { marker: true, ..plain };
    let mut k = 0;
    match m.block {
        Block::Fence => push(&mut out, 0, len, Span { code: true, ..gray }),
        Block::Code => push(&mut out, 0, len, Span { code: true, ..plain }),
        Block::Keyword | Block::Comment | Block::Drawer => push(&mut out, 0, len, gray),
        Block::Rule => {
            push(&mut out, 0, m.marker_start, plain);
            push(&mut out, m.marker_start, len, gray);
        }
        Block::Table => {
            let b = s.as_bytes();
            let code = Span { code: true, ..plain };
            let sep = s[m.marker_start..].starts_with("|-");
            let mut at = 0;
            while at < len {
                let bar = sep || b[at] == b'|';
                let e = if sep { len } else { at + b[at..].iter().position(|&c| (c == b'|') != bar).unwrap_or(len - at) };
                push(&mut out, at, e, if bar && at >= m.marker_start { Span { marker: true, ..code } } else { code });
                at = e;
            }
        }
        Block::Title => {
            push(&mut out, 0, m.marker_start, plain);
            push(&mut out, m.marker_start, m.marker_end, gray);
            walk(&m.emph, &mut k, m.marker_end, len, Span { bold: true, ..plain }, &mut out);
        }
        Block::Heading(_) => {
            let bold = Span { bold: true, ..plain };
            let (t0, prio, end) = heading_title(s, m);
            push(&mut out, 0, m.marker_end, Span { marker: true, ..bold });
            let mut at = m.marker_end;
            if let Some((a, b, done)) = m.todo {
                push(&mut out, at, a, bold);
                push(&mut out, a, b, Span { todo: !done, done, ..bold });
                at = b;
            }
            if let Some((a, b)) = prio {
                push(&mut out, at, a, bold);
                push(&mut out, a, b, Span { marker: true, ..bold });
                at = b;
            }
            push(&mut out, at, t0, bold);
            walk(&m.emph, &mut k, t0, end, bold, &mut out);
            if m.tags > 0 {
                push(&mut out, end, m.tags, bold);
                push(&mut out, m.tags, len, Span { marker: true, ..bold });
            } else {
                push(&mut out, end, len, bold);
            }
        }
        _ => {
            push(&mut out, 0, m.marker_start, plain);
            if matches!(m.block, Block::Task(_) | Block::Partial) {
                push(&mut out, m.marker_start, m.box_at, gray);
                push(&mut out, m.box_at, m.box_at + 3, Span { boxed: true, ..plain });
                push(&mut out, m.box_at + 3, m.marker_end, gray);
            } else {
                push(&mut out, m.marker_start, m.marker_end, gray);
            }
            walk(&m.emph, &mut k, m.marker_end, len, plain, &mut out);
        }
    }
    out
}

/// What Enter does at byte `caret` of line s, with what the line above left `open`: on a list item with the caret
/// after its marker, the next line starts with the same marker (a number one more, a box `[ ]`); on an item that holds
/// nothing but its marker, the marker goes. Anywhere else (a heading too, and inside a block) a plain line break.
pub fn org_enter(s: &str, caret: usize, open: Carry) -> Enter {
    let m = classify(s, open);
    if !matches!(m.block, Block::Item | Block::Task(_) | Block::Partial) || caret < m.marker_end {
        return Enter::Plain;
    }
    if s[m.marker_end..].trim().is_empty() {
        return Enter::End;
    }
    Enter::Continue(next_marker(s, &m))
}

/// The marker a list item's next item starts with: the same indent and bullet, the next number, a box unchecked.
fn next_marker(s: &str, m: &MdLine) -> String {
    let indent = &s[..m.marker_start];
    let mark = &s[m.marker_start..];
    let bullet = match mark.as_bytes()[0] {
        c @ (b'-' | b'+' | b'*') => (c as char).to_string(),
        _ => {
            let digits = mark.bytes().take_while(u8::is_ascii_digit).count();
            let n: u64 = mark[..digits].parse().unwrap_or(0);
            format!("{}{}", n.saturating_add(1), &mark[digits..digits + 1])
        }
    };
    let task = if matches!(m.block, Block::Task(_) | Block::Partial) { "[ ] " } else { "" };
    format!("{indent}{bullet} {task}")
}

/// A tap on a task's box in Org: the byte between its brackets and what it becomes: `X` for an empty box and for a
/// partial one (`[-]`), a space for a checked one (org-toggle-checkbox's). None on any other line.
pub fn org_toggle(s: &str) -> Option<(usize, &'static str)> {
    let m = classify(s, Carry::None);
    match m.block {
        Block::Task(true) => Some((m.box_at + 1, " ")),
        Block::Task(false) | Block::Partial => Some((m.box_at + 1, "X")),
        _ => None,
    }
}

/// Ctrl+B (`mark` `*`) or Ctrl+I (`/`) on the selection anchor..caret, in Org: with text selected, each line's part
/// of it (past a list's or a heading's marker, its white space at either end left out) is wrapped in the marks or,
/// when every part already is (the marks just outside it, or its first and last bytes), unwrapped; the selection
/// stays on the text. With nothing selected the marks go in as a pair, the caret between, and an empty pair around the
/// caret goes. None when nothing changes.
pub fn org_emphasis(text: &str, anchor: usize, caret: usize, mark: u8) -> Option<Edits> {
    let (one, pair): (&'static str, &'static str) = match mark {
        b'*' => ("*", "**"),
        b'/' => ("/", "//"),
        b'_' => ("_", "__"),
        b'+' => ("+", "++"),
        b'=' => ("=", "=="),
        b'~' => ("~", "~~"),
        _ => return None,
    };
    let b = text.as_bytes();
    if anchor == caret {
        if caret > 0 && b.get(caret - 1) == Some(&mark) && b.get(caret) == Some(&mark) {
            let edits = vec![Edit { at: caret, del: 1, ins: "" }, Edit { at: caret - 1, del: 1, ins: "" }];
            return Some(Edits { edits, anchor: caret - 1, caret: caret - 1 });
        }
        return Some(Edits { edits: vec![Edit { at: caret, del: 0, ins: pair }], anchor: caret + 1, caret: caret + 1 });
    }
    let (s, e) = (anchor.min(caret), anchor.max(caret));
    // each line's part: (start, end, how it is wrapped now: 0 not, 1 by its own first and last, 2 by what is around it)
    let mut parts = Vec::new();
    for (ls, le) in lines_touched(text, s, e) {
        let ml = classify(&text[ls..le], Carry::None);
        let mut a = s.max(ls);
        if matches!(ml.block, Block::Heading(_) | Block::Item | Block::Task(_) | Block::Partial | Block::Title) {
            a = a.max(ls + ml.marker_end);
        }
        let z = e.min(le).max(a);
        let part = &text[a..z];
        let a = a + (part.len() - part.trim_start().len());
        let z = z - (part.len() - part.trim_end().len());
        if a >= z {
            continue;
        }
        let how = if z - a > 2 && b[a] == mark && b[z - 1] == mark {
            1
        } else if a > ls && z < le && b[a - 1] == mark && b[z] == mark {
            2
        } else {
            0
        };
        parts.push((a, z, how));
    }
    if parts.is_empty() {
        return None;
    }
    let unwrap = parts.iter().all(|&(_, _, how)| how != 0);
    let mut edits = Vec::new();
    let mut shift: i64 = 0;
    let (mut first, mut last) = (0usize, 0usize);
    for (k, &(a, z, how)) in parts.iter().enumerate() {
        let (a, z) = (a as i64, z as i64);
        let (na, nz) = match (unwrap, how) {
            (true, 1) => {
                edits.push(Edit { at: a as usize, del: 1, ins: "" });
                edits.push(Edit { at: z as usize - 1, del: 1, ins: "" });
                shift -= 2;
                (a + shift + 2, z + shift)
            }
            (true, _) => {
                edits.push(Edit { at: a as usize - 1, del: 1, ins: "" });
                edits.push(Edit { at: z as usize, del: 1, ins: "" });
                shift -= 2;
                (a + shift + 1, z + shift + 1)
            }
            (false, 0) => {
                edits.push(Edit { at: a as usize, del: 0, ins: one });
                edits.push(Edit { at: z as usize, del: 0, ins: one });
                shift += 2;
                (a + shift - 1, z + shift - 1)
            }
            // (wrapping: a part that already is stays as it is)
            (false, _) => (a + shift, z + shift),
        };
        if k == 0 {
            first = na as usize;
        }
        last = nz as usize;
    }
    edits.reverse();
    let (anchor, caret) = if caret >= anchor { (first, last) } else { (last, first) };
    Some(Edits { edits, anchor, caret })
}

// ---- the helpers Grimacs's keys call ----

/// Each line of `text` read as Org from its start, with what the line above left open: its start, its end (its line
/// break not in it) and what it is (no emphasis), until `f` says stop (false).
fn org_lines(text: &str, mut f: impl FnMut(usize, usize, &MdLine) -> bool) {
    let mut open = Carry::None;
    let mut ls = 0;
    loop {
        let le = text[ls..].find('\n').map_or(text.len(), |i| ls + i);
        let m = classify(&text[ls..le], open);
        if !f(ls, le, &m) || le >= text.len() {
            return;
        }
        open = m.carry;
        ls = le + 1;
    }
}

/// The line that holds byte `at`: its start, its end and what it is, read with what the lines above leave open.
fn line_at(text: &str, at: usize) -> (usize, usize, MdLine) {
    let mut got = (0, 0, MdLine::default());
    org_lines(text, |ls, le, m| {
        if ls <= at {
            got = (ls, le, m.clone());
        }
        le < at
    });
    got
}

/// The heading holding byte `at` (the nearest heading line at or above it): its line start and level. None above
/// the first heading.
pub fn org_heading_at(text: &str, at: usize) -> Option<(usize, u8)> {
    let mut got = None;
    org_lines(text, |ls, le, m| {
        if ls <= at {
            if let Block::Heading(n) = m.block {
                got = Some((ls, n));
            }
        }
        le < at
    });
    got
}

/// org-blank-before-new-entry's value for one kind of entry: a blank line before M-RET's new entry always (`t`),
/// never (`nil`), or as the entries around it have (`auto`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlankBefore {
    Never,
    Always,
    Auto,
}

/// org-blank-before-new-entry: before a new heading and before a new list item. Grimacs's default (#570) is a blank
/// line before every new item and headings as Org's `auto`; Org's own default is `auto` for both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewEntryBlank {
    pub heading: BlankBefore,
    pub item: BlankBefore,
}

impl Default for NewEntryBlank {
    fn default() -> Self {
        NewEntryBlank { heading: BlankBefore::Auto, item: BlankBefore::Always }
    }
}

/// Whether the line before byte `ls` (a line's start) is empty or blank. False on the first line.
fn blank_line_before(text: &str, ls: usize) -> bool {
    if ls == 0 {
        return false;
    }
    let prev = text[..ls - 1].rfind('\n').map_or(0, |k| k + 1);
    text[prev..ls - 1].trim().is_empty()
}

/// `auto` for a new item after the item on line `ls..le` (org-list-separating-blank-lines-number): the spacing
/// between it and the next item of its list at its indent, else between the item before it and it, else none.
fn item_auto_blank(text: &str, ls: usize, le: usize, m: &MdLine) -> bool {
    let indent = m.marker_start;
    let mut lines: Vec<(usize, usize, MdLine)> = Vec::new();
    org_lines(text, |s, e, l| {
        lines.push((s, e, l.clone()));
        true
    });
    let Some(i) = lines.iter().position(|&(s, e, _)| s == ls && e == le) else { return false };
    let is_item = |l: &MdLine| matches!(l.block, Block::Item | Block::Task(_) | Block::Partial);
    // (a line of the list: an item, a blank line, or text indented past this item's marker; two blank lines in a row
    // end a list, as in Org)
    let inside = |k: usize| {
        let (s, e, l) = &lines[k];
        let t = &text[*s..*e];
        is_item(l) || t.trim().is_empty() || t.len() - t.trim_start().len() > indent
    };
    let sibling = |k: usize| is_item(&lines[k].2) && lines[k].2.marker_start == indent;
    // (an item less indented than this one is its parent's list: this list ends there)
    let parent = |k: usize| is_item(&lines[k].2) && lines[k].2.marker_start < indent;
    let ends = |k: usize, step: isize| {
        let j = k as isize + step;
        j >= 0 && (j as usize) < lines.len() && text[lines[k].0..lines[k].1].trim().is_empty() && text[lines[j as usize].0..lines[j as usize].1].trim().is_empty()
    };
    let mut k = i + 1;
    while k < lines.len() && inside(k) && !ends(k, 1) && !parent(k) {
        if sibling(k) {
            return blank_line_before(text, lines[k].0);
        }
        k += 1;
    }
    let mut k = i;
    while k > 0 && inside(k - 1) && !ends(k - 1, -1) && !parent(k - 1) {
        k -= 1;
        if sibling(k) {
            return blank_line_before(text, ls);
        }
    }
    false
}

/// `auto` for a new heading (org--blank-before-heading-p): whether the heading holding the caret has a blank line
/// before it; at the text's top, whether the next heading has one. None above the first heading: the first one.
fn heading_auto_blank(text: &str, caret: usize) -> bool {
    let mut heads = Vec::new();
    org_lines(text, |s, _, l| {
        if let Block::Heading(_) = l.block {
            heads.push(s);
        }
        true
    });
    let at = heads.iter().rposition(|&h| h <= caret).unwrap_or(0);
    match heads.get(at) {
        Some(&h) if h > 0 => blank_line_before(text, h),
        Some(_) => heads.get(at + 1).is_some_and(|&h| blank_line_before(text, h)),
        None => false,
    }
}

/// M-RET (org-meta-return): on a heading line or in its body, a new heading of the same level after the current
/// line's subtree start line; on a list item, a new item; elsewhere a new top-level heading. The edits and the
/// caret after them. (Each goes after the caret's line, a blank line before it as `blank` says
/// (org-blank-before-new-entry, #570); on an empty line the heading's stars go on that line.)
pub fn org_meta_return(text: &str, caret: usize, blank: NewEntryBlank) -> (Vec<TextEdit>, usize) {
    let caret = caret.min(text.len());
    let (ls, le, m) = line_at(text, caret);
    let gap = |b: BlankBefore, auto: &dyn Fn() -> bool| if b == BlankBefore::Always || (b == BlankBefore::Auto && auto()) { "\n\n" } else { "\n" };
    if matches!(m.block, Block::Item | Block::Task(_) | Block::Partial) {
        let ins = format!("{}{}", gap(blank.item, &|| item_auto_blank(text, ls, le, &m)), next_marker(&text[ls..le], &m));
        let after = le + ins.len();
        return (vec![TextEdit { at: le, del: 0, ins }], after);
    }
    let level = org_heading_at(text, caret).map_or(1, |(_, n)| n as usize);
    let stars = format!("{} ", "*".repeat(level));
    if text[ls..le].trim().is_empty() {
        let after = ls + stars.len();
        return (vec![TextEdit { at: ls, del: le - ls, ins: stars }], after);
    }
    let ins = format!("{}{stars}", gap(blank.heading, &|| heading_auto_blank(text, caret)));
    let after = le + ins.len();
    (vec![TextEdit { at: le, del: 0, ins }], after)
}

/// M-Left (`out`) / M-Right: a heading promoted or demoted one star, a list item outdented or indented two
/// spaces. Empty when the caret is on neither (the caller then moves by word), and for a first-level heading
/// promoted or an item with nothing to take away.
pub fn org_shift_level(text: &str, caret: usize, out: bool) -> Vec<TextEdit> {
    let caret = caret.min(text.len());
    let (ls, le, m) = line_at(text, caret);
    let line = &text[ls..le];
    match m.block {
        Block::Heading(n) if out && n > 1 => vec![TextEdit { at: ls, del: 1, ins: String::new() }],
        Block::Heading(_) if !out => vec![TextEdit { at: ls, del: 0, ins: "*".into() }],
        Block::Item | Block::Task(_) | Block::Partial if !out => vec![TextEdit { at: ls, del: 0, ins: ORG_INDENT.into() }],
        Block::Item | Block::Task(_) | Block::Partial => {
            let n = if line.starts_with('\t') { 1 } else { line.bytes().take(ORG_INDENT.len()).take_while(|&c| c == b' ').count() };
            if n == 0 {
                return vec![];
            }
            vec![TextEdit { at: ls, del: n, ins: String::new() }]
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Block::*;

    /// Each line read with what the line above left open, as the layout reads a text.
    fn blocks(lines: &[&str]) -> Vec<Block> {
        let mut open = Carry::None;
        lines
            .iter()
            .map(|l| {
                let m = org_line_after(l, open);
                open = m.carry;
                m.block
            })
            .collect()
    }

    /// The parts of s with a look: (text, what) for each, `what` naming its flags.
    fn looks(s: &str) -> Vec<(String, String)> {
        let m = org_line(s);
        let sp = org_spans(&m, s);
        // (in order, covering the line)
        assert_eq!(sp.first().map_or(0, |p| p.start), 0, "{s:?}");
        assert_eq!(sp.last().map_or(0, |p| p.end), s.len(), "{s:?}");
        for w in sp.windows(2) {
            assert_eq!(w[0].end, w[1].start, "{s:?}");
        }
        sp.iter()
            .map(|p| {
                let mut w = String::new();
                for (on, n) in [(p.bold, "b"), (p.marker, "m"), (p.code, "c"), (p.boxed, "x"), (p.underline, "u"), (p.strike, "s"), (p.todo, "T"), (p.done, "D")] {
                    if on {
                        w.push_str(n);
                    }
                }
                (s[p.start..p.end].to_string(), w)
            })
            .collect()
    }

    fn emph(s: &str) -> Vec<(&str, char)> {
        org_line(s).emph.iter().map(|&(o, c, m)| (&s[o + 1..c], m as char)).collect()
    }

    #[test]
    fn headings_take_stars_then_a_space_at_any_level() {
        assert_eq!(org_line("* Top").block, Heading(1));
        assert_eq!(org_line("** Two").block, Heading(2));
        assert_eq!(org_line("******** Eight").block, Heading(8));
        assert_eq!(org_line("*\tTab").block, Heading(1));
        let m = org_line("*** Three");
        assert_eq!((m.marker_start, m.marker_end), (0, 4));
    }

    #[test]
    fn bold_at_a_lines_start_is_no_heading() {
        assert_eq!(org_line("*bold* text").block, Plain);
        assert_eq!(emph("*bold* text"), [("bold", '*')]);
        assert_eq!(org_line("***").block, Plain);
        // an indented star is a list item, not a heading
        assert_eq!(org_line("  * item").block, Item);
        assert_eq!(org_line(" * x").marker_end, 3);
    }

    #[test]
    fn a_star_item_is_a_heading_in_org_and_an_item_in_markdown() {
        assert_eq!(org_line("* item").block, Heading(1));
        assert_eq!(crate::notemd::md_line("* item").block, Item);
        assert_eq!(org_line("- item").block, Item);
    }

    #[test]
    fn list_bullets_and_numbers() {
        for s in ["- a", "+ a", "1. a", "12) a", "  - nested", "-", "3.", "-\ttab"] {
            assert_eq!(org_line(s).block, Item, "{s:?}");
        }
        for s in ["-a", "1.a", "x. a", "+strike+", "1234567890. a", "* top"] {
            assert_ne!(org_line(s).block, Item, "{s:?}");
        }
        let m = org_line("  10. ten");
        assert_eq!((m.marker_start, m.marker_end), (2, 6));
    }

    #[test]
    fn checkboxes_empty_checked_and_partial() {
        let m = org_line("- [ ] milk");
        assert_eq!((m.block, m.box_at, m.marker_end), (Task(false), 2, 6));
        assert_eq!(org_line("- [X] done").block, Task(true));
        assert_eq!(org_line("- [x] done").block, Task(true));
        assert_eq!(org_line("  + [-] some").block, Partial);
        assert_eq!(org_line("1. [ ]").block, Task(false));
        assert_eq!(org_line("- [y] no").block, Item);
        assert_eq!(org_line("- [ ]x").block, Item);
        let parts = looks("- [-] half");
        assert_eq!(parts[1], ("[-]".to_string(), "x".to_string()));
    }

    #[test]
    fn a_box_toggle_writes_uppercase_x() {
        assert_eq!(org_toggle("- [ ] a"), Some((3, "X")));
        assert_eq!(org_toggle("- [-] a"), Some((3, "X")));
        assert_eq!(org_toggle("  - [X] a"), Some((5, " ")));
        assert_eq!(org_toggle("- [x] a"), Some((3, " ")));
        assert_eq!(org_toggle("* [ ] heading"), None);
        assert_eq!(org_toggle("- a"), None);
    }

    #[test]
    fn rules_need_five_dashes() {
        assert_eq!(org_line("-----").block, Rule);
        assert_eq!(org_line("  ----------  ").block, Rule);
        assert_eq!(org_line("----").block, Plain);
        assert_eq!(org_line("---").block, Plain);
        assert_eq!(org_line("----- x").block, Plain);
        let parts = looks(" -----");
        assert_eq!(parts, [(" ".into(), "".into()), ("-----".into(), "m".into())]);
    }

    #[test]
    fn title_and_keyword_lines() {
        let m = org_line("#+title: Waves");
        assert_eq!((m.block, m.marker_start, m.marker_end), (Title, 0, 9));
        assert_eq!(org_line("#+TITLE:   Big").marker_end, 11);
        assert_eq!(looks("#+title: *W*"), [("#+title: ".into(), "m".into()), ("*".into(), "bm".into()), ("W".into(), "b".into()), ("*".into(), "bm".into())]);
        for s in ["#+date: 2026-12-12", "#+filetags: :a:b:", "#+CHART_NAME: Song", "#+startup:", "  #+key: v", "#+transclude: [[file:x.org]]"] {
            assert_eq!(org_line(s).block, Keyword, "{s:?}");
        }
        // a `#+` line that is no keyword is gray too
        assert_eq!(org_line("#+end_src").block, Keyword);
        assert_eq!(looks("#+date: x"), [("#+date: x".into(), "m".into())]);
    }

    #[test]
    fn comments_and_fixed_width_lines() {
        assert_eq!(org_line("# a comment").block, Comment);
        assert_eq!(org_line("#").block, Comment);
        assert_eq!(org_line("  # indented").block, Comment);
        assert_eq!(org_line("#tag").block, Plain);
        assert_eq!(org_line(": fixed width").block, Code);
        assert_eq!(org_line(":not").block, Plain);
    }

    #[test]
    fn drawers_carry_across_lines() {
        let got = blocks(&[":PROPERTIES:", ":ID:       F1E2", ":ROAM_ALIASES: \"A b\"", ":END:", "#+title: x", "text"]);
        assert_eq!(got, [Drawer, Drawer, Drawer, Drawer, Title, Plain]);
        // any drawer, its end in any case; a line inside one is gray, whatever it holds
        assert_eq!(blocks(&[":LOGBOOK:", "- State \"DONE\"", "*bold*", ":end:", "- item"]), [Drawer, Drawer, Drawer, Drawer, Item]);
        // a heading ends a drawer (none holds one)
        assert_eq!(blocks(&[":NOTES:", "x", "* Head", "y"]), [Drawer, Drawer, Heading(1), Plain]);
        // a stray `:END:` opens nothing
        assert_eq!(blocks(&[":END:", "x"]), [Drawer, Plain]);
        // (a property line is gray in a drawer, and plain text outside one, as Org reads it)
        let m = org_line_after(":ID: X", Carry::Drawer);
        assert_eq!(org_spans(&m, ":ID: X"), [Span { start: 0, end: 6, marker: true, ..Default::default() }]);
        assert_eq!(org_line(":ID: X").block, Plain);
    }

    #[test]
    fn a_src_block_holding_a_star_line_stays_code() {
        let got = blocks(&["#+begin_src elisp", "* x", "- y", "*bold*", "#+end_src", "* after"]);
        assert_eq!(got, [Fence, Code, Code, Code, Fence, Heading(1)]);
        assert!(org_line_after("*b*", Carry::Block(OrgBlock::of("src"))).emph.is_empty());
        assert_eq!(looks("#+begin_src"), [("#+begin_src".into(), "mc".into())]);
        assert_eq!(org_spans(&org_line_after("* x", Carry::Block(OrgBlock::of("src"))), "* x"), [Span { start: 0, end: 3, code: true, ..Default::default() }]);
    }

    #[test]
    fn blocks_open_and_close_in_any_case() {
        assert_eq!(blocks(&["#+BEGIN_SRC python", "x = 1", "#+END_SRC", "y"]), [Fence, Code, Fence, Plain]);
        assert_eq!(blocks(&["#+Begin_Example", "a", "#+end_EXAMPLE", "b"]), [Fence, Code, Fence, Plain]);
        // the end of another kind closes nothing; the end needs nothing after it
        assert_eq!(blocks(&["#+begin_src", "#+end_example", "#+end_src x", "#+end_src  "]), [Fence, Code, Code, Fence]);
        // a block never closed runs to the end
        assert_eq!(blocks(&["#+begin_example", "a", "b"]), [Fence, Code, Code]);
    }

    #[test]
    fn a_quote_block_holds_markup_but_no_heading() {
        let got = blocks(&["#+begin_quote", "- item", "* not a heading", "#+begin_src", "#+end_quote", "after"]);
        assert_eq!(got, [Fence, Item, Plain, Keyword, Fence, Plain]);
        assert_eq!(emph("*b*"), [("b", '*')]);
        assert_eq!(org_line_after("*b* x", Carry::Block(OrgBlock::of("quote"))).emph.len(), 1);
    }

    #[test]
    fn table_rows_are_fixed_with_gray_bars() {
        assert_eq!(org_line("| a | b |").block, Table);
        assert_eq!(org_line("  |---+---|").block, Table);
        let parts = looks("| a |");
        assert_eq!(parts, [("|".into(), "mc".into()), (" a ".into(), "c".into()), ("|".into(), "mc".into())]);
        assert_eq!(looks("|---+--|"), [("|---+--|".into(), "mc".into())]);
    }

    #[test]
    fn todo_and_done_keywords() {
        let m = org_line("** TODO Buy milk");
        assert_eq!(m.todo, Some((3, 7, false)));
        assert_eq!(org_line("* DONE x").todo, Some((2, 6, true)));
        assert_eq!(org_line("* TODO").todo, Some((2, 6, false)));
        assert_eq!(org_line("* TODOs are many").todo, None);
        assert_eq!(org_line("* todo lower").todo, None);
        assert_eq!(org_line("- TODO item").todo, None);
        let parts = looks("* TODO x");
        assert_eq!(parts[1], ("TODO".into(), "bT".into()));
        let parts = looks("* DONE x");
        assert_eq!(parts[1], ("DONE".into(), "bD".into()));
    }

    #[test]
    fn heading_tags_and_priority() {
        let s = "* TODO [#A] Waves  :physics:notes:";
        let m = org_line(s);
        assert_eq!(&s[m.tags..], ":physics:notes:");
        let parts = looks(s);
        let gray: Vec<&str> = parts.iter().filter(|(_, w)| w.contains('m')).map(|(t, _)| t.as_str()).collect();
        assert_eq!(gray, ["* ", "[#A]", ":physics:notes:"]);
        assert!(parts.iter().any(|(t, w)| t == "Waves" && w == "b"));
        // no tags: a colon inside the title, a word with no space before it
        assert_eq!(org_line("* Note: x").tags, 0);
        assert_eq!(org_line("* a:b:").tags, 0);
        assert_eq!(org_line("* :only:").tags, 2);
        assert_eq!(org_line("* x :a b:").tags, 0);
    }

    #[test]
    fn emphasis_kinds() {
        assert_eq!(emph("*b* /i/ _u_ +s+ =v= ~c~"), [("b", '*'), ("i", '/'), ("u", '_'), ("s", '+'), ("v", '='), ("c", '~')]);
        let parts = looks("a /i/ _u_ +s+");
        let w: Vec<(&str, &str)> = parts.iter().map(|(t, w)| (t.as_str(), w.as_str())).collect();
        assert_eq!(w, [("a ", ""), ("/", "m"), ("i", ""), ("/", "m"), (" ", ""), ("_", "m"), ("u", "u"), ("_", "m"), (" ", ""), ("+", "m"), ("s", "s"), ("+", "m")]);
        let parts = looks("=v=");
        assert_eq!(parts, [("=".into(), "mc".into()), ("v".into(), "c".into()), ("=".into(), "mc".into())]);
    }

    #[test]
    fn emphasis_boundaries() {
        // before the opening marker: the start, white space or -({'"; after the closing: the end, white space or
        // -.,;:!?')}"\[
        assert_eq!(emph("(*b*)"), [("b", '*')]);
        assert_eq!(emph("\"/i/\","), [("i", '/')]);
        assert_eq!(emph("-_u_-"), [("u", '_')]);
        assert!(emph("a*b*").is_empty());
        assert!(emph("*b*a").is_empty());
        // no white space just inside the markers
        assert!(emph("* b*").is_empty());
        assert!(emph("*b *").is_empty());
        assert!(emph("**").is_empty());
        assert_eq!(emph("*a*"), [("a", '*')]);
        // the first closing marker that closes
        assert_eq!(emph("*a *b* c*"), [("a *b", '*')]);
        // file names and URLs are no emphasis
        assert!(emph("see my_file_name.org and a+b+c").is_empty());
    }

    #[test]
    fn nested_emphasis_and_verbatim_holds_none() {
        assert_eq!(emph("*bold /it/*"), [("bold /it/", '*'), ("it", '/')]);
        assert_eq!(emph("=*not*="), [("*not*", '=')]);
        let parts = looks("*a /b/*");
        assert!(parts.iter().any(|(t, w)| t == "b" && w == "b"));
        // emphasis inside a link's description; none inside its target
        assert_eq!(emph("[[id:X][*Waves*]]"), [("Waves", '*')]);
        assert!(emph("[[file:a_b_c.org][d]]").is_empty());
    }

    #[test]
    fn a_link_inside_verbatim_is_not_a_link() {
        assert!(links_in_line("=[[id:X][d]]=", Dialect::Org).is_empty());
        assert_eq!(emph("=[[id:X][d]]="), [("[[id:X][d]]", '=')]);
        assert_eq!(links_in_line("[[id:X][=d=]]", Dialect::Org).len(), 1);
    }

    #[test]
    fn emphasis_scans_in_bounded_time() {
        // every opening marker with no closing one, as long as a text may be: one search each
        for unit in ["*a ", "=a ", "/a /", "_+ ", "[[x][*y "] {
            let long = unit.repeat(200_000 / unit.len());
            let t = std::time::Instant::now();
            let m = org_line(&long);
            let _ = org_spans(&m, &long);
            assert!(t.elapsed().as_secs() < 5, "{unit:?}: {:?}", t.elapsed());
        }
    }

    #[test]
    fn enter_continues_items_and_is_plain_on_headings() {
        assert_eq!(org_enter("- one", 5, Carry::None), Enter::Continue("- ".into()));
        assert_eq!(org_enter("  + one", 7, Carry::None), Enter::Continue("  + ".into()));
        assert_eq!(org_enter("  * one", 7, Carry::None), Enter::Continue("  * ".into()));
        assert_eq!(org_enter("9) nine", 7, Carry::None), Enter::Continue("10) ".into()));
        assert_eq!(org_enter("- [X] done", 10, Carry::None), Enter::Continue("- [ ] ".into()));
        assert_eq!(org_enter("- [-] half", 10, Carry::None), Enter::Continue("- [ ] ".into()));
        assert_eq!(org_enter("- ", 2, Carry::None), Enter::End);
        assert_eq!(org_enter("* Heading", 9, Carry::None), Enter::Plain);
        assert_eq!(org_enter("- one", 1, Carry::None), Enter::Plain);
        assert_eq!(org_enter("- one", 5, Carry::Block(OrgBlock::of("src"))), Enter::Plain);
    }

    /// The edits applied in their order (from the text's end to its start).
    fn applied(text: &str, e: &Edits) -> String {
        let mut t = text.to_string();
        for ed in &e.edits {
            t.replace_range(ed.at..ed.at + ed.del, ed.ins);
        }
        t
    }

    #[test]
    fn ctrl_b_and_ctrl_i_put_stars_and_slashes() {
        let t = "say hello there";
        let e = org_emphasis(t, 4, 9, b'*').unwrap();
        assert_eq!(applied(t, &e), "say *hello* there");
        assert_eq!((e.anchor, e.caret), (5, 10));
        let w = applied(t, &e);
        let e2 = org_emphasis(&w, 5, 10, b'*').unwrap();
        assert_eq!((applied(&w, &e2).as_str(), e2.anchor, e2.caret), (t, 4, 9));
        let e3 = org_emphasis(&w, 4, 11, b'*').unwrap();
        assert_eq!((applied(&w, &e3).as_str(), e3.anchor, e3.caret), (t, 4, 9));
        let e = org_emphasis(t, 4, 9, b'/').unwrap();
        assert_eq!(applied(t, &e), "say /hello/ there");
        // over lines: past a list's and a heading's marker
        let l = "- milk\n* eggs\n\nbread";
        let e = org_emphasis(l, 0, l.len(), b'*').unwrap();
        let w = applied(l, &e);
        assert_eq!(w, "- *milk*\n* *eggs*\n\n*bread*");
        assert_eq!((e.anchor, e.caret), (3, w.len() - 1));
        assert_eq!(applied(&w, &org_emphasis(&w, 0, w.len(), b'*').unwrap()), l);
        // nothing selected: a pair, and an empty pair goes
        let e = org_emphasis("ab", 1, 1, b'/').unwrap();
        assert_eq!((applied("ab", &e).as_str(), e.caret), ("a//b", 2));
        let e = org_emphasis("a//b", 2, 2, b'/').unwrap();
        assert_eq!((applied("a//b", &e).as_str(), e.caret), ("ab", 1));
        assert_eq!(org_emphasis("a   b", 1, 4, b'*'), None);
    }

    #[test]
    fn heading_at_finds_the_nearest_heading_above() {
        let t = "intro\n* One\nbody\n** Two\n#+begin_src\n* not\n#+end_src\nmore";
        assert_eq!(org_heading_at(t, 0), None);
        assert_eq!(org_heading_at(t, 6), Some((6, 1)));
        assert_eq!(org_heading_at(t, 13), Some((6, 1)));
        let two = t.find("** Two").unwrap();
        assert_eq!(org_heading_at(t, two + 3), Some((two, 2)));
        // a star line inside a src block is no heading
        assert_eq!(org_heading_at(t, t.find("* not").unwrap() + 2), Some((two, 2)));
        assert_eq!(org_heading_at(t, t.len()), Some((two, 2)));
    }

    #[test]
    fn meta_return_makes_a_heading_or_an_item() {
        let apply = |t: &str, (e, c): (Vec<TextEdit>, usize)| {
            let mut s = t.to_string();
            for ed in &e {
                s.replace_range(ed.at..ed.at + ed.del, &ed.ins);
            }
            (s, c)
        };
        // (Org's spacing: no blank line before either, as `nil` for both)
        let tight = NewEntryBlank { heading: BlankBefore::Never, item: BlankBefore::Never };
        let t = "* One\nbody\n** Two";
        assert_eq!(apply(t, org_meta_return(t, 3, tight)), ("* One\n* \nbody\n** Two".to_string(), 8));
        assert_eq!(apply(t, org_meta_return(t, 8, tight)), ("* One\nbody\n* \n** Two".to_string(), 13));
        assert_eq!(apply(t, org_meta_return(t, t.len(), tight)), ("* One\nbody\n** Two\n** ".to_string(), t.len() + 4));
        let l = "- [X] a\n- b";
        assert_eq!(apply(l, org_meta_return(l, 3, tight)), ("- [X] a\n- [ ] \n- b".to_string(), 14));
        assert_eq!(apply("x", org_meta_return("x", 1, tight)), ("x\n* ".to_string(), 4));
        assert_eq!(apply("a\n\nb", org_meta_return("a\n\nb", 2, tight)), ("a\n* \nb".to_string(), 4));
    }

    /// #570: org-blank-before-new-entry. Grimacs's default puts a blank line before every new item, and before a new
    /// heading as `auto` says: when the heading at the caret has one before it (at the text's top, the next one).
    /// An item's `auto` follows its list: the spacing before its next sibling, else before itself, else none.
    #[test]
    fn meta_return_puts_a_blank_line_before_the_new_entry_as_set() {
        use BlankBefore::*;
        let run = |t: &str, at: usize, b: NewEntryBlank| {
            let (e, c) = org_meta_return(t, at, b);
            let mut s = t.to_string();
            for ed in &e {
                s.replace_range(ed.at..ed.at + ed.del, &ed.ins);
            }
            (s, c)
        };
        let def = NewEntryBlank::default();
        assert_eq!(def, NewEntryBlank { heading: Auto, item: Always });
        // (items: always, the default)
        assert_eq!(run("- a\n- b", 1, def), ("- a\n\n- \n- b".to_string(), 7));
        assert_eq!(run("1. a", 4, def), ("1. a\n\n2. ".to_string(), 9));
        assert_eq!(run("- [ ] a", 7, def).0, "- [ ] a\n\n- [ ] ");
        // (items: auto follows the list)
        let auto = NewEntryBlank { heading: Auto, item: Auto };
        assert_eq!(run("- a\n- b", 7, auto).0, "- a\n- b\n- ", "a tight list stays tight");
        assert_eq!(run("- a\n\n- b", 8, auto).0, "- a\n\n- b\n\n- ", "a loose list stays loose (the item before)");
        assert_eq!(run("- a\n\n- b\n- c", 1, auto).0, "- a\n\n- \n\n- b\n- c", "the next sibling's spacing first");
        assert_eq!(run("- a", 3, auto).0, "- a\n- ", "a lone item: none");
        assert_eq!(run("- a\n  - x\n\n  - y\n- b", 9, auto).0, "- a\n  - x\n\n  - \n\n  - y\n- b", "siblings at its own indent");
        assert_eq!(run("- a\n\n\n- b", 8, auto).0, "- a\n\n\n- b\n- ", "two blank lines end a list");
        assert_eq!(run("- a\n  - x\n- b\n\n  - y", 9, auto).0, "- a\n  - x\n  - \n- b\n\n  - y", "the parent's next item ends the sublist");
        // (headings: auto, the default)
        let t = "* One\nx\n\n* Two\ny";
        assert_eq!(run(t, t.len(), def).0, "* One\nx\n\n* Two\ny\n\n* ", "Two has a blank line before it");
        let t = "* One\nx\n* Two\ny";
        assert_eq!(run(t, t.len(), def).0, "* One\nx\n* Two\ny\n* ", "Two has none");
        let t = "* One\nx\n\n* Two";
        assert_eq!(run(t, 3, def).0, "* One\n\n* \nx\n\n* Two", "at the top, the next heading says");
        assert_eq!(run("* One", 5, def).0, "* One\n* ");
        // (always and never)
        let all = NewEntryBlank { heading: Always, item: Always };
        assert_eq!(run("* One", 5, all).0, "* One\n\n* ");
        assert_eq!(run("text", 4, all).0, "text\n\n* ");
        let none = NewEntryBlank { heading: Never, item: Never };
        assert_eq!(run("- a\n\n- b", 8, none).0, "- a\n\n- b\n- ");
        // (an empty line still takes the stars on itself)
        assert_eq!(run("a\n\nb", 2, all).0, "a\n* \nb");
    }

    #[test]
    fn shift_level_promotes_demotes_and_indents() {
        let t = "** Two\n- item\n  - deep\ntext";
        assert_eq!(org_shift_level(t, 3, true), [TextEdit { at: 0, del: 1, ins: String::new() }]);
        assert_eq!(org_shift_level(t, 3, false), [TextEdit { at: 0, del: 0, ins: "*".into() }]);
        assert_eq!(org_shift_level("* One", 2, true), []);
        assert_eq!(org_shift_level(t, 9, false), [TextEdit { at: 7, del: 0, ins: "  ".into() }]);
        assert_eq!(org_shift_level(t, 9, true), []);
        assert_eq!(org_shift_level(t, 18, true), [TextEdit { at: 14, del: 2, ins: String::new() }]);
        assert_eq!(org_shift_level(t, t.len(), false), []);
    }
}
