//! relief.rs: square panels in whole units (issue #638), what a theme's row asks for with Corners::Square,
//! Relief::Bevel, LightEdge::Dotted, Shade::Checker, Ground::Dots, Strokes::Whole and the etched rules (theme.rs). One unit is
//! `ui_unit` screen pixels, and every line, dot and pattern here is whole units of black or white, so nothing is
//! smoothed and a panel looks the same at every density.
//!
//! These functions only draw: which of them a control calls is the row's to say, and ui.rs and globalui.rs ask it.
//!
//! ```text
//! raised              well                a sheet
//! ##############      ##############      ##############
//! # . . . . . ##      ##############      # . . . . . ###
//! #.          ##      ##           #      #.          ### %
//! #           ##      ##          .#      #           ### %
//! #.          ##      ##           #      #.          ### %
//! ##############      ## . . . . . #      ############### %
//! ##############      ##############        % % % % % % % %
//! ```

use crate::prelude::*;
use crate::theme::LightEdge;

/// The side under which a box has its line alone: a heavy edge and two rows of dots would leave it no inside.
pub fn relief_min() -> i32 {
    13 * ui_unit()
}

/// Whether r is large enough for its relief.
pub fn relief_fits(r: Rect) -> bool {
    r.w >= relief_min() && r.h >= relief_min()
}

/// Dots along a row from x0 to x1, one unit in every two, the first at x0; a dot that does not fit whole is left out.
pub fn dots_across(c: &mut Canvas, x0: i32, x1: i32, y: i32, gray: u8) {
    let u = ui_unit();
    let mut x = x0;
    while x + u <= x1 {
        canvas_fill(c, Rect::new(x, y, u, u), gray);
        x += 2 * u;
    }
}

/// The same down a column from y0 to y1.
pub fn dots_down(c: &mut Canvas, x: i32, y0: i32, y1: i32, gray: u8) {
    let u = ui_unit();
    let mut y = y0;
    while y + u <= y1 {
        canvas_fill(c, Rect::new(x, y, u, u), gray);
        y += 2 * u;
    }
}

/// Where dots from a0 on start for the last of them to end at a1 (`dots_across`, `dots_down`): a well's two lines of them
/// meet in a dot at their far corner.
pub fn dots_back(a0: i32, a1: i32) -> i32 {
    let u = ui_unit();
    a1 - u - (a1 - u - a0).max(0) / (2 * u) * 2 * u
}

/// A box lifted off the page: a line `line` units wide round a white face, `heavy` units more at the bottom and the
/// right, and with LightEdge::Dotted a line of dots inside the top and the left. Too small for that (`relief_fits`),
/// its line alone.
pub fn relief_raised(c: &mut Canvas, r: Rect, line: i32, heavy: i32, light: LightEdge) {
    if !relief_fits(r) {
        relief_knob(c, r, line, 0);
        return;
    }
    let u = ui_unit();
    let (l, d) = (line * u, (line + heavy) * u);
    relief_knob(c, r, line, heavy);
    if light == LightEdge::Dotted {
        dots_across(c, r.x + l + 2 * u, r.x + r.w - d - u, r.y + l + u, 0);
        dots_down(c, r.x + l + u, r.y + l + 2 * u, r.y + r.h - d - u, 0);
    }
}

/// `relief_raised` with no dots, at any size: the knob of a slider or a switch, and with no `heavy` edge a white box in
/// its line alone.
pub fn relief_knob(c: &mut Canvas, r: Rect, line: i32, heavy: i32) {
    let u = ui_unit();
    let (l, d) = (line * u, (line + heavy) * u);
    let face = Rect::new(r.x + l, r.y + l, (r.w - l - d).max(0), (r.h - l - d).max(0));
    // (the face once and its edges round it: a screen's page is one of these)
    for part in rect_subtract(r, &[face]) {
        canvas_fill(c, part, 0);
    }
    canvas_fill(c, face, 255);
}

/// A box set into the page: `relief_raised` turned round, the heavy edge at the top and the left, the dots inside the
/// bottom and the right. Its inside is `face` (a page's paper, white; the black of a switch that is on).
pub fn relief_well(c: &mut Canvas, r: Rect, heavy: i32, light: LightEdge, face: u8) {
    let u = ui_unit();
    let heavy = if relief_fits(r) { heavy } else { 0 };
    let d = (1 + heavy) * u;
    canvas_fill(c, r, 0);
    canvas_fill(c, Rect::new(r.x + d, r.y + d, r.w - d - u, r.h - d - u), face);
    if heavy > 0 && light == LightEdge::Dotted && face != 0 {
        let (x1, y1) = (r.x + r.w - 2 * u, r.y + r.h - 2 * u);
        dots_across(c, dots_back(r.x + d + u, x1), x1, y1 - u, 0);
        dots_down(c, x1 - u, dots_back(r.y + d + u, y1), y1, 0);
    }
}

/// A white box in an outline of dots: a control that does nothing now. Each corner is a dot, and what a side has over
/// is white before the last one.
pub fn relief_dotted(c: &mut Canvas, r: Rect) {
    let u = ui_unit();
    let (x1, y1) = (r.x + r.w - u, r.y + r.h - u);
    canvas_fill(c, r, 255);
    for y in [r.y, y1] {
        dots_across(c, r.x, x1 - u, y, 0);
        canvas_fill(c, Rect::new(x1, y, u, u), 0);
    }
    for x in [r.x, x1] {
        dots_down(c, x, r.y, y1 - u, 0);
    }
}

/// A groove cut into the page from x0 to x1, its top at y: a line of one unit, and dots two units under it.
pub fn relief_groove(c: &mut Canvas, x0: i32, x1: i32, y: i32) {
    let u = ui_unit();
    canvas_fill(c, Rect::new(x0, y, x1 - x0, u), 0);
    dots_across(c, x0 + u, x1, y + 2 * u, 0);
}
/// The groove's height.
pub fn relief_groove_h() -> i32 {
    3 * ui_unit()
}

/// What a sheet casts: a band `deep` units wide beside the box's bottom and its right, black and white in a checker of
/// one unit, begun as far along each side as it is deep.
pub fn relief_shade(c: &mut Canvas, box_: Rect, deep: i32) {
    let u = ui_unit();
    let (x1, y1) = (box_.x + box_.w, box_.y + box_.h);
    // (whole units counted from the box's corner, where the two bands meet)
    let along = |side: i32| (side / u - deep).max(0) * u;
    for r in [
        Rect::new(x1 - along(box_.w), y1, along(box_.w) + deep * u, deep * u),
        Rect::new(x1, y1 - along(box_.h), deep * u, along(box_.h)),
    ] {
        pattern(c, r, (x1, y1), |x, y| (x + y) % 2 == 0);
    }
}

/// A select's arrow in the middle of r: ten units wide and six high, black, in three steps down to its point.
pub fn relief_arrow_down(c: &mut Canvas, r: Rect) {
    let u = ui_unit();
    let (x, y) = (r.x + r.w / 2, r.y + r.h / 2 - 3 * u);
    for (i, half) in [5, 3, 1].into_iter().enumerate() {
        canvas_fill(c, Rect::new(x - half * u, y + 2 * i as i32 * u, 2 * half * u, 2 * u), 0);
    }
}

/// White over every other square of what is black in r, a checker on a grid fixed to the screen: half of it is left, a
/// control that does nothing now. The one pattern finer than a unit, half of one: the strokes it cuts are a unit wide or
/// less and stand anywhere on the grid, and squares as wide as they are would take some of them whole. A stroke no wider
/// than those squares themselves (small text) would be left as dust, and stays whole.
pub fn relief_cut(c: &mut Canvas, r: Rect) {
    cut(c, r, None);
}

/// The same for what `draw` draws in r alone: each square it takes has what was there before, so that a control beside it,
/// or a black ground under it, is none the worse.
pub fn relief_cut_over(c: &mut Canvas, r: Rect, draw: impl FnOnce(&mut Canvas)) {
    let part = rect_intersect(r, c.clip);
    let before: Vec<u8> = (part.y..part.y + part.h).flat_map(|y| c.px[(y * c.stride + part.x) as usize..][..part.w as usize].iter().copied()).collect();
    draw(c);
    cut(c, r, Some(&before));
}

/// `relief_cut`'s squares over what is black in r, or what is there now and was not `before` (r's part inside the clip, row
/// by row), which is put back in them.
fn cut(c: &mut Canvas, r: Rect, before: Option<&[u8]>) {
    let s = ((ui_unit() + 1) / 2).max(1);
    let part = rect_intersect(r, c.clip);
    if rect_is_empty(part) {
        return;
    }
    let (w, h, n) = (part.w as usize, part.h as usize, s as usize);
    let at = |x: usize, y: usize| (part.y as usize + y) * c.stride as usize + part.x as usize + x;
    let ink: Vec<bool> = (0..w * h)
        .map(|i| {
            let p = c.px[at(i % w, i / w)];
            before.map_or(p < 128, |b| b[i] != p)
        })
        .collect();
    // (what is wider than a square both ways: in a block of ink one pixel more on a side)
    let mut wide = vec![false; w * h];
    for y in 0..h.saturating_sub(n) {
        let mut run = 0;
        for x in 0..w {
            run = if (y..=y + n).all(|j| ink[j * w + x]) { run + 1 } else { 0 };
            if run > n {
                for j in y..=y + n {
                    wide[j * w + x - n..=j * w + x].fill(true);
                }
            }
        }
    }
    for (i, _) in wide.iter().enumerate().filter(|(_, w)| **w) {
        let (x, y) = (part.x + (i % w) as i32, part.y + (i / w) as i32);
        if (x / s + y / s) % 2 != 0 {
            c.px[(y * c.stride + x) as usize] = before.map_or(255, |b| b[i]);
        }
    }
}

/// Whether the desk has a dot at the unit x across and y down from the screen's corner: one in every eight.
pub fn relief_desk_dot(x: i32, y: i32) -> bool {
    matches!((x.rem_euclid(4), y.rem_euclid(4)), (0, 0) | (2, 2))
}

/// The desk: white with one dot of a unit in every eight square units, on a grid fixed to the screen, so that a part
/// drawn again joins what stands round it.
pub fn relief_desk(c: &mut Canvas, r: Rect) {
    pattern(c, r, (0, 0), relief_desk_dot);
}

/// The desk in a box of its own that may stand anywhere, the editor's toolbar: the same dots, less those r has not the
/// whole of.
pub fn relief_desk_in(c: &mut Canvas, r: Rect) {
    let u = ui_unit();
    let inner = Rect::new((r.x + u - 1).div_euclid(u) * u, (r.y + u - 1).div_euclid(u) * u, r.w, r.h);
    let (w, h) = ((r.x + r.w - inner.x).div_euclid(u).max(0) * u, (r.y + r.h - inner.y).div_euclid(u).max(0) * u);
    canvas_fill(c, r, 255);
    relief_desk(c, Rect { w, h, ..inner });
}

/// White round r out to the desk's next whole units past `gap / 2` px, `gap` at most: what stands on the desk has no dot
/// cut by its edge or against it, and two of them no more than `gap` apart have none between them.
pub fn relief_seat(c: &mut Canvas, r: Rect, gap: i32) {
    let u = ui_unit();
    let less = |v: i32| ((v - gap / 2).div_euclid(u) * u).max(v - gap);
    let more = |v: i32| -((-v - gap / 2).div_euclid(u) * u).max(-v - gap);
    let (x0, y0, x1, y1) = (less(r.x), less(r.y), more(r.x + r.w), more(r.y + r.h));
    for part in [
        Rect::new(x0, y0, x1 - x0, r.y - y0),
        Rect::new(x0, r.y + r.h, x1 - x0, y1 - r.y - r.h),
        Rect::new(x0, r.y, r.x - x0, r.h),
        Rect::new(r.x + r.w, r.y, x1 - r.x - r.w, r.h),
    ] {
        canvas_fill(c, part, 255);
    }
}

// ---- what is no box ----

/// How many units a disc of radius r reaches past its middle one. Discs round one point share that unit, so a ring is as
/// wide all round.
fn cells_reach(r: f32) -> i32 {
    ((r / ui_unit() as f32 - 0.5).round() as i32).max(0)
}

/// The unit in the middle of what is drawn round (cx, cy): its corner.
fn cells_middle(cx: f32, cy: f32) -> (i32, i32) {
    let half = ui_unit() as f32 / 2.0;
    ((cx - half).round() as i32, (cy - half).round() as i32)
}

// The units within `reach` of the one round (cx, cy), each handed to `cell` with its place counted from that one.
fn cells_round(cx: f32, cy: f32, reach: i32, mut cell: impl FnMut(Rect, i32, i32)) {
    let (u, (x, y)) = (ui_unit(), cells_middle(cx, cy));
    // (half a unit over the reach, squared, in quarters: the usual round of a disc this small)
    let most = (2 * reach + 1) * (2 * reach + 1);
    for j in -reach..=reach {
        for i in -reach..=reach {
            if 4 * (i * i + j * j) <= most {
                cell(Rect::new(x + i * u, y + j * u, u, u), i, j);
            }
        }
    }
}

/// A disc of radius r round (cx, cy), an odd number of units across.
pub fn cells_disc(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8) {
    cells_round(cx, cy, cells_reach(r), |at, _, _| canvas_fill(c, at, gray));
}

/// A ring of radius r and t px wide round (cx, cy), one unit at least, and inside it white with black over `level` in
/// four of its units: none, one, every other one in a checker, or all.
pub fn cells_ring(c: &mut Canvas, cx: f32, cy: f32, r: f32, t: f32, level: i32) {
    let reach = cells_reach(r);
    cells_round(cx, cy, reach, |at, _, _| canvas_fill(c, at, 0));
    let inner = reach - ((t / ui_unit() as f32).round() as i32).max(1);
    if inner >= 0 {
        cells_round(cx, cy, inner, |at, i, j| {
            let black = match level {
                0 => false,
                1 => i % 2 == 0 && j % 2 == 0,
                2 | 3 => (i + j) % 2 == 0,
                _ => true,
            };
            canvas_fill(c, at, if black { 0 } else { 255 });
        });
    }
}

/// A square on its corner round (cx, cy), r px from its middle to each corner.
pub fn cells_lozenge(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8) {
    let (u, (x, y), n) = (ui_unit(), cells_middle(cx, cy), cells_reach(r));
    for j in -n..=n {
        let half = n - j.abs();
        canvas_fill(c, Rect::new(x - half * u, y + j * u, (2 * half + 1) * u, u), gray);
    }
}

/// A line through the points, `thick` units wide, in steps of whole units from the first of them: whole, or with `dash`
/// as many units on and then off, on round its corners.
pub fn cells_poly(c: &mut Canvas, pts: &[(f32, f32)], thick: i32, dash: Option<(i32, i32)>, gray: u8) {
    let Some(&first) = pts.first() else { return };
    let (u, from) = (ui_unit(), cells_middle(first.0, first.1));
    let cell = |p: (f32, f32)| (((p.0 - first.0) / u as f32).round() as i32, ((p.1 - first.1) / u as f32).round() as i32);
    let mut at = (0, 0);
    let mut step = 0;
    let mut stamp = |at: (i32, i32)| {
        if dash.is_none_or(|(on, off)| step % (on + off).max(1) < on) {
            canvas_fill(c, Rect::new(from.0 + (at.0 - thick / 2) * u, from.1 + (at.1 - thick / 2) * u, thick * u, thick * u), gray);
        }
        step += 1;
    };
    stamp(at);
    for &p in &pts[1..] {
        let to = cell(p);
        let (dx, dy) = ((to.0 - at.0).abs(), -(to.1 - at.1).abs());
        let (sx, sy) = ((to.0 - at.0).signum(), (to.1 - at.1).signum());
        let mut err = dx + dy;
        while at != to {
            let twice = 2 * err;
            if twice >= dy {
                err += dy;
                at.0 += sx;
            }
            if twice <= dx {
                err += dx;
                at.1 += sy;
            }
            stamp(at);
        }
    }
}

/// Every square unit of r on the screen's grid black or white, whichever most of it is: a picture drawn smooth, made
/// again in whole units.
pub fn cells_whole(c: &mut Canvas, r: Rect) {
    let u = ui_unit();
    let r = rect_intersect(r, Rect::new(0, 0, c.w, c.h));
    if rect_is_empty(r) {
        return;
    }
    for uy in r.y / u..=(r.y + r.h - 1) / u {
        for ux in r.x / u..=(r.x + r.w - 1) / u {
            let at = rect_intersect(Rect::new(ux * u, uy * u, u, u), r);
            let mut sum = 0;
            for y in at.y..at.y + at.h {
                let i = (y * c.stride + at.x) as usize;
                sum += c.px[i..i + at.w as usize].iter().map(|&p| p as i32).sum::<i32>();
            }
            canvas_fill(c, at, if sum < 128 * at.w * at.h { 0 } else { 255 });
        }
    }
}

/// Black over the units of r that `on` names, their places counted from `from` and in fours, white over the rest.
fn pattern(c: &mut Canvas, r: Rect, from: (i32, i32), on: impl Fn(i32, i32) -> bool) {
    let u = ui_unit();
    let part = rect_intersect(r, c.clip);
    if rect_is_empty(part) {
        return;
    }
    let unit = |v: i32, from: i32| (v - from).div_euclid(u).rem_euclid(4);
    // (four rows of units there are, each made once and laid down on every row of pixels it has)
    let rows: [Vec<u8>; 4] = std::array::from_fn(|uy| (part.x..part.x + part.w).map(|x| if on(unit(x, from.0), uy as i32) { 0 } else { 255 }).collect());
    for y in part.y..part.y + part.h {
        let i = (y * c.stride + part.x) as usize;
        c.px[i..i + part.w as usize].copy_from_slice(&rows[unit(y, from.1) as usize]);
    }
}
