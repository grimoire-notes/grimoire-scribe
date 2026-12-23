//! profilelayout.rs: where the blocks of the profile page go (issue #659; docs/DESIGN.md, The profile page): the three
//! ready layouts, each a few lines of text, and the solver that lays a page's blocks out in one.
//!
//! The page is one canvas of PAGE_W by PAGE_H px at 300 dpi whatever the device, and its height is counted in rows of 56
//! px, which a line of text has in every theme. The solver knows rows and pixels and nothing of themes, fonts or what a
//! block is, so a page is arranged alike in whatever look it is drawn.

use crate::prelude::*;

/// The canvas the page is made on: 36 rows.
pub const PAGE_W: i32 = 1760;
pub const PAGE_H: i32 = 2016;
/// A row: 14 units of the theme that is drawn in units.
pub const ROW: i32 = 56;
/// The rows between the page's head and foot, a row of air at each, and the margins at its sides.
pub const PAGE_ROWS: i32 = 34;
pub const PAGE_SIDE: i32 = 64;
/// Between two columns, and between two blocks one under another (a row).
const GUTTER: i32 = 80;
const GAP: i32 = 1;
/// The rows of the masthead: the picture over the name, or beside it.
const STACKED: i32 = 13;
const ACROSS: i32 = 5;

/// A ready layout: its id in profile.ini, and its text, a line for each thing it says:
///
/// ```text
/// masthead stacked    the masthead at the head of the first column; `across`: over the whole page
/// columns 40 60       columns with these shares of the width, filled in the page's order, the first one down to its
///                     foot and on in the next; broken where they come out the most even
/// tiles 50 50         or rows of tiles, each row as high as its highest; a last one alone has the whole width
/// most 5              no more blocks than this
/// ```
pub struct PageLayout {
    pub id: &'static str,
    text: &'static str,
}
/// The first is the one a page has until another is chosen, and the one for an id this version does not know.
pub const LAYOUTS: [PageLayout; 3] = [
    PageLayout { id: "two", text: "masthead stacked\ncolumns 40 60" },
    PageLayout { id: "board", text: "masthead across\ntiles 50 50" },
    PageLayout { id: "column", text: "masthead across\ncolumns 100\nmost 5" },
];
/// The layout of this id, or the first.
pub fn page_layout(id: &str) -> &'static PageLayout {
    LAYOUTS.iter().find(|l| l.id == id).unwrap_or(&LAYOUTS[0])
}

/// How many rows a block needs, at least and at best, and how many it gives up at a time: one of seals gives up a line of
/// them, for with a row less it would show no more than with that line gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    pub least: i32,
    pub want: i32,
    pub step: i32,
}

/// The page laid out, in the canvas's pixels.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Solved {
    pub masthead: Rect,
    /// the picture over the name, not beside it
    pub stacked: bool,
    /// the blocks that have a place, by their numbers, in the page's order
    pub places: Vec<(usize, Rect)>,
    /// the ones there was no room for: never drawn cut
    pub left_off: Vec<usize>,
}

/// A layout's text, read.
struct Plan {
    stacked: bool,
    tiles: bool,
    /// each column's or tile's left edge and width
    at: Vec<(i32, i32)>,
    most: usize,
}
fn plan(l: &PageLayout) -> Plan {
    let mut p = Plan { stacked: false, tiles: false, at: vec![(PAGE_SIDE, PAGE_W - 2 * PAGE_SIDE)], most: usize::MAX };
    for (word, rest) in l.text.lines().filter_map(|t| t.split_once(' ')) {
        match word {
            "masthead" => p.stacked = rest == "stacked",
            "most" => p.most = rest.parse().unwrap_or(p.most),
            "columns" | "tiles" => {
                p.tiles = word == "tiles";
                let shares: Vec<i32> = rest.split(' ').filter_map(|s| s.parse().ok()).collect();
                let room = PAGE_W - 2 * PAGE_SIDE - GUTTER * (shares.len() as i32 - 1);
                let mut x = PAGE_SIDE;
                p.at.clear();
                for s in &shares {
                    // (whole units of four pixels; the last one ends at the margin)
                    let w = if p.at.len() + 1 == shares.len() { PAGE_W - PAGE_SIDE - x } else { room * s / 100 / 4 * 4 };
                    p.at.push((x, w));
                    x += w + GUTTER;
                }
            }
            _ => {}
        }
    }
    p
}

/// The rows each of these gets one under another in `room`, a gap between two: what each wants, or where that is too much
/// a row less at a time for the one with the most to spare (the last of several alike). One that gives up more rows at once
/// does so only where the others have too few to give. None: not even their least fits.
fn fit(needs: &[Need], room: i32) -> Option<Vec<i32>> {
    let mut rows: Vec<i32> = needs.iter().map(|n| n.want.max(n.least)).collect();
    let mut over = rows.iter().sum::<i32>() + GAP * (needs.len() as i32 - 1).max(0) - room;
    while over > 0 {
        let spare = |i: usize| rows[i] - needs[i].least;
        let single: i32 = (0..needs.len()).filter(|i| needs[*i].step == 1).map(spare).sum();
        let gives = |i: &usize| spare(*i) >= needs[*i].step && (needs[*i].step == 1) == (single >= over);
        let i = (0..needs.len()).filter(gives).max_by_key(|i| spare(*i))?;
        rows[i] -= needs[i].step;
        over -= needs[i].step;
    }
    Some(rows)
}

/// Lays blocks 0 to n out in layout l, in that order. `need` is what a block needs at a width. When not all of them fit at
/// their least, the last ones are left off until the rest do.
pub fn page_solve(l: &PageLayout, n: usize, need: impl Fn(usize, i32) -> Need) -> Solved {
    let p = plan(l);
    let (x0, w0) = p.at[0];
    let head = if p.stacked { STACKED } else { ACROSS };
    let mast_w = if p.stacked { w0 } else { PAGE_W - 2 * PAGE_SIDE };
    let mut out = Solved { masthead: Rect::new(x0, ROW, mast_w, head * ROW), stacked: p.stacked, ..Solved::default() };
    // a column's blocks from row `top` on, in its place `at`
    let stack = |blocks: &[usize], rows: &[i32], top: i32, at: (i32, i32)| -> Vec<(usize, Rect)> {
        let mut y = top;
        let place = |(b, rows): (&usize, &i32)| {
            let r = Rect::new(at.0, ROW + y * ROW, at.1, rows * ROW);
            y += rows + GAP;
            (*b, r)
        };
        blocks.iter().zip(rows).map(place).collect()
    };
    let under = head + GAP;
    let mut take: Vec<usize> = (0..n.min(p.most)).collect();
    loop {
        let found = if p.tiles {
            let lines: Vec<&[usize]> = take.chunks(p.at.len()).collect();
            // (a tile alone in the last line has the page's width)
            let place = |line: &[usize], k: usize| if line.len() == 1 { (PAGE_SIDE, PAGE_W - 2 * PAGE_SIDE) } else { p.at[k] };
            let needs: Vec<Need> = lines
                .iter()
                .map(|line| {
                    let each = |f: fn(Need) -> i32| line.iter().enumerate().map(|(k, b)| f(need(*b, place(line, k).1))).max().unwrap_or(0);
                    // (beside another a tile's rows are not its own to give)
                    Need { least: each(|n| n.least), want: each(|n| n.want), step: if line.len() == 1 { each(|n| n.step) } else { 1 } }
                })
                .collect();
            fit(&needs, PAGE_ROWS - under).map(|rows| {
                let mut y = under;
                let mut places = Vec::new();
                for (line, rows) in lines.iter().zip(rows) {
                    places.extend(line.iter().enumerate().flat_map(|(k, b)| stack(&[*b], &[rows], y, place(line, k))));
                    y += rows + GAP;
                }
                places
            })
        } else {
            let column = |blocks: &[usize], top: i32, at: (i32, i32)| {
                let needs: Vec<Need> = blocks.iter().map(|b| need(*b, at.1)).collect();
                let rows = fit(&needs, PAGE_ROWS - top)?;
                let short: i32 = rows.iter().zip(&needs).map(|(r, n)| n.want.max(n.least) - r).sum();
                let foot = top + rows.iter().sum::<i32>() + GAP * rows.len() as i32 - GAP;
                Some((stack(blocks, &rows, top, at), short, foot))
            };
            match p.at[..] {
                [one] => column(&take, under, one).map(|c| c.0),
                // two columns, the masthead over the first or over both: the break that takes the fewest rows from the blocks,
                // of those the one with the columns' feet the nearest, and of two alike the one with more under the masthead
                [a, b, ..] => (0..=take.len())
                    .filter_map(|k| {
                        let (left, right) = (column(&take[..k], under, a)?, column(&take[k..], if p.stacked { 0 } else { under }, b)?);
                        Some(((left.1 + right.1, (left.2 - right.2).abs(), take.len() - k), left.0.into_iter().chain(right.0).collect::<Vec<_>>()))
                    })
                    .min_by_key(|(cost, _)| *cost)
                    .map(|(_, places)| places),
                [] => None,
            }
        };
        match found {
            Some(places) => {
                out.places = places;
                out.left_off = (take.len()..n).collect();
                return out;
            }
            // (with none left nothing is found either: the masthead alone)
            None if take.pop().is_none() => {
                out.left_off = (0..n).collect();
                return out;
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solve(id: &str, needs: &[(i32, i32)]) -> Solved {
        page_solve(page_layout(id), needs.len(), |i, _| Need { least: needs[i].0, want: needs[i].1, step: 1 })
    }
    /// Each block's first row and its rows, and whether it is in the page's left part.
    fn rows(s: &Solved) -> Vec<(usize, i32, i32, bool)> {
        s.places.iter().map(|(b, r)| (*b, (r.y - ROW) / ROW, r.h / ROW, r.x == PAGE_SIDE)).collect()
    }

    // The columns are the shares the drawings have, on whole units, from margin to margin.
    #[test]
    fn a_layouts_text_reads() {
        assert_eq!(LAYOUTS.each_ref().map(|l| plan(l).at), [vec![(64, 620), (764, 932)], vec![(64, 776), (920, 776)], vec![(64, 1632)]]);
        assert_eq!(LAYOUTS.each_ref().map(|l| (plan(l).stacked, plan(l).tiles)), [(true, false), (false, true), (false, false)]);
        assert_eq!((page_layout("board").id, page_layout("").id, page_layout("spiral").id), ("board", "two", "two"));
        assert_eq!(PAGE_H, (PAGE_ROWS + 2) * ROW);
    }

    // Two columns: down the left one under the masthead and on in the right, broken where the two are the most even.
    #[test]
    fn two_columns_are_filled_in_order_and_come_out_even() {
        let s = solve("two", &[(4, 8), (5, 8), (6, 7), (7, 7), (4, 8)]);
        assert_eq!(rows(&s), [(0, 14, 8, true), (1, 23, 8, true), (2, 0, 7, false), (3, 8, 7, false), (4, 16, 8, false)]);
        assert_eq!((s.masthead, s.stacked), (Rect::new(64, 56, 620, 13 * 56), true));
        // three blocks: the first beside the picture's foot, two at the right
        assert_eq!(rows(&solve("two", &[(4, 8), (5, 5), (7, 7)])), [(0, 14, 8, true), (1, 0, 5, false), (2, 6, 7, false)]);
        assert_eq!(rows(&solve("two", &[(7, 7)])), [(0, 0, 7, false)]);
    }

    #[test]
    fn a_boards_tiles_are_as_high_as_their_neighbours() {
        let s = solve("board", &[(4, 8), (5, 9), (6, 7), (7, 7), (4, 6)]);
        assert_eq!(rows(&s), [(0, 6, 9, true), (1, 6, 9, false), (2, 16, 7, true), (3, 16, 7, false), (4, 24, 6, true)]);
        assert_eq!((s.masthead, s.stacked), (Rect::new(64, 56, 1632, 280), false));
        // the last one alone has the whole width
        assert_eq!((s.places[4].1.w, s.places[3].1.w), (1632, 776));
    }

    // Too much for the page: a row less at a time where there is the most to spare, and then the last block goes, whole.
    #[test]
    fn a_block_gives_up_rows_and_then_its_place_but_is_never_cut() {
        let high = |needs: &[(i32, i32)]| rows(&solve("column", needs)).iter().map(|r| r.2).collect::<Vec<_>>();
        // (28 rows under the masthead: one too many, then two, each from the one with the most to spare, the last of two alike)
        assert_eq!((high(&[(4, 9), (5, 10), (6, 8)]), high(&[(4, 9), (5, 10), (6, 9)])), (vec![9, 9, 8], vec![8, 9, 9]));
        let s = solve("column", &[(4, 5), (5, 8), (6, 6), (7, 7), (4, 8)]);
        assert_eq!((rows(&s).len(), s.left_off.clone()), (4, vec![4]));
        assert!(rows(&s).iter().zip([4, 5, 6, 7]).all(|(r, least)| r.2 >= least));
        assert_eq!(solve("column", &[(2, 2); 7]).left_off, [5, 6]);
        // nothing fits: the masthead alone
        assert_eq!((solve("two", &[(40, 40)]).places, solve("two", &[(40, 40)]).left_off), (vec![], vec![0]));
        assert_eq!(solve("board", &[]).places, []);
    }

    // One that gives rows up by the line keeps them while the others can give, and then gives a line, no part of one.
    #[test]
    fn a_block_of_lines_gives_up_a_whole_line() {
        let high = |needs: &[(i32, i32, i32)]| {
            let s = page_solve(page_layout("column"), needs.len(), |i, _| Need { least: needs[i].0, want: needs[i].1, step: needs[i].2 });
            (rows(&s).iter().map(|r| r.2).collect::<Vec<_>>(), s.left_off.len())
        };
        // (28 rows under the masthead, three gaps: four too many, of which the others have three)
        assert_eq!(high(&[(4, 5, 1), (5, 9, 4), (6, 8, 1), (7, 7, 1)]), (vec![5, 5, 8, 7], 0));
        assert_eq!(high(&[(4, 5, 1), (5, 9, 4), (6, 7, 1), (7, 7, 1)]), (vec![5, 5, 7, 7], 0));
        assert_eq!(high(&[(4, 6, 1), (5, 9, 4), (6, 8, 1), (4, 5, 1)]), (vec![5, 9, 7, 4], 0));
        // (more than a line and the others' rows together)
        assert_eq!(high(&[(4, 8, 1), (5, 13, 4), (6, 8, 1), (7, 7, 1)]), (vec![6, 5, 7, 7], 0));
        assert_eq!(high(&[(8, 8, 1), (5, 9, 4), (6, 6, 1), (7, 7, 1)]), (vec![8, 9, 6], 1));
        // (and a tile that has the board's width to itself)
        let s = page_solve(page_layout("board"), 3, |i, _| if i < 2 { Need { least: 19, want: 20, step: 1 } } else { Need { least: 5, want: 9, step: 4 } });
        assert_eq!(rows(&s).iter().map(|r| r.2).collect::<Vec<_>>(), [20, 20, 5]);
    }

    // Whatever blocks there are: each has its least at the least, inside the page, on the rows, clear of the next by a row or
    // the gutter, in order; and every one is placed or named.
    #[test]
    fn no_page_overlaps_or_runs_out() {
        let mut seed = 0x5EED_u32;
        let mut any = |lo: i32, hi: i32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            lo + ((seed >> 8) % (hi - lo + 1) as u32) as i32
        };
        for _ in 0..3000 {
            let needs: Vec<Need> = (0..any(0, 12)).map(|_| (any(1, 12), any(0, 6), any(1, 4))).map(|(least, more, step)| Need { least, want: least + more / step * step, step }).collect();
            for l in &LAYOUTS {
                let s = page_solve(l, needs.len(), |i, _| needs[i]);
                let mut seen: Vec<usize> = s.places.iter().map(|p| p.0).chain(s.left_off.iter().copied()).collect();
                assert!(s.places.windows(2).all(|p| p[0].0 < p[1].0), "{}: {needs:?}", l.id);
                seen.sort_unstable();
                assert_eq!(seen, (0..needs.len()).collect::<Vec<_>>());
                let page = Rect::new(PAGE_SIDE, ROW, PAGE_W - 2 * PAGE_SIDE, PAGE_ROWS * ROW);
                let all: Vec<Rect> = std::iter::once(s.masthead).chain(s.places.iter().map(|p| p.1)).collect();
                for (i, r) in all.iter().enumerate() {
                    assert!(rect_contains_rect(page, *r) && (r.y - ROW) % ROW == 0 && r.h % ROW == 0 && r.x % 4 == 0 && r.w % 4 == 0, "{}: {r:?}", l.id);
                    // (a row under each, the gutter beside it)
                    let air = Rect { w: r.w + GUTTER - 1, h: r.h + ROW - 1, ..*r };
                    assert!(all[i + 1..].iter().all(|o| !rect_overlaps(air, *o) || o.y < r.y && !rect_overlaps(*r, *o)), "{}: {needs:?} {all:?}", l.id);
                }
                assert!(s.places.iter().all(|(b, r)| r.h >= needs[*b].least * ROW));
            }
        }
    }
}
