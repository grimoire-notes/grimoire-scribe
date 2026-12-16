//! Grimacs's Org tables (Rust only, Grimacs, issue #555; docs/GRIMACS.md, section 2): the table editor of Org
//! (org-table.el) without its formulas. A table is the run of lines that start, after their indentation, with `|`;
//! a line starting `|-` is a rule (an hline). Every command here aligns the table first, as Org does: each column as
//! wide as its widest cell, a column right-aligned when at least half its filled cells are numbers
//! (org-table-number-fraction), a rule drawn `|---+---|`.

use crate::grimacs::{self as g, cur, echo, Ask};
use crate::grimacskeys::Cmd;
use crate::prelude::*;
use crate::textview::*;

/// A table's rows: a row's cells, or None for a rule.
type Rows = Vec<Option<Vec<String>>>;

/// A table in the text: its lines' bytes s..e (the last line break not in), its first line's indentation, its rows.
#[derive(Clone, Debug, PartialEq)]
struct Tbl {
    s: usize,
    e: usize,
    indent: String,
    rows: Rows,
}

/// Where the caret is in a table: the row, the column, and how far into the cell's text (in bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pos {
    r: usize,
    c: usize,
    k: usize,
}

fn is_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

pub(crate) fn cells_of(line: &str) -> Option<Vec<String>> {
    let l = line.trim();
    if l.starts_with("|-") {
        return None;
    }
    let inner = l.strip_prefix('|').unwrap_or(l);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(|c| c.trim().to_string()).collect())
}

fn line_bounds(t: &str, at: usize) -> (usize, usize) {
    let ls = t[..at].rfind('\n').map_or(0, |k| k + 1);
    let le = t[at..].find('\n').map_or(t.len(), |k| at + k);
    (ls, le)
}

/// The table whose line holds `at`, and where the caret is in it.
fn table_at(t: &str, at: usize) -> Option<(Tbl, Pos)> {
    let (ls, le) = line_bounds(t, at);
    if !is_row(&t[ls..le]) {
        return None;
    }
    let mut s = ls;
    while s > 0 {
        let ps = t[..s - 1].rfind('\n').map_or(0, |k| k + 1);
        if !is_row(&t[ps..s - 1]) {
            break;
        }
        s = ps;
    }
    let mut e = le;
    while e < t.len() {
        let ne = t[e + 1..].find('\n').map_or(t.len(), |k| e + 1 + k);
        if !is_row(&t[e + 1..ne]) {
            break;
        }
        e = ne;
    }
    let lines: Vec<&str> = t[s..e].split('\n').collect();
    let indent: String = lines[0].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let rows: Rows = lines.iter().map(|l| cells_of(l)).collect();
    let r = t[s..ls].matches('\n').count();
    // (the column: the bars before the caret on its line; the offset: into the cell's trimmed text)
    let line = &t[ls..le];
    let col_at = at - ls;
    let bars = line[..col_at].matches('|').count();
    let c = bars.saturating_sub(1);
    let k = match &rows[r] {
        Some(_) if bars > 0 => {
            let cs = line[..col_at].rfind('|').unwrap() + 1;
            let ce = line[cs..].find('|').map_or(line.len(), |x| cs + x);
            let raw = &line[cs..ce];
            let lead = raw.len() - raw.trim_start().len();
            (col_at - cs).saturating_sub(lead).min(raw.trim().len())
        }
        _ => 0,
    };
    Some((Tbl { s, e, indent, rows }, Pos { r, c, k }))
}

fn width(s: &str) -> usize {
    s.chars().count()
}

/// Whether a cell reads as a number (org-table-number-regexp's first and commonest form).
fn is_number(s: &str) -> bool {
    let s = s.strip_prefix(['<', '>']).unwrap_or(s);
    let b = s.as_bytes();
    let lead = b.iter().take_while(|c| b"-+^.0123456789".contains(c)).count();
    match b[..lead].iter().rposition(|c| c.is_ascii_digit()) {
        Some(d) => b[d + 1..].iter().all(|c| b"-+^.0123456789eEdDx()%:".contains(c)),
        None => lead < b.len() && b[lead].is_ascii_digit() && b[lead..].iter().all(|c| b"-+^.0123456789eEdDx()%:".contains(c)),
    }
}

/// The table drawn aligned: its text and, for each row, where each cell's text starts in it.
fn render(rows: &Rows, indent: &str) -> (String, Vec<Vec<usize>>) {
    let n = rows.iter().flatten().map(|r| r.len()).max().unwrap_or(1).max(1);
    let mut w = vec![1usize; n];
    let mut nums = vec![(0usize, 0usize); n];
    for r in rows.iter().flatten() {
        for (c, cell) in r.iter().enumerate() {
            w[c] = w[c].max(width(cell));
            if !cell.is_empty() {
                nums[c].1 += 1;
                nums[c].0 += is_number(cell) as usize;
            }
        }
    }
    let right: Vec<bool> = nums.iter().map(|&(k, all)| all > 0 && 2 * k >= all).collect();
    let mut out = String::new();
    let mut starts = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(indent);
        let mut st = Vec::new();
        match row {
            None => {
                out.push('|');
                let dashes: Vec<String> = w.iter().map(|&x| "-".repeat(x + 2)).collect();
                out.push_str(&dashes.join("+"));
                out.push('|');
            }
            Some(r) => {
                out.push('|');
                for c in 0..n {
                    let cell = r.get(c).map_or("", |x| x.as_str());
                    let pad = w[c] - width(cell);
                    out.push(' ');
                    if right[c] {
                        out.push_str(&" ".repeat(pad));
                    }
                    st.push(out.len());
                    out.push_str(cell);
                    if !right[c] {
                        out.push_str(&" ".repeat(pad));
                    }
                    out.push_str(" |");
                }
            }
        }
        starts.push(st);
    }
    (out, starts)
}

/// A table's rows drawn aligned, as text (export's plain text).
pub(crate) fn render_rows(rows: &[Option<Vec<String>>]) -> String {
    let mut r: Rows = rows.to_vec();
    squared(&mut r);
    render(&r, "").0
}

fn cols(rows: &Rows) -> usize {
    rows.iter().flatten().map(|r| r.len()).max().unwrap_or(1).max(1)
}

/// Every row as wide as the widest (empty cells added).
fn squared(rows: &mut Rows) {
    let n = cols(rows);
    for r in rows.iter_mut().flatten() {
        r.resize(n, String::new());
    }
}

fn empty_row(n: usize) -> Option<Vec<String>> {
    Some(vec![String::new(); n])
}

/// The table at the caret replaced by `rows` drawn aligned, the caret put in cell (r, c) `k` bytes in (clamped).
fn put(a: &mut App, tb: &Tbl, rows: &Rows, to: Pos) {
    let (text, starts) = render(rows, &tb.indent);
    let r = to.r.min(rows.len().saturating_sub(1));
    let caret = match (starts.get(r), rows.get(r)) {
        (Some(st), Some(Some(cells))) if !st.is_empty() => {
            let c = to.c.min(st.len() - 1);
            let len = cells.get(c).map_or(0, |x| x.len());
            tb.s + st[c] + to.k.min(len)
        }
        _ => tb.s + text.split('\n').take(r).map(|l| l.len() + 1).sum::<usize>() + tb.indent.len(),
    };
    let old = cur(a).doc.buf.text()[tb.s..tb.e].to_string();
    if old == text {
        let c = caret.min(cur(a).doc.buf.text().len());
        cur(a).doc.buf.set_caret(c, false);
        g::after(a, Did::Moved);
        return;
    }
    crate::grimacsedit::replace(a, tb.s, tb.e, &text, caret);
}

fn here(a: &mut App) -> Option<(Tbl, Pos)> {
    let d = &cur(a).doc;
    if d.dialect != Dialect::Org {
        return None;
    }
    table_at(d.buf.text(), d.buf.caret())
}

/// Whether the caret is on a table's line (Org).
pub(crate) fn row_here(a: &mut App) -> bool {
    here(a).is_some()
}

// ---- the moves and edits, on rows ----

/// TAB: the next cell; past the last a new row.
fn next_field(rows: &mut Rows, p: Pos) -> Pos {
    let n = cols(rows);
    if rows[p.r].is_some() && p.c + 1 < n {
        return Pos { r: p.r, c: p.c + 1, k: 0 };
    }
    match (p.r + 1..rows.len()).find(|&r| rows[r].is_some()) {
        Some(r) => Pos { r, c: 0, k: 0 },
        None => {
            rows.push(empty_row(n));
            Pos { r: rows.len() - 1, c: 0, k: 0 }
        }
    }
}

/// S-TAB: the cell before; None at the first.
fn prev_field(rows: &Rows, p: Pos) -> Option<Pos> {
    if rows[p.r].is_some() && p.c > 0 {
        return Some(Pos { r: p.r, c: p.c - 1, k: 0 });
    }
    let r = (0..p.r).rev().find(|&r| rows[r].is_some())?;
    Some(Pos { r, c: cols(rows) - 1, k: 0 })
}

/// RET: the next row's cell in this column; a new row when the next is a rule or there is none.
fn next_row(rows: &mut Rows, p: Pos) -> Pos {
    let n = cols(rows);
    if !rows.get(p.r + 1).is_some_and(|r| r.is_some()) {
        rows.insert(p.r + 1, empty_row(n));
    }
    Pos { r: p.r + 1, c: p.c, k: 0 }
}

/// What one of the table keys does with the rows: the caret's new place, or the words for why not.
enum Did2 {
    To(Pos),
    No(&'static str),
}

fn move_column(rows: &mut Rows, p: Pos, left: bool) -> Did2 {
    let n = cols(rows);
    if left && p.c == 0 {
        // TRANSLATORS: Grimacs's echo area (Org's own words) for M-Left in a table's first column. About 900 px at
        // 44 px.
        return Did2::No(n_("Cannot move column further left"));
    }
    if !left && p.c + 1 >= n {
        // TRANSLATORS: Grimacs's echo area (Org's own words) for M-Right in a table's last column. About 900 px at
        // 44 px.
        return Did2::No(n_("Cannot move column further right"));
    }
    let o = if left { p.c - 1 } else { p.c + 1 };
    for r in rows.iter_mut().flatten() {
        r.swap(p.c, o);
    }
    Did2::To(Pos { c: o, ..p })
}

fn move_row(rows: &mut Rows, p: Pos, up: bool) -> Did2 {
    if (up && p.r == 0) || (!up && p.r + 1 >= rows.len()) {
        // TRANSLATORS: Grimacs's echo area (Org's own words) for M-Up or M-Down at a table's first or last row. About
        // 900 px at 44 px.
        return Did2::No(n_("Cannot move row further"));
    }
    let o = if up { p.r - 1 } else { p.r + 1 };
    rows.swap(p.r, o);
    Did2::To(Pos { r: o, ..p })
}

fn delete_column(rows: &mut Rows, p: Pos) -> Pos {
    for r in rows.iter_mut().flatten() {
        if p.c < r.len() && r.len() > 1 {
            r.remove(p.c);
        } else if r.len() == 1 {
            r[0].clear();
        }
    }
    Pos { c: p.c.min(cols(rows) - 1), k: 0, ..p }
}

fn insert_column(rows: &mut Rows, p: Pos) -> Pos {
    for r in rows.iter_mut().flatten() {
        r.insert(p.c.min(r.len()), String::new());
    }
    Pos { k: 0, ..p }
}

// ---- the commands ----

/// The text and the caret's place for a table made from `lines` (the region's): split at tabs when every line has
/// one, else at commas when every line has one, else at runs of spaces.
pub(crate) fn convert(lines: &[&str]) -> Rows {
    let all = |c: char| lines.iter().all(|l| l.contains(c));
    let split: Box<dyn Fn(&str) -> Vec<String>> = if all('\t') {
        Box::new(|l: &str| l.split('\t').map(|c| c.trim().to_string()).collect())
    } else if all(',') {
        Box::new(|l: &str| l.split(',').map(|c| c.trim().to_string()).collect())
    } else {
        Box::new(|l: &str| l.split_whitespace().map(|c| c.to_string()).collect())
    };
    let mut rows: Rows = lines.iter().map(|l| Some(split(l))).collect();
    squared(&mut rows);
    rows
}

/// C-c | (org-table-create-or-convert-from-region): the region's lines made a table; with no region a size asked.
fn create(a: &mut App) {
    if cur(a).doc.dialect != Dialect::Org || !g::may_edit(a) {
        return;
    }
    let (s, e) = cur(a).doc.buf.selection();
    if s != e {
        let t = cur(a).doc.buf.text().to_string();
        let (ls, _) = line_bounds(&t, s);
        let le = line_bounds(&t, e.saturating_sub(if e > s && t.as_bytes()[e - 1] == b'\n' { 1 } else { 0 })).1;
        let lines: Vec<&str> = t[ls..le].split('\n').filter(|l| !l.trim().is_empty()).collect();
        if lines.is_empty() {
            return;
        }
        let rows = convert(&lines);
        let (text, starts) = render(&rows, "");
        crate::grimacsedit::replace(a, ls, le, &text, ls + starts[0][0]);
        return;
    }
    // TRANSLATORS: Grimacs's prompt (Org's own words) for a new table's size: "5x2" means five columns and two rows;
    // keep the x. About 900 px at 44 px.
    crate::grimacscmd::open_mini(a, Ask::Table, tr("Table size Columns x Rows [e.g. 5x2]: "), "", Vec::new(), false);
}

/// The size for C-c | answered: the table put on the caret's line when it is blank, else after it.
pub(crate) fn answer(a: &mut App, text: &str) {
    let s = if text.trim().is_empty() { "5x2" } else { text.trim() };
    let Some((c, r)) = s.split_once(['x', 'X']).and_then(|(c, r)| Some((c.trim().parse::<usize>().ok()?, r.trim().parse::<usize>().ok()?))) else {
        // TRANSLATORS: Grimacs's echo area when C-c |'s size is not like 5x2: %s what was typed. About 700 px at 44 px.
        echo(a, &cformat!(tr("Not a table size: %s"), text.trim()));
        return;
    };
    let (c, r) = (c.clamp(1, 64), r.clamp(1, 256));
    let mut rows: Rows = (0..r).map(|_| empty_row(c)).collect();
    if r > 1 {
        rows.insert(1, None);
    }
    let t = cur(a).doc.buf.text().to_string();
    let at = cur(a).doc.buf.caret();
    let (ls, le) = line_bounds(&t, at);
    let indent: String = t[ls..le].chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let (body, starts) = render(&rows, &indent);
    if t[ls..le].trim().is_empty() {
        crate::grimacsedit::replace(a, ls, le, &body, ls + starts[0][0]);
    } else {
        let ins = format!("\n{body}");
        crate::grimacsedit::replace(a, le, le, &ins, le + 1 + starts[0][0]);
    }
}

/// C-c - outside a table (org-ctrl-c-minus's other half, as org-toggle-item): the line a list item, an item a line.
fn toggle_item(a: &mut App) {
    if cur(a).doc.dialect == Dialect::Fixed || !g::may_edit(a) {
        return;
    }
    let t = cur(a).doc.buf.text().to_string();
    let at = cur(a).doc.buf.caret();
    let (ls, le) = line_bounds(&t, at);
    let line = &t[ls..le];
    let lead = line.len() - line.trim_start().len();
    let rest = &line[lead..];
    let stars = rest.bytes().take_while(|&c| c == b'*').count();
    let marker = ["- ", "+ "].iter().find(|m| rest.starts_with(**m)).map(|m| m.len()).or_else(|| {
        let d = rest.bytes().take_while(|c| c.is_ascii_digit()).count();
        (d > 0 && (rest[d..].starts_with(". ") || rest[d..].starts_with(") "))).then_some(d + 2)
    });
    let (from, to, with) = match marker {
        Some(m) => (ls + lead, ls + lead + m, String::new()),
        // (a heading made an item: its stars become the bullet)
        None if lead == 0 && stars > 0 && rest.as_bytes().get(stars) == Some(&b' ') => (ls, ls + stars + 1, "- ".to_string()),
        None => (ls + lead, ls + lead, "- ".to_string()),
    };
    let caret = if at >= to { at + with.len() - (to - from) } else { from + with.len() };
    crate::grimacsedit::replace(a, from, to, &with, caret);
}

/// A table command: `f` given the rows and the caret's place, the table put back aligned.
fn edit_table(a: &mut App, f: impl FnOnce(&mut Rows, Pos) -> Did2) -> bool {
    let Some((tb, p)) = here(a) else { return false };
    if !g::may_edit(a) {
        return true;
    }
    let mut rows = tb.rows.clone();
    squared(&mut rows);
    match f(&mut rows, p) {
        Did2::To(to) => put(a, &tb, &rows, to),
        Did2::No(why) => {
            put(a, &tb, &rows, p);
            echo(a, tr(why));
        }
    }
    true
}

/// The plain keys on a table's line: TAB, S-TAB, RET (not at the line's start). False elsewhere.
pub(crate) fn table_key(a: &mut App, ch: &str) -> bool {
    if !matches!(ch, "TAB" | "<backtab>" | "RET") {
        return false;
    }
    if here(a).is_none() {
        return false;
    }
    // (RET at a line's very start breaks the line as anywhere)
    let at = cur(a).doc.buf.caret();
    if ch == "RET" && line_bounds(cur(a).doc.buf.text(), at).0 == at {
        return false;
    }
    edit_table(a, |rows, p| match ch {
        "TAB" => Did2::To(next_field(rows, p)),
        "RET" => Did2::To(next_row(rows, p)),
        // TRANSLATORS: Grimacs's echo area (Org's own words) for S-TAB in a table's first cell. About 900 px at 44 px.
        _ => prev_field(rows, p).map_or(Did2::No(n_("Cannot move to previous table field")), Did2::To),
    })
}

/// The commands that act on a table when the caret is in one (and some that act anyway). False for any other, or
/// for one of the M- keys outside a table (it does what it does elsewhere).
pub(crate) fn run(a: &mut App, c: Cmd) -> bool {
    match c {
        Cmd::TableCreate => create(a),
        Cmd::CtrlCMinus => {
            if !edit_table(a, |rows, p| {
                rows.insert(p.r + 1, None);
                Did2::To(p)
            }) {
                toggle_item(a);
            }
        }
        Cmd::TableAlign => {
            edit_table(a, |_, p| Did2::To(p));
        }
        // (C-c C-c in a table aligns it; in a capture buffer it finishes the capture first)
        Cmd::CtrlCCtrlC if cur(a).capture.is_none() => return edit_table(a, |_, p| Did2::To(p)),
        Cmd::MetaLeft => return edit_table(a, |rows, p| move_column(rows, p, true)),
        Cmd::MetaRight => return edit_table(a, |rows, p| move_column(rows, p, false)),
        Cmd::MetaUp => return edit_table(a, |rows, p| move_row(rows, p, true)),
        Cmd::MetaDown => return edit_table(a, |rows, p| move_row(rows, p, false)),
        Cmd::PromoteSubtree => return edit_table(a, |rows, p| Did2::To(delete_column(rows, p))),
        Cmd::DemoteSubtree => return edit_table(a, |rows, p| Did2::To(insert_column(rows, p))),
        Cmd::ShiftMetaUp | Cmd::ShiftMetaDown => {
            let up = c == Cmd::ShiftMetaUp;
            let done = edit_table(a, |rows, p| {
                if up {
                    rows.remove(p.r);
                    if rows.iter().all(|r| r.is_none()) {
                        rows.clear();
                    }
                    Did2::To(Pos { r: p.r.min(rows.len().saturating_sub(1)), k: 0, ..p })
                } else {
                    rows.insert(p.r, empty_row(cols(rows)));
                    Did2::To(Pos { k: 0, ..p })
                }
            });
            // (elsewhere the line dragged: org-drag-line-backward, -forward)
            if !done {
                crate::grimacsorg::move_block(a, up, true);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(t: &str) -> Rows {
        t.split('\n').map(cells_of).collect()
    }

    #[test]
    fn a_table_is_read_and_aligned_as_org_aligns_it() {
        let t = "x\n| Name|Qty |\n|-\n|apple| 3|\n| kiwi fruit |12\ny";
        let (tb, p) = table_at(t, t.find("apple").unwrap() + 2).unwrap();
        assert_eq!((tb.s, tb.e), (2, t.len() - 2));
        assert_eq!(p, Pos { r: 2, c: 0, k: 2 });
        let (text, starts) = render(&tb.rows, &tb.indent);
        assert_eq!(text, "| Name       | Qty |\n|------------+-----|\n| apple      |   3 |\n| kiwi fruit |  12 |");
        assert_eq!(starts[2], vec![44, 59], "where each cell's text starts, from the table's start");
        assert!(is_number("12") && is_number("-3.5") && is_number("50%") && !is_number("Qty") && !is_number("") && !is_number("1a"));
        let (_, p) = table_at(t, t.find(" 3|").unwrap() + 2).unwrap();
        assert_eq!(p, Pos { r: 2, c: 1, k: 1 });
    }

    #[test]
    fn tab_ret_and_the_moves_on_rows() {
        let mut r = rows("| a | b |\n|---+---|\n| c | d |");
        assert_eq!(next_field(&mut r, Pos { r: 0, c: 0, k: 0 }), Pos { r: 0, c: 1, k: 0 });
        assert_eq!(next_field(&mut r, Pos { r: 0, c: 1, k: 0 }), Pos { r: 2, c: 0, k: 0 }, "the rule passed");
        assert_eq!(next_field(&mut r, Pos { r: 2, c: 1, k: 0 }), Pos { r: 3, c: 0, k: 0 });
        assert_eq!(r.len(), 4, "a new row past the last cell");
        assert_eq!(prev_field(&r, Pos { r: 2, c: 0, k: 0 }), Some(Pos { r: 0, c: 1, k: 0 }));
        assert_eq!(prev_field(&r, Pos { r: 0, c: 0, k: 0 }), None);
        let mut r = rows("| a | b |\n|---+---|\n| c | d |");
        assert_eq!(next_row(&mut r, Pos { r: 0, c: 1, k: 0 }), Pos { r: 1, c: 1, k: 0 });
        assert_eq!(r[1], Some(vec![String::new(), String::new()]), "a new row before the rule");
        let mut r = rows("| a | b |\n| c | d |");
        assert!(matches!(move_column(&mut r, Pos { r: 0, c: 0, k: 0 }, false), Did2::To(Pos { c: 1, .. })));
        assert_eq!(render(&r, "").0, "| b | a |\n| d | c |");
        assert!(matches!(move_column(&mut r, Pos { r: 0, c: 0, k: 0 }, true), Did2::No(_)));
        assert!(matches!(move_row(&mut r, Pos { r: 1, c: 0, k: 0 }, true), Did2::To(Pos { r: 0, .. })));
        assert_eq!(render(&r, "").0, "| d | c |\n| b | a |");
        let p = insert_column(&mut r, Pos { r: 0, c: 1, k: 0 });
        assert_eq!((render(&r, "").0.as_str(), p.c), ("| d |   | c |\n| b |   | a |", 1));
        delete_column(&mut r, Pos { r: 0, c: 0, k: 0 });
        assert_eq!(render(&r, "  ").0, "  |   | c |\n  |   | a |");
    }

    #[test]
    fn the_region_becomes_a_table() {
        assert_eq!(render(&convert(&["a,b", "c,dd"]), "").0, "| a | b  |\n| c | dd |");
        assert_eq!(render(&convert(&["a\tb c", "d\te"]), "").0, "| a | b c |\n| d | e   |");
        assert_eq!(render(&convert(&["one two", "three"]), "").0, "| one   | two |\n| three |     |");
    }
}
