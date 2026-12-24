//! Handwriting turned into text (Rust only, issue #405): the ink a lasso took, read by the recognizer Find reads with,
//! and the box of typed text that stands where it stood.
//!
//! **The reading** is a job of the background child (bgjob.rs, BgKind::ReadSelection), so the page is written on
//! meanwhile: the child is forked with the ink that was asked for in its memory (ASKED), and leaves what it read in a
//! file of the cache folder, which is taken away as it is read back. One is asked for at a time, and stopping it ends the
//! child. Nothing of it is kept.
//!
//! **What goes** is only ink that was read: each line names its strokes, so a drawing or a rule in the selection stays
//! where it is, as one does that reads as nothing.
//!
//! **The box** (text_of_ink) has a line for each written one, joined where two stand side by side, with an empty one
//! where the writing left room for it. Its letters are as large as the writing was, in the steps the text bar has, and no
//! larger than the written lines' distance has room for; on paper with rules its first line is on the rule the first
//! written one was on.

use crate::hwr::{frame, Pt};
use crate::hwrindex::read_ink_lines;
use crate::hwrpage::writing_ink_at;
use crate::hwrpkg::{recognizer_active, recognizer_load};
use crate::hwrread::Reader;
use crate::prelude::*;
use std::cell::{Cell, RefCell};

/// A line of writing as it was read: its box and the middle of its foot (page px), how tall its small letters are, and
/// its strokes, by their places on the page it was read from.
#[derive(Clone, Debug, PartialEq)]
pub struct InkLine {
    pub bbox: [i32; 4],
    pub foot: i32,
    pub small: i32,
    pub strokes: Vec<usize>,
    pub text: String,
}

/// A line's foot and the height of its small letters, from its strokes: the frame the recognizer reads it in (hwr.rs),
/// whose scale is the band most of the ink is in.
pub fn ink_line_foot(strokes: &[&[Pt]]) -> (i32, i32) {
    let f = frame(strokes);
    let (x0, x1) = strokes.iter().flat_map(|s| s.iter()).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p[0]), b.max(p[0])));
    let mid = f.a + f.b * (x0 + x1) / 2.0;
    ((mid + f.s / 2.0).round() as i32, f.s.round().max(1.0) as i32)
}

// ---- asking for it ----

struct Asked {
    page: Box<Page>,
    /// the strokes to be read, by their places on it
    take: Vec<bool>,
}

thread_local! {
    static ASKED: RefCell<Option<Asked>> = const { RefCell::new(None) };
    static READY: Cell<Option<(u32, bool)>> = const { Cell::new(None) };
}

/// The tests' reader (docs/SIM.md): what the lines read as, one after the other, a `|` between them, `_` for a blank.
#[cfg(feature = "sim")]
fn sim_reads() -> Option<String> {
    std::env::var("GRIMOIRE_SIM_READS").ok().map(|s| s.replace('_', " "))
}
#[cfg(not(feature = "sim"))]
fn sim_reads() -> Option<String> {
    None
}

/// Whether a recognizer is installed (looked up again every few seconds: a bar that is drawn asks).
pub fn ink_reader_ready() -> bool {
    let now = now_ms();
    if let Some((at, yes)) = READY.with(Cell::get) {
        if now.wrapping_sub(at) < 3000 {
            return yes;
        }
    }
    let yes = sim_reads().is_some() || recognizer_active().is_some();
    READY.with(|r| r.set(Some((now, yes))));
    yes
}

fn result_path() -> String {
    format!("{}/.cache/selection-text", store_root())
}

/// Asks for the strokes `take` names of page p to be read, in the background.
pub fn ink_ask(p: &Page, take: Vec<bool>, dpi: f32) {
    ink_ask_stop();
    let page = Box::new(Page { text: None, ..p.clone() });
    ASKED.with(|a| *a.borrow_mut() = Some(Asked { page, take }));
    bg_stop_reading();
    bg_queue(BgKind::ReadSelection, None, Some("selection"), dpi, true);
}

/// What was asked for is not wanted any more: the child that reads it ends.
pub fn ink_ask_stop() {
    bg_stop_selection();
    ASKED.with(|a| *a.borrow_mut() = None);
    let _ = std::fs::remove_file(result_path());
}

/// The lines read, once the job has ended well: None when it left nothing that reads.
pub fn ink_answer() -> Option<Vec<InkLine>> {
    let path = result_path();
    let data = read_file_max(&path, 4 << 20);
    let _ = std::fs::remove_file(&path);
    ASKED.with(|a| *a.borrow_mut() = None);
    lines_parse(std::str::from_utf8(&data?).ok()?)
}

fn lines_write(lines: &[InkLine]) -> String {
    let mut s = String::from("grimoire-selection-text 1\n");
    for l in lines {
        let n: Vec<String> = [&l.bbox[..], &[l.foot, l.small]].concat().iter().map(i32::to_string).chain(l.strokes.iter().map(usize::to_string)).collect();
        s.push_str(&format!("{}\t{}\n", n.join(" "), l.text.replace(['\n', '\t'], " ")));
    }
    s
}

fn lines_parse(s: &str) -> Option<Vec<InkLine>> {
    let mut lines = s.lines();
    if lines.next()? != "grimoire-selection-text 1" {
        return None;
    }
    let mut out = Vec::new();
    for l in lines {
        let (n, text) = l.split_once('\t')?;
        let n: Vec<i32> = n.split(' ').map(|v| v.parse().ok()).collect::<Option<_>>()?;
        let [x0, y0, x1, y1, foot, small, strokes @ ..] = &n[..] else { return None };
        out.push(InkLine { bbox: [*x0, *y0, *x1, *y1], foot: *foot, small: *small, strokes: strokes.iter().map(|&i| i.max(0) as usize).collect(), text: text.to_string() });
    }
    Some(out)
}

/// The job, in the background child: 0 when the answer is written (it may say that nothing was read), else -1.
pub fn bg_read_selection() -> i32 {
    let Some(Asked { page, take }) = ASKED.with(|a| a.borrow_mut().take()) else { return -1 };
    let mut drop = vec![false; page.strokes.len()];
    page_droppable(&page, store_dpi(), &mut drop); // (the ink erasing hid: nobody saw it)
    for (d, t) in drop.iter_mut().zip(&take) {
        *d |= !t;
    }
    let ink = writing_ink_at(&page, Some(&drop));
    let lines = if let Some(said) = sim_reads() {
        let mut said = said.split('|').map(str::to_string).collect::<Vec<_>>().into_iter();
        crate::hwrindex::ink_lines_of(&ink, |_| said.next().filter(|t| !t.is_empty()))
    } else {
        let Some(active) = recognizer_active() else { return -1 };
        let r = match recognizer_load(&active.id) {
            Ok(r) => r,
            Err(e) => {
                qlog!("hwr: %s does not load: %s", &active.id, &e);
                return -1;
            }
        };
        let Ok(reader) = Reader::new(r.lm.as_ref(), &r.model.alphabet) else { return -1 };
        read_ink_lines(&r, &reader, &ink)
    };
    qlog!("hwr: %d line(s) of a selection read", lines.len() as i32);
    let _ = std::fs::create_dir_all(format!("{}/.cache", store_root()));
    write_file_atomic(&result_path(), lines_write(&lines).as_bytes())
}

/// The job run here, for the tests.
#[cfg(test)]
pub(crate) fn ink_read_here(p: &Page, take: Vec<bool>) -> Option<Vec<InkLine>> {
    ASKED.with(|a| *a.borrow_mut() = Some(Asked { page: Box::new(p.clone()), take }));
    (bg_read_selection() == 0).then(ink_answer).flatten()
}

// ---- the box ----

/// The lines as rows of text: the feet they stand on and what they say. Two lines side by side are one row.
fn rows_of(lines: &[InkLine]) -> Vec<(i32, String)> {
    let mut v: Vec<&InkLine> = lines.iter().filter(|l| !text_is_blank(&l.text)).collect();
    v.sort_by_key(|l| (l.foot, l.bbox[0]));
    let mut rows: Vec<Vec<&InkLine>> = Vec::new();
    for l in v {
        // (beside a line of this height, not under it: the feet differ by less than a small letter, and they do not
        // stand over each other)
        let beside = |r: &Vec<&InkLine>| l.foot - r[0].foot < l.small.max(r[0].small) && r.iter().all(|o| l.bbox[0] >= o.bbox[2] || l.bbox[2] <= o.bbox[0]);
        match rows.last_mut().filter(|r| beside(r)) {
            Some(r) => r.push(l),
            None => rows.push(vec![l]),
        }
    }
    let row = |mut r: Vec<&InkLine>| {
        r.sort_by_key(|l| l.bbox[0]);
        (r[0].foot, r.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" "))
    };
    rows.into_iter().map(row).collect()
}

fn median(mut v: Vec<i32>) -> Option<i32> {
    v.sort_unstable();
    v.get(v.len() / 2).copied()
}

/// The box of text the lines read make on page p, where they stand on it. None when they say nothing.
pub fn text_of_ink(p: &Page, lines: &[InkLine], dpi: f32) -> Option<TextBox> {
    let rows = rows_of(lines);
    let first = rows.first()?.0;
    let said = lines.iter().filter(|l| !text_is_blank(&l.text));
    let (x0, x1) = said.clone().fold((i32::MAX, 0), |(a, b), l| (a.min(l.bbox[0]), b.max(l.bbox[2])));
    let small = median(said.map(|l| l.small).collect())?;
    let probe = page_text_new_box_across(p, x0, x1, first, TextStyle::default(), dpi);
    let rules = page_text_rules_under(p, &probe, dpi);
    // (how far apart the lines are written, in px, or in rules)
    let place = |foot: i32| match &rules {
        Some(t) => {
            // (the rule a foot is nearest)
            let i = t.at(foot);
            if foot - t.y(i - 1) < t.y(i) - foot { i - 1 } else { i }
        }
        None => foot,
    };
    let steps: Vec<i32> = rows.windows(2).map(|w| place(w[1].0) - place(w[0].0)).collect();
    let step = median(steps.clone()).filter(|&s| s > 0);
    // The em: small letters are about half of it. No line may need more room than the written ones had.
    let room = match (&rules, step) {
        (Some(t), s) => t.pitch * s.unwrap_or(1).max(1) as f32 / 1.12,
        (None, Some(s)) => s as f32 / 1.35,
        (None, None) => f32::MAX,
    };
    let em = (small as f32 * 1.8).min(room);
    let hmm = (em * 2540.0 / dpi) as i32;
    let size = TEXT_SIZES_HMM.iter().rev().copied().find(|&s| s <= hmm + hmm / 12).unwrap_or(TEXT_SIZES_HMM[0]);
    let mut text = String::new();
    for (i, (_, row)) in rows.iter().enumerate() {
        if i > 0 {
            let gap = step.map_or(1, |s| ((steps[i - 1] as f32 / s as f32).round() as i32).clamp(1, 3));
            (0..gap).for_each(|_| text.push('\n'));
        }
        text.push_str(row);
    }
    let mut b = page_text_new_box_across(p, x0, p.w, first, TextStyle { size_hmm: size, ..Default::default() }, dpi);
    b.text = text_clean(&text);
    // As wide as the writing was, or as its longest line needs, inside the page.
    let mut on = Page { w: p.w, h: p.h, paper: p.paper, tail: p.tail.clone(), ..Default::default() };
    b.id = 1;
    let _ = page_text_put(&mut on, b.clone());
    let lay = page_text_layout(&on, 1, dpi)?;
    let need = lay.lines().iter().map(|l| l.x1 - l.x0).max().unwrap_or(0) + (b.em() * 0.5) as i32;
    // Its first line on the foot the writing's first stood on: by whole rules, or to the pixel.
    let off = first - lay.lines().first().map_or(first, |l| l.baseline);
    let r = b.rect();
    let y = match &rules {
        Some(t) => r.y + ((off as f32 / t.pitch.max(1.0)).round() * t.pitch).round() as i32,
        None => r.y + off,
    };
    b.id = 0;
    let edge = (p.w - r.x).max(1);
    b.set_rect(Rect { x: r.x, y: y.max(0), w: (x1 - x0).max(need).min(edge), h: 0 });
    // (on the rules a box begins just under one)
    Some(page_text_placed(p, &b, Spot { dx: 0.0, dy: 0.0, scale: 1.0 }, dpi))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: i32, foot: i32, w: i32, small: i32, text: &str) -> InkLine {
        InkLine { bbox: [x, foot - 2 * small, x + w, foot + small / 2], foot, small, strokes: vec![], text: text.into() }
    }

    #[test]
    fn an_answer_reads_back_as_written() {
        let l = vec![InkLine { strokes: vec![3, 4, 9], ..line(100, 500, 300, 28, "Buy\tmilk") }, line(-4, 560, 90, 30, "x")];
        let back = lines_parse(&lines_write(&l)).unwrap();
        assert_eq!((back[0].strokes.as_slice(), back[0].text.as_str(), back[0].foot), (&[3, 4, 9][..], "Buy milk", 500));
        assert_eq!(back[1], l[1]);
        assert!(lines_parse("another 1\n").is_none() && lines_parse("grimoire-selection-text 1\n1 2 3\tx\n").is_none());
        assert_eq!(lines_parse("grimoire-selection-text 1\n"), Some(vec![]));
    }

    #[test]
    fn lines_side_by_side_are_one_and_a_gap_is_an_empty_line() {
        let l = [line(100, 700, 300, 28, "second"), line(100, 500, 200, 28, "one"), line(700, 506, 200, 28, "two"), line(100, 602, 200, 30, "first"), line(100, 900, 200, 28, "last"), line(100, 800, 100, 28, " ")];
        let rows = rows_of(&l);
        assert_eq!(rows.iter().map(|r| r.1.as_str()).collect::<Vec<_>>(), ["one two", "first", "second", "last"]);
        ui_init(300.0);
        let p = page_new(1860, 2480, PAPER_BLANK);
        let b = text_of_ink(&p, &l, 300.0).unwrap();
        assert_eq!(b.text, "one two\nfirst\nsecond\n\nlast");
        // (the lines are 100 px apart: letters of 4.2 mm go there, not of 5)
        assert_eq!(b.size_hmm(300.0), 420);
        assert!(!b.on_rules() && (b.region, b.cell) == (0, 0));
        assert!(text_of_ink(&p, &[line(1, 1, 1, 1, "")], 300.0).is_none());
    }

    #[test]
    fn the_text_stands_where_the_writing_stood() {
        ui_init(300.0);
        for paper in [PAPER_BLANK, PAPER_MEDIUM] {
            let mut p = page_new(1860, 2480, paper);
            let rules = paper_text_rules(paper, p.h, 300.0);
            let feet: Vec<i32> = match &rules {
                Some(t) => (6..9).map(|i| t.y(i) - 5).collect(),
                None => vec![800, 900, 1000],
            };
            let l: Vec<InkLine> = feet.iter().zip(["Ask about", "the boat on Friday", "- and pay"]).map(|(&f, t)| line(420, f, 900, 26, t)).collect();
            let mut b = text_of_ink(&p, &l, 300.0).unwrap();
            b.id = 1;
            page_text_put(&mut p, b.clone()).unwrap();
            let lay = page_text_layout(&p, 1, 300.0).unwrap();
            assert_eq!(lay.lines().len(), 3, "{paper:?}");
            // (where there are no rules, letters as large as the writing's stand closer than it did)
            for (i, (l, f)) in lay.lines().iter().zip(&feet).enumerate() {
                let near = if i == 0 || rules.is_some() { -16..=16 } else { -100..=0 };
                assert!(near.contains(&(l.baseline - f)), "{paper:?}: a line at {} for writing at {f}", l.baseline);
            }
            assert!((lay.lines()[0].x0 - 420).abs() <= 1);
            assert_eq!(b.on_rules(), rules.is_some());
        }
    }
}
