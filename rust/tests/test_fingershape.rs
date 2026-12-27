// test_fingershape: the recorded one-finger shape gestures' pure module (docs/index-hook/
// index-hook-shape-gestures-2026-10-27.json, section 10.1): the capture state machine, every gate on
// both sides of its edge, the integer $P matcher's invariances and exact scores, the decision
// (threshold, margin, structure guard, the one-turn rule, the closure classes and the slip cap),
// the record checks (consistency, separation, the slip distance) and the gestures.ini shape value.
// The shapes come from fingershape_synth, which draws them with integer arithmetic and a
// fixed-seed PRNG: every score asserted here is the same on every architecture by construction,
// so the numbers are exact, not ranges.
#![allow(clippy::needless_range_loop)]
mod testlib;
use grimoire::fingershape_synth::*;
use grimoire::prelude::*;
use testlib::*;

fn none() {}

/// A shape recorded the way the record card records it: three recording-like draws through the
/// real capture and gates, then fs_prepare.
fn rec(name: &str, seed: u32) -> FsGesture {
    rec_drawn(name, seed, false, false)
}

/// rec, the shape mirrored left to right and/or drawn backward.
fn rec_drawn(name: &str, seed: u32, mirror: bool, reverse: bool) -> FsGesture {
    let mut r = Rng::new(seed);
    let mut ss = Vec::new();
    for k in 0..3 {
        let mut dv = vary_record(&mut r, seed * 10 + k);
        if mirror {
            dv.aspect = -dv.aspect;
        }
        dv.reverse = reverse;
        let mut s = FsSample::default();
        let l = capture(&shape_frames(name, &dv), 1000, FsMode::Record, &mut s);
        check!(l == FsLift::Shape);
        ss.push(s);
    }
    let mut g = FsGesture::default();
    fs_prepare(&mut g, &ss);
    g
}

/// Frames along a polyline at constant speed, landing at t = 0 and lifting at ms, with every vertex
/// a frame and the legs cut into pieces of about step px.
fn fpath(v: &[(i32, i32)], ms: u32, step: i32) -> Vec<Frame> {
    let len = |a: (i32, i32), b: (i32, i32)| -> i64 { isqrt(((b.0 - a.0) as i64).pow(2) + ((b.1 - a.1) as i64).pow(2)) };
    let total: i64 = v.windows(2).map(|w| len(w[0], w[1])).sum();
    let mut out = vec![Frame { x: v[0].0, y: v[0].1, t: 0 }];
    let mut acc = 0i64;
    for w in v.windows(2) {
        let l = len(w[0], w[1]);
        let n = (l / step as i64).max(1);
        for k in 1..=n {
            let x = w[0].0 + ((w[1].0 - w[0].0) as i64 * k / n) as i32;
            let y = w[0].1 + ((w[1].1 - w[0].1) as i64 * k / n) as i32;
            let t = ((acc + l * k / n) * ms as i64 / total.max(1)) as u32;
            out.push(Frame { x, y, t });
        }
        acc += l;
    }
    out
}

fn moved(v: &[(i32, i32)], dx: i32, dy: i32) -> Vec<(i32, i32)> {
    v.iter().map(|&(x, y)| (x + dx, y + dy)).collect()
}

fn lift_of(fr: &[Frame]) -> FsLift {
    let mut s = FsSample::default();
    capture(fr, 1000, FsMode::Runtime, &mut s)
}

// ---- the shared table ----

fn shared_gates() {
    // One table for the page and the record card (section 3): the same object, not a copy.
    check!(std::ptr::eq(fs_gates(FsMode::Runtime), fs_gates(FsMode::Record)));
    check!(std::ptr::eq(fs_gates(FsMode::Runtime), &FS_GATES));
    let g = FS_GATES;
    check!(g.slop_mm10 == 60 && g.trail_ms == 150 && g.lead_ms == 400 && g.dur_max_ms == 2500);
    check!(g.pause_mm10 == 15 && g.pause_ms == 500 && g.frames_min == 8);
    check!(g.box_mm10 == 200 && g.path_mm10 == 300 && g.speed_mm_s == 50);
    check!(g.chord_pct == 15 && g.tangle_x10 == 50);
    check!(g.swipe_mm10 == 300 && g.swipe_ms == 600 && g.swipe_tan_x10000 == 5774);
    // And the same verdict and sample for the same touch, shape or slip, in either mode.
    let mut r = Rng::new(4242);
    let mut differ = 0;
    for k in 0..60u32 {
        let fr = if k % 2 == 0 {
            shape_frames(SHAPES[k as usize % SHAPES.len()], &vary_use(&mut r, k))
        } else {
            let kind = SLIPS[k as usize % SLIPS.len()];
            frames_of(&place(&slip_path(kind, &mut r), false, &vary_use(&mut r, k)), &vary_use(&mut r, k))
        };
        let (mut a, mut b) = (FsSample::default(), FsSample::default());
        let la = capture(&fr, 1000, FsMode::Runtime, &mut a);
        let lb = capture(&fr, 1000, FsMode::Record, &mut b);
        if la != lb || a != b {
            differ += 1;
        }
    }
    check!(differ == 0);
}

fn mm_px() {
    // The design's numbers at the Scribe's 11.81 px/mm.
    check!(fs_mm_px(60, PX100) == 71);
    check!(fs_mm_px(200, PX100) == 236);
    check!(fs_mm_px(300, PX100) == 354);
    check!(fs_mm_px(15, PX100) == 18);
    check!(fs_mm_px(55, PX100) == 65);
    check!(fs_mm_px(65, PX100) == 77);
}

fn sine_table() {
    check!(fs_sin_q14(0) == 0 && fs_sin_q14(90) == 16384 && fs_sin_q14(180) == 0 && fs_sin_q14(270) == -16384);
    check!(fs_sin_q14(30) == 8192 && fs_sin_q14(-30) == -8192 && fs_sin_q14(390) == 8192);
    check!(fs_cos_q14(10) == 16135 && fs_sin_q14(10) == 2845 && fs_cos_q14(-10) == 16135);
    check!(fs_cos_q14(120) == -8192 && fs_cos_q14(240) == -8192 && fs_cos_q14(300) == 8192);
}

// ---- capture (section 2) ----

fn capture_slop() {
    let mut s = FsStroke::default();
    // 5.5 mm (65 px) never leaves the slop: a tap's band, nothing changes
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_add(&mut s, 1065, 1000, 100, false) == FsState::Pending);
    check!(fs_tick(&mut s, 300) == FsState::Pending);
    let mut out = FsSample::default();
    check!(fs_finish(&mut s, 320, FsMode::Runtime, &mut out) == FsLift::Nothing);
    check!(s.state == FsState::Idle);
    // 6.5 mm (77 px) does
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_add(&mut s, 1077, 1000, 100, false) == FsState::Pending);
    check!(fs_tick(&mut s, 160) == FsState::Drawing);
}

fn capture_trail_delay() {
    let mut s = FsStroke::default();
    // out of the slop at 50 ms, but a shape only from 150 ms: a late second finger never shows a trail
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_add(&mut s, 1100, 1000, 50, false) == FsState::Pending);
    check!(fs_tick(&mut s, 140) == FsState::Pending);
    check!(fs_tick(&mut s, 160) == FsState::Drawing);
    // the same by a frame
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_add(&mut s, 1100, 1000, 50, false) == FsState::Pending);
    check!(fs_add(&mut s, 1110, 1000, 140, false) == FsState::Pending);
    check!(fs_add(&mut s, 1120, 1000, 160, false) == FsState::Drawing);
}

fn capture_lead() {
    let mut s = FsStroke::default();
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_add(&mut s, 1077, 1000, 390, false) == FsState::Drawing);
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_add(&mut s, 1077, 1000, 410, false) == FsState::Dead);
    check!(s.dead == FsReason::LateStart);
    // dead for the rest of the touch: further moves are ignored, the lift reports why
    let f = s.frames;
    check!(fs_add(&mut s, 1500, 1000, 450, false) == FsState::Dead);
    check!(s.frames == f);
    let mut out = FsSample::default();
    check!(fs_finish(&mut s, 500, FsMode::Record, &mut out) == FsLift::Refused(FsReason::LateStart));
}

/// A finger that left the slop and kept moving 30 px every 20 ms until 300 ms.
fn drawing(s: &mut FsStroke, t0: u32) {
    fs_begin(s, 1000, 1000, t0, PX100);
    for k in 1..=15u32 {
        fs_add(s, 1000 + 30 * k as i32, 1000, t0.wrapping_add(20 * k), false);
    }
}

fn capture_pause() {
    let mut s = FsStroke::default();
    // a rest of 490 ms, then on: still a shape
    drawing(&mut s, 0);
    check!(s.state == FsState::Drawing);
    check!(fs_add(&mut s, 1450, 1100, 300 + 490, false) == FsState::Drawing);
    // a rest of 510 ms: "hold still to cancel"
    drawing(&mut s, 0);
    check!(fs_add(&mut s, 1450, 1100, 300 + 510, false) == FsState::Dead);
    check!(s.dead == FsReason::Paused);
    // the same on wall time (editor_tick), and a drift within 1.5 mm (18 px) is still a rest
    drawing(&mut s, 0);
    check!(fs_add(&mut s, 1460, 1000, 400, false) == FsState::Drawing);
    check!(fs_add(&mut s, 1450, 1010, 600, false) == FsState::Drawing);
    check!(fs_tick(&mut s, 300 + 490) == FsState::Drawing);
    check!(fs_tick(&mut s, 300 + 500) == FsState::Dead);
    check!(s.dead == FsReason::Paused);
    let mut out = FsSample::default();
    check!(fs_finish(&mut s, 900, FsMode::Runtime, &mut out) == FsLift::Refused(FsReason::Paused));
}

fn capture_pause_frames() {
    // Out of the slop at 40 ms, then a still finger until 700 ms (no frames: a still finger sends
    // none), then an N: the rest began while the stroke was still Pending. It is a pause all the
    // same, whether editor_tick ran during it or only the frames tell (a render backlog, a replay).
    let nfr = fpath(&n_shape(472), 700, 8);
    for ticks in [false, true] {
        let mut s = FsStroke::default();
        fs_begin(&mut s, 1000, 1000, 0, PX100);
        fs_add(&mut s, 1080, 1000, 40, false);
        if ticks {
            for t in (50..700).step_by(10) {
                fs_tick(&mut s, t);
            }
        }
        for f in &nfr {
            fs_add(&mut s, f.x + 280, f.y, 700 + f.t, false);
        }
        let mut out = FsSample::default();
        check!(fs_finish(&mut s, 700 + nfr.last().unwrap().t, FsMode::Runtime, &mut out) == FsLift::Refused(FsReason::Paused));
    }
    // and a rest of 490 ms across the switch is not one
    let mut s = FsStroke::default();
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    fs_add(&mut s, 1080, 1000, 40, false);
    check!(fs_add(&mut s, 1120, 1000, 530, false) == FsState::Drawing);
}

fn capture_flick() {
    // A quick one-finger flick that lifts inside the two-finger window (150 ms), with no cancel:
    // no second finger can come any more, so a straight one is a swipe like a slower one. 40 mm in
    // 12 frames, lifted at 120 to 160 ms.
    for ms in [120u32, 140, 150, 160] {
        check!(lift_of(&fpath(&[(1000, 1200), (1472, 1200)], ms, 40)) == FsLift::Swipe(FsSwipe::Right));
    }
    check!(lift_of(&fpath(&[(1000, 1200), (1000, 728)], 120, 40)) == FsLift::Swipe(FsSwipe::Up));
    // the swipe rule still holds: 29 mm, or 40 degrees off the axis, is nothing that quick
    check!(lift_of(&fpath(&[(1000, 1200), (1342, 1200)], 120, 40)) == FsLift::Nothing);
    let off = (1000 + 472 * fs_cos_q14(40) / 16384, 1200 + 472 * fs_sin_q14(40) / 16384);
    check!(lift_of(&fpath(&[(1000, 1200), off], 120, 40)) == FsLift::Nothing);
    // a quick curve is nothing either: a shape never fires before its trail could show
    check!(lift_of(&fpath(&n_shape(472), 140, 60)) == FsLift::Nothing);
    // and a second finger's cancel still ends it
    let mut s = FsStroke::default();
    let fr = fpath(&[(1000, 1200), (1472, 1200)], 120, 40);
    fs_begin(&mut s, fr[0].x, fr[0].y, 0, PX100);
    for f in &fr[1..] {
        fs_add(&mut s, f.x, f.y, f.t, false);
    }
    check!(fs_abort(&mut s) == FsLift::Nothing);
    let mut out = FsSample::default();
    check!(fs_finish(&mut s, 120, FsMode::Runtime, &mut out) == FsLift::Nothing);
}

fn capture_extremes() {
    // Coordinates far outside any screen are clamped into +-FS_COORD_MAX, so nothing overflows
    // (the debug build checks): a 190 million px line, the i32 corners, a 2e8 px jump, any scale.
    let mut s = FsSample::default();
    fs_sample_of(&[FsPt { x: 0, y: 0 }, FsPt { x: 189_812_532, y: 0 }], &mut s);
    check!(s.xy[0] == 0 && s.xy[62] == 255 && s.xy[1] == 127);
    fs_sample_of(&[FsPt { x: i32::MIN, y: i32::MAX }, FsPt { x: i32::MAX, y: i32::MIN }, FsPt { x: 0, y: 0 }], &mut s);
    check!(s.xy[0] == 0 && s.xy[1] == 255);
    let mut st = FsStroke::default();
    let mut out = FsSample::default();
    fs_begin(&mut st, i32::MIN, i32::MIN, 0, i32::MAX);
    fs_add(&mut st, i32::MAX, i32::MAX, 10, false);
    fs_add(&mut st, i32::MIN, 0, 20, false);
    fs_finish(&mut st, 30, FsMode::Runtime, &mut out);
    let m = FS_COORD_MAX;
    check!(fs_box(&st) == Rect { x: -m, y: -m, w: 2 * m + 1, h: 2 * m + 1 });
    check!(fs_points(&st)[1] == FsPt { x: m, y: m });
    fs_begin(&mut st, 0, 0, 0, PX100);
    for k in 1..=12u32 {
        fs_add(&mut st, 200_000_000 * (k as i32 % 2), 0, 20 * k, false);
    }
    fs_finish(&mut st, 260, FsMode::Runtime, &mut out);
    fs_begin(&mut st, 0, 0, 0, 0);
    fs_add(&mut st, 5, 0, 10, false);
    check!(fs_finish(&mut st, 20, FsMode::Runtime, &mut out) == FsLift::Nothing);
}

fn capture_overtime() {
    let mut s = FsStroke::default();
    drawing(&mut s, 0);
    for k in 1..=105u32 {
        // moving on (no pause) in a circle of 100 px
        let a = (k * 20) as i32;
        fs_add(&mut s, 1450 + fs_cos_q14(a) * 100 / 16384, 1000 + fs_sin_q14(a) * 100 / 16384, 300 + 20 * k, false);
    }
    check!(s.state == FsState::Drawing);
    check!(fs_tick(&mut s, 2490) == FsState::Drawing);
    check!(fs_tick(&mut s, 2510) == FsState::Dead);
    check!(s.dead == FsReason::TooSlow);
}

fn capture_cancels() {
    let mut s = FsStroke::default();
    let mut out = FsSample::default();
    // palm-sized at any frame
    drawing(&mut s, 0);
    check!(fs_add(&mut s, 1460, 1000, 320, true) == FsState::Dead);
    check!(fs_finish(&mut s, 400, FsMode::Runtime, &mut out) == FsLift::Refused(FsReason::Broad));
    // the off-screen cancel: drawing reports a cancel (the trail goes), pending nothing
    drawing(&mut s, 0);
    check!(fs_abort(&mut s) == FsLift::Refused(FsReason::Cancelled));
    check!(s.state == FsState::Idle);
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    check!(fs_abort(&mut s) == FsLift::Nothing);
    // the link hold fired
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    fs_kill(&mut s, FsReason::Held);
    check!(s.state == FsState::Dead);
    check!(fs_finish(&mut s, 700, FsMode::Runtime, &mut out) == FsLift::Refused(FsReason::Held));
    // a lift before any of it: a tap
    fs_begin(&mut s, 1000, 1000, 0, PX100);
    fs_add(&mut s, 1010, 1000, 30, false);
    check!(fs_finish(&mut s, 60, FsMode::Runtime, &mut out) == FsLift::Nothing);
    // nothing happens to an idle stroke
    let mut i = FsStroke::default();
    check!(fs_add(&mut i, 5, 5, 5, false) == FsState::Idle);
    check!(fs_points(&i).is_empty());
    check!(fs_box(&i) == RECT_EMPTY);
}

fn capture_tick_before_frame() {
    // The runner's frame clock can lead wall time. The same signed comparison must
    // preserve a pending/drawing session both normally and across the u32 wrap.
    for t0 in [1000u32, u32::MAX - 150] {
        let mut s = FsStroke::default();
        fs_begin(&mut s, 1000, 1000, t0, PX100);
        check!(fs_add(&mut s, 1100, 1000, t0.wrapping_add(50), false) == FsState::Pending);
        check!(fs_tick(&mut s, t0.wrapping_sub(10)) == FsState::Pending);
        drawing(&mut s, t0);
        check!(fs_tick(&mut s, t0.wrapping_sub(10)) == FsState::Drawing);
        check!(fs_tick(&mut s, t0.wrapping_add(200)) == FsState::Drawing);
        check!(fs_tick(&mut s, t0.wrapping_add(799)) == FsState::Drawing);
        check!(fs_tick(&mut s, t0.wrapping_add(800)) == FsState::Dead);
        check!(s.dead == FsReason::Paused);
    }
}

fn capture_clock_wrap() {
    // now_ms() wraps: a shape drawn across the wrap is the same shape
    let fr = shape_frames("Z", &Draw::default());
    let (mut a, mut b) = (FsSample::default(), FsSample::default());
    check!(capture(&fr, 1000, FsMode::Runtime, &mut a) == FsLift::Shape);
    check!(capture(&fr, u32::MAX - 300, FsMode::Runtime, &mut b) == FsLift::Shape);
    check!(a == b);
}

fn capture_decimation() {
    // 600 frames (2.4 s at 4 ms): the buffer halves itself and keeps the whole extent
    let mut v = Vec::new();
    for k in 0..=360 {
        v.push((1000 + 236 * fs_cos_q14(k) / 16384, 1200 + 236 * fs_sin_q14(k) / 16384));
    }
    let fr = fpath(&v, 2400, 2);
    let mut s = FsStroke::default();
    let mut out = FsSample::default();
    let l = capture_into(&mut s, &fr, 1000, FsMode::Runtime, &mut out);
    check!(l == FsLift::Shape);
    check!(s.frames as usize == fr.len());
    check!(fr.len() > 2 * FS_RAW_MAX);
    let pts = fs_points(&s);
    check!(pts.len() < FS_RAW_MAX);
    check!(pts[0] == FsPt { x: fr[0].x, y: fr[0].y });
    check!(*pts.last().unwrap() == FsPt { x: fr[fr.len() - 1].x, y: fr[fr.len() - 1].y });
    check!(fs_box(&s) == Rect { x: 764, y: 964, w: 473, h: 473 });
    let d = fs_distance(&out, &ideal("circle", &Draw::default()));
    eprintln!("  decimated circle vs ideal circle: {d}");
    check!(d == DECIMATED_CIRCLE);
}
const DECIMATED_CIRCLE: i32 = 1;

// ---- the gates (section 3), both sides of every edge ----

/// N in a box of b px: never a line, never tangled.
fn n_shape(b: i32) -> Vec<(i32, i32)> {
    moved(&[(0, b), (0, 0), (b, b), (b, 0)], 800, 1000)
}

fn gate_frames() {
    // 7 frames are refused, 8 pass (an N of 300 px, 100 ms apart)
    let v7 = moved(&[(0, 300), (0, 150), (0, 0), (150, 150), (300, 300), (300, 150), (300, 0)], 800, 1000);
    let fr: Vec<Frame> = v7.iter().enumerate().map(|(k, &(x, y))| Frame { x, y, t: 100 * k as u32 }).collect();
    check!(lift_of(&fr) == FsLift::Refused(FsReason::Frames));
    let v8 = moved(&[(0, 300), (0, 150), (0, 0), (150, 150), (300, 300), (300, 150), (300, 75), (300, 0)], 800, 1000);
    let fr: Vec<Frame> = v8.iter().enumerate().map(|(k, &(x, y))| Frame { x, y, t: 85 * k as u32 }).collect();
    check!(lift_of(&fr) == FsLift::Shape);
}

fn gate_box() {
    // 19 mm (224 px) and 21 mm (248 px)
    check!(lift_of(&fpath(&n_shape(224), 800, 8)) == FsLift::Refused(FsReason::TooSmall));
    check!(lift_of(&fpath(&n_shape(248), 800, 8)) == FsLift::Shape);
}

fn gate_path() {
    // a V 21 mm wide: legs to 118 px down make a 29 mm path (342 px), to 135 px a 31 mm one (366 px)
    let v = |h: i32| moved(&[(0, 0), (124, h), (248, 0)], 800, 1000);
    check!(lift_of(&fpath(&v(118), 600, 8)) == FsLift::Refused(FsReason::TooSmall));
    check!(lift_of(&fpath(&v(135), 600, 8)) == FsLift::Shape);
}

fn gate_duration() {
    // an N of 60 mm (708 px) drawn at an even pace: 2490 ms passes, 2510 ms is too slow
    check!(lift_of(&fpath(&n_shape(708), 2490, 8)) == FsLift::Shape);
    check!(lift_of(&fpath(&n_shape(708), 2510, 8)) == FsLift::Refused(FsReason::TooSlow));
}

fn gate_speed() {
    // An N of 30 mm: a 102.3 mm path (1209 px), out of the slop 72 px in. The gate reads section 3
    // as the whole path over the time from the slop exit to the lift; at an even pace the exit
    // comes at T x 72/1209, so the speed is 102.3 mm / (T x (1 - 72/1209)): 45 mm/s at 2418 ms,
    // 55 at 1978.
    check!(lift_of(&fpath(&n_shape(354), 2418, 8)) == FsLift::Refused(FsReason::TooSlow));
    check!(lift_of(&fpath(&n_shape(354), 1978, 8)) == FsLift::Shape);
}

fn gate_chord() {
    // A chevron on a 400 px chord: 56 px off it is 14% (a line), 64 px is 16% (a shape).
    let c = |h: i32| moved(&[(0, 0), (200, h), (400, 0)], 800, 1000);
    // quick and level: the line is a one-finger swipe
    check!(lift_of(&fpath(&c(56), 500, 8)) == FsLift::Swipe(FsSwipe::Right));
    check!(lift_of(&fpath(&c(64), 500, 8)) == FsLift::Shape);
    // slower than a swipe: too straight
    check!(lift_of(&fpath(&c(56), 800, 8)) == FsLift::Refused(FsReason::Straight));
}

fn gate_closed() {
    // A closed shape's chord is short: the distance from the start stands in, so a circle is no line.
    let mut v = Vec::new();
    for k in 0..=72 {
        v.push((1000 + 300 * fs_cos_q14(5 * k) / 16384, 1000 + 300 * fs_sin_q14(5 * k) / 16384));
    }
    check!(lift_of(&fpath(&v, 900, 8)) == FsLift::Shape);
}

fn gate_tangle() {
    // A 300 px square traced on past one lap: 2079 px is 4.9 times the diagonal (424 px), 2164 px
    // is 5.1 times.
    let lap = [(0, 0), (300, 0), (300, 300), (0, 300), (0, 0), (300, 0), (300, 300)];
    let mut a = lap.to_vec();
    a.push((21, 300));
    let mut b = lap.to_vec();
    b.push((0, 300));
    b.push((0, 236));
    check!(lift_of(&fpath(&moved(&a, 800, 1000), 1500, 8)) == FsLift::Shape);
    check!(lift_of(&fpath(&moved(&b, 800, 1000), 1500, 8)) == FsLift::Refused(FsReason::Tangled));
    // and a scribble is refused by the gates whatever is recorded
    let scrub = moved(&[(0, 0), (400, 30), (0, 60), (400, 20), (0, 50), (400, 10), (0, 40), (400, 30), (0, 20)], 800, 1000);
    check!(lift_of(&fpath(&scrub, 1200, 8)) == FsLift::Refused(FsReason::Tangled));
}

fn gate_swipe() {
    // 40 mm (472 px) lines: within 30 degrees of an axis and 600 ms they are swipes, else too straight
    let line = |deg: i32, ms: u32| {
        let v = [(1200, 1200), (1200 + 472 * fs_cos_q14(deg) / 16384, 1200 + 472 * fs_sin_q14(deg) / 16384)];
        lift_of(&fpath(&v, ms, 8))
    };
    check!(line(0, 400) == FsLift::Swipe(FsSwipe::Right));
    check!(line(90, 400) == FsLift::Swipe(FsSwipe::Down));
    check!(line(180, 400) == FsLift::Swipe(FsSwipe::Left));
    check!(line(270, 400) == FsLift::Swipe(FsSwipe::Up));
    check!(line(29, 400) == FsLift::Swipe(FsSwipe::Right));
    check!(line(31, 400) == FsLift::Refused(FsReason::Straight));
    check!(line(-119, 400) == FsLift::Swipe(FsSwipe::Up));
    check!(line(0, 600) == FsLift::Swipe(FsSwipe::Right));
    check!(line(0, 610) == FsLift::Refused(FsReason::Straight));
    // 29 mm is not enough for a swipe (and too small for a shape: a line's box is its length)
    let v = [(1200, 1200), (1200 + 342, 1200)];
    check!(lift_of(&fpath(&v, 400, 8)) == FsLift::Refused(FsReason::TooSmall));
}

/// Runs frames through a stroke the caller keeps (as the record card does) and lifts.
fn stroke_of(s: &mut FsStroke, fr: &[Frame]) -> FsLift {
    let mut out = FsSample::default();
    capture_into(s, fr, 1000, FsMode::Record, &mut out)
}

fn two_strokes() {
    // The first bar of an = or an X, whatever its lift made of it, and the next landing within
    // 700 ms of that lift: "One stroke, without lifting."
    let bar = |len: i32, ms: u32| fpath(&[(1000, 1200), (1000 + len, 1200)], ms, 8);
    let mut s = FsStroke::default();
    // a slow bar: too straight
    check!(stroke_of(&mut s, &bar(472, 800)) == FsLift::Refused(FsReason::Straight));
    check!(fs_two_strokes(&s, FsLift::Refused(FsReason::Straight), 1000, 1700));
    check!(!fs_two_strokes(&s, FsLift::Refused(FsReason::Straight), 1000, 1701));
    check!(fs_two_strokes(&s, FsLift::Refused(FsReason::Straight), u32::MAX - 100, 500));
    // a quick 35 mm bar is a swipe
    let l = stroke_of(&mut s, &bar(413, 300));
    check!(l == FsLift::Swipe(FsSwipe::Right));
    check!(fs_two_strokes(&s, l, 1000, 1500));
    // a 15 mm bar is too small
    let l = stroke_of(&mut s, &bar(177, 300));
    check!(l == FsLift::Refused(FsReason::TooSmall));
    check!(fs_two_strokes(&s, l, 1000, 1500));
    // a 12 mm bar flicked in 100 ms, lifted inside the two-finger window: nothing, but a bar
    let l = stroke_of(&mut s, &fpath(&[(1000, 1200), (1142, 1200)], 100, 16));
    check!(l == FsLift::Nothing);
    check!(fs_two_strokes(&s, l, 1000, 1500));
    // not bars: a shape, a tap, a short curve, and a bar that died (a late start)
    let l = stroke_of(&mut s, &fpath(&n_shape(472), 700, 8));
    check!(l == FsLift::Shape);
    check!(!fs_two_strokes(&s, l, 1000, 1500));
    let l = stroke_of(&mut s, &fpath(&[(1000, 1200), (1010, 1200)], 60, 2));
    check!(l == FsLift::Nothing);
    check!(!fs_two_strokes(&s, l, 1000, 1500));
    let l = stroke_of(&mut s, &fpath(&[(1000, 1200), (1080, 1260), (1160, 1200)], 300, 8));
    check!(l == FsLift::Refused(FsReason::TooSmall));
    check!(!fs_two_strokes(&s, l, 1000, 1500));
    let mut late = fpath(&[(1000, 1200), (1472, 1200)], 400, 8);
    for f in late.iter_mut().skip(1) {
        f.t += 450;
    }
    let l = stroke_of(&mut s, &late);
    check!(l == FsLift::Refused(FsReason::LateStart));
    check!(!fs_two_strokes(&s, l, 1000, 1500));
}

// ---- normalization and the $P distance (section 4) ----

fn normalize() {
    // The larger side spans 0-255, the smaller is centred, the order is kept.
    let mut s = FsSample::default();
    fs_sample_of(&[FsPt { x: 100, y: 500 }, FsPt { x: 900, y: 500 }], &mut s);
    check!(s.xy[0] == 0 && s.xy[1] == 127 && s.xy[62] == 255 && s.xy[63] == 127);
    check!(s.xy[2] == 8 && s.xy[4] == 16);
    let z = ideal("Z", &Draw::default());
    check!(z.xy[0] == 0 && z.xy[1] == 0 && z.xy[62] == 255 && z.xy[63] == 255);
    // a lone point and an empty path give the centre
    fs_sample_of(&[FsPt { x: 7, y: 7 }], &mut s);
    check!(s == FsSample::default());
    fs_sample_of(&[], &mut s);
    check!(s == FsSample::default());
}

fn invariances() {
    let d = Draw::default();
    // translation: the very same sample anywhere on the page
    let a = ideal("Z", &Draw { size_mm: 20, ..d });
    let c = ideal("Z", &Draw { size_mm: 20, cx: 300, cy: 2000, ..d });
    check!(a == c);
    // scale x5
    let b = ideal("Z", &Draw { size_mm: 100, ..d });
    check!(fs_distance(&a, &b) == 0);
    // direction and start point: a circle drawn either way, from anywhere, is one gesture
    let c0 = ideal("circle", &d);
    check!(fs_distance(&c0, &ideal("circle", &Draw { reverse: true, ..d })) == 0);
    check!(fs_distance(&c0, &ideal("circle", &Draw { shift: 25, ..d })) == 26);
    check!(fs_distance(&c0, &ideal("circle", &Draw { shift: 50, ..d })) == 34);
    check!(fs_distance(&c0, &ideal("circle", &Draw { reverse: true, shift: 75, ..d })) == 28);
    check!(fs_distance(&c0, &ideal("circle", &Draw { shift: 13, ..d })) == 13);
    let circle = rec("circle", 11);
    for (rev, shift) in [(false, 0), (true, 0), (false, 25), (false, 50), (true, 75)] {
        let s = ideal("circle", &Draw { reverse: rev, shift, ..d });
        check!(fs_match(&s, &[circle], &mut none).fired == Some(0));
    }
    // a square started at each corner
    let sq = ideal("square", &d);
    let mut ds = Vec::new();
    for shift in [25, 50, 75] {
        ds.push(fs_distance(&sq, &ideal("square", &Draw { shift, ..d })));
    }
    eprintln!("  square from other corners: {ds:?}");
    check!(ds == SQUARE_SHIFTS);
    // symmetric
    let v = ideal("V", &d);
    check!(fs_distance(&v, &c0) == fs_distance(&c0, &v));
}

fn v_and_caret() {
    // V and ^ are not one shape turned: 264 per mille apart, over 2 x T_MAX.
    let d = Draw::default();
    let v = ideal("V", &d);
    let c = ideal("caret", &d);
    check!(fs_distance(&v, &v) == 0);
    check!(fs_distance(&v, &c) == 264);
    check!(fs_distance(&c, &v) == 264);
    check!(fs_distance(&v, &c) >= 2 * FS_T_MAX);
    // One-turn shapes record since issue #534 and fire under the strict rule: a one-turn candidate
    // of about the same total turn, within FS_STRICT_T. Noisy draws (turned at most 8 degrees)
    // fire their own shape or nothing, never the other.
    let mut gv = rec("V", 21);
    let mut gc = rec("caret", 22);
    // (their slip distances measured, as the record card does: read without one, from a format 1
    // line, a gesture keeps T_g)
    gv.slip = fs_slip_distance(&gv, &mut none).0;
    gc.slip = fs_slip_distance(&gc, &mut none).0;
    eprintln!("  V: spread {} thr {} ratio {} turn {}; caret: spread {} thr {} ratio {} turn {}", gv.spread, gv.thr, gv.ratio, gv.turn, gc.spread, gc.thr, gc.ratio, gc.turn);
    check!(gv.turn > 0 && gc.turn > 0 && fs_cap(&gv) == FS_STRICT_T && fs_cap(&gc) == FS_STRICT_T);
    let gs = [gv, gc];
    let mut r = Rng::new(23);
    let (mut fv, mut fc, mut wrong) = (0, 0, 0);
    for k in 0..30 {
        for (i, name) in ["V", "caret"].iter().enumerate() {
            let mut dv = vary_use(&mut r, 100 + k);
            dv.rot = dv.rot.clamp(-8, 8);
            let mut s = FsSample::default();
            if capture(&shape_frames(name, &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                continue;
            }
            match fs_match(&s, &gs, &mut none).fired {
                Some(j) if j == i => {
                    if i == 0 {
                        fv += 1
                    } else {
                        fc += 1
                    }
                }
                Some(_) => wrong += 1,
                None => {}
            }
        }
    }
    eprintln!("  V fired {fv}/30, caret fired {fc}/30, wrong {wrong}");
    check!(wrong == 0);
    check!(fv == V_FIRED && fc == CARET_FIRED);
    // each ideal candidate's exact distances to both: each fires its own
    let mv = fs_match(&ideal("V", &d), &gs, &mut none);
    let mc = fs_match(&ideal("caret", &d), &gs, &mut none);
    eprintln!("  ideal V: {mv:?}\n  ideal caret: {mc:?}");
    check!(mv.fired == Some(0) && mc.fired == Some(1));
    check!(mv.d1 == V_D1 && mv.d2 == FS_FAR + 1 && mc.d1 == CARET_D1 && mc.d2 == FS_FAR + 1);
    check!(mv.cap == FS_STRICT_T && mc.cap == FS_STRICT_T);
}
const V_FIRED: i32 = 20;
const CARET_FIRED: i32 = 24;
const V_D1: i32 = 22;
const CARET_D1: i32 = 14;

fn rotation() {
    // Z tolerates +-9 degrees (the -10/0/+10 tries) and not +-25.
    let z = rec("Z", 5);
    check!(z.spread == 37 && z.thr == 78 && z.ratio == 2334);
    let d = Draw::default();
    let at = |rot: i32| {
        let s = ideal("Z", &Draw { rot, ..d });
        (fs_gesture_distance(&z, &s), fs_match(&s, &[z], &mut none))
    };
    let mut got = Vec::new();
    for rot in (-25..=25).step_by(5) {
        let (dd, m) = at(rot);
        // fs_match ranks by the very D_g fs_gesture_distance gives
        check!(m.d1 == dd.min(FS_FAR + 1));
        got.push((rot, dd, m.fired.is_some()));
    }
    eprintln!("  Z turned: {got:?}");
    check!(got == Z_TURNED);
    for rot in -9..=9 {
        check!(at(rot).1.fired == Some(0));
    }
    for rot in [-25, 25] {
        let m = at(rot).1;
        check!(m.fired.is_none() && m.why == FsReason::NoMatch);
    }
    // A turned try is normalized after the turn (the larger box side 512 again): a Z drawn 10
    // degrees off and turned back is the upright Z, so it scores within a few of it, either way.
    // Left at the upright scale it scored 40 at -10, against 22 upright.
    let (d0, d_neg, d_pos) = (at(0).0, at(-10).0, at(10).0);
    check!(d_neg <= d0 + 6 && d_pos <= d0 + 6);
    // D_g is the least over all three tries, whatever the upright try scores: at every turn it is
    // within a few of the same Z drawn 10 degrees either way and measured as drawn (the turned try
    // turns the sample's 32 points, the drawing turns the path, so they differ by the resampling).
    // A shortcut that skipped the turns when the upright try was far read 121 at -15 against 40.
    let upright = |rot: i32| (0..z.n).map(|i| fs_distance(&ideal("Z", &Draw { rot, ..d }), &z.samples[i])).min().unwrap();
    let mut slack = 0;
    for rot in -30..=30 {
        let drawn = upright(rot - 10).min(upright(rot)).min(upright(rot + 10));
        slack = slack.max(at(rot).0 - drawn);
        check!(at(rot).0 <= upright(rot));
    }
    eprintln!("  Z turned: D_g at most {slack} over the best drawn turn");
    check!(slack == Z_TURN_SLACK);
    // So a copy of Undo's Z turned 15-26 degrees, recorded for Redo, is refused as Undo's shape,
    // or recorded (separation has no pad since issue #534: near is d < max(T_h, T_new)). Where it
    // is recorded, Undo's own Z within +-9 never fires Redo: it fires Undo or, between the two,
    // is unclear and fires nothing.
    let mut table = Vec::new();
    for turn in [-25, -23, -20, -18, -15, 15, 18, 20, 23, 26] {
        let mut ss = Vec::new();
        for k in 0..3 {
            ss.push(ideal("Z", &Draw { rot: turn + k - 1, ..d }));
        }
        let mut copy = FsGesture::default();
        fs_prepare(&mut copy, &ss);
        let sep = fs_record_separation(&copy, &[z]);
        let (mut own, mut unclear) = (0, 0);
        if sep == FsSeparation::Clear {
            for rot in -9..=9 {
                let m = fs_match(&ideal("Z", &Draw { rot, ..d }), &[z, copy], &mut none);
                check!(m.fired != Some(1));
                own += (m.fired == Some(0)) as i32;
                unclear += (m.why == FsReason::Unclear) as i32;
            }
        } else {
            check!(sep == FsSeparation::SameAs(0) || sep == FsSeparation::TooClose(0));
        }
        table.push((turn, sep == FsSeparation::Clear, own, unclear));
    }
    eprintln!("  Z copies turned (turn, recorded, Undo fired of 19, unclear): {table:?}");
    check!(table == Z_COPIES);
}
const Z_COPIES: [(i32, bool, i32, i32); 10] = [
    (-25, true, 13, 6),
    (-23, true, 12, 7),
    (-20, false, 0, 0),
    (-18, false, 0, 0),
    (-15, false, 0, 0),
    (15, false, 0, 0),
    (18, false, 0, 0),
    (20, false, 0, 0),
    (23, false, 0, 0),
    (26, true, 14, 5),
];
const Z_TURNED: [(i32, i32, bool); 11] = [
    (-25, 120, false),
    (-20, 82, false),
    (-15, 40, true),
    (-10, 21, true),
    (-5, 34, true),
    (0, 22, true),
    (5, 34, true),
    (10, 20, true),
    (15, 35, true),
    (20, 70, true),
    (25, 105, false),
];
const Z_TURN_SLACK: i32 = 11;

fn thresholds() {
    check!(fs_threshold(0) == 70);
    check!(fs_threshold(31) == 70);
    check!(fs_threshold(32) == 72);
    check!(fs_threshold(40) == 82);
    check!(fs_threshold(50) == 95);
    check!(fs_threshold(60) == 95);
    check!(fs_threshold(200) == 95);
    // derived from the samples: spread, T_g, the ratio, and the medoid
    let g = rec("S", 31);
    eprintln!("  S: spread {} thr {} ratio {} medoid {}", g.spread, g.thr, g.ratio, fs_medoid(&g));
    check!(g.n == 3);
    let mut sp = 0;
    for i in 0..3 {
        for j in i + 1..3 {
            sp = sp.max(fs_distance(&g.samples[i], &g.samples[j]));
        }
    }
    check!(g.spread == sp);
    check!(g.thr == fs_threshold(g.spread));
    check!((g.spread, g.thr, g.ratio, fs_medoid(&g)) == S_PREPARED);
    // two samples work too; more than three are not used
    let mut g2 = FsGesture::default();
    fs_prepare(&mut g2, &g.samples[..2]);
    check!(g2.n == 2 && g2.spread == fs_distance(&g.samples[0], &g.samples[1]));
    let four = [g.samples[0], g.samples[1], g.samples[2], ideal("V", &Draw::default())];
    let mut g4 = FsGesture::default();
    fs_prepare(&mut g4, &four);
    check!(g4.n == 3 && g4.spread == g.spread);
}
const S_PREPARED: (i32, i32, i32, usize) = (28, 70, 1926, 1);

// ---- the decision ----

fn unknown_shapes() {
    // N, Z, S and a circle recorded: no other shape fires anything.
    let gs = [rec("N", 41), rec("Z", 42), rec("S", 43), rec("circle", 44)];
    let d = Draw::default();
    let mut fired = Vec::new();
    for name in SHAPES {
        let m = fs_match(&ideal(name, &d), &gs, &mut none);
        eprintln!("  {name:9} {m:?}");
        if let Some(i) = m.fired {
            fired.push((*name, i));
        }
    }
    // A square is near the circle as a cloud (69, within its 81). The open N, Z and S stood within
    // the margin of it and left it unclear; they are no longer compared with a closed candidate
    // (issue #534), so it fires the circle, as it does wherever the circle is the only closed shape.
    check!(fired == [("N", 0), ("Z", 1), ("S", 2), ("circle", 3), ("square", 3)]);
    let sq = ideal("square", &d);
    let old_d2 = (0..3).map(|i| fs_gesture_distance(&gs[i], &sq)).min().unwrap().min(FS_FAR + 1);
    eprintln!("  square: d2 from the open shapes {old_d2}");
    check!(fs_decide(69, 81, old_d2, fs_ratio(&sq), gs[3].ratio) == FsReason::Unclear);
    check!(fs_match(&sq, &gs[3..], &mut none).fired == Some(0));
    let sp = fs_match(&ideal("star", &d), &gs, &mut none);
    check!(sp.fired.is_none() && sp.why == FsReason::NoMatch);
    // nothing recorded: nothing fires
    let m = fs_match(&ideal("Z", &d), &[], &mut none);
    check!(m.fired.is_none() && m.why == FsReason::NoMatch && m.best == -1 && m.d1 == FS_FAR + 1);
}

fn margin() {
    // Two actions whose shapes look alike as clouds (a circle, and one drawn twice over): a circle
    // is as near to both, so nothing fires.
    let gs = [rec("circle", 51), rec("dcircle", 52)];
    let m = fs_match(&ideal("circle", &Draw::default()), &gs, &mut none);
    eprintln!("  margin: {m:?}");
    check!(m.fired.is_none() && m.why == FsReason::Unclear);
    check!((m.best, m.d1, m.thr, m.d2) == MARGIN);
    check!(m.d2 - m.d1 < FS_MARGIN_MIN);
    // The edges, from the numbers (ratio alike): d2 - d1 = 35 fires, 34 is unclear, at every d1
    // up to the ceiling. 30% of d1 is at most 28 there, so 35 always binds.
    for d1 in [0, 20, 60, 70, FS_T_MAX] {
        check!(fs_decide(d1, FS_T_MAX, d1 + 35, 2000, 2000) == FsReason::None);
        check!(fs_decide(d1, FS_T_MAX, d1 + 34, 2000, 2000) == FsReason::Unclear);
        check!(FS_MARGIN_PCT * d1 <= 100 * 34);
    }
    // the threshold's own edge
    check!(fs_decide(70, 70, 131, 2000, 2000) == FsReason::None);
    check!(fs_decide(71, 70, 131, 2000, 2000) == FsReason::NoMatch);
}

fn match_exact() {
    // fs_match measures far gestures only up to the second nearest so far, nearest bound first,
    // with the lower-bound shortcut: its d1, d2 and winner must be exactly what measuring every
    // gesture in full (fs_gesture_distance) and ranking them gives.
    let mut gs = Vec::new();
    for (k, name) in ["N", "Z", "S", "circle", "alpha", "M", "e", "two", "W", "V", "caret", "square"].iter().enumerate() {
        gs.push(rec(name, 600 + k as u32));
    }
    let mut r = Rng::new(611);
    let mut differ = 0;
    for k in 0..240u32 {
        let dv = vary_use(&mut r, k);
        let fr = if k % 3 == 2 {
            frames_of(&place(&slip_path(SLIPS[k as usize % SLIPS.len()], &mut r), false, &dv), &dv)
        } else {
            shape_frames(SHAPES[k as usize % SHAPES.len()], &dv)
        };
        let mut s = FsSample::default();
        if capture(&fr, 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
            continue;
        }
        let m = fs_match(&s, &gs, &mut none);
        // (only the gestures of the candidate's closure class are compared)
        let class = fs_closure_of(&s);
        let mut d: Vec<(i32, usize)> = gs.iter().enumerate().filter(|(_, g)| fs_closure_meets(class, g.closure)).map(|(i, g)| (fs_gesture_distance(g, &s).min(FS_FAR + 1), i)).collect();
        d.sort();
        d.push((FS_FAR + 1, usize::MAX));
        d.push((FS_FAR + 1, usize::MAX));
        let best = if d[0].1 == usize::MAX { -1 } else { d[0].1 as i32 };
        if (m.best, m.d1, m.d2) != (best, d[0].0, d[1].0) {
            differ += 1;
            eprintln!("  match_exact {k}: {m:?} against {:?}", &d[..2]);
        }
    }
    check!(differ == 0);
}
const MARGIN: (i32, i32, i32, i32) = (0, 15, 72, 16);
const SQUARE_SHIFTS: [i32; 3] = [30, 43, 30];

fn structure_guard() {
    // A circle recorded alone. A spiral of two tight turns and a circle drawn twice are near it as
    // clouds, but their path is 1.8-2x as long for the size: the guard refuses them.
    let gs = [rec("circle", 61)];
    let d = Draw::default();
    let ts = fs_match(&ideal("tspiral", &d), &gs, &mut none);
    let dc = fs_match(&ideal("dcircle", &d), &gs, &mut none);
    let c = fs_match(&ideal("circle", &d), &gs, &mut none);
    eprintln!("  guard: tspiral {ts:?}\n  dcircle {dc:?}\n  circle {c:?}; circle ratio {}", gs[0].ratio);
    check!(ts.fired.is_none() && ts.why == FsReason::Structure && ts.d1 <= ts.thr);
    check!(dc.fired.is_none() && dc.why == FsReason::Structure && dc.d1 <= dc.thr);
    check!(c.fired == Some(0));
    // The slip guard only rejects one-direction partial turns: a two-turn S, a loop, a loop with
    // a tail and a two-turn spiral remain usable as recorded shapes.
    for (k, name) in ["S", "circle", "alpha", "spiral"].iter().enumerate() {
        let g = [rec(name, 660 + k as u32)];
        let m = fs_match(&ideal(name, &Draw::default()), &g, &mut none);
        check!(m.fired == Some(0));
    }
    check!((ts.d1, dc.d1, c.d1) == GUARD_D1);
    // the candidates' ratios are fs_ratio's, against the circle's mean
    check!(ts.ratio == fs_ratio(&ideal("tspiral", &d)) && ts.g_ratio == gs[0].ratio);
    check!(ts.ratio * 10 > FS_GUARD_HI_X10 * gs[0].ratio);
    // The edges, from the numbers: 0.6x and 1.6x of the gesture's ratio both pass, one less or
    // one more is refused.
    let g = 2000;
    check!(fs_decide(20, 70, 131, 1200, g) == FsReason::None);
    check!(fs_decide(20, 70, 131, 1199, g) == FsReason::Structure);
    check!(fs_decide(20, 70, 131, 3200, g) == FsReason::None);
    check!(fs_decide(20, 70, 131, 3201, g) == FsReason::Structure);
    // a threshold or margin refusal comes first
    check!(fs_decide(71, 70, 131, 9999, g) == FsReason::NoMatch);
    check!(fs_decide(20, 70, 40, 9999, g) == FsReason::Unclear);
}
const GUARD_D1: (i32, i32, i32) = (44, 5, 5);

fn pump() {
    // work_pump after a gesture whenever the comparisons (a sample against one of the candidate's
    // 3 tries) have passed another multiple of 4: 8 shapes of 3 samples are 9 each, so a call after
    // every gesture compared. A Z (open) is not compared with the circle (closed), which costs
    // nothing.
    let mut gs = Vec::new();
    for (k, name) in ["N", "Z", "S", "circle", "alpha", "M", "e", "two"].iter().enumerate() {
        gs.push(rec(name, 70 + k as u32));
    }
    let z = ideal("Z", &Draw::default());
    let compared = gs.iter().filter(|g| fs_closure_meets(fs_closure_of(&z), g.closure)).count() as i32;
    let mut n = 0;
    fs_match(&z, &gs, &mut || n += 1);
    eprintln!("  pump: {n} calls, {compared} of 8 gestures compared");
    check!(n == compared && n == PUMP_CALLS);
}
const PUMP_CALLS: i32 = 7;

// ---- recording (sections 5 and 6.3) ----

/// The record card's test recordings: rec(name, 90 + k).
const CLASS_NAMES: [&str; 12] = ["V", "caret", "check", "lt", "gt", "L", "U", "C", "N", "Z", "S", "circle"];

fn one_turn_class() {
    // Every sample's turn signature, and what fs_prepare makes of them: the one-turn shapes have
    // turn > 0 (most samples one open turn, reverse at most 12), the others 0; the circle is closed.
    let mut got = Vec::new();
    for (k, name) in CLASS_NAMES.iter().enumerate() {
        let g = rec(name, 90 + k as u32);
        let mut sigs = [(0, 0, false); 3];
        for i in 0..3 {
            sigs[i] = fs_turn_sig(&g.samples[i]);
        }
        eprintln!("  class {name}: thr {} turn {} closure {} sigs {sigs:?}", g.thr, g.turn, g.closure);
        got.push((g.thr, g.turn, g.closure, sigs));
        // turn is the mean of the one-turn samples' totals
        let ones: Vec<i32> = (0..3).filter_map(|i| fs_one_turn(&g.samples[i], FS_ONE_TURN_REC_REV)).collect();
        check!(g.turn == if ones.len() * 2 > 3 { ones.iter().sum::<i32>() / ones.len() as i32 } else { 0 });
    }
    check!(got == ONE_TURN_CLASS);
    // fs_one_turn's edges: closed, reverse turn, total
    let o = fs_one_turn(&ideal("V", &Draw::default()), FS_ONE_TURN_REV);
    check!(o.is_some());
    check!(fs_one_turn(&ideal("circle", &Draw::default()), FS_ONE_TURN_REV).is_none());
    check!(fs_one_turn(&ideal("Z", &Draw::default()), FS_ONE_TURN_REV).is_none());
}
const ONE_TURN_CLASS: [(i32, i32, u8, [(i32, i32, bool); 3]); 12] = [
    (82, 129, FS_OPEN, [(0, 130, false), (3, 128, false), (0, 128, false)]),
    (70, 127, FS_OPEN, [(129, 0, false), (126, 0, false), (128, 0, false)]),
    (72, 111, FS_OPEN, [(3, 110, false), (0, 111, false), (0, 109, false)]),
    (91, 128, FS_OPEN, [(3, 130, false), (0, 122, false), (0, 131, false)]),
    (70, 129, FS_OPEN, [(126, 3, false), (129, 6, false), (125, 0, false)]),
    (70, 93, FS_OPEN, [(0, 88, false), (4, 93, false), (0, 95, false)]),
    (70, 176, FS_OPEN, [(0, 176, false), (0, 175, false), (0, 177, false)]),
    (74, 228, FS_OPEN, [(0, 226, false), (0, 235, false), (0, 223, false)]),
    (70, 0, FS_OPEN, [(137, 138, false), (139, 136, false), (135, 137, false)]),
    (85, 0, FS_OPEN, [(133, 134, false), (133, 134, false), (130, 130, false)]),
    (77, 0, FS_OPEN, [(172, 185, false), (169, 176, false), (172, 183, false)]),
    (82, 0, FS_CLOSED, [(0, 0, true), (0, 0, true), (0, 0, true)]),
];

fn slip_distance() {
    // The walk before Use: the least D_g of any bank path, and that path. It refuses nothing; every
    // shape is capped at its slip distance - 11, or - 7 with several turns (floor 35), which leaves
    // T_g wherever the bank check before issue #534 passed: the one-turn shapes near a slip at 35,
    // the C (66) at 55.
    let mut got = Vec::new();
    let mut hits = Vec::new();
    let mut p = [FsPt::default(); FS_BANK_PTS];
    let mut bank_s = FsSample::default();
    for (k, name) in CLASS_NAMES.iter().enumerate() {
        let mut g = rec(name, 90 + k as u32);
        let mut pumps = 0;
        let (slip, path) = fs_slip_distance(&g, &mut || pumps += 1);
        // the whole bank is walked, pumped every 64 paths, whatever it finds
        check!(pumps == (fs_bank_len() - 1) / FS_BANK_PUMP);
        // The equivalence that keeps format 1 lines as they were: a slip distance over
        // T_g + FS_BANK_PAD is exactly the bank check passing at T_g.
        let hit = fs_bank_hit(&g, g.thr, &mut none);
        check!((slip > g.thr + FS_BANK_PAD) == hit.is_none());
        hits.push(hit);
        if path != usize::MAX {
            let n = fs_bank_path(path, &mut p);
            fs_sample_of(&p[..n], &mut bank_s);
            check!(fs_gesture_distance(&g, &bank_s) == slip);
        } else {
            check!(slip == FS_SLIP_FAR);
        }
        g.slip = slip;
        eprintln!("  slip {name}: thr {} slip {slip} path {} cap {} hit {hit:?} pumps {pumps}", g.thr, path as i64, fs_cap(&g));
        got.push((slip, path, fs_cap(&g)));
        check!(fs_format_of(&g) == if hit.is_none() { FS_FORMAT } else { FS_FORMAT_SLIP });
    }
    check!(got == SLIP_DISTANCES);
    check!(hits == BANK_HITS);
    // the bank itself: 1764 paths, generated on the fly
    check!(fs_bank_len() == 1764);
    check!(fs_bank_path(0, &mut p) == 3);
    eprintln!("  bank path 0: {:?}", &p[..3]);
    check!(p[..3] == [FsPt { x: 0, y: 0 }, FsPt { x: 800, y: 0 }, FsPt { x: 3571, y: 1600 }]);
    check!(fs_bank_path(1619, &mut p) == 45);
    // the first hairpin: out 2000 along 0 degrees, round a tip 120 across, back 60% parallel
    check!(fs_bank_path(1620, &mut p) == 15);
    eprintln!("  bank path 1620: {:?}", &p[..15]);
    check!(p[1] == FsPt { x: 2000, y: 0 } && p[7] == FsPt { x: 2060, y: 60 });
    check!(p[13] == FsPt { x: 2000, y: 120 } && p[14] == FsPt { x: 800, y: 120 });
    check!(fs_bank_path(1763, &mut p) == 15);
    check!(fs_bank_path(1764, &mut p) == 0);
}
const M: usize = usize::MAX;
const SLIP_DISTANCES: [(i32, usize, i32); 12] = [
    (30, 941, 35),
    (34, 950, 35),
    (19, 960, 35),
    (16, 856, 35),
    (28, 937, 35),
    (38, 477, 35),
    (14, 1611, 35),
    (66, 1615, 55),
    (106, M, 70),
    (104, 1689, 85),
    (90, 1686, 77),
    (106, M, 82),
];
const BANK_HITS: [Option<usize>; 12] =
    [Some(761), Some(771), Some(42), Some(587), Some(669), Some(208), Some(1574), Some(1614), None, None, None, None];

fn match_one_turn() {
    // A V recorded (slip 30): a V drawn turned up to 12 degrees fires, with every turn tried.
    let mut g = rec("V", 90);
    g.slip = 30;
    check!(g.turn == 129 && fs_cap(&g) == FS_STRICT_T);
    let d = Draw::default();
    let mut got = Vec::new();
    for rot in [-12, -8, -4, 0, 4, 8, 12] {
        let s = ideal("V", &Draw { rot, ..d });
        let m = fs_match(&s, &[g], &mut none);
        let (cw, ccw, closed) = fs_turn_sig(&s);
        eprintln!("  V turned {rot}: {m:?} sig ({cw}, {ccw}, {closed})");
        got.push((rot, m.d1, cw.min(ccw), cw + ccw, m.fired.is_some()));
    }
    check!(got == V_TURNED);
    // The nearest slide of the bank is a V, and it fires: the trade the one-turn shapes make.
    let mut p = [FsPt::default(); FS_BANK_PTS];
    let mut s = FsSample::default();
    let n = fs_bank_path(941, &mut p);
    fs_sample_of(&p[..n], &mut s);
    let m = fs_match(&s, &[g], &mut none);
    eprintln!("  bank slide 941: {m:?}");
    check!(m.fired == Some(0) && m.d1 == 30);
    // A hairpin and an L are far from the V as clouds (past 130).
    let n = fs_bank_path(1620, &mut p);
    fs_sample_of(&p[..n], &mut s);
    let hp = fs_match(&s, &[g], &mut none);
    let l = fs_match(&ideal("L", &d), &[g], &mut none);
    eprintln!("  hairpin 1620: {hp:?}\n  L: {l:?}");
    check!(hp.fired.is_none() && hp.why == FsReason::NoMatch && hp.d1 == FS_FAR + 1);
    check!(l.fired.is_none() && l.why == FsReason::NoMatch && l.d1 == FS_FAR + 1);
    // The whole bank against the V: what fires (within 35 and one turn of about 129 degrees),
    // what is near as a cloud but not one such turn (Structure), and what is within T_g but past
    // the cap (Slip). The first Structure path is one turn too many or of another total.
    let (mut fired, mut structure, mut slip, mut first_structure) = (0, 0, 0, None);
    for i in 0..fs_bank_len() {
        let n = fs_bank_path(i, &mut p);
        fs_sample_of(&p[..n], &mut s);
        let m = fs_match(&s, &[g], &mut none);
        match m.why {
            FsReason::None => fired += 1,
            FsReason::Structure => {
                structure += 1;
                if first_structure.is_none() {
                    let (cw, ccw, closed) = fs_turn_sig(&s);
                    eprintln!("  bank path {i} against the V: {m:?} sig ({cw}, {ccw}, {closed})");
                    first_structure = Some((i, m.d1, cw, ccw));
                }
            }
            FsReason::Slip => slip += 1,
            _ => {}
        }
    }
    eprintln!("  the bank against the V: {fired} fire, {structure} Structure, {slip} Slip");
    check!((fired, structure, slip) == V_BANK && first_structure.is_none());
    // Near as a cloud but not this one turn: a V with a hook at its end (a reverse turn). And a V
    // drawn ever wider (a smaller total turn), up to the first that does not fire.
    let hooked = |hook: i32| {
        let pts = [FsPt { x: 0, y: 0 }, FsPt { x: 250, y: 500 }, FsPt { x: 500, y: 0 }, FsPt { x: 500 + hook, y: hook }];
        let mut s = FsSample::default();
        fs_sample_of(&pts, &mut s);
        s
    };
    let mut hooks = Vec::new();
    for hook in [0, 20, 40, 60] {
        let hs = hooked(hook);
        let m = fs_match(&hs, &[g], &mut none);
        let (cw, ccw, _) = fs_turn_sig(&hs);
        hooks.push((hook, m.d1, cw, ccw, m.why));
    }
    eprintln!("  hooked V (hook, d1, cw, ccw, why): {hooks:?}");
    check!(hooks == V_HOOKS);
    let mut wide = None;
    for aspect in 100..=220 {
        let ws = ideal("V", &Draw { aspect, ..d });
        let m = fs_match(&ws, &[g], &mut none);
        if m.why != FsReason::None {
            let (cw, ccw, _) = fs_turn_sig(&ws);
            eprintln!("  V at aspect {aspect}: {m:?} sig ({cw}, {ccw})");
            wide = Some((aspect, m.d1, cw + ccw, m.why));
            break;
        }
    }
    check!(wide == V_WIDE);
    // Within T_g but past the cap: Slip. The first V made narrower that reads so.
    let mut slip_at = None;
    for aspect in (40..=100).rev() {
        let m = fs_match(&ideal("V", &Draw { aspect, ..d }), &[g], &mut none);
        if m.why == FsReason::Slip {
            eprintln!("  V at aspect {aspect}: {m:?}");
            slip_at = Some((aspect, m.d1, m.cap, m.thr));
            break;
        }
    }
    check!(slip_at == V_SLIP);
}
const V_TURNED: [(i32, i32, i32, i32, bool); 7] = [
    (-12, 14, 0, 128, true),
    (-8, 17, 0, 127, true),
    (-4, 20, 0, 128, true),
    (0, 11, 0, 127, true),
    (4, 17, 0, 127, true),
    (8, 16, 0, 127, true),
    (12, 15, 0, 128, true),
];
const V_BANK: (i32, i32, i32) = (2, 0, 8);
/// A hook of 60 turns back 33 degrees, past the 25 a one-turn candidate may: Structure, though
/// as a cloud it is within the cap.
const V_HOOKS: [(i32, i32, i32, i32, FsReason); 4] =
    [(0, 11, 0, 127, FsReason::None), (20, 20, 8, 126, FsReason::None), (40, 32, 19, 124, FsReason::None), (60, 33, 33, 127, FsReason::Structure)];
/// A V drawn wider leaves the cap (Slip) while its turn is still within 30 of 129.
const V_WIDE: Option<(i32, i32, i32, FsReason)> = Some((112, 36, 121, FsReason::Slip));
const V_SLIP: Option<(i32, i32, i32, i32)> = Some((84, 37, 35, 82));

fn match_slip_cap() {
    // Shapes a slip comes near: the threshold capped at the slip distance - 7 for several turns
    // (FS_TURNS_PAD, issue #710), - 11 for one.
    let mut got = Vec::new();
    for (k, name) in ["question", "two", "star", "seven", "zigzag"].iter().enumerate() {
        let mut g = rec(name, 300 + k as u32);
        let (slip, path) = fs_slip_distance(&g, &mut none);
        g.slip = slip;
        eprintln!("  {name} ({}): thr {} slip {slip} path {} cap {} turn {} closure {}", 300 + k, g.thr, path as i64, fs_cap(&g), g.turn, g.closure);
        let mut p = [FsPt::default(); FS_BANK_PTS];
        let mut bs = FsSample::default();
        let n = fs_bank_path(path, &mut p);
        fs_sample_of(&p[..n], &mut bs);
        check!(fs_gesture_distance(&g, &bs) == slip);
        got.push((g.thr, slip, path, fs_cap(&g), g.turn > 0, g.closure));
    }
    check!(got == SLIP_CAPS);
    // A question mark: a draw between the cap and T_g is Slip, one under the cap fires, and the same
    // shape read from a format 1 line (slip not known) fires both, as before issue #534.
    let mut q = rec("question", 300);
    q.slip = SLIP_CAPS[0].1;
    let cap = fs_cap(&q);
    let mut far = q;
    far.slip = FS_SLIP_FAR;
    check!(fs_cap(&far) == far.thr);
    let mut r = Rng::new(310);
    let (mut slipped, mut fired) = (None, None);
    for k in 0..200u32 {
        let dv = vary_use(&mut r, k);
        let mut s = FsSample::default();
        if capture(&shape_frames("question", &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
            continue;
        }
        let m = fs_match(&s, &[q], &mut none);
        let mf = fs_match(&s, &[far], &mut none);
        if slipped.is_none() && m.why == FsReason::Slip {
            check!(m.d1 > cap && m.d1 <= m.thr && m.cap == cap);
            check!(mf.fired == Some(0) && mf.cap == mf.thr);
            slipped = Some((k, m.d1));
        }
        if fired.is_none() && m.fired == Some(0) {
            check!(m.d1 <= cap && mf.fired == Some(0));
            fired = Some((k, m.d1));
        }
    }
    eprintln!("  question: Slip at {slipped:?}, fired at {fired:?} (cap {cap})");
    check!(slipped == QUESTION_SLIP && fired == QUESTION_FIRED);
}
const SLIP_CAPS: [(i32, i32, usize, i32, bool, u8); 5] = [
    (70, 66, 738, 59, false, FS_OPEN),
    (86, 104, 1536, 86, false, FS_OPEN),
    (87, 83, 1130, 76, false, FS_CLOSED),
    (70, 43, 846, 35, true, FS_OPEN),
    (77, 83, 1125, 76, false, FS_OPEN),
];
const QUESTION_SLIP: Option<(u32, i32)> = Some((2, 60));
const QUESTION_FIRED: Option<(u32, i32)> = Some((0, 15));

fn closure_filter() {
    // A C is never compared with a circle, nor a circle with a C: each is the other's closure class.
    let circle = rec("circle", 101);
    let c = rec("C", 97);
    check!(circle.closure == FS_CLOSED && c.closure == FS_OPEN);
    let d = Draw::default();
    let (ic, io) = (ideal("C", &d), ideal("circle", &d));
    check!(fs_closure_of(&ic) == FS_OPEN && fs_closure_of(&io) == FS_CLOSED);
    let mc = fs_match(&ic, &[circle], &mut none);
    let mo = fs_match(&io, &[c], &mut none);
    // (the distances the matcher no longer measures, for the record)
    eprintln!("  C against the circle: D {} (thr {}); circle against the C: D {} (thr {})", fs_gesture_distance(&circle, &ic), circle.thr, fs_gesture_distance(&c, &io), c.thr);
    check!(mc.best == -1 && mc.fired.is_none() && mc.why == FsReason::NoMatch);
    check!(mo.best == -1 && mo.fired.is_none() && mo.why == FsReason::NoMatch);
    check!(fs_record_separation(&c, &[circle]) == FsSeparation::Clear);
    check!(fs_record_separation(&circle, &[c]) == FsSeparation::Clear);
    // the rule
    for g in [FS_OPEN, FS_CLOSED, FS_MIXED] {
        check!(fs_closure_meets(FS_NEAR, g));
    }
    for cand in [FS_OPEN, FS_CLOSED, FS_NEAR] {
        check!(fs_closure_meets(cand, FS_MIXED));
    }
    check!(!fs_closure_meets(FS_OPEN, FS_CLOSED) && !fs_closure_meets(FS_CLOSED, FS_OPEN));
    check!(fs_closure_meets(FS_OPEN, FS_OPEN) && fs_closure_meets(FS_CLOSED, FS_CLOSED));
    // The band: the ends a seventh of the diagonal apart are closed, a fifth near, more open. A
    // square drawn with a gap at its corner (the diagonal 255 x 1.414, so a seventh is 51.5 and a
    // fifth 72.1 in sample units).
    let mut classes = Vec::new();
    for gap in [0, 51, 52, 72, 73, 80] {
        let pts = [FsPt { x: gap, y: 0 }, FsPt { x: 255, y: 0 }, FsPt { x: 255, y: 255 }, FsPt { x: 0, y: 255 }, FsPt { x: 0, y: 0 }];
        let mut s = FsSample::default();
        fs_sample_of(&pts, &mut s);
        classes.push((gap, fs_closure_of(&s)));
    }
    eprintln!("  square with a gap: {classes:?}");
    check!(classes == SQUARE_GAPS);
    // a gesture whose recordings differ is mixed
    let mut g = FsGesture::default();
    fs_prepare(&mut g, &[circle.samples[0], c.samples[0]]);
    check!(g.closure == FS_MIXED);
}
const SQUARE_GAPS: [(i32, u8); 6] = [(0, FS_CLOSED), (51, FS_CLOSED), (52, FS_NEAR), (72, FS_NEAR), (73, FS_OPEN), (80, FS_OPEN)];

/// The bank check as it refused before issue #534, against 10 recordings of each shape (section 5's
/// results): the one-turn shapes are in reach of a slip in every recording; N, Z and the circle in
/// none. Each recording also holds the format 1 equivalence with its slip distance. Slow in the
/// debug run:
///   cargo test --release --test test_fingershape -- --ignored bank_acceptance
#[test]
#[ignore]
fn bank_acceptance() {
    let mut table = Vec::new();
    for name in ["V", "caret", "lt", "gt", "check", "L", "U", "C", "seven", "N", "Z", "S", "circle", "zigzag", "alpha", "square", "two", "spiral", "triangle", "M", "W", "e", "question", "star"] {
        let mut pass = 0;
        for k in 0..10u32 {
            let g = rec(name, 900 + 37 * k);
            let ok = fs_bank_hit(&g, g.thr, &mut none).is_none();
            // the format 1 equivalence (slip_distance), on every recording
            check!((fs_slip_distance(&g, &mut none).0 > g.thr + FS_BANK_PAD) == ok);
            pass += ok as usize;
        }
        table.push((name, pass));
    }
    eprintln!("passes of 10: {table:?}");
    check!(table == BANK_ACCEPTANCE);
    for &(name, pass) in &table {
        if ["V", "caret", "lt", "gt", "check", "L", "U", "C", "seven"].contains(&name) {
            check!(pass == 0);
        }
        if ["N", "Z", "circle"].contains(&name) {
            check!(pass == 10);
        }
    }
    done();
}
// (S, zigzag, alpha and the triangle pass less often than in the design's prototype, whose bank
// measured D_g with a shortcut and no pad: the exact D_g and the pad bring them within reach of
// a slip in some recordings; see FS_BANK_PAD)
const BANK_ACCEPTANCE: [(&str, usize); 24] = [
    ("V", 0),
    ("caret", 0),
    ("lt", 0),
    ("gt", 0),
    ("check", 0),
    ("L", 0),
    ("U", 0),
    ("C", 0),
    ("seven", 0),
    ("N", 10),
    ("Z", 10),
    ("S", 8),
    ("circle", 10),
    ("zigzag", 5),
    ("alpha", 6),
    ("square", 10),
    ("two", 10),
    ("spiral", 10),
    ("triangle", 5),
    ("M", 10),
    ("W", 10),
    ("e", 10),
    ("question", 0),
    ("star", 5),
];

fn record_consistent() {
    // A later sample within FS_CONSIST_MAX (75 since issue #534) of every earlier one is kept.
    check!(FS_CONSIST_MAX == 75);
    let z0 = ideal("Z", &Draw::default());
    let near = Draw { size_mm: 70, rot: 5, aspect: 92, shift: 16, ms: 641, jitter: 8, wobble: 32, cx: 988, cy: 1351, seed: 22, ..Draw::default() };
    let far = Draw { size_mm: 84, rot: -6, aspect: 91, shift: 47, ms: 670, jitter: 3, wobble: 21, cx: 838, cy: 1292, seed: 11, ..Draw::default() };
    let (mut a, mut b) = (FsSample::default(), FsSample::default());
    check!(capture(&shape_frames("Z", &near), 1000, FsMode::Record, &mut a) == FsLift::Shape);
    check!(capture(&shape_frames("Z", &far), 1000, FsMode::Record, &mut b) == FsLift::Shape);
    check!(fs_distance(&z0, &a) == 56);
    check!(fs_distance(&z0, &b) == 65);
    check!(fs_record_consistent(&a, &[z0]).is_ok());
    // (65 was "not like the first one" at the old limit of 60)
    check!(fs_record_consistent(&b, &[z0]).is_ok());
    // The edges: Z drawn narrower and wider, at 75 and just past it from the first
    let mut edges = Vec::new();
    for aspect in [72, 73, 74, 128, 130, 131, 132] {
        let c = ideal("Z", &Draw { aspect, ..Draw::default() });
        let d = fs_distance(&z0, &c);
        check!(fs_record_consistent(&c, &[z0]).is_ok() == (d <= FS_CONSIST_MAX));
        edges.push((aspect, d));
    }
    eprintln!("  Z stretched: {edges:?}");
    check!(edges == CONSIST_EDGES);
    // Being near sample 2 cannot rescue sample 3 when it is too far from sample 1. Test both
    // orders so consistency cannot depend on which earlier sample is checked first.
    let c = ideal("Z", &Draw { aspect: CONSIST_EDGES[1].0, ..Draw::default() });
    let c3 = ideal("Z", &Draw { aspect: CONSIST_FAR, ..Draw::default() });
    eprintln!("  Z at {CONSIST_FAR}%: {} from the first, {} from the {}% one", fs_distance(&z0, &c3), fs_distance(&c, &c3), CONSIST_EDGES[1].0);
    check!(fs_distance(&z0, &c3) > FS_CONSIST_MAX && fs_distance(&c, &c3) <= FS_CONSIST_MAX);
    check!(fs_record_consistent(&c3, &[z0]) == Err(FsReason::Inconsistent));
    check!(fs_record_consistent(&c3, &[z0, c]) == Err(FsReason::Inconsistent));
    check!(fs_record_consistent(&c3, &[c, z0]) == Err(FsReason::Inconsistent));
    check!(fs_record_consistent(&b, &[]).is_ok());
}
/// Z drawn at these aspects (%), and its distance from the upright Z: 75 is kept, 76 and more not.
const CONSIST_EDGES: [(i32, i32); 7] = [(72, 78), (73, 75), (74, 70), (128, 69), (130, 72), (131, 74), (132, 76)];
/// ...and one this narrow is past 75 from the upright Z but within 75 of the 73% one.
const CONSIST_FAR: i32 = 60;

fn record_separation() {
    let z_undo = rec("Z", 101);
    let z_redo = rec("Z", 102);
    let n = rec("N", 103);
    let s = rec("S", 104);
    let circle = rec("circle", 105);
    let e = rec("e", 106);
    // the same shape for another action: "That is the shape for Undo. Use moves it here."
    check!(fs_record_separation(&z_redo, &[n, z_undo]) == FsSeparation::SameAs(1));
    // An e is near a circle as a cloud (a loop with a bar), within the circle's own threshold, and
    // was refused as the circle's shape. It is open and the circle closed: the matcher never
    // compares one with the other's draws, so separation leaves them apart (issue #534).
    let sep = fs_record_separation(&e, &[n, s, circle]);
    eprintln!("  e against circle: {sep:?}, D {} thr {}, closure {} and {}", fs_gesture_distance(&circle, &e.samples[0]), circle.thr, e.closure, circle.closure);
    check!(fs_shape_distance(&e, &circle) <= circle.thr);
    check!(e.closure == FS_OPEN && circle.closure == FS_CLOSED && sep == FsSeparation::Clear);
    // An alpha after an N, 109 apart with thresholds 95 and 81: too close under the old pad of 20,
    // clear now (near is d < max(T_h, T_new)).
    let n2 = rec("N", 200);
    let alpha = rec("alpha", 204);
    let d = fs_shape_distance(&alpha, &n2);
    eprintln!("  alpha against N: D {d}, T_N {}, T_alpha {}", n2.thr, alpha.thr);
    check!((d, n2.thr, alpha.thr) == ALPHA_N);
    check!(fs_record_separation(&alpha, &[s, n2]) == FsSeparation::Clear);
    // The distance is taken both ways (each shape's samples turned against the other's), so it
    // is symmetric, and so is the verdict, and it is no more than either one-way measure.
    check!(fs_shape_distance(&n2, &alpha) == d);
    let mut one_way = 1000;
    for i in 0..3 {
        one_way = one_way.min(fs_gesture_distance(&n2, &alpha.samples[i]));
    }
    check!(d <= one_way);
    // Whatever two shapes and whichever is recorded first: Clear one way is Clear the other way.
    let mut pool = Vec::new();
    for (k, name) in ["N", "Z", "S", "circle", "alpha", "two", "M", "e", "triangle", "W", "spiral", "square"].iter().enumerate() {
        pool.push(rec(name, 200 + k as u32));
    }
    let mut asym = 0;
    for i in 0..pool.len() {
        for j in 0..i {
            let a = fs_record_separation(&pool[i], &pool[j..j + 1]) == FsSeparation::Clear;
            let b = fs_record_separation(&pool[j], &pool[i..i + 1]) == FsSeparation::Clear;
            if a != b {
                asym += 1;
            }
        }
    }
    check!(asym == 0);
    // A shape too close to one action is never saved by being another's: a Z for Redo that is
    // Undo's shape and too close to a third action's is refused, naming the third, whichever is
    // listed first. (Too close is within the new shape's threshold and past the other's, so the
    // new Z is one with a wide threshold, 90; the first recording of another shape that is too
    // close to it stands in for the third action.)
    let z_new = rec("Z", 201);
    let z_undo = rec("Z", ZIGZAG_UNDO);
    check!(z_new.thr == 90);
    let mut too_close = None;
    'search: for seed in 0..40u32 {
        for name in TOO_CLOSE_NAMES {
            let h = rec(name, 300 + seed);
            let dh = fs_shape_distance(&z_new, &h);
            if dh > h.thr && dh < h.thr.max(z_new.thr) {
                too_close = Some((seed, name, h));
                break 'search;
            }
        }
    }
    eprintln!("  a shape too close to the Z: {:?}", too_close.map(|t| (300 + t.0, t.1)));
    check!(too_close.map(|t| (t.0, t.1)) == TOO_CLOSE);
    let too_close = too_close.map(|t| (t.0, t.2));
    if let Some((seed, h)) = too_close {
        eprintln!("  that shape (seed {}): D {} T {} and {}; the Undo Z: D {} T {}", 300 + seed, fs_shape_distance(&z_new, &h), h.thr, z_new.thr, fs_shape_distance(&z_new, &z_undo), z_undo.thr);
        check!(fs_record_separation(&z_new, &[z_undo]) == FsSeparation::SameAs(0));
        check!(fs_record_separation(&z_new, &[h]) == FsSeparation::TooClose(0));
        check!(fs_record_separation(&z_new, &[z_undo, h]) == FsSeparation::TooClose(1));
        check!(fs_record_separation(&z_new, &[h, z_undo]) == FsSeparation::TooClose(0));
    }
    // The shape of two actions at once: moving it would leave it the other's, so too close.
    let z_new = rec("Z", 102);
    let z_undo = rec("Z", 101);
    let z_third = rec("Z", 103);
    check!(fs_shape_distance(&z_new, &z_third) <= z_third.thr);
    check!(matches!(fs_record_separation(&z_new, &[z_undo, z_third]), FsSeparation::TooClose(_)));
    // clear
    check!(fs_record_separation(&n, &[s, circle, z_undo]) == FsSeparation::Clear);
    check!(fs_record_separation(&n, &[]) == FsSeparation::Clear);
    // room for 32 shapes
    check!(fs_record_room(31).is_ok());
    check!(fs_record_room(32) == Err(FsReason::Full));
}
const ALPHA_N: (i32, i32, i32) = (109, 95, 81);
const TOO_CLOSE_NAMES: [&str; 6] = ["zigzag", "N", "two", "S", "W", "M"];
const TOO_CLOSE: Option<(u32, &str)> = Some((10, "two"));
const ZIGZAG_UNDO: u32 = 101;

// ---- the gestures.ini value (section 8) ----

/// The design's own example: a real Z from the prototype, 46 raw frames resampled to 32.
const DESIGN_Z: &str = "1607180331034c00660581079b0ab609d00cea04ec17d829cb3fba53a66592777c86689855ab44bf34d41ee312f62cf447f362f57cf995ffb0fdc7fae0fbedf7";

fn codec() {
    // Format 1: a shape no slip comes near (slip over T_g + 10, or not known).
    let g = rec("Z", 5);
    check!(g.slip == FS_SLIP_FAR && fs_format_of(&g) == FS_FORMAT);
    let mut buf = [0u8; FS_VALUE_MAX];
    let mut v = fs_encode(&g, &mut buf).unwrap().to_string();
    check!(v.len() == 3 + 3 * 129 && v.len() + 4 == FS_VALUE_MAX);
    check!(v.starts_with("1,3,"));
    let mut out = [FsSample::default(); 3];
    check!(fs_decode(&v, &mut out) == Ok((3, FS_SLIP_FAR)));
    check!(out == g.samples);
    // byte for byte what the format 1 writer before issue #534 wrote: "1,N" and the hex samples
    let mut old = String::from("1,3");
    for smp in &g.samples {
        old.push(',');
        for b in smp.xy {
            old.push_str(&format!("{b:02x}"));
        }
    }
    check!(v == old);
    // Only what the reader takes back is written: 2 or 3 samples, none degenerate, a slip in range.
    let flat = FsSample::default();
    let prep = |ss: &[FsSample]| {
        let mut x = FsGesture::default();
        fs_prepare(&mut x, ss);
        x
    };
    check!(fs_encode(&prep(&[]), &mut buf) == Err(FsCodec::Malformed));
    check!(fs_encode(&prep(&g.samples[..1]), &mut buf) == Err(FsCodec::Malformed));
    check!(fs_encode(&prep(&[g.samples[0], flat]), &mut buf) == Err(FsCodec::Malformed));
    check!(fs_encode(&prep(&[flat, flat, flat]), &mut buf) == Err(FsCodec::Malformed));
    let mut bad_n = g;
    bad_n.n = 4;
    check!(fs_encode(&bad_n, &mut buf) == Err(FsCodec::Malformed));
    for slip in [-1, FS_SLIP_FAR + 1] {
        let mut x = g;
        x.slip = slip;
        check!(fs_encode(&x, &mut buf) == Err(FsCodec::Malformed));
    }
    // a decoded shape is the very shape: it matches with the same score
    let mut g2 = FsGesture::default();
    fs_prepare(&mut g2, &out);
    check!(g2.spread == g.spread && g2.thr == g.thr && g2.ratio == g.ratio && g2.turn == g.turn && g2.closure == g.closure);
    // case
    check!(fs_decode(&v.to_ascii_uppercase(), &mut out) == Ok((3, FS_SLIP_FAR)));
    check!(out == g.samples);
    // two samples
    v = fs_encode(&prep(&g.samples[..2]), &mut buf).unwrap().to_string();
    check!(v.len() == 3 + 2 * 129);
    check!(fs_decode(&v, &mut out) == Ok((2, FS_SLIP_FAR)));
    check!(out[..2] == g.samples[..2]);
    let h0 = v.split(',').nth(2).unwrap().to_string();
    // Format 2: a shape a slip comes within T_g + 10 of carries its slip distance.
    let mut vg = rec("V", 90);
    vg.slip = 30;
    check!(fs_format_of(&vg) == FS_FORMAT_SLIP);
    let v2 = fs_encode(&vg, &mut buf).unwrap().to_string();
    check!(v2.starts_with("2,3,30,") && v2.len() == 3 + 3 + 3 * 129);
    check!(fs_decode(&v2, &mut out) == Ok((3, 30)));
    check!(out == vg.samples);
    // a Z with slip 104 (T_g 85): format 1, byte for byte as before
    let mut zg = rec("Z", 99);
    zg.slip = 104;
    check!(zg.thr == 85 && fs_format_of(&zg) == FS_FORMAT);
    let v1 = fs_encode(&zg, &mut buf).unwrap().to_string();
    check!(v1.starts_with("1,3,") && fs_decode(&v1, &mut out) == Ok((3, FS_SLIP_FAR)));
    // at the edge: slip T_g + 10 is format 2, T_g + 11 format 1
    zg.slip = zg.thr + FS_BANK_PAD;
    check!(fs_encode(&zg, &mut buf).unwrap().starts_with("2,3,95,"));
    zg.slip = zg.thr + FS_BANK_PAD + 1;
    check!(fs_encode(&zg, &mut buf).unwrap().starts_with("1,3,"));
    // the longest value: three digits of slip
    let mut big = vg;
    big.thr = FS_T_MAX;
    big.slip = 100;
    check!(fs_encode(&big, &mut buf).unwrap().len() == FS_VALUE_MAX);
    big.slip = 0;
    check!(fs_encode(&big, &mut buf).unwrap().starts_with("2,3,0,"));
    // SLIP is 1-3 digits, at most 106
    for (field, want) in [
        ("0", Ok((2, 0))),
        ("106", Ok((2, FS_SLIP_FAR))),
        ("030", Ok((2, 30))),
        ("107", Err(FsCodec::Malformed)),
        ("-1", Err(FsCodec::Malformed)),
        ("", Err(FsCodec::Malformed)),
        ("1000", Err(FsCodec::Malformed)),
        ("3a", Err(FsCodec::Malformed)),
        (" 3", Err(FsCodec::Malformed)),
    ] {
        let line = format!("2,2,{field},{h0},{h0}");
        let got = fs_decode(&line, &mut out);
        if got != want {
            eprintln!("  SLIP {field:?}: {got:?}");
        }
        check!(got == want);
    }
    // a format 2 value missing its slip field, or with one sample too many
    check!(fs_decode(&format!("2,2,{h0},{h0}"), &mut out) == Err(FsCodec::Malformed));
    check!(fs_decode(&format!("2,2,30,{h0},{h0},{h0}"), &mut out) == Err(FsCodec::Malformed));
    // malformed: count, hex, length, extra or missing fields, a degenerate sample
    for bad in [
        format!("1,1,{h0}"),
        format!("1,4,{h0},{h0},{h0},{h0}"),
        format!("1,2,{h0}"),
        format!("1,2,{h0},{h0},{h0}"),
        format!("1,2,{h0},{}", &h0[..127]),
        format!("1,2,{h0},{}g", &h0[..127]),
        format!("1,2,{h0},{}", "80".repeat(64)),
        format!("1,2,{h0}, {}", &h0[1..]),
        format!("0,2,{h0},{h0}"),
        format!("x,2,{h0},{h0}"),
        // (a format 1 value with a slip field reads as a sample of 2 hex digits)
        format!("1,2,30,{h0},{h0}"),
        String::new(),
        "1".into(),
        "2".into(),
    ] {
        check!(fs_decode(&bad, &mut out) == Err(FsCodec::Malformed));
    }
    // another format: carried
    check!(fs_decode("3,whatever,the,newer,one,writes", &mut out) == Err(FsCodec::Newer));
    check!(fs_decode("17", &mut out) == Err(FsCodec::Newer));
    // the design's example decodes and is a Z to our Z gesture
    let d = format!("1,2,{DESIGN_Z},{DESIGN_Z}");
    check!(fs_decode(&d, &mut out) == Ok((2, FS_SLIP_FAR)));
    check!(fs_gesture_distance(&g, &out[0]) == 30);
    check!(fs_match(&out[0], &[g], &mut none).fired == Some(0));
}

/// Format 1 lines (every shape recorded before issue #534) fire as they did: with the slip not
/// known the cap is T_g, so for a shape that is not one turn the matcher is the old one (the
/// threshold, the margin, the ratio guard and the open single-turn guard) apart from the closure
/// classes, which only ever take a fire away. The old decision is rebuilt here from its parts.
fn format1_fires_as_before() {
    let mut r = Rng::new(820);
    let (mut same, mut filtered, mut fired) = (0, 0, 0);
    for (k, name) in ["Z", "N", "S", "circle", "alpha", "M", "W", "e", "square", "triangle"].iter().enumerate() {
        let g = rec(name, 800 + k as u32);
        check!(g.slip == FS_SLIP_FAR && g.turn == 0 && fs_cap(&g) == g.thr);
        for j in 0..60u32 {
            let dv = vary_use(&mut r, j);
            // its own shape, and the other shapes and slips around it
            let fr = match j % 3 {
                0 => shape_frames(name, &dv),
                1 => shape_frames(SHAPES[j as usize % SHAPES.len()], &dv),
                _ => frames_of(&place(&slip_path(SLIPS[j as usize % SLIPS.len()], &mut r), false, &dv), &dv),
            };
            let mut s = FsSample::default();
            if capture(&fr, 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                continue;
            }
            let m = fs_match(&s, &[g], &mut none);
            let d1 = fs_gesture_distance(&g, &s).min(FS_FAR + 1);
            let mut old = fs_decide(d1, g.thr, FS_FAR + 1, fs_ratio(&s), g.ratio);
            if old == FsReason::None && fs_open_single_turn(&s) {
                old = FsReason::Structure;
            }
            if fs_closure_meets(fs_closure_of(&s), g.closure) {
                check!(m.why == old && m.d1 == d1 && m.cap == g.thr);
                same += 1;
                fired += (old == FsReason::None) as i32;
            } else {
                check!(m.fired.is_none() && m.best == -1);
                filtered += 1;
            }
        }
    }
    eprintln!("  format 1: {same} draws decided as before ({fired} fired), {filtered} of the other closure class not compared");
    check!((same, fired, filtered) == FORMAT1_DRAWS);
}
const FORMAT1_DRAWS: (i32, i32, i32) = (413, 196, 110);

/// A noisy returning hairpin used to match S as an unordered cloud. Its endpoint gap and
/// one-way signed turns must keep it out even when its cloud distance is within the S threshold.
fn near_closed_hairpin_is_not_an_s() {
    let sample = FsSample { xy: [120,0,125,11,128,27,132,44,138,60,140,76,142,93,147,109,
        149,126,153,143,156,159,158,176,162,192,165,209,167,226,169,243,157,254,143,255,
        129,247,124,231,120,214,116,198,112,181,109,165,106,148,101,132,99,115,94,99,
        92,82,89,66,85,50,89,34] };
    let g = rec("S", 202);
    let m = fs_match(&sample, &[g], &mut none);
    check!(m.d1 <= m.thr && m.fired.is_none() && m.why == FsReason::Structure);
}

/// A shape drawn the way rec draws a named one, from a path in the synth's 0-1000 box: three
/// recording-like draws through the real capture and gates (each must be a shape), then fs_prepare.
fn rec_path(path: &[(i32, i32)], seed: u32) -> FsGesture {
    let mut r = Rng::new(seed);
    let mut ss = Vec::new();
    for k in 0..3 {
        let dv = vary_record(&mut r, seed * 10 + k);
        let mut s = FsSample::default();
        let l = capture(&frames_of(&place(path, false, &dv), &dv), 1000, FsMode::Record, &mut s);
        check!(l == FsLift::Shape);
        ss.push(s);
    }
    let mut g = FsGesture::default();
    fs_prepare(&mut g, &ss);
    g
}

/// An arc of `sweep` degrees round the box's centre, a point every 5 degrees.
fn arc_path(sweep: i32) -> Vec<(i32, i32)> {
    (0..=sweep / 5)
        .map(|k| (500 + 500 * fs_cos_q14(5 * k) / 16384, 500 + 500 * fs_sin_q14(5 * k) / 16384))
        .collect()
}

/// One-turn shapes that turn near an end of the path: a line with a foot a sixth as long, an L
/// whose foot is 30% of its leg, a check mark whose first stroke is a quarter of its second, a line
/// ending in a rounded quarter turn. A swipe that hooks as the finger lifts draws each of them.
const HOOK_PATHS: [(&str, &[(i32, i32)]); 4] = [
    ("foot", &[(0, 0), (0, 1000), (170, 1000)]),
    ("short L", &[(0, 0), (0, 1000), (300, 1000)]),
    ("short check", &[(0, 750), (200, 1000), (1000, 0)]),
    ("round hook", &[(0, 1000), (0, 250), (17, 158), (73, 73), (158, 17), (250, 0)]),
];

fn hook() {
    // Where an ideal shape turns (per mille of the path from the nearer end), and its six-chord
    // total: a V at the middle, a check mark at about 370, a hook near an end.
    let d = Draw::default();
    let mut ideals = Vec::new();
    for name in ["V", "caret", "check", "L", "U", "C", "seven", "Z", "circle"] {
        let s = ideal(name, &d);
        ideals.push((fs_turn_place(&s), fs_one_turn(&s, FS_ONE_TURN_REC_REV)));
    }
    for (_, path) in HOOK_PATHS {
        let pts: Vec<FsPt> = place(path, false, &d).iter().map(|&(x, y)| FsPt { x, y }).collect();
        let mut s = FsSample::default();
        fs_sample_of(&pts, &mut s);
        ideals.push((fs_turn_place(&s), fs_one_turn(&s, FS_ONE_TURN_REC_REV)));
    }
    eprintln!("  ideal (place, one turn): {ideals:?}");
    check!(ideals == HOOK_IDEALS);
    // Recorded: the one-turn shapes of the record card's tests are no hooks, the hook paths are.
    let mut got = Vec::new();
    for (k, name) in CLASS_NAMES[..8].iter().chain(["seven"].iter()).enumerate() {
        let g = rec(name, 90 + k as u32);
        let places: Vec<i32> = g.samples[..g.n].iter().map(fs_turn_place).collect();
        eprintln!("  {name}: turn {} places {places:?} hook {}", g.turn, fs_hook(&g));
        got.push((g.turn, fs_hook(&g)));
    }
    for (k, (name, path)) in HOOK_PATHS.iter().enumerate() {
        let g = rec_path(path, 120 + k as u32);
        let places: Vec<i32> = g.samples[..g.n].iter().map(fs_turn_place).collect();
        eprintln!("  {name}: turn {} places {places:?} hook {}", g.turn, fs_hook(&g));
        got.push((g.turn, fs_hook(&g)));
    }
    check!(got == HOOK_RECORDED);
    // Not one turn, or one turn of 120 or more: never a hook, wherever it turns.
    check!(!fs_hook(&rec("Z", 99)) && !fs_hook(&rec("circle", 101)));
    let mut wide = rec_path(HOOK_PATHS[0].1, 120);
    wide.turn = FS_HOOK_TURN;
    check!(!fs_hook(&wide));
    // The swipes of the slip corpus that the gates pass as one turn are hooks: the refused region
    // is where the swipe draws. Each read as a one-sample gesture, as the card's first sample is.
    let mut r = Rng::new(77);
    let (mut one, mut hooks) = (0, 0);
    for k in 0..200u32 {
        let path = slip_path("swipe", &mut r);
        let mut dv = vary_use(&mut r, 1000 + k);
        dv.rot = r.range(0, 359);
        dv.ms = r.range(250, 900) as u32;
        let mut s = FsSample::default();
        if capture(&frames_of(&place(&path, false, &dv), &dv), 1000, FsMode::Record, &mut s) != FsLift::Shape {
            continue;
        }
        let mut g = FsGesture::default();
        fs_prepare(&mut g, &[s]);
        if g.turn > 0 {
            one += 1;
            hooks += fs_hook(&g) as i32;
        }
    }
    eprintln!("  swipes past the record gates, one turn: {one}, hooks: {hooks}");
    check!((one, hooks) == SWIPE_HOOKS);
}
const HOOK_IDEALS: [(i32, Option<i32>); 13] = [
    (493, Some(127)),
    (493, Some(127)),
    (347, Some(108)),
    (394, Some(90)),
    (485, Some(174)),
    (493, Some(222)),
    (485, Some(123)),
    (319, None),
    (493, None),
    (136, Some(71)),
    (229, Some(90)),
    (234, Some(103)),
    (211, Some(64)),
];
const HOOK_RECORDED: [(i32, bool); 13] = [
    (129, false),
    (127, false),
    (111, false),
    (128, false),
    (129, false),
    (93, false),
    (176, false),
    (228, false),
    (124, false),
    (85, true),
    (91, true),
    (102, true),
    (67, true),
];
const SWIPE_HOOKS: (i32, i32) = (44, 37);

/// The slip corpus against each one-turn shape alone (the record card's test recordings, their slip
/// distances measured) and against the hooks, had they been kept: per kind, (past the gates,
/// fired). The one-turn shapes near a slip fire for some slides and palm drifts (the trade issue
/// #534 makes); none fires for a swipe, a thumb arc or a scrub. The hooks fire for swipes and thumb
/// arcs, which is why the card refuses them.
fn one_turn_slips(per_kind: u32) -> Vec<(&'static str, Vec<(&'static str, u32, u32)>)> {
    let mut out = Vec::new();
    for (k, name) in CLASS_NAMES[..8].iter().enumerate() {
        let mut g = rec(name, 90 + k as u32);
        g.slip = fs_slip_distance(&g, &mut none).0;
        check!(!fs_hook(&g));
        out.push((*name, slip_fires(&[g], per_kind, &mut Rng::new(302))));
    }
    for (k, (name, path)) in HOOK_PATHS.iter().enumerate() {
        let mut g = rec_path(path, 120 + k as u32);
        g.slip = fs_slip_distance(&g, &mut none).0;
        check!(fs_hook(&g));
        out.push((*name, slip_fires(&[g], per_kind, &mut Rng::new(302))));
    }
    out
}

/// The gates of one_turn_slips. Swipes, thumb arcs and scrubs (the strokes of scrolling) fire a
/// one-turn shape the card keeps at most once per 1000, and (with enough slips to tell, `full`)
/// every hook it refuses at least 10 times per 1000. Slides, hairpins and palm drifts fire a kept
/// one-turn shape at most 10 times per 1000 of each: the trade issue #534 makes (a deliberate V
/// and a slip that turns once like it are one shape), measured at up to 6.5 per 1000 drifts (a U).
fn one_turn_slip_gates(runs: &[(&'static str, Vec<(&'static str, u32, u32)>)], full: bool) {
    for (name, kinds) in runs {
        let quick = kinds.iter().filter(|(k, _, _)| matches!(*k, "swipe" | "thumbarc" | "scrub"));
        let (n, fired) = quick.fold((0, 0), |(n, f), (_, kn, kf)| (n + kn, f + kf));
        if HOOK_PATHS.iter().any(|(h, _)| h == name) {
            check!(fired * 1000 >= 10 * n || !full);
        } else {
            check!(fired * 1000 <= n);
            for &(kind, kn, kf) in kinds {
                if matches!(kind, "slide" | "hairpin" | "drift") {
                    check!(kf * 1000 <= 10 * kn);
                }
            }
        }
    }
}

fn corpus_one_turn() {
    // Reduced to what a debug test run affords; corpus_one_turn_full runs 12,000 per kind.
    let runs = one_turn_slips(150);
    for (name, kinds) in &runs {
        eprintln!("  {name}: {kinds:?}");
    }
    let fired: Vec<(&str, [u32; 7])> = runs.iter().map(|(n, k)| (*n, core::array::from_fn(|i| k[i].2))).collect();
    check!(fired == CORPUS_ONE_TURN);
    one_turn_slip_gates(&runs, false);
}
const CORPUS_ONE_TURN: [(&str, [u32; 7]); 12] = [
    ("V", [0; 7]),
    ("caret", [0; 7]),
    ("check", [0; 7]),
    ("lt", [0; 7]),
    ("gt", [0; 7]),
    ("L", [0, 0, 1, 0, 0, 0, 0]),
    ("U", [0; 7]),
    ("C", [0; 7]),
    ("foot", [2, 0, 1, 0, 0, 0, 0]),
    ("short L", [0, 0, 2, 0, 0, 0, 0]),
    ("short check", [6, 0, 0, 0, 0, 0, 0]),
    ("round hook", [4, 3, 1, 0, 2, 0, 0]),
];

/// one_turn_slips at the design's 12,000 slips per kind. Too slow for the debug run:
///   cargo test --release --test test_fingershape -- --ignored corpus_one_turn_full
#[test]
#[ignore]
fn corpus_one_turn_full() {
    let runs = one_turn_slips(12_000);
    eprintln!();
    for (name, kinds) in &runs {
        eprintln!("{name}: {kinds:?}");
    }
    let fired: Vec<(&str, [u32; 7])> = runs.iter().map(|(n, k)| (*n, core::array::from_fn(|i| k[i].2))).collect();
    check!(fired == CORPUS_ONE_TURN_FULL);
    one_turn_slip_gates(&runs, true);
    done();
}
/// (past the gates, of 12,000: swipe 3321, thumb arc 5913, slide 9488, hairpin 11673, drift 6727,
/// scrub 185, scribble 11253)
const CORPUS_ONE_TURN_FULL: [(&str, [u32; 7]); 12] = [
    ("V", [0, 0, 8, 0, 0, 0, 1]),
    ("caret", [0, 0, 3, 0, 0, 0, 0]),
    ("check", [1, 0, 36, 0, 0, 0, 0]),
    ("lt", [0, 0, 6, 0, 0, 0, 0]),
    ("gt", [0, 0, 8, 0, 0, 0, 0]),
    ("L", [0, 0, 24, 0, 2, 0, 0]),
    ("U", [0, 0, 0, 0, 44, 0, 0]),
    ("C", [0, 0, 0, 0, 4, 0, 0]),
    ("foot", [196, 2, 61, 0, 16, 0, 0]),
    ("short L", [122, 0, 72, 0, 13, 0, 0]),
    ("short check", [124, 1, 49, 0, 5, 0, 1]),
    ("round hook", [133, 439, 109, 0, 152, 0, 0]),
];

fn closure_band() {
    // A recorded sample whose ends are within a quarter of its diagonal makes its shape mixed: an
    // arc of 335 degrees (ends under a fifth apart, open as a candidate) is compared with a
    // circle at recording and at runtime. An arc of 300 (ends about a third apart) stays open.
    let a335 = rec_path(&arc_path(335), 140);
    let a300 = rec_path(&arc_path(300), 141);
    let circle = rec("circle", 101);
    let classes: Vec<Vec<u8>> = [a335, a300].iter().map(|g| g.samples[..g.n].iter().map(fs_closure_of).collect()).collect();
    eprintln!("  arc 335: closure {} samples {:?}; arc 300: closure {} samples {:?}", a335.closure, classes[0], a300.closure, classes[1]);
    check!(a335.closure == FS_MIXED && a300.closure == FS_OPEN && circle.closure == FS_CLOSED);
    check!(classes == ARC_SAMPLE_CLASSES);
    // At recording it is the circle's shape, either way round; as an open shape (before) the pair
    // was never compared.
    let sep = (fs_record_separation(&a335, &[circle]), fs_record_separation(&circle, &[a335]));
    let mut open = a335;
    open.closure = FS_OPEN;
    let before = (fs_record_separation(&open, &[circle]), fs_record_separation(&circle, &[open]));
    eprintln!("  arc 335 and the circle: {sep:?} (as an open shape: {before:?})");
    check!(sep == ARC_SEPARATION && before == (FsSeparation::Clear, FsSeparation::Clear));
    // Kept anyway (a file written by hand): draws of the arc that close meet both, and the margin
    // decides; as an open shape they met only the circle and fired its action.
    let mut r = Rng::new(31);
    let (mut n, mut wrong, mut wrong_before) = (0, 0, 0);
    for k in 0..200u32 {
        let dv = vary_use(&mut r, k);
        let mut s = FsSample::default();
        if capture(&frames_of(&place(&arc_path(335), false, &dv), &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
            continue;
        }
        n += 1;
        wrong += (fs_match(&s, &[circle, a335], &mut none).fired == Some(0)) as i32;
        wrong_before += (fs_match(&s, &[circle, open], &mut none).fired == Some(0)) as i32;
    }
    eprintln!("  arc 335 draws: {n}, the circle's action fired {wrong} (as an open shape: {wrong_before})");
    check!((n, wrong, wrong_before) == ARC_WRONG);
}
const ARC_SAMPLE_CLASSES: [[u8; 3]; 2] = [[FS_NEAR; 3], [FS_OPEN; 3]];
const ARC_SEPARATION: (FsSeparation, FsSeparation) = (FsSeparation::SameAs(0), FsSeparation::SameAs(0));
const ARC_WRONG: (i32, i32, i32) = (200, 0, 77);

fn one_turn_with_hooks() {
    // A one-turn shape recorded with a small lift hook (2-4.5 mm at 90 degrees) on its samples:
    // their reverse turn is 13 to 25 degrees, within a candidate's limit. Read as one turn, its
    // clean draws fire; read as not one turn (the recording limit was 12 before), the open
    // single-turn guard refused them as Structure.
    let mut got = Vec::new();
    for (k, name) in ["V", "L", "check", "caret"].iter().enumerate() {
        for seed in 0..6u32 {
            let mut r = Rng::new(3000 + 10 * k as u32 + seed);
            let mut ss = Vec::new();
            for j in 0..3u32 {
                let mut dv = vary_record(&mut r, seed * 10 + j);
                dv.hook = 20 + 5 * seed as i32;
                dv.hook_turn = if seed % 2 == 0 { 90 } else { -90 };
                let mut s = FsSample::default();
                check!(capture(&shape_frames(name, &dv), 1000, FsMode::Record, &mut s) == FsLift::Shape);
                ss.push(s);
            }
            let reverse: Vec<i32> = ss.iter().map(|s| fs_turn_sig(s).0.min(fs_turn_sig(s).1)).collect();
            if reverse.iter().filter(|&&v| v > 12).count() < 2 {
                continue;
            }
            // (a recording the limit of 12 read as not one turn)
            let mut g = FsGesture::default();
            fs_prepare(&mut g, &ss);
            g.slip = fs_slip_distance(&g, &mut none).0;
            let mut old = g;
            old.turn = 0;
            let mut r2 = Rng::new(4000 + seed);
            let (mut n, mut fired, mut fired_before) = (0, 0, 0);
            for j in 0..40u32 {
                let dv = vary_record(&mut r2, j);
                let mut s = FsSample::default();
                if capture(&shape_frames(name, &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                    continue;
                }
                n += 1;
                fired += fs_match(&s, &[g], &mut none).fired.is_some() as i32;
                fired_before += fs_match(&s, &[old], &mut none).fired.is_some() as i32;
            }
            eprintln!("  {name} seed {seed}: reverse {reverse:?} turn {} clean draws {n}: fired {fired} (read as not one turn: {fired_before})", g.turn);
            check!(g.turn > 0);
            got.push((*name, seed, n, fired, fired_before));
        }
    }
    check!(got == HOOKED_RECORDINGS);
}
const HOOKED_RECORDINGS: [(&str, u32, i32, i32, i32); 6] =
    [("V", 4, 40, 38, 1), ("L", 2, 40, 40, 3), ("L", 4, 40, 40, 4), ("check", 4, 40, 40, 6), ("caret", 3, 40, 39, 0), ("caret", 5, 40, 35, 3)];

fn format1_one_turn() {
    // A one-turn shape the record card accepted before issue #534 (no slip within T_g + 10: a
    // bracket, an arc of 300 degrees) is written as format 1 and read back with the slip not known.
    // It keeps T_g, as every format 1 line does, and fires for a one-turn draw of about its total
    // turn (before, the open single-turn guard refused most of its own draws).
    let mut got = Vec::new();
    let bracket = [(0, 0), (1000, 0), (1000, 1000), (0, 1000)];
    for (k, path) in [bracket.to_vec(), arc_path(300)].iter().enumerate() {
        let mut g = rec_path(path, 150 + k as u32);
        let (slip, _) = fs_slip_distance(&g, &mut none);
        check!(fs_bank_hit(&g, g.thr, &mut none).is_none() && slip > g.thr + FS_BANK_PAD);
        g.slip = slip;
        check!(fs_format_of(&g) == FS_FORMAT);
        let mut buf = [0u8; FS_VALUE_MAX];
        let mut out = [FsSample::default(); FS_SAMPLES_MAX];
        let (n, read) = fs_decode(fs_encode(&g, &mut buf).unwrap(), &mut out).unwrap();
        let mut f1 = FsGesture::default();
        fs_prepare(&mut f1, &out[..n]);
        f1.slip = read;
        check!(f1.turn > 0 && f1.slip == FS_SLIP_FAR && fs_cap(&f1) == f1.thr);
        let mut r = Rng::new(160 + k as u32);
        let (mut draws, mut fired, mut fired_before) = (0, 0, 0);
        for j in 0..60u32 {
            let dv = vary_use(&mut r, j);
            let mut s = FsSample::default();
            if capture(&frames_of(&place(path, false, &dv), &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                continue;
            }
            draws += 1;
            let m = fs_match(&s, &[f1], &mut none);
            check!(m.why != FsReason::Slip);
            fired += m.fired.is_some() as i32;
            // the decision before issue #534
            let d1 = fs_gesture_distance(&f1, &s).min(FS_FAR + 1);
            let mut old = fs_decide(d1, f1.thr, FS_FAR + 1, fs_ratio(&s), f1.ratio);
            if old == FsReason::None && fs_open_single_turn(&s) {
                old = FsReason::Structure;
            }
            fired_before += (old == FsReason::None) as i32;
        }
        eprintln!("  format 1 one turn {k}: thr {} turn {} slip {slip}; draws {draws}: fired {fired} (before: {fired_before})", f1.thr, f1.turn);
        got.push((f1.thr, f1.turn, draws, fired, fired_before));
    }
    check!(got == FORMAT1_ONE_TURN);
}
const FORMAT1_ONE_TURN: [(i32, i32, i32, i32, i32); 2] = [(73, 179, 60, 55, 7), (70, 254, 60, 54, 12)];

// ---- pairs: a shape and its mirror image, or itself drawn the other way (issue #602) ----

fn winding_and_hand() {
    let d = Draw::default();
    let w = |name: &str, d: Draw| fs_winding(&ideal(name, &d));
    // positive clockwise on the screen; a mirror image or a backward draw turns the other way
    let got = [
        w("circle", d),
        w("circle", Draw { reverse: true, ..d }),
        w("circle", Draw { shift: 40, ..d }),
        w("spiral", d),
        w("spiral", Draw { aspect: -100, ..d }),
        w("spiral", Draw { reverse: true, ..d }),
        w("spiral", Draw { aspect: -100, reverse: true, ..d }),
        w("V", d),
        w("C", d),
        w("Z", d),
        w("S", d),
        w("N", d),
    ];
    eprintln!("  windings {got:?}");
    check!(got == WINDINGS);
    let h = |name: &str, d: Draw| fs_hand(&ideal(name, &d));
    check!(h("spiral", d) == 1 && h("spiral", Draw { aspect: -100, ..d }) == -1);
    check!(h("V", d) == -1 && h("V", Draw { reverse: true, ..d }) == 1);
    check!(h("Z", d) == 0 && h("S", d) == 0 && h("N", d) == 0);
    // a recorded shape has a hand when every sample turns the same way
    check!(rec("spiral", 7).hand == 1 && rec_drawn("spiral", 8, true, false).hand == -1);
    check!(rec("Z", 9).hand == 0);
    let (cw, ccw) = (ideal("circle", &d), ideal("circle", &Draw { reverse: true, ..d }));
    let mut g = FsGesture::default();
    fs_prepare(&mut g, &[cw, cw, cw]);
    check!(g.hand == 1 && g.pair.is_none());
    fs_prepare(&mut g, &[cw, ccw, cw]);
    check!(g.hand == 0);
}
const WINDINGS: [i32; 12] = [315, -315, 315, 602, -602, -602, 602, -128, -235, 0, 0, 0];

fn pairs() {
    let d = Draw::default();
    // The owner's case: a spiral for Undo, its mirror image for Redo. The mirror's cloud is near
    // the spiral's, within both thresholds: before, separation answered "That is the shape for
    // Undo".
    let undo = rec("spiral", 7);
    let redo = rec_drawn("spiral", 8, true, false);
    let dp = fs_shape_distance(&undo, &redo);
    eprintln!("  spiral and its mirror: D {dp}, thr {} and {}", undo.thr, redo.thr);
    check!((dp, undo.thr, redo.thr) == SPIRAL_PAIR);
    check!(dp < undo.thr.max(redo.thr));
    check!(fs_record_separation(&redo, &[undo]) == FsSeparation::Clear);
    check!(fs_pair_distance(&undo, &redo) == Some(dp) && fs_pair_distance(&redo, &undo) == Some(dp));
    // the spiral again, turning Undo's way, is still Undo's shape
    check!(fs_record_separation(&rec("spiral", 9), &[undo]) == FsSeparation::SameAs(0));
    // and the mirror drawn backward turns Undo's way too: its cloud is near, so it is Undo's
    check!(fs_record_separation(&rec_drawn("spiral", 10, true, true), &[undo]) == FsSeparation::SameAs(0));
    // A pair is the set's: fs_prepare leaves it unknown, fs_pair_all finds it.
    let mut bank = [undo, redo];
    check!(bank[0].pair.is_none() && bank[1].pair.is_none());
    fs_pair_all(&mut bank);
    check!(bank[0].pair == Some(dp) && bank[1].pair == Some(dp));
    // Each fires drawn its own way, the other way's not standing in its way; the spiral drawn
    // backward (from the outside in) turns the mirror's way, but its cloud is the spiral's: it
    // fires neither.
    let spiral = ideal("spiral", &d);
    let mirrored = ideal("spiral", &Draw { aspect: -100, ..d });
    let backward = ideal("spiral", &Draw { reverse: true, ..d });
    check!(fs_match(&spiral, &bank, &mut none).fired == Some(0));
    check!(fs_match(&mirrored, &bank, &mut none).fired == Some(1));
    let m = fs_match(&backward, &bank, &mut none);
    check!(m.fired.is_none() && m.why == FsReason::OtherWay && m.best == 1);
    let m = fs_match(&ideal("spiral", &Draw { aspect: -100, reverse: true, ..d }), &bank, &mut none);
    check!(m.fired.is_none() && m.why == FsReason::OtherWay && m.best == 0);
    // Unpaired, as before: the spiral fires drawn either way.
    let mut alone = [undo];
    fs_pair_all(&mut alone);
    check!(alone[0].pair.is_none());
    check!(fs_match(&backward, &alone, &mut none).fired == Some(0));
    // A circle each way: one cloud (9 apart), told apart by the hand alone, from any start.
    let cw = rec("circle", 11);
    let ccw = rec_drawn("circle", 12, false, true);
    check!(fs_record_separation(&ccw, &[cw]) == FsSeparation::Clear);
    let mut circles = [cw, ccw];
    fs_pair_all(&mut circles);
    eprintln!("  circle each way: pair {:?}", circles[0].pair);
    check!(circles[0].pair == CIRCLE_PAIR && circles[1].pair == CIRCLE_PAIR);
    for (reverse, want) in [(false, 0), (true, 1)] {
        for shift in [0, 25, 50, 75] {
            let s = ideal("circle", &Draw { reverse, shift, ..d });
            check!(fs_match(&s, &circles, &mut none).fired == Some(want));
        }
    }
    // An unpaired shape beside a pair still fires drawn either way: the circle beside the spirals.
    let mut three = [undo, redo, cw];
    fs_pair_all(&mut three);
    check!(three[2].pair.is_none());
    check!(fs_match(&ideal("circle", &Draw { reverse: true, ..d }), &three, &mut none).fired == Some(2));
    // A shape that turns both ways about equally (an S, a Z) has no hand, mirrored or not, so it
    // is never kept beside a mirror image near it.
    let (s1, s2) = (rec("S", 13), rec_drawn("S", 14, true, false));
    check!(s1.hand == 0 && s2.hand == 0 && fs_record_separation(&s2, &[s1]) != FsSeparation::Clear);
    check!(rec_drawn("Z", 16, true, false).hand == 0);
    // A pair is within a closure class: an open shape and a closed one are never a pair.
    let e = rec("e", 17);
    check!(e.hand == -1 && cw.hand == 1 && fs_pair_distance(&e, &cw).is_none());
}
const SPIRAL_PAIR: (i32, i32, i32) = (47, 82, 73);
const CIRCLE_PAIR: Option<i32> = Some(9);

/// Harsh draws (vary_use: any size, turned, stretched, jittered, rounded, hooked) of each shape of
/// six pairs: drawn the way each was recorded, and for the mirror pairs drawn backward. Per kind:
/// fired its own, fired the other, fired nothing; and, for the draws the way they were recorded,
/// how many the shape alone (no pair recorded) fires. A draw the way it was recorded never fires
/// the other, and fires about as often as alone. (The full measure, 200 draws a kind over twelve
/// kinds of pair, is in fs_match's comment.)
fn pair_draws() {
    let mut got = Vec::new();
    for &(name, mirror) in &[("spiral", true), ("tspiral", true), ("e", true), ("circle", false), ("C", false), ("V", false)] {
        let a = rec(name, 7);
        let b = if mirror { rec_drawn(name, 8, true, false) } else { rec_drawn(name, 8, false, true) };
        let mut bank = [a, b];
        fs_pair_all(&mut bank);
        check!(bank[0].pair.is_some());
        let kinds: &[(bool, bool, Option<usize>)] = if mirror {
            &[(false, false, Some(0)), (true, false, Some(1)), (false, true, None), (true, true, None)]
        } else {
            &[(false, false, Some(0)), (false, true, Some(1))]
        };
        for &(mi, rv, want) in kinds {
            let mut r = Rng::new(4242);
            let (mut own, mut other, mut nothing, mut alone) = (0, 0, 0, 0);
            for k in 0..40u32 {
                let mut du = vary_use(&mut r, 9000 + k);
                du.reverse = rv;
                if mi {
                    du.aspect = -du.aspect;
                }
                let mut s = FsSample::default();
                if capture(&shape_frames(name, &du), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                    continue;
                }
                let fired = fs_match(&s, &bank, &mut none).fired;
                match (fired, want) {
                    (None, _) => nothing += 1,
                    (Some(f), Some(w)) if f == w => own += 1,
                    _ => other += 1,
                }
                if let Some(w) = want {
                    alone += (fs_match(&s, &[[a, b][w]], &mut none).fired == Some(0)) as u32;
                }
            }
            if want.is_some() {
                check!(other == 0);
            }
            got.push((name, mi, rv, own, other, nothing, alone));
        }
    }
    eprintln!("  pair draws {got:?}");
    check!(got == PAIR_DRAWS);
}
const PAIR_DRAWS: [(&str, bool, bool, u32, u32, u32, u32); 18] = [
    ("spiral", false, false, 40, 0, 0, 40),
    ("spiral", true, false, 37, 0, 1, 38),
    ("spiral", false, true, 0, 0, 39, 0),
    ("spiral", true, true, 0, 0, 39, 0),
    ("tspiral", false, false, 40, 0, 0, 40),
    ("tspiral", true, false, 39, 0, 0, 39),
    ("tspiral", false, true, 0, 0, 39, 0),
    ("tspiral", true, true, 0, 0, 39, 0),
    ("e", false, false, 37, 0, 0, 37),
    ("e", true, false, 38, 0, 0, 38),
    ("e", false, true, 0, 0, 38, 0),
    ("e", true, true, 0, 0, 37, 0),
    ("circle", false, false, 38, 0, 2, 38),
    ("circle", false, true, 37, 0, 3, 38),
    ("C", false, false, 38, 0, 2, 38),
    ("C", false, true, 34, 0, 6, 35),
    ("V", false, false, 38, 0, 2, 38),
    ("V", false, true, 36, 0, 4, 36),
];

// ---- the corpus (10.2) ----

/// What one corpus run measured.
struct Corpus {
    kept: Vec<&'static str>,
    /// per regime (use, recording): fired the right action, tries
    ok_use: u32,
    ok_rec: u32,
    tries: u32,
    /// captured use and recording candidates compared with the matcher
    matches: u32,
    wrong: u32,
    /// per slip kind: past the gates, fired
    slips: Vec<(&'static str, u32, u32)>,
}

/// The shapes the corpus records, in the order a user would: each is kept when separation accepts
/// it, with its slip distance, as the record card does since issue #534.
const CORPUS_SHAPES: [&str; 12] = ["N", "Z", "S", "circle", "alpha", "two", "M", "e", "triangle", "W", "spiral", "square"];

/// Records the corpus shapes, then draws `per_shape` use-like and recording-like tries of each
/// kept shape and `per_kind` slips of each kind against them.
fn corpus_run(per_shape: u32, per_kind: u32, quiet: bool) -> Corpus {
    let mut kept: Vec<(&'static str, FsGesture)> = Vec::new();
    for (k, name) in CORPUS_SHAPES.iter().enumerate() {
        let mut g = rec(name, 200 + k as u32);
        let others: Vec<FsGesture> = kept.iter().map(|k| k.1).collect();
        let sep = fs_record_separation(&g, &others);
        let (slip, path) = fs_slip_distance(&g, &mut none);
        g.slip = slip;
        if !quiet {
            eprintln!("  record {name}: thr {} sep {sep:?} slip {slip} (path {}) cap {}", g.thr, path as i64, fs_cap(&g));
        }
        if sep == FsSeparation::Clear {
            kept.push((name, g));
        }
    }
    // (paired as the gestures.ini reader pairs them: since issue #602 a near shape that turns the
    // other way is kept, as the spiral is beside the e)
    let mut gs: Vec<FsGesture> = kept.iter().map(|k| k.1).collect();
    fs_pair_all(&mut gs);
    let mut c = Corpus { kept: kept.iter().map(|k| k.0).collect(), ok_use: 0, ok_rec: 0, tries: 0, matches: 0, wrong: 0, slips: Vec::new() };
    // Use-like (the design's harsh regime) and recording-like draws of each kept shape.
    let mut r = Rng::new(300);
    for (i, (name, _)) in kept.iter().enumerate() {
        for k in 0..per_shape {
            c.tries += 1;
            for regime in 0..2 {
                let mut dv = if regime == 0 { vary_use(&mut r, k) } else { vary_record(&mut r, k) };
                // (a shape of a pair fires drawn the way it was recorded, its contract: never backward)
                dv.reverse &= gs[i].pair.is_none();
                let mut s = FsSample::default();
                if capture(&shape_frames(name, &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                    continue;
                }
                c.matches += 1;
                match fs_match(&s, &gs, &mut none).fired {
                    Some(j) if j == i => {
                        if regime == 0 {
                            c.ok_use += 1
                        } else {
                            c.ok_rec += 1
                        }
                    }
                    Some(_) => c.wrong += 1,
                    None => {}
                }
            }
        }
    }
    c.slips = slip_fires(&gs, per_kind, &mut Rng::new(301));
    c
}

/// Slips at any orientation, quick or slow, with the finger model's noise, rounding and hooks,
/// against a set of gestures: per kind, how many passed the gates and how many fired.
fn slip_fires(gs: &[FsGesture], per_kind: u32, r: &mut Rng) -> Vec<(&'static str, u32, u32)> {
    let mut out = Vec::new();
    for &kind in SLIPS {
        let (mut shapes, mut fired) = (0, 0);
        for k in 0..per_kind {
            let path = slip_path(kind, r);
            let mut dv = vary_use(r, 1000 + k);
            dv.rot = r.range(0, 359);
            dv.reverse = false;
            dv.ms = r.range(250, 900) as u32;
            let mut s = FsSample::default();
            if capture(&frames_of(&place(&path, false, &dv), &dv), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                continue;
            }
            shapes += 1;
            if fs_match(&s, gs, &mut none).fired.is_some() {
                fired += 1;
            }
        }
        out.push((kind, shapes, fired));
    }
    out
}

/// The design's acceptance gates for a corpus run (10.2): >= 92% under use (its harsh regime) and
/// >= 97% under recording, and no wrong action.
fn corpus_accept_gates(c: &Corpus) {
    check!(c.wrong == 0);
    check!(c.ok_use * 100 >= 92 * c.tries);
    check!(c.ok_rec * 100 >= 97 * c.tries);
}

/// The slip gates at full size (10.2): no swipe, thumb-arc or scrub fires; at most two of each
/// single-turn kind (slide and hairpin) fire; palm-like drifts stay at most 1 per 1000. Scribbles
/// remain unbounded by the design, but still contribute to the wrong-action count.
fn corpus_slip_gates(c: &Corpus, per_kind: u32) {
    let single_turns: u32 = c.slips.iter().filter(|(k, _, _)| *k == "slide" || *k == "hairpin").map(|(_, _, n)| *n).sum();
    check!(single_turns <= 2);
    for &(kind, _, fired) in &c.slips {
        match kind {
            "slide" | "hairpin" => check!(fired <= 2),
            "drift" => check!(fired * 1000 <= per_kind),
            "scribble" => {}
            _ => check!(fired == 0),
        }
    }
}

fn corpus() {
    // Reduced to what a debug test run affords; corpus_full runs the design's 12,000 per kind.
    let c = corpus_run(20, 300, false);
    eprintln!("  kept {:?}", c.kept);
    eprintln!("  use: {}/{} fired, recording: {}/{}, wrong {}", c.ok_use, c.tries, c.ok_rec, c.tries, c.wrong);
    for (kind, shapes, fired) in &c.slips {
        eprintln!("  slips {kind}: {shapes}/300 past the gates, {fired} fired");
    }
    check!(c.kept == CORPUS_KEPT);
    check!((c.ok_use, c.ok_rec, c.tries) == CORPUS_ACCEPT);
    check!(c.slips == CORPUS_SLIPS);
    corpus_accept_gates(&c);
    // (300 slips of a kind cannot hold a rate per 1000: corpus_full holds the slip gates)
}
// (the 2 and the square are another kept shape's: the Z's and the circle's; the spiral, near the e
// but turning the other way, is kept as its pair since issue #602)
const CORPUS_KEPT: [&str; 10] = ["N", "Z", "S", "circle", "alpha", "M", "e", "triangle", "W", "spiral"];
const CORPUS_ACCEPT: (u32, u32, u32) = (190, 200, 200);
const CORPUS_SLIPS: [(&str, u32, u32); 7] =
    [("swipe", 91, 0), ("thumbarc", 126, 0), ("slide", 240, 0), ("hairpin", 289, 0), ("drift", 160, 0), ("scrub", 9, 0), ("scribble", 277, 1)];

/// The design's corpus plus 6,200+ matcher comparisons: 500 tries per kept shape in each regime
/// and 12,000 slips of each kind (10.2), with its gates. Too slow for the debug run:
///   cargo test --release --test test_fingershape -- --ignored corpus_full
#[test]
#[ignore]
fn corpus_full() {
    let c = corpus_run(500, 12_000, true);
    eprintln!("kept {:?}", c.kept);
    eprintln!("use: {}/{} fired, recording: {}/{}, matcher comparisons {}, wrong {}", c.ok_use, c.tries, c.ok_rec, c.tries, c.matches, c.wrong);
    for (kind, shapes, fired) in &c.slips {
        eprintln!("slips {kind}: {shapes}/12000 past the gates, {fired} fired");
    }
    check!(c.kept == CORPUS_KEPT);
    check!(c.matches >= 6_200);
    check!(c.slips == CORPUS_FULL_SLIPS);
    corpus_accept_gates(&c);
    corpus_slip_gates(&c, 12_000);
    done();
}
const CORPUS_FULL_SLIPS: [(&str, u32, u32); 7] = [
    ("swipe", 3256, 0),
    ("thumbarc", 5951, 0),
    ("slide", 9444, 0),
    ("hairpin", 11651, 2),
    ("drift", 6829, 0),
    ("scrub", 183, 0),
    // (59 before issue #602 kept the spiral, as the e's pair)
    ("scribble", 11223, 54),
];

// ---- the second try and the repeat (issue #710) ----

/// Twelve draws of one undo shape as grimoire.log had them on a tablet (issue #710), each the second
/// of its lift and its distance: threshold 92, cap 71 then, so slip distance 82, and the second
/// nearest shape out of range every time. Seven of the twelve were refused. They are the draws that
/// were compared with a shape: one that a gate refused (too small, paused, too slow, tangled) left no
/// line in the log then, and it would have ended a second try. So the counts below are the most this
/// morning's draws can say for the rules, not what the person got.
const UNDO_DRAWS: [(u32, i32); 12] = [
    (0, 54), (293, 74), (295, 84), (303, 81), (304, 74), (306, 70), (381, 70), (383, 60), (1018, 92), (1080, 74), (1082, 105), (1083, 50),
];

/// A gesture of a threshold, a slip distance and a turn alone: what the caps are made of.
fn numbers_only(thr: i32, slip: i32, turn: i32) -> FsGesture {
    let mut g = FsGesture::default();
    (g.thr, g.slip, g.turn) = (thr, slip, turn);
    g
}

fn second_try_numbers() {
    // The decision alone, for a shape of several turns (cap 75 with FS_TURNS_PAD) and for one of one
    // turn (cap 71 as it was). A draw lands 700 ms before its lift.
    let mut got = Vec::new();
    for turn in [0, 200] {
        let g = numbers_only(92, 82, turn);
        let mut recent = FsRecent::default();
        let mut fired = Vec::new();
        for (sec, d1) in UNDO_DRAWS {
            let (land, lift) = (sec * 1000 + 300, sec * 1000 + 1000);
            let ease = fs_recent_ease(&recent, land);
            let bound = if ease == FsEase::None { fs_cap(&g) } else { fs_ease(&g) };
            let m = decided(fs_decide(d1, g.thr, FS_FAR + 1, 2000, 2000), d1, bound, &g);
            if m.fired.is_some() {
                fired.push((sec, if m.eased { ease } else { FsEase::None }));
            }
            recent = fs_recent_after(&recent, &m, SHORTCUT_UNDO, land, lift);
        }
        eprintln!("  turn {turn}: cap {} ease {} fired {fired:?}", fs_cap(&g), fs_ease(&g));
        got.push((fs_cap(&g), fs_ease(&g), fired));
    }
    use FsEase::{None as No, SecondTry};
    // several turns: eight of twelve, five before. The 74s fire at once; 84 and 92 are past the nearest
    // slip, 81 comes eight seconds after the draw before it, and 105 is no shape's.
    check!(got[0] == (75, 81, vec![(0, No), (293, No), (304, No), (306, No), (381, No), (383, No), (1080, No), (1083, No)]));
    // one turn: six of twelve. The 74 a second after the 81 fires as its second try.
    check!(got[1] == (71, 81, vec![(0, No), (304, SecondTry), (306, No), (381, No), (383, No), (1083, No)]));
}

fn recent_after() {
    let g = numbers_only(92, 82, 200);
    let (cap, ease) = (fs_cap(&g), fs_ease(&g));
    let m = |d1: i32, bound: i32| decided(fs_decide(d1, g.thr, FS_FAR + 1, 2000, 2000), d1, bound, &g);
    let of = |r: &FsRecent, d1: i32, action: i32, land: u32| {
        fs_recent_after(r, &m(d1, if fs_recent_ease(r, land) == FsEase::None { cap } else { ease }), action, land, land.wrapping_add(500))
    };
    let none = FsRecent::default();
    check!(fs_recent_ease(&none, 0) == FsEase::None && fs_recent_ease(&none, 3000) == FsEase::None);
    // Slip starts a second try, a fire a repeat, for FS_EASE_MS from the lift to the next landing.
    let slip = of(&none, 78, 7, 1000);
    check!((slip.ease, slip.action) == (FsEase::SecondTry, 7));
    check!(fs_recent_ease(&slip, 1500 + FS_EASE_MS) == FsEase::SecondTry && fs_recent_ease(&slip, 1501 + FS_EASE_MS) == FsEase::None);
    let fired = of(&none, 60, 7, 1000);
    check!((fired.ease, fired.action) == (FsEase::Again, 7) && fs_recent_ease(&fired, 1501 + FS_EASE_MS) == FsEase::None);
    // NoMatch within thr + 35 of the same action keeps it, with its own time; it never starts one.
    check!(of(&slip, 92 + 35, 7, 3000) == slip && of(&fired, 105, 7, 3000) == fired);
    check!(of(&none, 105, 7, 3000) == none);
    check!(of(&slip, 92 + 36, 7, 3000) == none && of(&slip, 105, 8, 3000) == none && of(&slip, 105, 7, 1501 + FS_EASE_MS) == none);
    // A Slip or a fire of another action is that action's from then on.
    check!(of(&slip, 88, 8, 3000).action == 8 && of(&slip, 60, 8, 3000).action == 8);
    // A second try still past fs_ease is a Slip again, and starts over from its own lift.
    let again = of(&slip, 90, 7, 3000);
    check!(again.ease == FsEase::SecondTry && fs_recent_ease(&again, 3500 + FS_EASE_MS) == FsEase::SecondTry);
    // Any other refusal ends it: unclear between two shapes, unlike in structure, the pair's other way.
    for why in [FsReason::Unclear, FsReason::Structure, FsReason::OtherWay] {
        check!(fs_recent_after(&slip, &FsMatch { why, ..m(60, cap) }.unfired(), 7, 3000, 3500) == none);
    }
    // The clock wraps.
    let late = of(&none, 78, 7, u32::MAX - 100);
    check!(fs_recent_ease(&late, 2000) == FsEase::SecondTry && fs_recent_ease(&late, 399 + FS_EASE_MS + 1) == FsEase::None);
}

trait Unfired {
    fn unfired(self) -> Self;
}
impl Unfired for FsMatch {
    fn unfired(self) -> Self {
        FsMatch { fired: None, eased: false, ..self }
    }
}

fn eased_match() {
    // fs_match_eased widens the named gesture's cap and nothing else: the margin to the second
    // nearest, the ratio, the turns and a pair's direction decide as they do without it.
    let mut r = Rng::new(710);
    let mut q = rec("question", 300);
    q.slip = SLIP_CAPS[0].1;
    let mut spiral = [rec("spiral", 7), rec_drawn("spiral", 8, true, false)];
    fs_pair_all(&mut spiral);
    for g in &mut spiral {
        g.slip = 45;
    }
    let mut v = rec("V", 90);
    v.slip = 60;
    let z = rec("Z", 5);
    let bank = [q, spiral[0], spiral[1], v, z];
    let (mut same, mut eased, mut slip, mut other) = (0, 0, 0, 0);
    for name in ["question", "spiral", "V", "seven", "two", "check", "Z", "S"] {
        for k in 0..120 {
            let mut d = vary_use(&mut r, k);
            d.aspect *= if name == "spiral" && k % 4 == 1 { -1 } else { 1 };
            let mut s = FsSample::default();
            if capture(&shape_frames(name, &d), 1000, FsMode::Runtime, &mut s) != FsLift::Shape {
                continue;
            }
            let plain = fs_match(&s, &bank, &mut none);
            check!(!plain.eased);
            for i in 0..bank.len() {
                let m = fs_match_eased(&s, &bank, Some(i), &mut none);
                check!((m.best, m.d1, m.thr, m.d2, m.cap) == (plain.best, plain.d1, plain.thr, plain.d2, plain.cap));
                if plain.why != FsReason::Slip || plain.best != i as i32 || m.d1 > fs_ease(&bank[i]) {
                    check!(m == plain);
                    same += 1;
                    slip += (m.why == FsReason::Slip && plain.best == i as i32) as i32;
                } else if m.fired == Some(i) {
                    check!(m.eased && m.d1 > m.cap && m.d1 <= fs_ease(&bank[i]));
                    eased += 1;
                } else {
                    // (the one check after the cap: a pair's shape drawn the other way)
                    check!(m.why == FsReason::OtherWay && !m.eased);
                    other += 1;
                }
            }
        }
    }
    eprintln!("  same {same}, eased {eased}, still Slip {slip}, OtherWay {other}");
    check!((same, eased, slip, other) == EASED_MATCH);
    // No bound is under the cap, or over the threshold, whatever the slip distance.
    for turn in [0, 90] {
        for thr in FS_T_MIN..=FS_T_MAX {
            for slip in 0..=FS_SLIP_FAR {
                let g = numbers_only(thr, slip, turn);
                check!(fs_cap(&g) <= fs_ease(&g) && fs_ease(&g) <= thr && fs_cap(&g) >= FS_STRICT_T);
            }
        }
    }
}
const EASED_MATCH: (i32, i32, i32, i32) = (4779, 11, 61, 5);

type Pt = (i32, i32);

/// A path's vertices joined by a point every 10 units, as fingershape_synth joins its own (the
/// finger model rounds a corner over the points near it).
fn dense(v: &[Pt]) -> Vec<Pt> {
    let mut o = vec![v[0]];
    for w in v.windows(2) {
        let (dx, dy) = ((w[1].0 - w[0].0) as i64, (w[1].1 - w[0].1) as i64);
        let n = (isqrt(dx * dx + dy * dy) / 10).max(1);
        for k in 1..=n {
            o.push((w[0].0 + (dx * k / n) as i32, w[0].1 + (dy * k / n) as i32));
        }
    }
    o
}

/// An undo arrow in one stroke, four ways, or one of fingershape_synth's shapes by its name:
/// "undo 1" a tail that goes right, round and back left over it, and one barb; "undo 2" the same with
/// both barbs; "undo 3" most of a ring drawn counter-clockwise with an arrowhead; "undo 4" an arch
/// with an arrowhead (one turn on the whole, as the matcher reads it).
fn ease_path(name: &str) -> Vec<Pt> {
    let arc = |o: &mut Vec<Pt>, c: Pt, r: i32, a0: i32, a1: i32| {
        for k in 0..=(a1 - a0).abs() {
            let a = a0 + (a1 - a0).signum() * k;
            o.push((c.0 + r * fs_cos_q14(a) / 16384, c.1 + r * fs_sin_q14(a) / 16384));
        }
    };
    let mut o = Vec::new();
    match name {
        "undo 1" | "undo 2" => {
            o.push((150, 1000));
            arc(&mut o, (650, 650), 350, 90, -90);
            o.extend([(0, 300), (270, 30)]);
            if name == "undo 2" {
                o.extend([(0, 300), (270, 570)]);
            }
        }
        "undo 3" => {
            arc(&mut o, (550, 550), 450, 60, -180);
            o.extend([(0, 250), (100, 550), (350, 350)]);
        }
        "undo 4" => {
            arc(&mut o, (550, 600), 450, 0, -170);
            o.extend([(0, 250), (100, 520), (420, 420)]);
        }
        _ => return shape_path(name),
    }
    dense(&o)
}

/// The path pulled out of shape smoothly by up to about w units, as a hand draws the same shape with
/// other proportions each time (vary_use only turns and stretches it).
fn warp(p: &[Pt], w: i32, r: &mut Rng) -> Vec<Pt> {
    let (a, b) = (r.range(-w, w), r.range(-w, w));
    let (f, g) = (r.range(0, 359), r.range(0, 359));
    let (c, d) = (r.range(-w, w), r.range(-w, w));
    p.iter()
        .map(|&(x, y)| {
            (
                x + a * fs_sin_q14(y * 180 / 1000 + f) / 16384 + c * (y - 500) / 1000,
                y + b * fs_sin_q14(x * 180 / 1000 + g) / 16384 + d * (x - 500) / 1000,
            )
        })
        .collect()
}

/// A loose recording's draw (its thresholds come out at 80 to 95), and a hurried one: 300 to 650 ms,
/// corners cut, hooked in one draw of two.
fn vary_ease(r: &mut Rng, hurried: bool, seed: u32) -> Draw {
    let pick = |r: &mut Rng, l: (i32, i32), h: (i32, i32)| if hurried { r.range(h.0, h.1) } else { r.range(l.0, l.1) };
    let hooked = r.range(0, if hurried { 1 } else { 2 }) == 0;
    let hook = pick(r, (5, 20), (5, 40));
    Draw {
        size_mm: pick(r, (25, 60), (20, 60)),
        rot: pick(r, (-6, 6), (-15, 15)),
        aspect: pick(r, (85, 118), (75, 133)),
        ms: pick(r, (500, 1000), (300, 650)) as u32,
        jitter: pick(r, (3, 7), (4, 9)),
        wobble: pick(r, (0, 12), (0, 18)),
        round: pick(r, (0, 25), (10, 60)),
        hook: if hooked { hook } else { 0 },
        hook_turn: r.range(40, 120) * if r.next() & 1 == 0 { 1 } else { -1 },
        seed,
        ..Draw::default()
    }
}

fn sample_of(path: &[Pt], d: &Draw, mode: FsMode) -> Option<FsSample> {
    let mut s = FsSample::default();
    (capture(&frames_of(&place(path, false, d), d), 1000, mode, &mut s) == FsLift::Shape).then_some(s)
}

/// A shape recorded as the record card would: samples unlike the earlier ones drawn again, no hook,
/// the slip distance measured.
fn rec_ease(name: &str, loose: bool, seed: u32) -> Option<FsGesture> {
    let p = ease_path(name);
    let mut r = Rng::new(seed);
    let mut ss: Vec<FsSample> = Vec::new();
    for k in 0..40 {
        let s = if loose {
            let d = vary_ease(&mut r, false, seed * 10 + k);
            sample_of(&warp(&p, 60, &mut r), &d, FsMode::Record)
        } else {
            let d = vary_record(&mut r, seed * 10 + k);
            sample_of(&p, &d, FsMode::Record)
        };
        ss.extend(s.filter(|s| fs_record_consistent(s, &ss).is_ok()));
        if ss.len() == 3 {
            break;
        }
    }
    let mut g = FsGesture::default();
    fs_prepare(&mut g, &ss);
    g.slip = fs_slip_distance(&g, &mut none).0;
    (ss.len() == 3 && !fs_hook(&g)).then_some(g)
}

/// The pads fs_cap was measured with, and the bounds a second try was, each from the slip distance (the
/// last: the threshold itself).
const PADS: [i32; 6] = [10, 8, 6, 4, 2, 0];
const BOUNDS: [i32; 6] = [-3, -1, 1, 3, 5, 1000];
/// FS_TURNS_PAD's and fs_ease's places in them.
const PAD: usize = 2;
const BOUND: usize = 1;
const EASE_SHAPES: [&str; 16] =
    ["undo 1", "undo 2", "undo 3", "undo 4", "alpha", "e", "spiral", "Z", "question", "star", "zigzag", "check", "V", "L", "U", "seven"];

/// What ease_run counts for one recording of a shape.
#[derive(Clone, Default)]
struct EaseCount {
    g: FsGesture,
    /// accidental strokes compared, and fired at the first try by pad; scribbles apart (a deliberate
    /// stroke, which the design leaves unbounded)
    slips: [u32; 2],
    slip_fired: [[u32; 6]; 2],
    /// the same accidental strokes, each taken for the first one after a draw the person wanted, that
    /// fire by bound: the most one stroke can do
    wanted: [u32; 6],
    /// hurried draws, and fired at the first try by pad
    draws: u32,
    draw_fired: [u32; 6],
    /// runs of alike accidental strokes (swipes to scrubs, then scribbles), and those where a stroke
    /// past the cap fires as a second try or a repeat, by bound
    runs: [u32; 2],
    eased: [[u32; 6]; 2],
    /// hurried draws right after a hurried draw refused as Slip: all, fired by the cap, by fs_ease
    tries: [u32; 3],
}

impl EaseCount {
    /// The same counts of another recording, added to these (the rate over both: an average).
    fn add(&mut self, o: &EaseCount) {
        let sum = |a: &mut [u32], b: &[u32]| a.iter_mut().zip(b).for_each(|(x, y)| *x += y);
        for i in 0..2 {
            sum(&mut self.slip_fired[i], &o.slip_fired[i]);
            sum(&mut self.eased[i], &o.eased[i]);
        }
        sum(&mut self.slips, &o.slips);
        sum(&mut self.wanted, &o.wanted);
        self.draws += o.draws;
        sum(&mut self.draw_fired, &o.draw_fired);
        sum(&mut self.runs, &o.runs);
        sum(&mut self.tries, &o.tries);
    }
}

fn ease_run(per_kind: u32, recordings: u32, draws: u32, seed: u32) -> Vec<(&'static str, Vec<EaseCount>)> {
    // An accident is slip_fires's; a run is three of one path, each turned, stretched, scaled, hooked
    // and pulled out of shape a little on its own, all within the time a second try has.
    let (mut slips, mut runs) = (Vec::new(), Vec::new());
    let (mut r, mut q) = (Rng::new(302 + seed), Rng::new(777 + seed));
    for &kind in SLIPS {
        let scribble = (kind == "scribble") as usize;
        for k in 0..per_kind {
            let draw = |r: &mut Rng| {
                let path = slip_path(kind, r);
                let mut dv = vary_use(r, 1000 + k);
                dv.rot = r.range(0, 359);
                dv.reverse = false;
                dv.ms = r.range(250, 900) as u32;
                (path, dv)
            };
            let (path, dv) = draw(&mut r);
            slips.extend(sample_of(&path, &dv, FsMode::Runtime).map(|s| (scribble, s)));
            let (path, dv) = draw(&mut q);
            let run: Vec<FsSample> = (0..3u32)
                .filter_map(|j| {
                    let mut d = dv;
                    d.rot += q.range(-10, 10);
                    d.aspect = d.aspect * q.range(90, 110) / 100;
                    d.size_mm = (d.size_mm * q.range(80, 125) / 100).max(15);
                    d.round = (d.round + q.range(-5, 5)).max(0);
                    d.hook_turn += q.range(-20, 20);
                    if d.hook > 0 {
                        d.hook = (d.hook + q.range(-8, 8)).max(1);
                    }
                    d.ms = (d.ms as i32 * q.range(85, 118) / 100) as u32;
                    d.seed = 7 * k + 100_000 * (j + 1);
                    sample_of(&warp(&path, 40, &mut q), &d, FsMode::Runtime)
                })
                .collect();
            if run.len() >= 2 {
                runs.push((scribble, run));
            }
        }
    }
    let one = |name: &'static str, k: u32| {
        let g = rec_ease(name, k > 0, 900 + 17 * k + 1000 * seed)?;
        let mut c = EaseCount { g, ..Default::default() };
        // (every other check passed, and the distance: the caps are then only compared)
        let mut wide = g;
        wide.slip = FS_SLIP_FAR;
        let of = |s: &FsSample| {
            let m = fs_match(s, &[wide], &mut none);
            (m.why, m.d1)
        };
        let (cap, ease) = (fs_cap(&g), fs_ease(&g));
        let within = |d: i32| g.thr.min((g.slip + d).max(FS_STRICT_T));
        let caps = PADS.map(|p| within(-p - 1));
        let bounds = BOUNDS.map(within);
        check!(PADS[PAD] == FS_TURNS_PAD && bounds[BOUND] == ease && cap == if g.turn > 0 { caps[0] } else { caps[PAD] });
        for (scribble, s) in &slips {
            c.slips[*scribble] += 1;
            let (why, d1) = of(s);
            for i in 0..6 {
                c.slip_fired[*scribble][i] += (why == FsReason::None && d1 <= caps[i]) as u32;
                c.wanted[i] += (*scribble == 0 && why == FsReason::None && d1 <= bounds[i].max(cap)) as u32;
            }
        }
        for (scribble, run) in &runs {
            c.runs[*scribble] += 1;
            let v: Vec<(FsReason, i32)> = run.iter().map(of).collect();
            for (i, &wider) in bounds.iter().enumerate() {
                let (mut recent, mut eased) = (FsRecent::default(), false);
                for (j, &(why, d1)) in v.iter().enumerate() {
                    let t = 1000 * j as u32;
                    let bound = if fs_recent_ease(&recent, t) == FsEase::None { cap } else { wider };
                    let m = decided(why, d1, bound, &g);
                    eased |= m.eased;
                    recent = fs_recent_after(&recent, &m, 1, t, t + 500);
                }
                c.eased[*scribble][i] += eased as u32;
            }
        }
        let path = ease_path(name);
        let mut r = Rng::new(5000 + k + seed);
        let mut slipped = false;
        for j in 0..draws {
            let d = vary_ease(&mut r, true, j);
            let Some(s) = sample_of(&warp(&path, 330, &mut r), &d, FsMode::Runtime) else { continue };
            let (why, d1) = of(&s);
            let ok = why == FsReason::None;
            c.draws += 1;
            for i in 0..6 {
                c.draw_fired[i] += (ok && d1 <= caps[i]) as u32;
            }
            if slipped {
                c.tries[0] += 1;
                c.tries[1] += (ok && d1 <= cap) as u32;
                c.tries[2] += (ok && d1 <= ease) as u32;
            }
            slipped = ok && d1 > cap;
        }
        Some(c)
    };
    std::thread::scope(|sc| {
        let hs: Vec<_> = EASE_SHAPES.iter().map(|&name| (name, sc.spawn(move || (0..recordings).filter_map(|k| one(name, k)).collect()))).collect();
        hs.into_iter().map(|(name, h)| (name, h.join().unwrap())).collect()
    })
}

/// The match fs_match_eased makes of a draw that passed or failed every other check with `why`, at
/// d1 from g and held to `bound`: the decision's numbers alone.
fn decided(why: FsReason, d1: i32, bound: i32, g: &FsGesture) -> FsMatch {
    let why = if why == FsReason::None && d1 > bound { FsReason::Slip } else { why };
    let fired = (why == FsReason::None).then_some(0);
    FsMatch { fired, why, best: 0, d1, thr: g.thr, d2: FS_FAR + 1, ratio: 2000, g_ratio: 2000, cap: fs_cap(g), eased: fired.is_some() && d1 > fs_cap(g) }
}

/// Where FS_TURNS_PAD and fs_ease come from (issue #710), with the limits they keep, over three sets of
/// writers. A person records a shape once, so a rate is taken for each recording too, not only for the
/// average over a shape's eight:
/// - at the first try a shape of several turns fires on average for at most 3 accidental strokes in
///   10,000, the rate issue #534 states, and at most 1 recording in 50 is over that, none over 7;
/// - every recording, of one turn or several, fires in at most 1 run of alike accidents in 1000 as a
///   second try or a repeat.
///
/// Every stroke of a run lands in time for that, so the figures hold for any FS_EASE_MS. One accident
/// right after a draw the person wanted has no limit of its own: it is printed, with the worst
/// recording. Too slow for the debug run:
///   cargo test --release --test test_fingershape -- --ignored second_try_full --nocapture
#[test]
#[ignore]
fn second_try_full() {
    let row = |v: &[u32], n: u32, of: f64| v.iter().map(|&x| format!("{:6.2}", x as f64 * of / n.max(1) as f64)).collect::<Vec<_>>().join(" ");
    // (the place of the pad fs_cap uses, and of the bound)
    let pad = |o: &EaseCount| if o.g.turn > 0 { 0 } else { PAD };
    let bound = |_: &EaseCount| BOUND;
    let mut got = Vec::new();
    // (recordings of several turns, and those of them over 3 in 10,000 by pad; the worst rates in 10,000:
    // the first try, runs, one accident after a wanted draw, each for several turns and for one)
    let (mut several, mut over, mut worst) = (0, [0u32; 6], [[0f64; 2]; 3]);
    for seed in 0..3 {
        eprintln!("\nwriters {seed}: pads {PADS:?}, bounds from the slip distance {BOUNDS:?}");
        eprintln!("(each line: the average, then the worst recording at the value used)");
        for (name, all) in ease_run(12_000, 8, 2_000, seed) {
            let mut c = EaseCount::default();
            all.iter().for_each(|o| c.add(o));
            let turns = all.iter().filter(|o| o.g.turn == 0).count();
            eprintln!("{name}: {} recordings, {turns} of several turns", all.len());
            let line = |what: &str, v: &dyn Fn(&EaseCount) -> ([u32; 6], u32), at: &dyn Fn(&EaseCount) -> usize| {
                let rate = |o: &EaseCount| v(o).0[at(o)] as f64 * 1e4 / v(o).1.max(1) as f64;
                let k = (0..all.len()).max_by(|&i, &j| rate(&all[i]).total_cmp(&rate(&all[j]))).unwrap();
                let ((a, n), (b, m)) = (v(&c), v(&all[k]));
                eprintln!("  {what:35}: {} | no. {k} {}", row(&a, n, 1e4), row(&b, m, 1e4));
                [0, 1].map(|one| all.iter().filter(|o| (o.g.turn > 0) as usize == one).map(rate).fold(0.0, f64::max))
            };
            let first = line("accidents, per 10,000, by pad", &|o| (o.slip_fired[0], o.slips[0]), &pad);
            line("scribbles, per 10,000, by pad", &|o| (o.slip_fired[1], o.slips[1]), &pad);
            let runs = line("runs, per 10,000, by bound", &|o| (o.eased[0], o.runs[0]), &bound);
            line("runs of scribbles, per 10,000", &|o| (o.eased[1], o.runs[1]), &bound);
            let wanted = line("one after a wanted one, per 10,000", &|o| (o.wanted, o.slips[0]), &bound);
            eprintln!("  {:35}: {}", "hurried draws, per 100, by pad", row(&c.draw_fired, c.draws, 100.0));
            eprintln!("  after a hurried Slip ({:4}), per 100 : {} (the cap, fs_ease)", c.tries[0], row(&c.tries[1..], c.tries[0], 100.0));
            for (w, x) in worst.iter_mut().zip([first, runs, wanted]) {
                *w = [w[0].max(x[0]), w[1].max(x[1])];
            }
            for o in all.iter().filter(|o| o.g.turn == 0) {
                several += 1;
                for i in 0..6 {
                    over[i] += (o.slip_fired[0][i] as u64 * 10_000 > 3 * o.slips[0] as u64) as u32;
                }
            }
            check!(turns < all.len() || c.slip_fired[0][PAD] as u64 * 10_000 <= 3 * c.slips[0] as u64);
            check!(all.iter().all(|o| o.eased[0][BOUND] as u64 * 1000 <= o.runs[0] as u64));
            got.push((name, [c.slip_fired[0][0], c.slip_fired[0][PAD], c.draw_fired[0], c.draw_fired[PAD], c.eased[0][BOUND], c.wanted[BOUND]]));
        }
    }
    eprintln!("\n{several} recordings of several turns; over 3 in 10,000 at the first try, by pad: {over:?}");
    let worst = worst.map(|w| w.map(|x| (x * 100.0).round() as u32));
    eprintln!("the worst recording, per million, of several turns and of one: first try {:?}, runs {:?}, one after a wanted one {:?}", worst[0], worst[1], worst[2]);
    check!(over[PAD] * 50 <= several && worst[0][0] <= 700);
    check!((several, over, worst) == SECOND_TRY_WORST);
    eprintln!("{got:?}");
    check!(got == SECOND_TRY_FULL);
    done();
}
/// The recordings of several turns, those of them over 3 in 10,000 at the first try by pad, and the worst
/// recording's rates per million (of several turns, of one): first try, runs, one after a wanted draw.
const SECOND_TRY_WORST: (u32, [u32; 6], [[u32; 2]; 3]) = (242, [3, 4, 4, 14, 23, 32], [[616, 2310], [703, 923], [1019, 2310]]);
/// Per set of writers and shape: accidental strokes that fire at pad 10 and at FS_TURNS_PAD (of about
/// 298,000), hurried draws that do (of about 15,000), runs of accidents (of about 296,000) where one past
/// the cap fires as a second try or a repeat, and accidental strokes that fire right after a wanted draw.
const SECOND_TRY_FULL: [(&str, [u32; 6]); 48] = [
    ("undo 1", [35, 42, 8841, 9160, 21, 80]),
    ("undo 2", [2, 12, 9385, 9672, 0, 20]),
    ("undo 3", [2, 2, 7631, 8388, 0, 7]),
    ("undo 4", [0, 0, 3666, 4047, 0, 2]),
    ("alpha", [4, 15, 7867, 8509, 46, 66]),
    ("e", [9, 10, 10886, 10944, 0, 11]),
    ("spiral", [0, 0, 12530, 12555, 0, 0]),
    ("Z", [12, 19, 8566, 8744, 2, 24]),
    ("question", [9, 26, 5622, 6518, 98, 129]),
    ("star", [0, 0, 4626, 5610, 0, 0]),
    ("zigzag", [0, 0, 6130, 6823, 1, 3]),
    ("check", [355, 355, 1620, 1620, 0, 355]),
    ("V", [70, 70, 737, 737, 0, 70]),
    ("L", [255, 255, 921, 921, 31, 270]),
    ("U", [252, 252, 1389, 1389, 12, 255]),
    ("seven", [110, 118, 574, 649, 56, 158]),
    ("undo 1", [41, 60, 9276, 9696, 6, 82]),
    ("undo 2", [0, 1, 9207, 9338, 1, 8]),
    ("undo 3", [0, 0, 7527, 8312, 1, 9]),
    ("undo 4", [0, 1, 3589, 4064, 0, 6]),
    ("alpha", [8, 19, 7977, 8614, 51, 69]),
    ("e", [3, 3, 10918, 11041, 0, 4]),
    ("spiral", [0, 0, 12304, 12405, 0, 0]),
    ("Z", [5, 6, 8641, 8753, 0, 13]),
    ("question", [8, 34, 5954, 6795, 115, 132]),
    ("star", [0, 0, 4694, 5727, 0, 0]),
    ("zigzag", [0, 0, 5892, 6649, 3, 1]),
    ("check", [407, 407, 1842, 1842, 0, 407]),
    ("V", [85, 85, 780, 780, 0, 85]),
    ("L", [288, 288, 926, 926, 0, 288]),
    ("U", [397, 400, 1661, 1727, 24, 410]),
    ("seven", [106, 119, 611, 673, 80, 146]),
    ("undo 1", [15, 36, 8602, 8966, 37, 72]),
    ("undo 2", [9, 16, 8385, 8584, 6, 19]),
    ("undo 3", [4, 4, 7122, 7827, 0, 6]),
    ("undo 4", [0, 1, 3531, 3913, 0, 4]),
    ("alpha", [5, 19, 8219, 8876, 47, 60]),
    ("e", [3, 3, 10892, 10993, 0, 3]),
    ("spiral", [0, 0, 12921, 12921, 0, 0]),
    ("Z", [8, 19, 7913, 8216, 5, 29]),
    ("question", [8, 30, 5742, 6544, 64, 117]),
    ("star", [0, 0, 4991, 6014, 0, 0]),
    ("zigzag", [0, 0, 6031, 6821, 1, 5]),
    ("check", [291, 291, 1420, 1420, 0, 291]),
    ("V", [104, 104, 783, 783, 6, 104]),
    ("L", [311, 311, 1029, 1029, 9, 317]),
    ("U", [315, 315, 1653, 1653, 8, 318]),
    ("seven", [114, 122, 749, 799, 62, 150]),
];

/// The bench's gestures: 32 shapes of 3 samples, every corpus shape once and the first few twice.
fn bench_gestures() -> Vec<FsGesture> {
    (0..FS_SHAPES_MAX).map(|k| rec(SHAPES[k % SHAPES.len()], 400 + k as u32)).collect()
}

/// The least time per match over 5 rounds of 20 (the least is what a loaded machine distorts
/// least), for each candidate.
fn bench_match(gs: &[FsGesture], names: &[&str]) -> Vec<std::time::Duration> {
    names
        .iter()
        .map(|name| {
            let c = ideal(name, &Draw::default());
            let mut best = std::time::Duration::MAX;
            for _ in 0..5 {
                let t = std::time::Instant::now();
                for _ in 0..20 {
                    std::hint::black_box(fs_match(&c, gs, &mut none));
                }
                best = best.min(t.elapsed() / 20);
            }
            best
        })
        .collect()
}

const BENCH_CANDIDATES: [&str; 4] = ["Z", "circle", "star", "W"];

fn bench() {
    // The host time per match for 8 and for 32 shapes (3 samples each). This is the test profile,
    // so the assertion here is the device budget's (25 ms); bench_release holds the design's 2.5 ms.
    let gs = bench_gestures();
    let t32 = bench_match(&gs, &BENCH_CANDIDATES);
    let t8 = bench_match(&gs[..8], &BENCH_CANDIDATES);
    eprintln!("  32 x 3 match: {t32:?}; 8 x 3: {t8:?}");
    for t in t32.iter().chain(t8.iter()) {
        check!(t.as_micros() < 25_000);
    }
    let t = std::time::Instant::now();
    let g = rec("N", 5);
    let _ = std::hint::black_box(fs_slip_distance(&g, &mut none));
    eprintln!("  slip distance walk for N: {:?}", t.elapsed());
}

/// The design's ceiling (10.1): 2.5 ms on the host for 32 shapes x 3 samples, in an optimized
/// build, for each bench candidate (8 shapes are printed beside it). Wall time, so not in the
/// default run:
///   cargo test --release --test test_fingershape -- --ignored bench_release
#[test]
#[ignore]
fn bench_release() {
    let gs = bench_gestures();
    let t32 = bench_match(&gs, &BENCH_CANDIDATES);
    let t8 = bench_match(&gs[..8], &BENCH_CANDIDATES);
    eprintln!("32 x 3 match: {t32:?}; 8 x 3: {t8:?}");
    for t in &t32 {
        check!(t.as_micros() <= 2500);
    }
    done();
}

#[test]
fn test_fingershape() {
    run!(shared_gates);
    run!(mm_px);
    run!(sine_table);
    run!(capture_slop);
    run!(capture_trail_delay);
    run!(capture_lead);
    run!(capture_pause);
    run!(capture_pause_frames);
    run!(capture_flick);
    run!(capture_extremes);
    run!(capture_overtime);
    run!(capture_cancels);
    run!(capture_tick_before_frame);
    run!(capture_clock_wrap);
    run!(capture_decimation);
    run!(gate_frames);
    run!(gate_box);
    run!(gate_path);
    run!(gate_duration);
    run!(gate_speed);
    run!(gate_chord);
    run!(gate_closed);
    run!(gate_tangle);
    run!(gate_swipe);
    run!(two_strokes);
    run!(normalize);
    run!(invariances);
    run!(v_and_caret);
    run!(rotation);
    run!(thresholds);
    run!(unknown_shapes);
    run!(margin);
    run!(match_exact);
    run!(structure_guard);
    run!(near_closed_hairpin_is_not_an_s);
    run!(pump);
    run!(one_turn_class);
    run!(slip_distance);
    run!(match_one_turn);
    run!(match_slip_cap);
    run!(closure_filter);
    run!(record_consistent);
    run!(record_separation);
    run!(codec);
    run!(format1_fires_as_before);
    run!(hook);
    run!(closure_band);
    run!(one_turn_with_hooks);
    run!(format1_one_turn);
    run!(winding_and_hand);
    run!(pairs);
    run!(pair_draws);
    run!(second_try_numbers);
    run!(recent_after);
    run!(eased_match);
    run!(corpus);
    run!(corpus_one_turn);
    run!(bench);
    done();
}
