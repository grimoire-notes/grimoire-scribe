//! Basic markdown in text notes (Rust only, issue #405, Phase 0): what a line of a note is (a heading, a list item,
//! a task with its box, or plain text), where its markers are, and its **bold** parts; what Enter carries on to the
//! next line of a list; and what a tap on a task's box changes. The note stays plain markdown: the screen styles
//! each line as it is typed (textnote.rs), its markers kept on screen in a lighter gray, so what the caret edits is
//! always what is seen. Italic is not styled: no built-in family has an italic face.

/// What a line is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Block {
    #[default]
    Plain,
    /// `#` to `######` and a space: the level
    Heading(u8),
    /// `- `, `* `, `+ `, or a number with `.` or `)` and a space
    Item,
    /// a list item whose text starts with `[ ]` or `[x]`: checked or not
    Task(bool),
}

/// A line read as markdown: what it is, where its marker starts (after the leading white space) and ends (where the
/// line's own text starts, its space included), a task's box (`[`'s place), and its bold parts, each the place of
/// its opening `**` and of its closing one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MdLine {
    pub block: Block,
    pub marker_start: usize,
    pub marker_end: usize,
    pub box_at: usize,
    pub bold: Vec<(usize, usize)>,
}

/// A part of a line as drawn: plain or bold, a marker (drawn lighter) or a task's box (drawn as a box, its three
/// characters' width).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub bold: bool,
    pub marker: bool,
    pub boxed: bool,
}

/// Where a list item's marker ends (its space included) at `i` in s, the marker being `-`, `*` or `+`, or one to
/// nine digits and `.` or `)`, followed by a space. None for anything else.
fn item_marker(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut j = i;
    if matches!(b.get(j), Some(b'-' | b'*' | b'+')) {
        j += 1;
    } else {
        while j < b.len() && j - i < 9 && b[j].is_ascii_digit() {
            j += 1;
        }
        if j == i || !matches!(b.get(j), Some(b'.' | b')')) {
            return None;
        }
        j += 1;
    }
    (b.get(j) == Some(&b' ')).then_some(j + 1)
}

/// The bold parts of s from `from` on: `**` pairs, left to right, each holding text that neither starts nor ends
/// with white space (`** x **` and `****` are not bold).
fn bold_spans(s: &str, from: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = from;
    while let Some(o) = s[at..].find("**").map(|k| at + k) {
        let inner = o + 2;
        let Some(c) = s[inner..].find("**").map(|k| inner + k) else { break };
        let t = &s[inner..c];
        if t.is_empty() || t.starts_with(char::is_whitespace) || t.ends_with(char::is_whitespace) {
            // (not a pair: the closing one may open the next)
            at = if t.is_empty() { c + 2 } else { inner };
            continue;
        }
        out.push((o, c));
        at = c + 2;
    }
    out
}

/// What a line (no line break in it) is, as markdown.
pub fn md_line(s: &str) -> MdLine {
    let lead = s.len() - s.trim_start_matches([' ', '\t']).len();
    let b = s.as_bytes();
    let mut m = MdLine { marker_start: lead, marker_end: lead, ..Default::default() };
    // a heading: one to six #, then a space or the line's end, no more than three spaces in
    let hashes = b[lead..].iter().take_while(|&&c| c == b'#').count();
    if lead <= 3 && (1..=6).contains(&hashes) && matches!(b.get(lead + hashes), None | Some(b' ')) {
        m.block = Block::Heading(hashes as u8);
        m.marker_end = (lead + hashes + 1).min(s.len());
    } else if let Some(e) = item_marker(s, lead) {
        m.block = Block::Item;
        m.marker_end = e;
        let rest = &b[e..];
        if rest.len() >= 3 && rest[0] == b'[' && rest[2] == b']' && matches!(rest[1], b' ' | b'x' | b'X') && matches!(rest.get(3), None | Some(b' ')) {
            m.block = Block::Task(rest[1] != b' ');
            m.box_at = e;
            m.marker_end = (e + 4).min(s.len());
        }
    }
    m.bold = bold_spans(s, m.marker_end);
    m
}

impl MdLine {
    /// The line's parts in order, from its start to its end (len): the leading white space plain, the marker, a task's
    /// box, the text, each bold part's `**` markers and its bold text. A heading's text is bold throughout.
    pub fn spans(&self, len: usize) -> Vec<Span> {
        let heading = matches!(self.block, Block::Heading(_));
        let mut out = Vec::new();
        let mut push = |start: usize, end: usize, bold: bool, marker: bool, boxed: bool| {
            if end > start {
                out.push(Span { start, end, bold, marker, boxed });
            }
        };
        push(0, self.marker_start, false, false, false);
        if let Block::Task(_) = self.block {
            push(self.marker_start, self.box_at, false, true, false);
            push(self.box_at, self.box_at + 3, false, false, true);
            push(self.box_at + 3, self.marker_end, false, true, false);
        } else {
            push(self.marker_start, self.marker_end, heading, true, false);
        }
        let mut at = self.marker_end;
        for &(o, c) in &self.bold {
            push(at, o, heading, false, false);
            push(o, o + 2, heading, true, false);
            push(o + 2, c, true, false, false);
            push(c, c + 2, heading, true, false);
            at = c + 2;
        }
        push(at, len, heading, false, false);
        out
    }
}

/// What Enter does on a list line: carry the marker on to the new line, or end the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Enter {
    /// a plain line break
    Plain,
    /// a line break and then this marker (the same indent and bullet, the next number, an empty box)
    Continue(String),
    /// the item is empty: its marker goes, and no line break is typed (Enter on an empty item ends the list)
    End,
}

/// What Enter does at byte `caret` of line s: on a list item or a task with the caret after its marker, the next
/// line starts with the same marker (a number one more, a box unchecked); on an item that holds nothing but its
/// marker, the marker goes. Anywhere else, a plain line break.
pub fn md_enter(s: &str, caret: usize) -> Enter {
    let m = md_line(s);
    if !matches!(m.block, Block::Item | Block::Task(_)) || caret < m.marker_end {
        return Enter::Plain;
    }
    if s[m.marker_end..].trim().is_empty() {
        return Enter::End;
    }
    let indent = &s[..m.marker_start];
    let mark = &s[m.marker_start..];
    let bullet = match mark.as_bytes()[0] {
        c @ (b'-' | b'*' | b'+') => (c as char).to_string(),
        _ => {
            let digits = mark.bytes().take_while(u8::is_ascii_digit).count();
            let n: u64 = mark[..digits].parse().unwrap_or(0);
            format!("{}{}", n.saturating_add(1), &mark[digits..digits + 1])
        }
    };
    let task = if matches!(m.block, Block::Task(_)) { "[ ] " } else { "" };
    Enter::Continue(format!("{indent}{bullet} {task}"))
}

/// A tap on a task's box: the byte to change (the one between its brackets) and what it becomes, `x` for an empty box
/// and a space for a checked one. None on any other line.
pub fn md_toggle(s: &str) -> Option<(usize, &'static str)> {
    match md_line(s).block {
        Block::Task(done) => Some((md_line(s).box_at + 1, if done { " " } else { "x" })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headings_need_a_space_and_at_most_six_hashes() {
        assert_eq!(md_line("# Title").block, Block::Heading(1));
        assert_eq!(md_line("### Sub").block, Block::Heading(3));
        assert_eq!(md_line("###").block, Block::Heading(3));
        assert_eq!(md_line("#hashtag").block, Block::Plain);
        assert_eq!(md_line("####### seven").block, Block::Plain);
        assert_eq!(md_line("   # three in").block, Block::Heading(1));
        assert_eq!(md_line("    # four in").block, Block::Plain);
        let m = md_line("## Two");
        assert_eq!((m.marker_start, m.marker_end), (0, 3));
    }

    #[test]
    fn list_items_take_bullets_and_numbers() {
        for s in ["- a", "* a", "+ a", "1. a", "12) a", "  - nested"] {
            assert_eq!(md_line(s).block, Block::Item, "{s}");
        }
        for s in ["-a", "1.a", "x. a", "1234567890. a", "--- rule"] {
            assert_eq!(md_line(s).block, Block::Plain, "{s}");
        }
        let m = md_line("  10. ten");
        assert_eq!((m.marker_start, m.marker_end), (2, 6));
    }

    #[test]
    fn a_task_is_an_item_with_a_box() {
        let m = md_line("- [ ] milk");
        assert_eq!((m.block, m.box_at, m.marker_end), (Block::Task(false), 2, 6));
        assert_eq!(md_line("- [x] done").block, Block::Task(true));
        assert_eq!(md_line("* [X] done").block, Block::Task(true));
        assert_eq!(md_line("- [ ]").block, Block::Task(false));
        assert_eq!(md_line("- [y] no").block, Block::Item);
        assert_eq!(md_line("- [ ]x").block, Block::Item);
    }

    #[test]
    fn bold_pairs_hold_text_that_does_not_start_or_end_with_space() {
        assert_eq!(md_line("a **b** c").bold, [(2, 5)]);
        assert_eq!(md_line("**one** and **two**").bold, [(0, 5), (12, 17)]);
        assert!(md_line("a ** b ** c").bold.is_empty());
        assert!(md_line("****").bold.is_empty());
        assert!(md_line("**open").bold.is_empty());
        // the marker of a list item is no bold opener
        assert_eq!(md_line("* **x**").bold, [(2, 5)]);
        assert_eq!(md_line("**ä** ñ").bold, [(0, 4)]);
    }

    #[test]
    fn spans_cover_the_line_in_order() {
        let s = "- [x] buy **milk** now";
        let sp = md_line(s).spans(s.len());
        assert_eq!(sp.first().unwrap().start, 0);
        assert_eq!(sp.last().unwrap().end, s.len());
        for w in sp.windows(2) {
            assert_eq!(w[0].end, w[1].start);
        }
        let boxed: Vec<&str> = sp.iter().filter(|p| p.boxed).map(|p| &s[p.start..p.end]).collect();
        assert_eq!(boxed, ["[x]"]);
        let bold: Vec<&str> = sp.iter().filter(|p| p.bold).map(|p| &s[p.start..p.end]).collect();
        assert_eq!(bold, ["milk"]);
        let markers: Vec<&str> = sp.iter().filter(|p| p.marker).map(|p| &s[p.start..p.end]).collect();
        assert_eq!(markers, ["- ", " ", "**", "**"]);
        // a heading is bold throughout, its marker too
        let h = "## Big **b**";
        let sp = md_line(h).spans(h.len());
        assert!(sp.iter().all(|p| p.bold));
        assert_eq!(md_line("").spans(0), []);
    }

    #[test]
    fn enter_carries_the_marker_on_and_ends_an_empty_item() {
        assert_eq!(md_enter("- one", 5), Enter::Continue("- ".into()));
        assert_eq!(md_enter("  * one", 7), Enter::Continue("  * ".into()));
        assert_eq!(md_enter("9. nine", 7), Enter::Continue("10. ".into()));
        assert_eq!(md_enter("3) c", 4), Enter::Continue("4) ".into()));
        assert_eq!(md_enter("- [x] done", 10), Enter::Continue("- [ ] ".into()));
        assert_eq!(md_enter("- ", 2), Enter::End);
        assert_eq!(md_enter("- [ ] ", 6), Enter::End);
        assert_eq!(md_enter("plain", 5), Enter::Plain);
        assert_eq!(md_enter("# Head", 6), Enter::Plain);
        // the caret inside the marker: a plain break
        assert_eq!(md_enter("- one", 1), Enter::Plain);
    }

    #[test]
    fn a_tap_on_a_box_flips_the_byte_between_its_brackets() {
        assert_eq!(md_toggle("- [ ] a"), Some((3, "x")));
        assert_eq!(md_toggle("  - [x] a"), Some((5, " ")));
        assert_eq!(md_toggle("- a"), None);
    }
}
