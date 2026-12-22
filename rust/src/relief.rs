//! relief.rs: square panels in whole units (issue #638), what a theme's row asks for with Corners::Square,
//! Relief::Bevel, LightEdge::Dotted, Shade::Checker, Ground::Dots and the etched rules (theme.rs). One unit is
//! `ui_unit` screen pixels, and every line, dot and pattern here is whole units of black or white, so nothing is
//! smoothed and a panel looks the same at every density.
//!
//! These functions only draw: which of them a control calls is the row's to say, and ui.rs and globalui.rs ask it.
//!
//!     raised              well                a sheet
//!     ##############      ##############      ##############
//!     # . . . . . ##      ##############      # . . . . . ###
//!     #.          ##      ##           #      #.          ### %
//!     #           ##      ##          .#      #           ### %
//!     #.          ##      ##           #      #.          ### %
//!     ##############      ## . . . . . #      ############### %
//!     ##############      ##############        % % % % % % % %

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

/// `relief_raised` with no dots, at any size: the knob of a slider or a switch.
pub fn relief_knob(c: &mut Canvas, r: Rect, line: i32, heavy: i32) {
    let u = ui_unit();
    let (l, d) = (line * u, (line + heavy) * u);
    canvas_fill(c, r, 0);
    canvas_fill(c, Rect::new(r.x + l, r.y + l, r.w - l - d, r.h - l - d), 255);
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

/// White over every other unit of r in a checker, on a grid fixed to the screen: what is black under it is left as
/// half of it, a control that does nothing now.
pub fn relief_cut(c: &mut Canvas, r: Rect) {
    let u = ui_unit();
    let part = rect_intersect(r, c.clip);
    for y in part.y..part.y + part.h {
        for x in part.x..part.x + part.w {
            if (x / u + y / u) % 2 != 0 {
                c.px[(y * c.stride + x) as usize] = 255;
            }
        }
    }
}

/// The desk: white with one dot of a unit in every eight square units, on a grid fixed to the screen, so that a part
/// drawn again joins what stands round it.
pub fn relief_desk(c: &mut Canvas, r: Rect) {
    pattern(c, r, (0, 0), |x, y| (x % 4 == 0 && y % 4 == 0) || (x % 4 == 2 && y % 4 == 2));
}

/// Black over the units of r that `on` names, their places counted from `from` and in fours, white over the rest.
fn pattern(c: &mut Canvas, r: Rect, from: (i32, i32), on: impl Fn(i32, i32) -> bool) {
    let u = ui_unit();
    let part = rect_intersect(r, c.clip);
    if rect_is_empty(part) {
        return;
    }
    canvas_fill(c, part, 255);
    let unit = |v: i32, from: i32| (v - from).div_euclid(u);
    for uy in unit(part.y, from.1)..=unit(part.y + part.h - 1, from.1) {
        for ux in unit(part.x, from.0)..=unit(part.x + part.w - 1, from.0) {
            if on(ux.rem_euclid(4), uy.rem_euclid(4)) {
                canvas_fill(c, rect_intersect(Rect::new(from.0 + ux * u, from.1 + uy * u, u, u), part), 0);
            }
        }
    }
}
