//! The page reader (issue #595, phase 1 of #404): a page's ink to lines, each line's strokes in reading order (its
//! words left to right, each word's strokes in the order they were written), ready for hwr::features and the
//! network. `tools/hwr/pagereader.py` is the reference (`segment`, `words_in_order`, `scale_of`, `ink_of`), and
//! `tools/hwr/fixtures/pages/` holds its lines for synthetic pages, which the tests here must give index for index.
//!
//! How lines are found: by the order the hand wrote in, not by gaps between lines, which everyday joined writing
//! about one letter height apart does not leave. A stroke whose height on the page (the median of its points'
//! heights) is near the stroke written before it continues that stroke's line; one well above or below it, or
//! lower after the pen came back to the left (the return to the margin), starts one. Small and flat marks (dots,
//! crossbars, commas, dashes) then join the line of the stroke written before them, or the nearest band. A long
//! straight stroke (a strike through words, an X over them, a rule, an underline) is not writing and is in no line.
//!
//! The arithmetic is in f64 and follows numpy's where the reference uses it (the median, the linear percentile,
//! the sum in pairs), so the decisions come out the same on the same numbers.

use crate::brush::{
    PenSample, ToolKind, TOOL_BALLPOINT, TOOL_ERASER, TOOL_HIGHLIGHTER, TOOL_MARKER, TOOL_SHADER, TOOL_SPRAY,
};
use crate::hwr::Pt;
use crate::page::Page;

/// A stroke taller or wider than this share of H is a stroke of a word; a smaller one is a mark.
const SMALL_SHARE: f64 = 0.4;
/// A stroke this many H above or below the one written before it, after the pen came back left, starts a line.
const BAND: f64 = 0.6;
/// A stroke this many H above or below the one written before it starts a line wherever the pen came down.
const FAR: f64 = 1.5;
/// The return to the margin: the pen came down this many H left of where it left the stroke before.
const BACK: f64 = 2.0;
/// Parts of lines on one band whose medians are this close (in H) are one line.
const MERGE: f64 = 0.5;
/// Further right than this many H is another column, and parts of a band this far apart stay apart.
const COLUMN_GAP: f64 = 5.0;
/// Inside a line, strokes this many H apart or closer are one word.
const WORD_GAP: f64 = 0.5;
/// A stroke at least this many H from end to end and at least STRAIGHT straight is not writing: no letter is that
/// long and that straight, and each such stroke used to start a line of its own (the measure is pagereader.py's).
const RULE: f64 = 2.0;
/// The distance between a stroke's ends over its path's length, 1 for a straight line.
const STRAIGHT: f64 = 0.9;

/// Ink a hand writes letters with, by a stroke's tool and tip variant (pagereader.py's `pages.is_writing`). Left
/// out: erase strokes and floor markers, every highlighter tip, the marker's tips above 1 (they spray), the
/// ballpoint's cell tip (pixel art), and spray and the shader, which a page in memory knows by ids of their own.
pub fn is_writing(tool: ToolKind, ext: [u8; 3]) -> bool {
    let tip = ext[2] & 15;
    if tool == TOOL_ERASER || tool == TOOL_HIGHLIGHTER || tool == TOOL_SPRAY || tool == TOOL_SHADER {
        return false;
    }
    if tool == TOOL_MARKER && tip > 1 {
        return false;
    }
    !(tool == TOOL_BALLPOINT && tip == 1)
}

/// A page's writing, stroke by stroke in the order it was written (by each stroke's first point's time, then its
/// place on the page): `pagereader.ink_of`. `dropped`, when given, marks the strokes erasing hid
/// (page::page_droppable), which are left out as well; it is as long as the page's strokes.
pub fn writing_ink(p: &Page, dropped: Option<&[bool]>) -> Vec<Vec<Pt>> {
    writing_ink_at(p, dropped).into_iter().map(|v| v.1).collect()
}

/// writing_ink, each stroke with its place among the page's.
pub fn writing_ink_at(p: &Page, dropped: Option<&[bool]>) -> Vec<(usize, Vec<Pt>)> {
    let mut out: Vec<(u32, usize, Vec<Pt>)> = Vec::new();
    for (i, s) in p.strokes.iter().enumerate() {
        if s.pts.is_empty() || dropped.is_some_and(|d| d.get(i).copied().unwrap_or(false)) {
            continue;
        }
        if s.pts.iter().map(|q| q.x).fold(f32::NEG_INFINITY, f32::max) < -1000.0 {
            continue;
        }
        if !is_writing(s.tool, s.ext) {
            continue;
        }
        out.push((s.pts[0].t_ms, i, s.pts.iter().map(|q: &PenSample| [q.x as f64, q.y as f64]).collect()));
    }
    out.sort_by_key(|v| (v.0, v.1));
    out.into_iter().map(|v| (v.1, v.2)).collect()
}

/// numpy's median of a non-empty list.
fn median(v: &[f64]) -> f64 {
    let mut a = v.to_vec();
    a.sort_by(|x, y| x.total_cmp(y));
    middle(&a)
}

/// The median of a sorted list.
fn middle(a: &[f64]) -> f64 {
    let n = a.len();
    if n % 2 == 1 {
        a[n / 2]
    } else {
        (a[n / 2 - 1] + a[n / 2]) / 2.0
    }
}

/// numpy's percentile `q` (0..100) of a non-empty list, linear between the two nearest, as numpy works it out
/// (its `_lerp`: from the lower value under the half, from the upper one at or over it).
fn percentile(v: &[f64], q: f64) -> f64 {
    let mut a = v.to_vec();
    a.sort_by(|x, y| x.total_cmp(y));
    let pos = q / 100.0 * (a.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(a.len() - 1);
    let t = pos - lo as f64;
    let d = a[hi] - a[lo];
    if t >= 0.5 {
        a[hi] - d * (1.0 - t)
    } else {
        a[lo] + d * t
    }
}

/// numpy's sum of a list: in halves down to 128 numbers, each run of those in eight running sums, so the last bits
/// are the reference's.
fn sum(v: &[f64]) -> f64 {
    if v.len() > 128 {
        let half = v.len() / 2 / 8 * 8;
        return sum(&v[..half]) + sum(&v[half..]);
    }
    if v.len() < 8 {
        return v.iter().sum();
    }
    let whole = v.len() / 8 * 8;
    let mut r = [0.0f64; 8];
    for eight in v[..whole].chunks_exact(8) {
        for (a, x) in r.iter_mut().zip(eight) {
            *a += x;
        }
    }
    let all = ((r[0] + r[1]) + (r[2] + r[3])) + ((r[4] + r[5]) + (r[6] + r[7]));
    v[whole..].iter().fold(all, |a, x| a + x)
}

/// The distance between a stroke's ends.
fn reach(s: &[Pt]) -> f64 {
    let (a, b) = (s[0], s[s.len() - 1]);
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// How straight a stroke is: its reach over its path's length, 0 for a stroke of no length
/// (`pagereader.straightness`).
fn straightness(s: &[Pt]) -> f64 {
    let d = sum(&s.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).collect::<Vec<_>>());
    if d == 0.0 {
        0.0
    } else {
        reach(s) / d
    }
}

/// A letter's height on a page (H): the 75th percentile of its strokes' heights, 1 when no stroke has any.
pub fn scale_of(strokes: &[Vec<Pt>]) -> f64 {
    let hs: Vec<f64> = strokes
        .iter()
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (lo, hi) = s.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])));
            hi - lo
        })
        .filter(|&v| v > 0.0)
        .collect();
    if hs.is_empty() {
        1.0
    } else {
        percentile(&hs, 75.0)
    }
}

/// A stroke's box: x0, y0, x1, y1.
type Box4 = [f64; 4];

fn box_of(s: &[Pt]) -> Box4 {
    s.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
        [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
    })
}

/// A line's strokes in reading order: its words left to right (a word: strokes whose spans overlap or stand less
/// than WORD_GAP H apart), each word's strokes in writing order (`pagereader.words_in_order`).
fn words_in_order(strokes_of_line: &[usize], boxes: &[Box4], h: f64) -> Vec<usize> {
    let mut idx = strokes_of_line.to_vec();
    idx.sort_by(|&a, &b| boxes[a][0].total_cmp(&boxes[b][0]));
    let mut words: Vec<Vec<usize>> = Vec::new();
    let mut x1 = f64::NAN;
    for j in idx {
        if words.is_empty() || boxes[j][0] - x1 > WORD_GAP * h {
            words.push(vec![j]);
            x1 = boxes[j][2];
        } else {
            words.last_mut().unwrap().push(j);
            x1 = x1.max(boxes[j][2]);
        }
    }
    let mut out = Vec::new();
    for mut w in words {
        w.sort_unstable();
        out.extend(w);
    }
    out
}

/// Strokes of words on one line (a part, or parts joined): where they stand on the page, kept as the line grows
/// rather than worked out again for every pair looked at.
struct Line {
    strokes: Vec<usize>,
    x0: f64,
    x1: f64,
    /// The strokes' heights on the page, sorted, and their median.
    ys: Vec<f64>,
    y: f64,
}

impl Line {
    fn new(strokes: Vec<usize>, boxes: &[Box4], center: &[f64]) -> Line {
        let x0 = strokes.iter().map(|&j| boxes[j][0]).fold(f64::INFINITY, f64::min);
        let x1 = strokes.iter().map(|&j| boxes[j][2]).fold(f64::NEG_INFINITY, f64::max);
        let mut ys: Vec<f64> = strokes.iter().map(|&j| center[j]).collect();
        ys.sort_by(|a, b| a.total_cmp(b));
        let y = middle(&ys);
        Line { strokes, x0, x1, ys, y }
    }

    /// Whether the two are one line: on one band, side by side, less than a column's gap apart.
    fn joins(&self, o: &Line, h: f64) -> bool {
        let overlap = self.x1.min(o.x1) - self.x0.max(o.x0);
        (self.y - o.y).abs() < MERGE * h && overlap < 0.2 * (self.x1 - self.x0).min(o.x1 - o.x0) && -overlap < COLUMN_GAP * h
    }

    fn take(&mut self, o: Line) {
        self.strokes.extend(o.strokes);
        self.x0 = self.x0.min(o.x0);
        self.x1 = self.x1.max(o.x1);
        self.ys.extend(o.ys);
        self.ys.sort_by(|a, b| a.total_cmp(b));
        self.y = middle(&self.ys);
    }
}

/// Joins the parts that are one line, a pair at a time: always the first pair, in the lines' order, that joins, into
/// the first of the two. The reference looks at every pair again after each; here only at the pairs a line that has
/// changed is in, as no other can have changed its answer (a drawing of some thousand strokes otherwise took longer
/// than the reading's job may run, childcaps.rs).
fn join_parts(lines: &mut Vec<Line>, h: f64) {
    let mut at = 0; // (no two of the lines before it join)
    while at < lines.len() {
        let mut k = at;
        while let Some((a, b)) = (0..k)
            .find(|&j| lines[j].joins(&lines[k], h))
            .map(|j| (j, k))
            .or_else(|| (k + 1..lines.len()).find(|&j| lines[k].joins(&lines[j], h)).map(|j| (k, j)))
        {
            let moved = lines.remove(b);
            lines[a].take(moved);
            if b <= at {
                at -= 1;
            }
            k = a;
        }
        at += 1;
    }
}

/// A page's lines, top to bottom, each the indices of its strokes in reading order. `strokes` are in writing
/// order (writing_ink). A stroke at least RULE H from end to end and at least STRAIGHT straight is not writing and
/// is in no line; a page of nothing else has none. Each stroke of a word (taller or wider than SMALL_SHARE H, and
/// not flat: under 0.2 H tall and 2 H wide) starts a line when it is more than FAR H above or below the stroke of a
/// word written before it, or more than BAND H when the pen came down more than BACK H left of where it left that
/// stroke or more than COLUMN_GAP H right of it; else it continues that stroke's line. Parts written apart on one
/// band (a word added to a line later) are joined when they do not overlap and stand less than COLUMN_GAP H apart. A
/// mark joins the line of the stroke of a word written before it when it lies over that line's ink, else the line
/// whose band is nearest, else none. `pagereader.segment`.
pub fn segment(strokes: &[Vec<Pt>]) -> Vec<Vec<usize>> {
    let n = strokes.len();
    if n == 0 || strokes.iter().any(|s| s.is_empty()) {
        return Vec::new();
    }
    let h = scale_of(strokes);
    let boxes: Vec<Box4> = strokes.iter().map(|s| box_of(s)).collect();
    let center: Vec<f64> = strokes.iter().map(|s| median(&s.iter().map(|p| p[1]).collect::<Vec<_>>())).collect();
    let gone: Vec<bool> = strokes.iter().map(|s| s.len() > 1 && reach(s) >= RULE * h && straightness(s) >= STRAIGHT).collect();
    let mut is_big: Vec<bool> = boxes
        .iter()
        .zip(&gone)
        .map(|(b, &gone)| {
            let (w, t) = (b[2] - b[0], b[3] - b[1]);
            w.max(t) >= SMALL_SHARE * h && !(t < 0.2 * h && w < 2.0 * h) && !gone
        })
        .collect();
    if !is_big.iter().any(|&b| b) {
        // (marks only: they are the writing, but for the strokes that are not)
        is_big = gone.iter().map(|&gone| !gone).collect();
        if !is_big.iter().any(|&b| b) {
            return Vec::new();
        }
    }

    // The parts: runs of strokes of words the hand wrote without leaving a line.
    let mut parts: Vec<Vec<usize>> = Vec::new();
    let mut prev: Option<usize> = None;
    for i in 0..n {
        if !is_big[i] {
            continue;
        }
        let starts = match prev {
            None => true,
            Some(p) => {
                let dy = (center[i] - center[p]).abs();
                let (down, left) = (strokes[i][0][0], strokes[p][strokes[p].len() - 1][0]);
                let turn = down < left - BACK * h || down > left + COLUMN_GAP * h;
                dy > FAR * h || (dy > BAND * h && turn)
            }
        };
        if starts {
            parts.push(Vec::new());
        }
        parts.last_mut().unwrap().push(i);
        prev = Some(i);
    }

    // Parts on one band, side by side: one line.
    let mut lines: Vec<Line> = parts.into_iter().map(|p| Line::new(p, &boxes, &center)).collect();
    join_parts(&mut lines, h);
    let mut which = vec![usize::MAX; n];
    for (k, l) in lines.iter().enumerate() {
        for &j in &l.strokes {
            which[j] = k;
        }
    }

    // The marks.
    let mut extra: Vec<Vec<usize>> = vec![Vec::new(); lines.len()];
    let mut last_big: Option<usize> = None;
    for i in 0..n {
        if is_big[i] {
            last_big = Some(i);
            continue;
        }
        if gone[i] {
            continue;
        }
        let (b, c) = (boxes[i], center[i]);
        let mut target: Option<usize> = None;
        if let Some(lb) = last_big {
            let k = which[lb];
            let Line { x0, x1, y, .. } = lines[k];
            if x0 - h <= b[0] && b[0] <= x1 + h && -1.5 * h <= c - y && c - y <= 1.0 * h {
                target = Some(k);
            }
        }
        if target.is_none() {
            let mut best: Option<f64> = None;
            for (k, l) in lines.iter().enumerate() {
                let Line { x0, x1, y, .. } = *l;
                if !(x0 - h <= b[0] && b[0] <= x1 + h) {
                    continue;
                }
                let d = (c - (y - 0.25 * h)).abs();
                if best.is_none_or(|v| d < v) {
                    best = Some(d);
                    target = Some(k);
                }
            }
            if best.is_some_and(|v| v > 1.5 * h) {
                target = None;
            }
        }
        if let Some(k) = target {
            extra[k].push(i);
        }
    }

    let out: Vec<Vec<usize>> = lines
        .iter()
        .zip(&extra)
        .map(|(l, e)| words_in_order(&l.strokes.iter().chain(e).copied().collect::<Vec<_>>(), &boxes, h))
        .collect();
    let mut order: Vec<usize> = (0..out.len()).collect();
    order.sort_by(|&a, &b| lines[a].y.total_cmp(&lines[b].y));
    order.into_iter().map(|k| out[k].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json_min::{json_get, json_parse, json_string, JsonTok, JsonType};

    const PAGES_EXPECTED: &str = include_str!("../../tools/hwr/fixtures/pages/expected.json");

    struct Doc {
        text: &'static [u8],
        toks: Vec<JsonTok>,
    }

    impl Doc {
        fn new() -> Doc {
            let text = PAGES_EXPECTED.as_bytes();
            let mut toks = vec![JsonTok::default(); 400_000];
            let n = json_parse(text, &mut toks);
            assert!(n > 0, "the fixture reads as JSON");
            toks.truncate(n as usize);
            Doc { text, toks }
        }
        fn get(&self, obj: i32, key: &str) -> i32 {
            let v = json_get(self.text, &self.toks, obj, key);
            assert!(v >= 0, "the fixture has {key}");
            v
        }
        fn items(&self, arr: i32) -> Vec<i32> {
            let t = &self.toks[arr as usize];
            assert_eq!(t.type_, JsonType::Array);
            let mut out = Vec::new();
            let mut at = arr + 1;
            for _ in 0..t.size {
                out.push(at);
                at = self.toks[at as usize].next;
            }
            out
        }
        fn raw(&self, tok: i32) -> &str {
            let t = &self.toks[tok as usize];
            std::str::from_utf8(&self.text[t.start as usize..t.end as usize]).unwrap()
        }
        fn num(&self, tok: i32) -> f64 {
            self.raw(tok).parse().unwrap()
        }
        fn string(&self, tok: i32) -> String {
            let t = &self.toks[tok as usize];
            let mut out = Vec::new();
            assert!(json_string(self.text, t, &mut out, 1 << 10));
            String::from_utf8(out).unwrap()
        }
    }

    /// Each synthetic page of the fixture: its name, strokes, lines and H as the reference found them.
    fn cases() -> Vec<(String, Vec<Vec<Pt>>, Vec<Vec<usize>>, Option<f64>)> {
        let d = Doc::new();
        d.items(0)
            .into_iter()
            .map(|c| {
                let strokes = d
                    .items(d.get(c, "strokes"))
                    .into_iter()
                    .map(|s| d.items(s).into_iter().map(|p| {
                        let xy = d.items(p);
                        [d.num(xy[0]), d.num(xy[1])]
                    }).collect())
                    .collect();
                let lines = d
                    .items(d.get(c, "lines"))
                    .into_iter()
                    .map(|l| d.items(l).into_iter().map(|j| d.num(j) as usize).collect())
                    .collect();
                let sc = d.get(c, "scale");
                let scale = if d.raw(sc) == "null" { None } else { Some(d.num(sc)) };
                (d.string(d.get(c, "name")), strokes, lines, scale)
            })
            .collect()
    }

    #[test]
    fn synthetic_pages_split_into_the_references_lines() {
        let all = cases();
        assert_eq!(all.len(), 18, "the fixture's pages");
        for (name, strokes, lines, scale) in &all {
            assert_eq!(&segment(strokes), lines, "{name}: the lines, stroke for stroke");
            if let Some(s) = scale {
                assert!((scale_of(strokes) - s).abs() < 1e-6, "{name}: H");
            }
        }
        let count = |n: &str| all.iter().find(|c| c.0 == n).unwrap().2.len();
        assert_eq!(count("tight"), 16, "lines one H and a fifth apart, told apart by the return to the margin");
        assert_eq!(count("tighter"), 18, "and one H apart");
        assert_eq!(count("a word added later"), 8, "a word written after the page joins its line");
        assert_eq!(count("two columns"), 16);
        assert_eq!(count("no ink"), 0);
        // (the lines, and the strokes in none of them)
        let rules = |n: &str| {
            let c = all.iter().find(|c| c.0 == n).unwrap();
            (c.2.len(), c.1.len() - c.2.iter().map(Vec::len).sum::<usize>())
        };
        assert_eq!(rules("words struck through"), (6, 2), "a strike through a word and one through a line are not writing");
        assert_eq!(rules("words crossed out"), (6, 4), "nor an X over them");
        assert_eq!(rules("underlines"), (6, 4));
        assert_eq!(rules("rules only"), (0, 10), "a page of nothing else has no line");
        assert_eq!(rules("dashes between rules"), (1, 3), "marks are the writing where the rest is rules");
        assert_eq!(rules("short straight letters"), (5, 0), "a straight letter stays");
        assert_eq!(rules("either side of the rule"), (7, 2), "a stroke just short of RULE and one just less than STRAIGHT stay");
        assert_eq!(rules("a drawing"), (124, 0), "240 parts joined in the reference's order");
    }

    // A page may have PAGE_STROKES_MAX strokes, and one hatched or stippled has thousands. Every pair looked at again
    // after each join took 4,000 of them most of a minute here, and on a Kindle more than the whole job may take.
    #[test]
    fn a_dense_drawing_splits_in_a_moment() {
        let mut seed = 595u32;
        let mut upto = |n: f64| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f64 / (1 << 24) as f64 * n
        };
        // (patches of a hundred short arcs, as a hand shades)
        let mut at = (0.0, 0.0);
        let ink: Vec<Vec<Pt>> = (0..4000)
            .map(|k| {
                if k % 100 == 0 {
                    at = (upto(1500.0), upto(2200.0));
                }
                let (x, y, turn) = (at.0 + upto(200.0), at.1 + upto(200.0), upto(6.0));
                (0..8).map(|i| turn + i as f64 * 0.3).map(|a| [x + 20.0 * a.cos(), y + 20.0 * a.sin()]).collect()
            })
            .collect();
        let t = std::time::Instant::now();
        let lines = segment(&ink);
        assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
        assert!(lines.len() > 100 && lines.iter().map(Vec::len).sum::<usize>() > 3900);
    }

    #[test]
    fn every_stroke_of_a_word_lands_in_one_line_once() {
        for (name, strokes, _, _) in cases() {
            let lines = segment(&strokes);
            let mut seen = vec![0; strokes.len()];
            for l in &lines {
                for &j in l {
                    seen[j] += 1;
                }
            }
            assert!(seen.iter().all(|&c| c <= 1), "{name}: a stroke in two lines");
        }
    }

    #[test]
    fn numpys_median_and_percentile() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), 2.0);
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), 2.5);
        assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 75.0), 3.25);
        assert_eq!(percentile(&[10.0, 20.0], 75.0), 17.5);
        assert_eq!(percentile(&[5.0], 75.0), 5.0);
        assert_eq!(scale_of(&[vec![[0.0, 0.0], [1.0, 0.0]]]), 1.0, "no stroke with any height");
    }

    #[test]
    fn numpys_sum_and_how_straight_a_stroke_is() {
        // (numpy's own sums of the square roots of 1..n, to the last bit; adding in order gives others)
        let roots = |n: usize| (1..=n).map(|k| (k as f64).sqrt()).collect::<Vec<f64>>();
        for (n, want) in [
            (0, 0.0),
            (5, 8.382332347441762),
            (8, 16.306000526035724),
            (100, 671.4629471031478),
            (129, 982.2469261411575),
            (300, 3472.556388576409),
            (1000, 21097.455887480734),
        ] {
            assert_eq!(sum(&roots(n)), want, "{n} numbers");
        }
        assert_ne!(roots(300).iter().sum::<f64>(), sum(&roots(300)));
        assert_eq!(straightness(&[[0.0, 0.0], [3.0, 4.0], [6.0, 8.0]]), 1.0);
        assert_eq!(straightness(&[[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]]), 5.0 / 7.0);
        assert_eq!(straightness(&[[2.0, 2.0], [2.0, 2.0]]), 0.0, "a stroke of no length");
        assert_eq!(straightness(&[[2.0, 2.0]]), 0.0, "a dot");
    }

    #[test]
    fn what_is_writing() {
        use crate::brush::TOOL_PENCIL;
        assert!(is_writing(TOOL_BALLPOINT, [0, 0, 0]));
        assert!(!is_writing(TOOL_BALLPOINT, [0, 0, 1]), "the cell tip: pixel art");
        assert!(is_writing(TOOL_MARKER, [0, 0, 1]));
        assert!(!is_writing(TOOL_MARKER, [0, 0, 2]), "a spraying tip");
        assert!(!is_writing(TOOL_HIGHLIGHTER, [0, 0, 0]));
        assert!(!is_writing(TOOL_ERASER, [0, 0, 0]));
        assert!(!is_writing(TOOL_SPRAY, [0, 0, 0]));
        assert!(!is_writing(TOOL_SHADER, [0, 0, 0]));
        assert!(is_writing(TOOL_PENCIL, [0, 0, 0x30]), "the high bits are not the tip");
    }

    /// The owner's own pages (private, never in the repository): with GRIMOIRE_HWR_PAGES naming the expected
    /// lines `pagereader.py --expect` wrote for them (one JSON object a line: path, lines), every page splits as
    /// the reference split it.
    #[test]
    #[ignore]
    fn real_pages_split_as_the_reference_splits_them() {
        let Ok(list) = std::env::var("GRIMOIRE_HWR_PAGES") else {
            return;
        };
        let text = std::fs::read_to_string(&list).expect("the list reads");
        let mut n = 0;
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let (path, want) = line.split_once('\t').expect("path TAB lines");
            let buf = std::fs::read(path).expect("the page reads");
            let mut page = None;
            assert_eq!(crate::store::page_deserialize_quiet(&buf, &mut page), 0, "{path} parses");
            let page = page.unwrap();
            let got = segment(&writing_ink(&page, None));
            let got = got.iter().map(|l| l.iter().map(|j| j.to_string()).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(";");
            assert_eq!(got, want, "{path}");
            n += 1;
        }
        assert!(n > 0, "pages to check");
        eprintln!("{n} pages split as the reference splits them");
    }
}
