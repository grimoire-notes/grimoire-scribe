// Not a port of a C test: Symmetry (issue #401), the pure part (lasso.rs symmetry_turns, symmetry_spot,
// stroke_mirrored, symmetry_seed, symmetry_mirrors_of).
//
// The modes and the mirrors each makes; a copy being the lasso's flip of its stroke put down across the page, bit
// for bit (points, tilts, pressures, tip, ext, tool), on upright, sideways and odd-sized pages; every mirrored point
// on the page, pixel column i on column pw - 1 - i and a point on the centre line on itself; tilts negated and tips
// mirrored as a flip turns them; a copy drawing exactly as its flipped twin, and as its stroke drawn and mirrored
// for the pens whose look has a direction; the copies' own seeds (white ink's texture kept); and a stroke and its
// copies told apart from strokes that are not its mirrors (Shape the last stroke over a symmetric lift).
mod testlib;
use grimoire::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use testlib::*;

const DPI: f32 = 300.0;
const HALF: Turn = Turn { m: [[-1, 0], [0, -1]] };
/// Upright, sideways (a landscape notebook's page), the larger Scribe's, and odd both ways.
const SIZES: [(i32, i32); 5] = [(1860, 2480), (2480, 1860), (1986, 2648), (1404, 1872), (1001, 777)];

static SEED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
fn rnd() -> u32 {
    let s = SEED.load(Ordering::Relaxed).wrapping_mul(1664525).wrapping_add(1013904223);
    SEED.store(s, Ordering::Relaxed);
    s >> 8
}
/// A float in lo..hi with every bit of its fraction used (not a whole or a short binary number).
fn frand(lo: f32, hi: f32) -> f32 {
    lo + (hi - lo) * (rnd() % 1_000_003) as f32 / 1_000_003.0
}

fn stroke_of(t: ToolKind, tip: u8, pts: &[(f32, f32)], tilt: (f32, f32), seed: u32) -> Box<Stroke> {
    let mut prm = ToolParams::default();
    tool_params_default(t, &mut prm);
    if t == TOOL_MARKER {
        // (the marker's grain draws the paper's tooth, which belongs to the page, not the stroke)
        prm.grain = 0.0;
    }
    let mut s = stroke_new(t, &prm, seed);
    s.ext[2] = tip;
    for (k, &(x, y)) in pts.iter().enumerate() {
        let q = PenSample { x, y, pressure: 0.3 + 0.6 * ((k % 7) as f32 / 6.0), tilt_x: tilt.0, tilt_y: tilt.1, t_ms: k as u32 * 8 };
        stroke_append(&mut s, &q, DPI);
    }
    s
}

/// A wandering line of n points about (cx, cy), every coordinate a full f32 fraction.
fn wander(cx: f32, cy: f32, n: usize) -> Vec<(f32, f32)> {
    let (mut x, mut y) = (cx, cy);
    (0..n)
        .map(|_| {
            x += frand(-6.0, 9.0);
            y += frand(-7.0, 7.0);
            (x, y)
        })
        .collect()
}

fn bits(s: &Stroke) -> Vec<[u32; 5]> {
    s.pts.iter().map(|q| [q.x.to_bits(), q.y.to_bits(), q.pressure.to_bits(), q.tilt_x.to_bits(), q.tilt_y.to_bits()]).collect()
}

/// The lasso's flip of s by t (lasso_turned) put down at the spot symmetry_spot gives (lasso_place): the twin a copy
/// must be.
fn twin(s: &Stroke, t: Turn, w: i32, h: i32) -> Box<Stroke> {
    let mut p = page_new(w, h, PAPER_BLANK);
    page_add(&mut p, s.clone().into());
    let g = lasso_lift(&p, &[0], Vec::new(), DPI);
    let mut c = Canvas::default();
    check!(canvas_init(&mut c, w, h) == 0);
    let placed = lasso_place(&mut c, &lasso_turned(&g, t, DPI), symmetry_spot(t, w, h), &HashMap::new(), None, &[false; FLOOR_LAYERS], DPI).unwrap();
    placed.strokes.into_iter().next().unwrap()
}

fn render(w: i32, h: i32, strokes: Vec<Box<Stroke>>) -> Canvas {
    let mut p = page_new(w, h, PAPER_BLANK);
    for s in strokes {
        page_add(&mut p, s);
    }
    let mut c = Canvas::default();
    check!(canvas_init(&mut c, w, h) == 0);
    page_render(&mut c, &p, Rect { x: 0, y: 0, w, h }, DPI);
    c
}

// ---- 1. the modes ----

fn modes_and_their_mirrors() {
    check!(symmetry_turns(SYMMETRY_OFF).is_empty());
    check!(symmetry_turns(SYMMETRY_LEFT_RIGHT) == [Turn::FLIP_H]);
    check!(symmetry_turns(SYMMETRY_TOP_BOTTOM) == [Turn::FLIP_V]);
    check!(symmetry_turns(SYMMETRY_FOUR_WAYS) == [Turn::FLIP_H, Turn::FLIP_V, HALF]);
    check!(Turn::FLIP_H.then(Turn::FLIP_V) == HALF);
    check!(symmetry_turns(-1).is_empty() && symmetry_turns(SYMMETRY_MODES).is_empty());
    check!(SYMMETRY_NAMES == ["off", "left-right", "top-bottom", "four-ways"] && SYMMETRY_MODES == 4);
    // across the page by its whole width or height, whole pixels, scale 1
    for (w, h) in SIZES {
        let sp = |t: Turn| {
            let s = symmetry_spot(t, w, h);
            (s.dx, s.dy, s.scale)
        };
        check!(sp(Turn::FLIP_H) == (w as f32, 0.0, 1.0));
        check!(sp(Turn::FLIP_V) == (0.0, h as f32, 1.0));
        check!(sp(HALF) == (w as f32, h as f32, 1.0));
    }
}

// ---- 2. a copy is the lasso's flip ----

fn a_copy_is_the_lasso_flip_put_across_the_page() {
    SEED.store(0x401, Ordering::Relaxed);
    for (w, h) in SIZES {
        let (cx, cy) = (w as f32 * 0.3, h as f32 * 0.35);
        let mut hl = stroke_of(TOOL_HIGHLIGHTER, TIP_HIGHLIGHTER_VERTICAL, &wander(cx - 40.3, cy + 20.7, 40), (0.0, 0.0), 14);
        hl.ext[2] |= 0x30; // (flag bits a later version may set: kept as they are)
        let strokes = [
            stroke_of(TOOL_BALLPOINT, 0, &wander(cx, cy, 120), (0.0, 0.0), 11),
            stroke_of(TOOL_FOUNTAIN, 0, &wander(cx + 20.1, cy + 60.9, 80), (12.5, -31.25), 12),
            stroke_of(TOOL_CALLIGRAPHY, 0, &wander(cx - 30.6, cy + 120.2, 60), (-40.0, 22.75), 13),
            hl,
            stroke_of(TOOL_PENCIL, 0, &[(cx + 0.37, cy + 0.61)], (0.0, 0.0), 15),
        ];
        for s in &strokes {
            for &t in symmetry_turns(SYMMETRY_FOUR_WAYS) {
                let c = stroke_mirrored(s, t, w, h, DPI);
                let tw = twin(s, t, w, h);
                check!(bits(&c) == bits(&tw));
                check!(c.ext == tw.ext && c.seed == tw.seed && c.tool == tw.tool && c.params.size_max_mm == tw.params.size_max_mm);
                check!(c.bbox == tw.bbox);
                // its ext bits but the tip are the stroke's, its seed is the stroke's (the editor gives it its own)
                check!(c.ext[2] & 0xF0 == s.ext[2] & 0xF0 && c.ext[..2] == s.ext[..2] && c.seed == s.seed);
            }
        }
    }
}

// ---- 3. on the page, pixel for pixel ----

fn mirrored_points_land_on_the_page() {
    SEED.store(0x2401, Ordering::Relaxed);
    for (w, h) in SIZES {
        let (fw, fh) = (w as f32, h as f32);
        // the corners and edges, and points anywhere on the page
        let mut pts: Vec<(f32, f32)> = vec![(0.0, 0.0), (fw, fh), (0.0, fh), (fw, 0.0), (fw / 2.0, fh / 2.0), (0.01, fh - 0.01)];
        for _ in 0..3000 {
            pts.push((frand(0.0, fw), frand(0.0, fh)));
        }
        let s = stroke_of(TOOL_BALLPOINT, 0, &pts, (0.0, 0.0), 3);
        for &t in symmetry_turns(SYMMETRY_FOUR_WAYS) {
            let c = stroke_mirrored(&s, t, w, h, DPI);
            check!(c.pts.len() == s.pts.len());
            for (p, q) in s.pts.iter().zip(&c.pts) {
                check!(q.x >= 0.0 && q.x <= fw && q.y >= 0.0 && q.y <= fh);
                let (fx, fy) = (t.m[0][0] < 0, t.m[1][1] < 0);
                // a coordinate the mirror leaves keeps its very bits
                check!(fx || q.x.to_bits() == p.x.to_bits());
                check!(fy || q.y.to_bits() == p.y.to_bits());
                // pixel column i (row j) lands on column w - 1 - i (row h - 1 - j), odd sizes too
                if fx && p.x.fract() != 0.0 && (fw - p.x).fract() != 0.0 && p.x < fw {
                    check!(q.x.floor() as i32 == w - 1 - p.x.floor() as i32);
                }
                if fy && p.y.fract() != 0.0 && (fh - p.y).fract() != 0.0 && p.y < fh {
                    check!(q.y.floor() as i32 == h - 1 - p.y.floor() as i32);
                }
            }
        }
        // a point on the centre line is its own mirror (its untilted pen's tilt negated: -0, as the lasso's flip)
        let mid = stroke_of(TOOL_BALLPOINT, 0, &[(fw / 2.0, 100.25), (fw / 2.0, 200.5)], (0.0, 0.0), 3);
        let m = stroke_mirrored(&mid, Turn::FLIP_H, w, h, DPI);
        check!(m.pts.iter().zip(&mid.pts).all(|(a, b)| a.x.to_bits() == b.x.to_bits() && a.y.to_bits() == b.y.to_bits() && a.tilt_x == b.tilt_x));
    }
}

// ---- 4. tilt and tips ----

fn tilt_and_tips_follow_the_mirror() {
    let pts = [(300.25, 400.5), (340.75, 420.125), (390.5, 470.0)];
    for (tool, tips) in [(TOOL_FOUNTAIN, &[0u8, 1, 2, 3][..]), (TOOL_CALLIGRAPHY, &[0, 1]), (TOOL_HIGHLIGHTER, &[0, 1, 2]), (TOOL_PENCIL, &[0])] {
        for &v in tips {
            let s = stroke_of(tool, v, &pts, (21.5, -33.25), 9);
            for &t in symmetry_turns(SYMMETRY_FOUR_WAYS) {
                let c = stroke_mirrored(&s, t, 1860, 2480, DPI);
                check!(stroke_tip(&c) == brush_tip_turned(tool, v, t.m));
                let (tx, ty) = (if t.m[0][0] < 0 { -21.5 } else { 21.5 }, if t.m[1][1] < 0 { 33.25 } else { -33.25 });
                check!(c.pts.iter().all(|q| q.tilt_x == tx && q.tilt_y == ty));
            }
        }
    }
    // the fountain pen's nib mirrored by a flip, and back as it was by the half turn; the calligraphy pen's lean the
    // other way by a flip; the highlighter's edge kept by all three
    let f = stroke_of(TOOL_FOUNTAIN, 0, &pts, (0.0, 0.0), 9);
    check!(stroke_tip(&stroke_mirrored(&f, Turn::FLIP_H, 1860, 2480, DPI)) == TIP_FOUNTAIN_MIRRORED);
    check!(stroke_tip(&stroke_mirrored(&f, Turn::FLIP_V, 1860, 2480, DPI)) == TIP_FOUNTAIN_MIRRORED);
    check!(stroke_tip(&stroke_mirrored(&f, HALF, 1860, 2480, DPI)) == 0);
    let k = stroke_of(TOOL_CALLIGRAPHY, 0, &pts, (0.0, 0.0), 9);
    check!(stroke_tip(&stroke_mirrored(&k, Turn::FLIP_H, 1860, 2480, DPI)) == TIP_CALLIGRAPHY_LEANS_LEFT);
    check!(stroke_tip(&stroke_mirrored(&k, HALF, 1860, 2480, DPI)) == 0);
    let e = stroke_of(TOOL_HIGHLIGHTER, TIP_HIGHLIGHTER_VERTICAL, &pts, (0.0, 0.0), 9);
    check!(symmetry_turns(SYMMETRY_FOUR_WAYS).iter().all(|&t| stroke_tip(&stroke_mirrored(&e, t, 1860, 2480, DPI)) == TIP_HIGHLIGHTER_VERTICAL));
    // white ink takes its texture's tip, and keeps its texture
    let mut prm = ToolParams::default();
    tool_params_default(TOOL_FOUNTAIN, &mut prm);
    let mut wf = stroke_new(TOOL_ERASER, &prm, erase_seed(TOOL_FOUNTAIN, 5));
    for &(x, y) in &pts {
        stroke_append(&mut wf, &PenSample { x, y, pressure: 0.7, ..Default::default() }, DPI);
    }
    let wc = stroke_mirrored(&wf, Turn::FLIP_H, 1860, 2480, DPI);
    check!(stroke_is_erase(&wc) && stroke_render_tool(&wc) == TOOL_FOUNTAIN && stroke_tip(&wc) == TIP_FOUNTAIN_MIRRORED);
}

// ---- 5. drawn ----

/// Canvas c's pixels against o's mirrored by t across a w x h canvas: the pixels that differ by more than 2 levels,
/// those either one inks (darker than 250), and the largest difference.
fn compare_mirrored(o: &Canvas, c: &Canvas, t: Turn) -> (usize, usize, i32) {
    let (mut off, mut inked, mut most) = (0, 0, 0);
    for y in 0..o.h {
        for x in 0..o.w {
            let px = if t.m[0][0] < 0 { o.w - 1 - x } else { x };
            let py = if t.m[1][1] < 0 { o.h - 1 - y } else { y };
            let (a, b) = (o.px[(y * o.stride + x) as usize] as i32, c.px[(py * c.stride + px) as usize] as i32);
            if a < 250 || b < 250 {
                inked += 1;
            }
            if (a - b).abs() > 2 {
                off += 1;
            }
            most = most.max((a - b).abs());
        }
    }
    (off, inked, most)
}

fn copies_draw_as_their_flipped_twins() {
    SEED.store(0x4011, Ordering::Relaxed);
    for (w, h) in [(700, 600), (701, 523)] {
        let pts: Vec<(f32, f32)> = (0..90)
            .map(|k| {
                let a = k as f32 * 0.11;
                (200.37 + 120.0 * a.cos() * (0.6 + 0.004 * k as f32), 210.61 + 80.0 * (1.7 * a).sin())
            })
            .collect();
        let cases: [(&str, ToolKind, u8, (f32, f32)); 7] = [
            ("ballpoint", TOOL_BALLPOINT, 0, (0.0, 0.0)),
            ("pencil", TOOL_PENCIL, 0, (0.0, 0.0)),
            ("fountain", TOOL_FOUNTAIN, 0, (0.0, 0.0)),
            ("calligraphy upright", TOOL_CALLIGRAPHY, 0, (0.0, 0.0)),
            ("calligraphy leaning", TOOL_CALLIGRAPHY, 0, (35.0, -20.0)),
            ("highlighter edge", TOOL_HIGHLIGHTER, TIP_HIGHLIGHTER_VERTICAL, (0.0, 0.0)),
            ("marker without grain", TOOL_MARKER, 0, (0.0, 0.0)),
        ];
        for (name, tool, tip, tilt) in cases {
            let s = stroke_of(tool, tip, &pts, tilt, 7);
            let o = render(w, h, vec![s.clone().into()]);
            for &t in symmetry_turns(SYMMETRY_FOUR_WAYS) {
                // the copy and the lasso's flip of the stroke draw the very same pixels
                let c = render(w, h, vec![stroke_mirrored(&s, t, w, h, DPI)]);
                let tw = render(w, h, vec![twin(&s, t, w, h)]);
                check!(c.px == tw.px);
                // and draw the stroke mirrored, but where a dab's edge rounds (the seed is the stroke's here: a
                // grain hashed on the place draws the grain of the new place, as a moved stroke's does)
                let (off, inked, most) = compare_mirrored(&o, &c, t);
                eprintln!("  {w}x{h} {name} {:?}: {off} of {inked} inked px off by more than 2 levels, at most {most}", t.m);
                check!(inked > 1000);
                if tool != TOOL_PENCIL {
                    check!(off * 1000 <= inked); // (at most 0.1%)
                }
                // with the tip kept as it was, a pen with a direction draws otherwise
                if tool == TOOL_FOUNTAIN || (tool == TOOL_CALLIGRAPHY && tilt == (0.0, 0.0) && t != HALF) {
                    let mut kept = stroke_mirrored(&s, t, w, h, DPI);
                    kept.ext[2] = tip;
                    if stroke_tip(&kept) != stroke_tip(&stroke_mirrored(&s, t, w, h, DPI)) {
                        let (off2, inked2, _) = compare_mirrored(&o, &render(w, h, vec![kept]), t);
                        eprintln!("    with its tip as it was: {off2} of {inked2} off");
                        check!(off2 * 20 > inked2);
                    }
                }
            }
        }
    }
}

// ---- 6. seeds ----

fn each_copy_has_a_seed_of_its_own() {
    SEED.store(0x5eed, Ordering::Relaxed);
    for _ in 0..5000 {
        let seed = rnd() ^ (rnd() << 16);
        let v: Vec<u32> = (0..=3).map(|k| if k == 0 { seed } else { symmetry_seed(seed, k, false) }).collect();
        for i in 0..4 {
            for j in 0..i {
                check!(v[i] != v[j]);
            }
        }
        // an erase stroke's copies keep its texture (white ink's), and still differ
        let e = erase_seed(TOOL_CHARCOAL, seed);
        let ev: Vec<u32> = (0..=3).map(|k| if k == 0 { e } else { symmetry_seed(e, k, true) }).collect();
        for i in 0..4 {
            check!(ev[i] >> 24 == e >> 24);
            for j in 0..i {
                check!(ev[i] != ev[j]);
            }
        }
    }
    // the same stroke's copy k always asks for the same seed
    check!(symmetry_seed(77, 2, false) == symmetry_seed(77, 2, false));
}

// ---- 7. a stroke and its copies told apart ----

fn copies_are_told_by_their_points() {
    SEED.store(0x7e11, Ordering::Relaxed);
    let (w, h) = (1860, 2480);
    let s = stroke_of(TOOL_INK_PEN, 0, &wander(400.3, 500.7, 50), (0.0, 0.0), 21);
    let mut cs: Vec<Box<Stroke>> = symmetry_turns(SYMMETRY_FOUR_WAYS).iter().map(|&t| stroke_mirrored(&s, t, w, h, DPI)).collect();
    for (k, c) in cs.iter_mut().enumerate() {
        c.seed = symmetry_seed(c.seed, k as u32 + 1, false);
    }
    check!(symmetry_mirrors_of(&s, &cs, w, h, DPI) == Some(vec![Turn::FLIP_H, Turn::FLIP_V, HALF]));
    check!(symmetry_mirrors_of(&s, &cs[1..2], w, h, DPI) == Some(vec![Turn::FLIP_V]));
    let swapped = vec![cs[2].clone(), cs[0].clone()];
    check!(symmetry_mirrors_of(&s, &swapped, w, h, DPI) == Some(vec![HALF, Turn::FLIP_H]));
    // none, a copy one ulp off, a copy of another page size, another stroke: not its mirrors
    check!(symmetry_mirrors_of(&s, &[], w, h, DPI).is_none());
    let mut nudged = cs[0].clone();
    nudged.pts[7].x = f32::from_bits(nudged.pts[7].x.to_bits() + 1);
    check!(symmetry_mirrors_of(&s, &[nudged], w, h, DPI).is_none());
    check!(symmetry_mirrors_of(&s, &cs[..1], 1404, 1872, DPI).is_none());
    let other = stroke_of(TOOL_INK_PEN, 0, &wander(900.3, 500.7, 50), (0.0, 0.0), 22);
    check!(symmetry_mirrors_of(&s, &[other], w, h, DPI).is_none());
}

#[test]
fn test_symmetry() {
    run!(modes_and_their_mirrors);
    run!(a_copy_is_the_lasso_flip_put_across_the_page);
    run!(mirrored_points_land_on_the_page);
    run!(tilt_and_tips_follow_the_mirror);
    run!(copies_draw_as_their_flipped_twins);
    run!(each_copy_has_a_seed_of_its_own);
    run!(copies_are_told_by_their_points);
    done();
}
