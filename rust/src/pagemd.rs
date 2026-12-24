//! The typed text of a notebook as one Markdown document (Rust only, issue #405; docs/FORMAT.md, The Markdown of a
//! notebook): Share's notebook page and its ZIPs have it, and grimoire-export writes it (--md). Handwriting is not in it.
//!
//! The text is markdown as it is kept and is copied as it is. What is added is the notebook's name as the title, a
//! heading for each page with text, and where a link to a page of this notebook goes: to that heading.

use crate::notelink::LinkTo;
use crate::notemd::{md_line_after, Block, Carry};
use crate::prelude::*;
use crate::textfind::{from_the_top, page_file_text};
use std::collections::HashMap;

/// The boxes in the order they are read: from the top of the page, those of a Custom layout's regions in the regions'
/// order among their places (a repeat's cells one after the other).
fn in_order(boxes: &[TextBox]) -> Vec<&TextBox> {
    let mut all = from_the_top(boxes);
    let own: Vec<usize> = (0..all.len()).filter(|&i| all[i].region != 0).collect();
    // (a page has few: each goes up while it is before the one over it)
    let mut settle = |cells: bool| {
        for k in 1..own.len() {
            for j in (1..=k).rev() {
                let (a, b) = (all[own[j]], all[own[j - 1]]);
                let before = if cells { a.cell != 0 && b.cell != 0 && (a.cell, a.region) < (b.cell, b.region) } else { a.region < b.region };
                if !before {
                    break;
                }
                all.swap(own[j], own[j - 1]);
            }
        }
    };
    settle(false);
    settle(true);
    all
}

/// A name as a heading's words: what markdown would read as a mark has a backslash before it.
fn heading_words(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.char_indices() {
        let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        let mark = match c {
            '\\' | '`' | '*' | '[' | ']' | '<' => true,
            '_' => !(inside(name[..i].chars().next_back()) && inside(name[i + 1..].chars().next())),
            _ => false,
        };
        if mark {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The names headings are linked to by, as the programs that show markdown make them: small letters, digits, `-` and `_`,
/// a `-` for a space, and `-1`, `-2` after one there already is.
#[derive(Default)]
struct Anchors(HashMap<String, usize>);
impl Anchors {
    fn of(&mut self, words: &str) -> String {
        let mut plain = String::new();
        for c in words.trim().chars().flat_map(char::to_lowercase) {
            if c == ' ' {
                plain.push('-');
            } else if c.is_alphanumeric() || matches!(c, '-' | '_') {
                plain.push(c);
            }
        }
        let mut name = plain.clone();
        while self.0.contains_key(&name) {
            let n = self.0.get(&plain).map_or(1, |n| n + 1);
            self.0.insert(plain.clone(), n);
            name = cformat!("%s-%d", &plain, n as i32);
        }
        self.0.insert(name.clone(), 0);
        name
    }
    /// The headings of a text, counted in; and the line that ends a code fence the text leaves open.
    fn pass(&mut self, text: &str) -> String {
        let mut carry = Carry::None;
        for (line, parts) in text.split('\n').zip(text_read_parts(text)) {
            let m = md_line_after(line, carry);
            carry = m.carry;
            if matches!(m.block, Block::Heading(_)) {
                let mut words = String::new();
                parts.iter().for_each(|&(a, b)| words.push_str(&text[a..b]));
                self.of(&words);
            }
        }
        match carry {
            Carry::Fence(f) => {
                let line = if text.ends_with('\n') { "" } else { "\n" };
                line.chars().chain((0..f.len).map(|_| f.ch as char)).collect()
            }
            _ => String::new(),
        }
    }
}

/// The picture of page i in a notebook's ZIP.
pub fn page_png_name(i: usize) -> String {
    cformat!("page-%03d.png", i as i32 + 1)
}

/// What is typed on the notebook's pages, as Markdown. None when nothing is. With `pngs` the pages' pictures are beside
/// it (a notebook's ZIP): each page with text has a link to its own, and so has a link to a page without text.
pub fn notebook_md(nb: &NotebookInfo, pngs: bool) -> Option<String> {
    let ids = &nb.page_ids;
    let mut nav = Nav::default();
    nav_load_names(nb.id.as_str(), &mut nav);
    let mut anchors = Anchors::default();
    anchors.of(nb.name.as_str());
    // each page with text: its number, its boxes, its name and the heading's own; first, as a link may go to a page
    // further on
    let mut pages: Vec<(usize, Vec<TextBox>, String, String)> = Vec::new();
    for (i, &pid) in ids.iter().enumerate() {
        let mut boxes = page_file_text(&crate::store::page_path(nb, pid));
        if boxes.is_empty() {
            continue;
        }
        let name = match nav_name(&nav, pid) {
            "" => cformat!(tr("Page %d"), i as i32 + 1),
            name => name.to_string(),
        };
        let anchor = anchors.of(&name);
        boxes = in_order(&boxes).into_iter().cloned().collect();
        for b in &mut boxes {
            let end = anchors.pass(&b.text);
            b.text.push_str(&end);
        }
        pages.push((i, boxes, name, anchor));
    }
    if pages.is_empty() {
        return None;
    }
    let goes = |pid: u32| {
        let i = ids.iter().position(|&p| p == pid)?;
        match pages.iter().find(|p| p.0 == i) {
            Some(p) => Some(cformat!("#%s", &p.3)),
            None => pngs.then(|| page_png_name(i)),
        }
    };
    let mut out = cformat!("# %s\n", &heading_words(nb.name.as_str()));
    for (i, boxes, name, _) in &pages {
        out.push_str(&cformat!("\n## %s\n", &heading_words(name)));
        if pngs {
            let png = page_png_name(*i);
            out.push_str(&cformat!("\n[%s](%s)\n", &png, &png));
        }
        for b in boxes {
            let mut text = b.text.clone();
            for l in text_links(&b.text).iter().rev() {
                if let LinkTo::Page(n, pid) = &l.at.to {
                    if let Some(place) = (*n == nb.id.as_str()).then(|| goes(*pid)).flatten() {
                        text.replace_range(l.at.target.0..l.at.target.1, &place);
                    }
                }
            }
            out.push('\n');
            out.push_str(text.trim_matches('\n'));
            out.push('\n');
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, region: u16, cell: u16, text: &str) -> TextBox {
        TextBox { id: 1, y, region, cell, text: text.to_string(), ..Default::default() }
    }

    #[test]
    fn boxes_are_read_from_the_top_and_regions_in_their_order() {
        let of = |boxes: &[(i32, u16, u16)]| -> Vec<String> {
            let boxes: Vec<TextBox> = boxes.iter().enumerate().map(|(k, &(y, r, c))| at(y, r, c, &k.to_string())).collect();
            in_order(&boxes).into_iter().map(|b| b.text.clone()).collect()
        };
        assert_eq!(of(&[(30, 0, 0), (10, 0, 0), (20, 0, 0)]), ["1", "2", "0"]);
        // two columns: the second region starts higher than the first one's second box; free text keeps its place
        assert_eq!(of(&[(10, 2, 0), (40, 2, 0), (20, 3, 0), (5, 0, 0), (30, 0, 0)]), ["3", "0", "1", "4", "2"]);
        // a repeat's cells, each with two regions, between a region before it and one after it
        assert_eq!(of(&[(10, 5, 1), (11, 6, 1), (12, 5, 2), (13, 6, 2), (1, 2, 0), (99, 9, 0)]), ["4", "0", "1", "2", "3", "5"]);
    }

    #[test]
    fn a_heading_is_words_and_its_name_is_one_of_its_own() {
        assert_eq!(heading_words("Tides *and* [x] a_b _c_ 2 < 3"), r"Tides \*and\* \[x\] a_b \_c\_ 2 \< 3");
        let mut a = Anchors::default();
        let got: Vec<String> = ["Page 3", "Mar\u{e9}as: 2.a parte!", "Page 3", "page 3", "Page 3-1", "\u{6f22}\u{5b57} _x_"].iter().map(|w| a.of(w)).collect();
        assert_eq!(got, ["page-3", "mar\u{e9}as-2a-parte", "page-3-1", "page-3-2", "page-3-1-1", "\u{6f22}\u{5b57}-_x_"]);
        // a typed heading takes its name, by its words alone; none in code; a fence left open is closed
        assert_eq!(a.pass("## **Page** [four](https://x.example)\n```\n# Page 5\n"), "```");
        assert_eq!(a.pass("~~~~ x\nin"), "\n~~~~");
        assert_eq!((a.of("Page four"), a.of("Page 5")), ("page-four-1".to_string(), "page-5".to_string()));
        assert_eq!(a.pass("a ``` b"), "");
    }
}
