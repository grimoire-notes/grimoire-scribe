//! Which parts of the screen an app's drawing pass can have changed, told from its commands before any of them is
//! drawn (issue #651). The screen is cut into tiles; each command is counted, in its order, into every tile its room
//! touches; and a tile whose count comes out as the last pass's holds the same commands in the same order, so the same
//! pixels. Only the others are made white, drawn and compared (apphost.rs apphost_pass), which on the Kindle is most of
//! what a game's pass costs. It holds for a pass whose every command's room and pixels are told (apphost.rs `told`),
//! over a screen that still holds the last pass (`forget` when it does not).

use crate::prelude::*;

/// A tile's side. A game's cell or so: a smaller one finds a smaller part and costs more to count.
pub const TILE: i32 = 64;
/// The most parts a pass is taken in; past it, the box of them all.
pub const PARTS_MAX: usize = 6;

/// One number into a count. Every bit of either is spread over all of the result (two multiplies, each folded down). It
/// takes both: a multiply carries a change upward alone, so with less the change of one digit of a text was undone by
/// that of another some places on, the tile counted as unchanged, and the old words stayed on the screen.
#[inline]
pub fn mix(h: u64, v: u64) -> u64 {
    let x = h.rotate_left(23) ^ v;
    let x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// A rectangle into a count.
pub fn mix_rect(h: u64, r: Rect) -> u64 {
    mix(mix(h, (r.x as u32 as u64) << 32 | r.y as u32 as u64), (r.w as u32 as u64) << 32 | r.h as u32 as u64)
}

/// A text's bytes into a count, and how many they are.
pub fn mix_text(h: u64, s: &str) -> u64 {
    s.as_bytes().chunks(8).fold(mix(h, s.len() as u64), |h, b| {
        let mut word = [0; 8];
        word[..b.len()].copy_from_slice(b);
        mix(h, u64::from_le_bytes(word))
    })
}

/// The counts of the last two passes.
#[derive(Debug, Default)]
pub struct Tiles {
    size: (i32, i32),
    now: Vec<u64>,
    was: Vec<u64>,
    /// `was` is what the screen holds
    known: bool,
}

impl Tiles {
    /// The screen no longer holds the last pass counted (something else drew on it, or the pass had a command that
    /// could not be counted): the next pass is all of it.
    pub fn forget(&mut self) {
        self.known = false;
    }

    /// Starts counting a pass on a screen of `w` by `h`.
    pub fn begin(&mut self, w: i32, h: i32) {
        let n = (w.max(0) as usize).div_ceil(TILE as usize) * (h.max(0) as usize).div_ceil(TILE as usize);
        if self.size != (w, h) {
            *self = Tiles { size: (w, h), was: vec![0; n], ..Tiles::default() };
        }
        self.now.clear();
        self.now.resize(n, 0);
    }

    /// Counts a command whose pixels all lie in `room` (cut to the screen here), `what` being all it is drawn by.
    pub fn add(&mut self, room: Rect, what: u64) {
        let (w, h) = self.size;
        let r = rect_intersect(room, Rect { x: 0, y: 0, w, h });
        if rect_is_empty(r) {
            return;
        }
        let cols = (w as usize).div_ceil(TILE as usize);
        let (c0, c1) = ((r.x / TILE) as usize, ((r.x + r.w - 1) / TILE) as usize);
        for row in (r.y / TILE) as usize..=((r.y + r.h - 1) / TILE) as usize {
            for t in &mut self.now[row * cols + c0..=row * cols + c1] {
                *t = mix(*t, what);
            }
        }
    }

    /// Ends the pass: the parts of the screen it may have changed since the last one, none of them over another; none
    /// at all when it is the same picture. None when that is not known: all of the screen.
    pub fn end(&mut self) -> Option<Vec<Rect>> {
        let known = std::mem::replace(&mut self.known, true);
        std::mem::swap(&mut self.now, &mut self.was);
        if !known {
            return None;
        }
        let (w, h) = self.size;
        let (cols, rows) = ((w as usize).div_ceil(TILE as usize), (h as usize).div_ceil(TILE as usize));
        let unlike = |r: usize, c: usize| self.now[r * cols + c] != self.was[r * cols + c];
        let mut parts: Vec<Rect> = Vec::new();
        // (by columns, then each by rows: what stands side by side on a page changes apart, and what moves in a column
        // of it is above or below what else changed there)
        for (c0, c1) in runs(cols, |c| (0..rows).any(|r| unlike(r, c))) {
            for (r0, r1) in runs(rows, |r| (c0..c1).any(|c| unlike(r, c))) {
                let edge = |i: usize, end: i32| (i as i32 * TILE).min(end);
                let (x0, y0, x1, y1) = (edge(c0, w), edge(r0, h), edge(c1, w), edge(r1, h));
                parts.push(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
            }
        }
        if parts.len() > PARTS_MAX {
            parts = vec![parts.iter().fold(RECT_EMPTY, |all, &p| rect_union(all, p))];
        }
        Some(parts)
    }
}

/// The runs of `0..n` in which `on` holds, each as its first and the one past its last.
fn runs(n: usize, on: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = None;
    for i in 0..=n {
        match (i < n && on(i), from) {
            (true, None) => from = Some(i),
            (false, Some(f)) => {
                out.push((f, i));
                from = None;
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    fn pass(t: &mut Tiles, boxes: &[(Rect, u64)]) -> Option<Vec<Rect>> {
        t.begin(300, 200);
        for &(b, g) in boxes {
            t.add(b, mix_rect(g, b));
        }
        t.end()
    }

    #[test]
    fn a_pass_changes_the_tiles_of_the_commands_that_changed() {
        let mut t = Tiles::default();
        let (page, a, b) = (r(0, 0, 300, 200), r(10, 10, 10, 10), r(250, 150, 30, 40));
        assert_eq!(pass(&mut t, &[(page, 255), (a, 0)]), None, "nothing to compare with");
        assert_eq!(pass(&mut t, &[(page, 255), (a, 0)]), Some(vec![]), "the same picture");
        assert_eq!(pass(&mut t, &[(page, 255), (a, 0), (b, 0)]), Some(vec![r(192, 128, 108, 64)]));
        assert_eq!(pass(&mut t, &[(page, 255), (a, 7), (b, 0)]), Some(vec![r(0, 0, 64, 64)]), "another gray");
        // Another order is another picture, where the two meet.
        assert_eq!(pass(&mut t, &[(page, 255), (b, 0), (a, 7)]), Some(vec![]), "they do not meet");
        assert_eq!(pass(&mut t, &[(b, 0), (page, 255), (a, 7)]), Some(vec![r(192, 128, 108, 64)]));
        // The same command twice is not it once, and one that is not on the screen is nothing.
        assert_eq!(pass(&mut t, &[(b, 0), (page, 255), (a, 7), (a, 7)]), Some(vec![r(0, 0, 64, 64)]));
        assert_eq!(pass(&mut t, &[(b, 0), (page, 255), (a, 7), (a, 7), (r(300, 0, 9, 9), 1), (r(5, 5, 0, 9), 1)]), Some(vec![]));
        t.forget();
        assert_eq!(pass(&mut t, &[(page, 255)]), None);
        // (another size is another screen)
        t.begin(100, 100);
        assert_eq!(t.end(), None);
    }

    /// Two changes side by side are two parts, and one under another two; more of them than PARTS_MAX one box.
    #[test]
    fn changes_apart_are_parts_apart_up_to_a_number() {
        let dot = |c: i32, row: i32| (r(c * TILE + 3, row * TILE + 3, 2, 2), 9);
        let mut t = Tiles::default();
        let mut now = |boxes: &[(Rect, u64)]| {
            t.begin(1000, 1000);
            t.end();
            t.begin(1000, 1000);
            boxes.iter().for_each(|&(b, g)| t.add(b, g));
            t.end().unwrap()
        };
        let tile = |c: i32, row: i32| r(c * TILE, row * TILE, TILE, TILE);
        assert_eq!(now(&[dot(1, 1), dot(4, 1), dot(4, 8)]), vec![tile(1, 1), tile(4, 1), tile(4, 8)]);
        assert_eq!(now(&[dot(1, 1), dot(2, 2)]), vec![r(TILE, TILE, 2 * TILE, 2 * TILE)], "corner to corner is one");
        let six: Vec<_> = (0..6).map(|k| dot(2 * k, 3)).collect();
        assert_eq!(now(&six).len(), 6);
        let seven: Vec<_> = (0..7).map(|k| dot(2 * k, 3)).collect();
        assert_eq!(now(&seven), vec![r(0, 3 * TILE, 13 * TILE, TILE)]);
    }

    #[test]
    fn a_text_is_counted_by_its_words_and_their_length() {
        let words = ["", "a", "b", "ab", "score 100", "score 101", "score 1000", "score 10\0", "score 10", "abcdefgh", "abcdefgh\0"];
        for (i, a) in words.iter().enumerate() {
            for (j, b) in words.iter().enumerate() {
                assert_eq!(mix_text(5, a) == mix_text(5, b), i == j, "{a:?} {b:?}");
            }
        }
    }

    /// Digits of one text that change together do not undo each other in its count, wherever they stand: the texts of one
    /// shape (`#`: any digit) all have counts of their own, from any count before them. (A few digits apart by a word
    /// of eight bytes and a little are the ones that did.)
    #[test]
    fn digits_that_change_together_change_the_count() {
        for shape in ["Score 1#,0#9", "Best 1:##.##", "Score 1#,0#9,2#4", "0123456#89#123#5", "Lines #  Level ##"] {
            let digits: Vec<usize> = shape.bytes().enumerate().filter(|b| b.1 == b'#').map(|b| b.0).collect();
            for before in 0..20 {
                let mut counts = std::collections::HashMap::new();
                for k in 0..10u32.pow(digits.len() as u32) {
                    let mut words = shape.as_bytes().to_vec();
                    digits.iter().enumerate().for_each(|(i, &at)| words[at] = b'0' + (k / 10u32.pow(i as u32) % 10) as u8);
                    let words = String::from_utf8(words).unwrap();
                    if let Some(other) = counts.insert(mix_text(mix(5, before), &words), words.clone()) {
                        panic!("{other:?} and {words:?} have one count");
                    }
                }
            }
        }
    }

    /// Random pictures of fills, each drawn whole and by the parts over the one before: the same pixels.
    #[test]
    fn drawing_the_parts_alone_gives_the_whole_picture() {
        const W: i32 = 300;
        const H: i32 = 200;
        let mut s = 7u32;
        let mut rnd = |n: i32| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            (s % n as u32) as i32
        };
        let page = r(0, 0, W, H);
        let draw = |px: &mut [u8], boxes: &[(Rect, u64)], within: Rect| {
            for &(b, g) in std::iter::once(&(page, 255u64)).chain(boxes) {
                let b = rect_intersect(b, within);
                for y in b.y..b.y + b.h {
                    px[(y * W + b.x) as usize..][..b.w as usize].fill(g as u8);
                }
            }
        };
        let mut t = Tiles::default();
        let mut screen = vec![255u8; (W * H) as usize];
        let mut boxes: Vec<(Rect, u64)> = Vec::new();
        for _ in 0..2_000 {
            for _ in 0..rnd(4) {
                let b = (r(rnd(W), rnd(H), 1 + rnd(90), 1 + rnd(90)), rnd(256) as u64);
                match rnd(3) {
                    0 if !boxes.is_empty() => drop(boxes.remove(rnd(boxes.len() as i32) as usize)),
                    1 if !boxes.is_empty() => {
                        let i = rnd(boxes.len() as i32) as usize;
                        boxes[i] = b;
                    }
                    _ => boxes.push(b),
                }
            }
            for p in pass(&mut t, &boxes).unwrap_or(vec![page]) {
                draw(&mut screen, &boxes, p);
            }
            let mut whole = vec![0u8; (W * H) as usize];
            draw(&mut whole, &boxes, page);
            assert!(screen == whole);
        }
    }
}
