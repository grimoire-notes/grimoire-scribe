//! canvas.h: 8-bit grayscale raster (0 black .. 255 white) with a clip rect.

use crate::prelude::*;

/// The C's `owned` flag is the Vec: a canvas always owns its pixels. A canvas with no pixels (px
/// empty, w and h set) is page.c's dry canvas, which a dry brush measures on and never touches.
#[derive(Clone, Debug, Default)]
pub struct Canvas {
    /// row-major, stride bytes per row
    pub px: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub stride: i32,
    /// all drawing is clipped to this AND to the canvas bounds
    pub clip: Rect,
}

/// allocates, fills white, clip = full. -1 when the memory is not there (the C's malloc failing:
/// a page-size canvas is megabytes, and the Kindle has 1 GB), as try_reserve tells it.
pub fn canvas_init(c: &mut Canvas, w: i32, h: i32) -> i32 {
    *c = Canvas::default();
    let n = (w.max(0) as usize) * (h.max(0) as usize);
    let mut px = Vec::new();
    if px.try_reserve_exact(n).is_err() {
        return -1;
    }
    px.resize(n, 255u8);
    *c = Canvas { px, w, h, stride: w, clip: Rect { x: 0, y: 0, w, h } ,
    };
    0
}
pub fn canvas_free(c: &mut Canvas) {
    *c = Canvas::default();
}
/// intersected with bounds
pub fn canvas_set_clip(c: &mut Canvas, r: Rect) {
    c.clip = rect_intersect(r, Rect { x: 0, y: 0, w: c.w, h: c.h ,
        },
    );
}
pub fn canvas_reset_clip(c: &mut Canvas) {
    c.clip = Rect { x: 0, y: 0, w: c.w, h: c.h ,
    };
}

pub fn canvas_fill(c: &mut Canvas, r: Rect, gray: u8) {
    let r = rect_intersect(r, c.clip);
    for y in r.y..r.y + r.h {
        let at = (y * c.stride + r.x) as usize;
        c.px[at..at + r.w as usize].fill(gray);
    }
}
/// Outline of thickness t drawn inside r.
pub fn canvas_rect_outline(c: &mut Canvas, r: Rect, t: i32, gray: u8) {
    if t * 2 >= r.w || t * 2 >= r.h {
        canvas_fill(c, r, gray);
        return;
    }
    canvas_fill(c, Rect { x: r.x, y: r.y, w: r.w, h: t ,
        }, gray,
    );
    canvas_fill(c, Rect { x: r.x, y: r.y + r.h - t, w: r.w, h: t ,
        }, gray,
    );
    canvas_fill(c, Rect { x: r.x, y: r.y + t, w: t, h: r.h - 2 * t ,
        }, gray,
    );
    canvas_fill(c, Rect { x: r.x + r.w - t, y: r.y + t, w: t, h: r.h - 2 * t ,
        }, gray,
    );
}

/// A solid black slash rising across r. The mask stays inside r and the canvas clip;
/// only black and white are used, as required by the e-ink panel's DU waveform.
pub fn canvas_slash(c: &mut Canvas, r: Rect, thick: i32) {
    if thick <= 0 || rect_is_empty(r) || c.px.is_empty() { return; }
    let clip = rect_intersect(rect_intersect(r, c.clip), Rect { x: 0, y: 0, w: c.w, h: c.h });
    if rect_is_empty(clip) { return; }
    let pad = thick.min(r.w).min(r.h) as f64 * 0.5;
    let (x0, y0) = (r.x as f64 + pad, (r.y + r.h) as f64 - pad);
    let (dx, dy) = ((r.w as f64 - 2.0 * pad).max(0.0), -(r.h as f64 - 2.0 * pad).max(0.0));
    let len2 = dx * dx + dy * dy;
    for y in clip.y..clip.y + clip.h {
        for x in clip.x..clip.x + clip.w {
            let (px, py) = (x as f64 + 0.5 - x0, y as f64 + 0.5 - y0);
            let t = if len2 > 0.0 { ((px * dx + py * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let (ex, ey) = (px - t * dx, py - t * dy);
            if ex * ex + ey * ey <= pad * pad { c.px[(y * c.stride + x) as usize] = 0; }
        }
    }
}

/// "Over" blend of gray at alpha a into one pixel (clip already checked).
/// (`*p + (gray - *p) * a` is one contracted multiply-add in the C build, see fmla, then the 0.5 is
/// added on its own.)
#[inline]
fn blend_px(p: &mut u8, gray: u8, a: f32) {
    if a <= 0.0 {
        return;
    }
    if a >= 1.0 {
        *p = gray;
        return;
    }
    *p = (fmla((gray as i32 - *p as i32) as f32, a, *p as f32) + 0.5) as u8;
}

/// Coverage of a pixel whose center is at signed distance d from an edge (negative = inside).
#[inline]
fn cov(d: f32) -> f32 {
    clampf(0.5 - d, 0.0, 1.0)
}

/// Coverage of the pixel centered at (px, py) by a rounded rect (or its outline of width t).
#[inline]
fn rr_alpha(r: Rect, rr: f32, px: f32, py: f32, filled: bool, t: i32) -> f32 {
    // Distance to the rounded rect boundary (negative inside).
    let cx = clampf(px, r.x as f32 + rr, (r.x + r.w) as f32 - rr);
    let cy = clampf(py, r.y as f32 + rr, (r.y + r.h) as f32 - rr);
    let dx = px - cx;
    let dy = py - cy;
    let d = if dx != 0.0 || dy != 0.0 {
        // in a corner zone (dx * dx + dy * dy: the first product fused, the second rounded)
        fmla(dx, dx, dy * dy).sqrt() - rr
    } else {
        // core: distance to the nearest straight edge
        -((px - r.x as f32).min((r.x + r.w) as f32 - px)).min((py - r.y as f32).min((r.y + r.h) as f32 - py))
    };
    let mut a = cov(d);
    if !filled {
        a = a.min(cov(-(d + t as f32)));
    }
    a
}

/// Rounded rect, filled or outlined (thickness t), antialiased corners.
pub fn canvas_round_rect(c: &mut Canvas, r: Rect, mut radius: i32, gray: u8, filled: bool, t: i32) {
    if rect_is_empty(r) {
        return;
    }
    let maxr = (if r.w < r.h { r.w } else { r.h }) / 2;
    if radius > maxr {
        radius = maxr;
    }
    if radius < 0 {
        radius = 0;
    }
    let b = rect_intersect(r, c.clip);
    let rr = radius as f32;
    // Pixels farther than E from the left and right edges all get the same coverage within a
    // row (their distance to the boundary is vertical, or saturates the coverage either way),
    // so each row computes the left and right edge zones per pixel and the middle span once.
    // Same output as the per-pixel loop, at a fraction of the cost (a keyboard redraw went
    // from ~6 M evaluated pixels to a few hundred thousand).
    let e = (if radius > t { radius } else { t }) + 2;
    let (m0, m1) = (r.x + e, r.x + r.w - e); // middle span [m0, m1)
    for y in b.y..b.y + b.h {
        let py = y as f32 + 0.5;
        let row = y as usize * c.stride as usize;
        let mut x = b.x;
        while x < b.x + b.w {
            if x >= m0 && x < m1 {
                let a = rr_alpha(r, rr, x as f32 + 0.5, py, filled, t);
                let x1 = if m1 < b.x + b.w { m1 } else { b.x + b.w };
                if a >= 1.0 {
                    c.px[row + x as usize..row + x1 as usize].fill(gray);
                } else if a > 0.0 {
                    for k in x..x1 {
                        blend_px(&mut c.px[row + k as usize], gray, a);
                    }
                }
                x = x1;
                continue;
            }
            let a = rr_alpha(r, rr, x as f32 + 0.5, py, filled, t);
            if a > 0.0 {
                blend_px(&mut c.px[row + x as usize], gray, a);
            }
            x += 1;
        }
    }
}

/// Coverage of a rect with its corners cut off at 45 degrees by ch px (an octagon; a square with
/// ch = half its side is a lozenge). The boundary is the intersection of half-planes, so the max
/// of the plane distances is the exact signed distance inside and a close one outside.
// (0.70710678f is the C's literal: the nearest float to 1 / sqrt(2), as FRAC_1_SQRT_2 is)
#[allow(clippy::approx_constant, clippy::too_many_arguments)]
#[inline]
fn ch_alpha(cx: f32, cy: f32, hw: f32, hh: f32, k: f32, px: f32, py: f32, filled: bool, t: i32,
) -> f32 {
    let ax = (px - cx).abs();
    let ay = (py - cy).abs();
    let d = (ax - hw).max(ay - hh).max((ax + ay - k) * 0.70710678);
    let mut a = cov(d);
    if !filled {
        a = a.min(cov(-(d + t as f32)));
    }
    a
}

/// Rect with 45-degree cut corners (ch px), same filled/outline rules as canvas_round_rect.
pub fn canvas_chamfer_rect(c: &mut Canvas, r: Rect, mut ch: i32, gray: u8, filled: bool, t: i32) {
    if rect_is_empty(r) {
        return;
    }
    let maxc = (if r.w < r.h { r.w } else { r.h }) / 2;
    if ch > maxc {
        ch = maxc;
    }
    if ch < 0 {
        ch = 0;
    }
    let b = rect_intersect(r, c.clip);
    let hw = r.w as f32 * 0.5;
    let hh = r.h as f32 * 0.5;
    let cx = r.x as f32 + hw;
    let cy = r.y as f32 + hh;
    let k = hw + hh - ch as f32;
    // As in canvas_round_rect: away from the cut corners a row's coverage depends on y only.
    let e = ch + t + 2;
    let (m0, m1) = (r.x + e, r.x + r.w - e);
    for y in b.y..b.y + b.h {
        let py = y as f32 + 0.5;
        let row = y as usize * c.stride as usize;
        let mut x = b.x;
        while x < b.x + b.w {
            if x >= m0 && x < m1 {
                let a = ch_alpha(cx, cy, hw, hh, k, x as f32 + 0.5, py, filled, t);
                let x1 = if m1 < b.x + b.w { m1 } else { b.x + b.w };
                if a >= 1.0 {
                    c.px[row + x as usize..row + x1 as usize].fill(gray);
                } else if a > 0.0 {
                    for q in x..x1 {
                        blend_px(&mut c.px[row + q as usize], gray, a);
                    }
                }
                x = x1;
                continue;
            }
            let a = ch_alpha(cx, cy, hw, hh, k, x as f32 + 0.5, py, filled, t);
            if a > 0.0 {
                blend_px(&mut c.px[row + x as usize], gray, a);
            }
            x += 1;
        }
    }
}

/// `gray` over each corner of r that lies outside a filled shape, `cover` giving the shape's coverage of the pixel
/// centred at (px, py): only the four corner boxes `k` px a side are walked, the rest of r being inside the shape.
fn corners_outside(c: &mut Canvas, r: Rect, k: i32, gray: u8, cover: impl Fn(f32, f32) -> f32) {
    let k = k.min(r.w).min(r.h).max(0);
    for (x0, y0) in [(r.x, r.y), (r.x + r.w - k, r.y), (r.x, r.y + r.h - k), (r.x + r.w - k, r.y + r.h - k)] {
        let b = rect_intersect(Rect::new(x0, y0, k, k), c.clip);
        for y in b.y..b.y + b.h {
            let row = y as usize * c.stride as usize;
            for x in b.x..b.x + b.w {
                let a = 1.0 - cover(x as f32 + 0.5, y as f32 + 0.5);
                if a > 0.0 {
                    blend_px(&mut c.px[row + x as usize], gray, a);
                }
            }
        }
    }
}

/// The part of r outside the rounded rect canvas_round_rect fills there, painted gray, its edge antialiased as the
/// shape's is: a picture blitted into r, then this with the paper's gray, shows nothing past the round corners.
pub fn canvas_round_rect_outside(c: &mut Canvas, r: Rect, radius: i32, gray: u8) {
    if rect_is_empty(r) {
        return;
    }
    let radius = radius.min(r.w.min(r.h) / 2).max(0);
    let rr = radius as f32;
    corners_outside(c, r, radius + 1, gray, |px, py| rr_alpha(r, rr, px, py, true, 0));
}

/// The part of r outside the rect with cut corners canvas_chamfer_rect fills there (ch px), painted gray, as
/// canvas_round_rect_outside does for round corners.
pub fn canvas_chamfer_rect_outside(c: &mut Canvas, r: Rect, ch: i32, gray: u8) {
    if rect_is_empty(r) {
        return;
    }
    let ch = ch.min(r.w.min(r.h) / 2).max(0);
    let (hw, hh) = (r.w as f32 * 0.5, r.h as f32 * 0.5);
    let (cx, cy) = (r.x as f32 + hw, r.y as f32 + hh);
    let k = hw + hh - ch as f32;
    corners_outside(c, r, ch + 1, gray, |px, py| ch_alpha(cx, cy, hw, hh, k, px, py, true, 0));
}

/// Filled diamond of "radius" r (center to tip).
pub fn canvas_lozenge(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8) {
    let s = (r * 2.0).round_ties_even() as i32;
    canvas_chamfer_rect(
        c,
        Rect { x: (cx - r).round_ties_even() as i32, y: (cy - r).round_ties_even() as i32, w: s, h: s ,
        },
        s / 2,
        gray,
        true,
        0,
    );
}

/// Axis-aligned crisp lines (used by paper rules). Thickness grows down/right.
pub fn canvas_hline(c: &mut Canvas, mut x0: i32, mut x1: i32, y: i32, t: i32, gray: u8) {
    if x1 < x0 {
        std::mem::swap(&mut x0, &mut x1);
    }
    canvas_fill(c, Rect { x: x0, y, w: x1 - x0, h: t ,
        }, gray,
    );
}
pub fn canvas_vline(c: &mut Canvas, x: i32, mut y0: i32, mut y1: i32, t: i32, gray: u8) {
    if y1 < y0 {
        std::mem::swap(&mut y0, &mut y1);
    }
    canvas_fill(c, Rect { x, y: y0, w: t, h: y1 - y0 ,
        }, gray,
    );
}

/// The dashes of an edge len px long, each `on` long with the gaps about `off`: (start, length) in whole
/// pixels. The nearest whole number of dashes to on-and-off fits, the gaps stretched or squeezed to it, so
/// both ends of the edge are dashes (the corners are solid). An edge too short for two dashes is one run.
fn dash_runs(len: i32, on: i32, off: i32) -> Vec<(i32, i32)> {
    let on = on.max(1);
    if len <= 2 * on {
        return vec![(0, len.max(0))];
    }
    let off = off.max(0);
    let n = (((len + off) as f32 / (on + off) as f32).round() as i32).clamp(2, (len / on).max(2));
    let span = (len - on) as f32 / (n - 1) as f32;
    (0..n).map(|k| ((k as f32 * span).round() as i32, on)).collect()
}

/// A 1-bit 50% dither over r for a screen-only overlay (the link outlines, 2.0.0-rc.12): a checkerboard
/// of DITHER_CELL px squares, so e-ink shows it grainy (a 1 px checker reads as a plain gray line at 300
/// dpi), anchored to the canvas so the pieces and refreshes of one band line up (a pixel's value depends
/// only on where it is). Clipped like canvas_fill.
/// The link outlines' dither cell, px (2 at 300 dpi: visibly grainy, still a fine band).
pub const DITHER_CELL: i32 = 2;

pub fn canvas_fill_dither(c: &mut Canvas, r: Rect) {
    let b = rect_intersect(rect_intersect(r, c.clip), Rect { x: 0, y: 0, w: c.w, h: c.h });
    if rect_is_empty(b) {
        return;
    }
    for y in b.y..b.y + b.h {
        let row = (y * c.stride) as usize;
        for x in b.x..b.x + b.w {
            c.px[row + x as usize] = if (x.div_euclid(DITHER_CELL) + y.div_euclid(DITHER_CELL)) & 1 == 0 { 0 } else { 255 };
        }
    }
}

/// canvas_fill_dither as an overlay that only darkens: the checker's black squares over r, its white ones leaving
/// what is there, so ink under it stays ink (Symmetry's guide, issue #401). Only 0 is written: a 1-bit refresh shows
/// it as it is, and a grayscale one takes it off clean. Clipped like canvas_fill.
pub fn canvas_darken_dither(c: &mut Canvas, r: Rect) {
    let b = rect_intersect(rect_intersect(r, c.clip), Rect { x: 0, y: 0, w: c.w, h: c.h });
    if rect_is_empty(b) {
        return;
    }
    for y in b.y..b.y + b.h {
        let row = (y * c.stride) as usize;
        for x in b.x..b.x + b.w {
            if (x.div_euclid(DITHER_CELL) + y.div_euclid(DITHER_CELL)) & 1 == 0 {
                c.px[row + x as usize] = 0;
            }
        }
    }
}

/// A rectangle outlined by a dithered band (canvas_fill_dither) `thick` px wide inside r, continuous and
/// with square corners, over a white halo of `halo` px on both sides of every edge so it reads over ink
/// and rules alike: the link areas' outline (2.0.0-rc.12; it was canvas_dash_rect's fine dots). Only 0
/// and 255; clipped like canvas_fill.
pub fn canvas_dither_rect(c: &mut Canvas, r: Rect, thick: i32, halo: i32) {
    if rect_is_empty(r) || thick <= 0 {
        return;
    }
    let t = thick.min(r.w).min(r.h);
    let edges = [
        Rect { x: r.x, y: r.y, w: r.w, h: t },
        Rect { x: r.x, y: r.y + r.h - t, w: r.w, h: t },
        Rect { x: r.x, y: r.y, w: t, h: r.h },
        Rect { x: r.x + r.w - t, y: r.y, w: t, h: r.h },
    ];
    if halo > 0 {
        for e in edges {
            canvas_fill(c, rect_inflate(e, halo), 255);
        }
    }
    for e in edges {
        canvas_fill_dither(c, e);
    }
}

/// A polyline as a continuous dithered band: a square pen `thick` px wide walks the path stamping
/// canvas_fill_dither, so a path drawn piece by piece (each piece starting at the last one's final point)
/// is the path drawn whole, pixel for pixel, the pattern anchored to the canvas. Each segment's length is
/// rounded to a whole pixel and its final point is never stamped (the next piece's first). With `halo` > 0
/// a white band of `halo` px goes down first on both sides; a caller drawing in pieces passes 0. The link
/// lasso and snapped link outlines (2.0.0-rc.12; they were canvas_dash_poly's dashes). Only 0 and 255.
pub fn canvas_dither_poly(c: &mut Canvas, pts: &[(f32, f32)], thick: i32, halo: i32) {
    if pts.len() < 2 || thick <= 0 {
        return;
    }
    let square = |x: f32, y: f32, t: i32| Rect {
        x: (x - t as f32 / 2.0 + 0.5).floor() as i32,
        y: (y - t as f32 / 2.0 + 0.5).floor() as i32,
        w: t,
        h: t,
    };
    let seg_len = |a: (f32, f32), b: (f32, f32)| -> i32 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt();
        if l.is_finite() { l.round().min(1.0e6) as i32 } else { 0 }
    };
    for pass in [true, false] {
        if pass && halo <= 0 {
            continue;
        }
        for w in pts.windows(2) {
            let l = seg_len(w[0], w[1]);
            for t in 0..l {
                let f = t as f32 / l as f32;
                let (x, y) = (w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f);
                if pass {
                    canvas_fill(c, square(x, y, thick + 2 * halo), 255);
                } else {
                    canvas_fill_dither(c, square(x, y, thick));
                }
            }
        }
    }
}

/// A dashed rectangle for an overlay that is not ink: `thick` px dashes, `on` long with about `off` between,
/// along the four edges of r (drawn inside it, as canvas_rect_outline does), each edge starting and ending
/// on a dash so the corners are solid. A white halo band of `halo` px on both sides of every edge goes down
/// first, so the dashes read over ink and over rules alike. Only 0 and 255, so a 1-bit refresh shows it
/// as it is; everything is clipped to the canvas's clip like canvas_fill.
pub fn canvas_dash_rect(c: &mut Canvas, r: Rect, thick: i32, on: i32, off: i32, halo: i32) {
    if rect_is_empty(r) || thick <= 0 {
        return;
    }
    let t = thick.min(r.w).min(r.h);
    let top = Rect { x: r.x, y: r.y, w: r.w, h: t ,
    };
    let bottom = Rect { x: r.x, y: r.y + r.h - t, w: r.w, h: t ,
    };
    let left = Rect { x: r.x, y: r.y, w: t, h: r.h ,
    };
    let right = Rect { x: r.x + r.w - t, y: r.y, w: t, h: r.h ,
    };
    if halo > 0 {
        for e in [top, bottom, left, right] {
            canvas_fill(c, Rect { x: e.x - halo, y: e.y - halo, w: e.w + 2 * halo, h: e.h + 2 * halo ,
                }, 255,
            );
        }
    }
    for (x, w) in dash_runs(r.w, on, off) {
        canvas_fill(c, Rect { x: r.x + x, y: top.y, w, h: t ,
            }, 0,
        );
        canvas_fill(c, Rect { x: r.x + x, y: bottom.y, w, h: t ,
            }, 0,
        );
    }
    for (y, h) in dash_runs(r.h, on, off) {
        canvas_fill(c, Rect { x: left.x, y: r.y + y, w: t, h ,
            }, 0,
        );
        canvas_fill(c, Rect { x: right.x, y: r.y + y, w: t, h ,
            }, 0,
        );
    }
}

/// A dashed polyline for an overlay that is not ink (the lasso around a link's area): a square pen
/// `thick` px wide walks the path, on for `on` px and off for `off` px measured along it, starting `phase` px
/// into that pattern, and the phase at the path's end comes back, so a path drawn piece by piece (each piece
/// starting at the last one's final point, with the phase the last one returned) is the path drawn whole,
/// pixel for pixel. Lengths are counted in whole pixels per segment (each segment's length rounded), which is
/// what keeps the pieces exact; the pen's own width counts toward a dash, so a horizontal or vertical run
/// shows dashes `on` long and gaps `off` long. A path's final point is never stamped: it is the next piece's
/// first. With `halo` > 0 a white band of `halo` px goes down first on both sides of the whole path (dashes
/// and gaps), so the dashes read over ink; drawn piece by piece, a halo may clip the end of the piece before,
/// so a caller that draws in pieces passes 0. Only 0 and 255; clipped to the canvas's clip like canvas_fill.
pub fn canvas_dash_poly(c: &mut Canvas, pts: &[(f32, f32)], thick: i32, on: i32, off: i32, halo: i32, phase: i32,
) -> i32 {
    let period = (on.max(0) + off.max(0)).max(1);
    let mut ph = phase.rem_euclid(period);
    if pts.len() < 2 {
        return ph;
    }
    // the samples a dash inks: the pen's width already adds thick - 1 px to every run of them
    let ink_len = if off <= 0 { period } else { (on - (thick - 1)).max(1).min(on.max(1)) };
    let stamp = |c: &mut Canvas, x: f32, y: f32, t: i32, gray: u8| {
        let x0 = (x - t as f32 / 2.0 + 0.5).floor() as i32;
        let y0 = (y - t as f32 / 2.0 + 0.5).floor() as i32;
        canvas_fill(c, Rect { x: x0, y: y0, w: t, h: t ,
            }, gray,
        );
    };
    // the integer length of each segment, the same in the whole path and in any piece of it
    let seg_len = |a: (f32, f32), b: (f32, f32)| -> i32 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt();
        if l.is_finite() { l.round().min(1.0e6) as i32 } else { 0 }
    };
    if thick > 0 && halo > 0 {
        let ht = thick + 2 * halo;
        for w in pts.windows(2) {
            let l = seg_len(w[0], w[1]);
            for t in 0..l {
                let f = t as f32 / l as f32;
                stamp(c, w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f, ht, 255,
                );
            }
        }
    }
    for w in pts.windows(2) {
        let l = seg_len(w[0], w[1]);
        if thick > 0 && on > 0 {
            for t in 0..l {
                if (ph + t) % period < ink_len {
                    let f = t as f32 / l as f32;
                    stamp(c, w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f, thick, 0,
                    );
                }
            }
        }
        ph = (ph + l % period) % period;
    }
    ph
}

/// A dotted polyline for a screen-only overlay: round dots of radius `r` at `pitch` px along
/// the path. A white ring of `halo` px is painted first, so the dots read over ink and paper
/// rules alike. Only 0 and 255 are written. `phase` is distance already walked into the current
/// pitch; the returned phase lets a path be painted in pieces without changing the dot spacing.
/// As with canvas_dash_poly, each segment's length is rounded to a whole pixel and the final
/// point is included, so adjoining pieces can share their boundary point.
fn dot_pass(
    c: &mut Canvas,
    pts: &[(f32, f32)],
    radius: i32,
    pitch: i32,
    phase: i32,
    gray: u8,
) -> i32 {
    if pts.is_empty() {
        return phase;
    }
    // A dot is a binary raster disc, centred on the logical pixel coordinates supplied by the
    // path. The clip includes the canvas bounds, as it does for canvas_fill.
    let stamp = |c: &mut Canvas, x: f32, y: f32| {
        if radius < 0 || !x.is_finite() || !y.is_finite() {
            return;
        }
        let b = rect_intersect(
            Rect {
                x: (x - radius as f32).floor() as i32,
                y: (y - radius as f32).floor() as i32,
                w: 2 * radius + 1,
                h: 2 * radius + 1,
            },
            c.clip,
        );
        let rr = radius as f32 * radius as f32;
        for py in b.y..b.y + b.h {
            let dy = py as f32 - y;
            for px in b.x..b.x + b.w {
                let dx = px as f32 - x;
                if fmla(dx, dx, dy * dy) <= rr {
                    c.px[(py * c.stride + px) as usize] = gray;
                }
            }
        }
    };
    let seg_len = |a: (f32, f32), b: (f32, f32)| -> i32 {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt();
        if l.is_finite() {
            l.round().min(1.0e6) as i32
        } else {
            0
        }
    };
    if pts.len() == 1 {
        if phase == 0 {
            stamp(c, pts[0].0, pts[0].1);
        }
        return phase;
    }
    let mut ph = phase;
    for w in pts.windows(2) {
        let len = seg_len(w[0], w[1]);
        let first = if ph == 0 { 0 } else { pitch - ph };
        let mut t = first;
        while t <= len {
            let f = if len > 0 { t as f32 / len as f32 } else { 0.0 };
            stamp(
                c,
                w[0].0 + (w[1].0 - w[0].0) * f,
                w[0].1 + (w[1].1 - w[0].1) * f,
            );
            t += pitch;
        }
        ph = (ph + len % pitch).rem_euclid(pitch);
    }
    ph
}

pub fn canvas_dot_poly(
    c: &mut Canvas,
    pts: &[(f32, f32)],
    r: i32,
    pitch: i32,
    halo: i32,
    phase: i32,
) -> i32 {
    let pitch = pitch.max(1);
    let phase = phase.rem_euclid(pitch);
    // Paint all halos first, so no halo erases a neighbouring dot's black core.
    if halo > 0 {
        dot_pass(c, pts, r.max(0).saturating_add(halo), pitch, phase, 255);
    }
    dot_pass(c, pts, r.max(0), pitch, phase, 0)
}

/// Antialiased line with round caps; width in px (may be fractional). Opaque paint (not deposit).
pub fn canvas_line_aa(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, gray: u8) {
    let hw = width * 0.5;
    let b = rect_intersect(rect_from_points(x0, y0, x1, y1, hw + 1.0), c.clip);
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = fmla(dx, dx, dy * dy);
    for y in b.y..b.y + b.h {
        let py = y as f32 + 0.5;
        // The capsule lies inside this infinite strip. Restrict work to its row span,
        // then retain the original coverage arithmetic for identical edge pixels and caps.
        let (left, right) = if dy != 0.0 && len2.is_finite() {
            let centre = x0 as f64 + (py as f64 - y0 as f64) * dx as f64 / dy as f64;
            let reach = (hw as f64 + 0.5).max(0.0) * (len2 as f64).sqrt() / (dy as f64).abs();
            (b.x.max(((centre - reach).floor() as i32).saturating_sub(2)),
             (b.x + b.w).min(((centre + reach).ceil() as i32).saturating_add(2)))
        } else { (b.x, b.x + b.w) };
        for x in left..right {
            let px = x as f32 + 0.5;
            let t = if len2 > 0.0 { clampf(fmla(px - x0, dx, (py - y0) * dy) / len2, 0.0, 1.0) } else { 0.0 };
            let ex = px - fmla(dx, t, x0);
            let ey = py - fmla(dy, t, y0);
            let a = cov(fmla(ex, ex, ey * ey).sqrt() - hw);
            if a > 0.0 {
                blend_px(&mut c.px[(y * c.stride + x) as usize], gray, a);
            }
        }
    }
}

#[cfg(test)]
fn canvas_line_aa_reference(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, gray: u8) {
    let hw = width * 0.5;
    let b = rect_intersect(rect_from_points(x0, y0, x1, y1, hw + 1.0), c.clip);
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len2 = fmla(dx, dx, dy * dy);
    for y in b.y..b.y + b.h {
        let py = y as f32 + 0.5;
        for x in b.x..b.x + b.w {
            let px = x as f32 + 0.5;
            let t = if len2 > 0.0 { clampf(fmla(px - x0, dx, (py - y0) * dy) / len2, 0.0, 1.0) } else { 0.0 };
            let ex = px - fmla(dx, t, x0);
            let ey = py - fmla(dy, t, y0);
            let a = cov(fmla(ex, ex, ey * ey).sqrt() - hw);
            if a > 0.0 {
                blend_px(&mut c.px[(y * c.stride + x) as usize], gray, a);
            }
        }
    }
}

/// Binary Bayer fill for a map node: 0 empty, 1 quarter, 2 half, 3 three quarters, 4 solid.
/// Pattern cells are 2 by 2 pixels and anchored to screen coordinates.
pub fn canvas_disc_pattern(c: &mut Canvas, cx: f32, cy: f32, radius: f32, level: i32) {
    const BAYER: [[i32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    if radius <= 0.0 || !radius.is_finite() || c.px.is_empty() { return; }
    let b = rect_intersect(rect_from_points(cx, cy, cx, cy, radius), c.clip);
    let threshold = level.clamp(0, 4) * 4;
    for y in b.y..b.y+b.h {
        for x in b.x..b.x+b.w {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if fmla(dx, dx, dy * dy) <= radius * radius {
                let black = BAYER[((y / 2) & 3) as usize][((x / 2) & 3) as usize] < threshold;
                c.px[(y * c.stride + x) as usize] = if black { 0 } else { 255 };
            }
        }
    }
}

/// Antialiased filled disc painted toward gray with alpha in 0..1 (normal "over" blend).
pub fn canvas_disc_aa(c: &mut Canvas, cx: f32, cy: f32, r: f32, gray: u8, alpha: f32) {
    let b = rect_intersect(rect_from_points(cx, cy, cx, cy, r + 1.0), c.clip);
    for y in b.y..b.y + b.h {
        let py = y as f32 + 0.5 - cy;
        for x in b.x..b.x + b.w {
            let px = x as f32 + 0.5 - cx;
            let a = cov(fmla(px, px, py * py).sqrt() - r) * alpha;
            if a > 0.0 {
                blend_px(&mut c.px[(y * c.stride + x) as usize], gray, a);
            }
        }
    }
}

/// Ink deposit: darken-only blend. dst = dst - (dst - ink) * a, only if that is darker.
/// (clang contracts `*p - (*p - ink) * a` into one multiply-add, as its default -ffp-contract=on
/// allows; see fmla.)
#[inline]
pub fn canvas_deposit_px(c: &mut Canvas, x: i32, y: i32, ink: u8, a: f32) {
    if x < c.clip.x || y < c.clip.y || x >= c.clip.x + c.clip.w || y >= c.clip.y + c.clip.h {
        return;
    }
    canvas_deposit_px_in(c, x, y, ink, a);
}

/// canvas_deposit_px for a pixel already inside c.clip: the brush clips each dab's box to the clip,
/// so its per-pixel loop (the hot path when drawing over an image or a dense page) need not test
/// the four bounds again for every pixel it deposits.
#[inline]
pub fn canvas_deposit_px_in(c: &mut Canvas, x: i32, y: i32, ink: u8, a: f32) {
    let p = &mut c.px[(y * c.stride + x) as usize];
    if *p <= ink {
        return;
    }
    let v = (fmla(-((*p - ink) as f32), a, *p as f32) + 0.5) as i32;
    if v < *p as i32 {
        *p = v as u8;
    }
}

/// Paper restore, the deposit's mirror (erase strokes): lighten-only toward the paper value under
/// the pixel, never past it. dst = dst + (paper - dst) * a, only if that is lighter; a >= 0.999
/// lands exactly on the paper.
/// (`*p + (paper - *p) * a` is one contracted multiply-add in the C build, as above.)
#[inline]
pub fn canvas_restore_px(c: &mut Canvas, x: i32, y: i32, paper: u8, a: f32) {
    if x < c.clip.x || y < c.clip.y || x >= c.clip.x + c.clip.w || y >= c.clip.y + c.clip.h {
        return;
    }
    canvas_restore_px_in(c, x, y, paper, a);
}

/// canvas_restore_px for a pixel already inside c.clip (see canvas_deposit_px_in): the brush's
/// erase path, which clips its dab's box the same way.
#[inline]
pub fn canvas_restore_px_in(c: &mut Canvas, x: i32, y: i32, paper: u8, a: f32) {
    let p = &mut c.px[(y * c.stride + x) as usize];
    if *p >= paper {
        return;
    }
    if a >= 0.999 {
        *p = paper;
        return;
    }
    let v = (fmla((paper - *p) as f32, a, *p as f32) + 0.5) as i32;
    if v > *p as i32 {
        *p = if v < paper as i32 { v as u8 } else { paper };
    }
}

/// Copy src rect to dst at (dx,dy), clipped by dst clip.
pub fn canvas_blit(dst: &mut Canvas, src: &Canvas, srect: Rect, dx: i32, dy: i32) {
    let s = rect_intersect(srect, Rect { x: 0, y: 0, w: src.w, h: src.h ,
        },
    );
    let d = rect_intersect(Rect { x: dx, y: dy, w: s.w, h: s.h ,
        }, dst.clip,
    );
    for y in d.y..d.y + d.h {
        let sy = s.y + (y - dy);
        let sx = s.x + (d.x - dx);
        let to = (y * dst.stride + d.x) as usize;
        let from = (sy * src.stride + sx) as usize;
        dst.px[to..to + d.w as usize].copy_from_slice(&src.px[from..from + d.w as usize]);
    }
}

// The two downsamples read a whole page for a thumbnail or a paper's preview: the pens are read
// every 64 rows of it (work_pump, common.h).
/// The source span each output coordinate of a box-filter resample covers: its first source pixel
/// and one past its last, clamped to the source. The spans depend on one axis only, so they are made
/// once per axis rather than once per output pixel (a page-to-thumbnail resample is millions of
/// output-box reads, and this was two 64-bit divisions per output pixel on top of them).
fn resample_spans(dst_n: i32, src_n: i32) -> Vec<(i32, i32)> {
    let mut v = Vec::with_capacity(dst_n.max(0) as usize);
    for i in 0..dst_n {
        let a = (i as i64 * src_n as i64 / dst_n as i64) as i32;
        let mut b = ((i + 1) as i64 * src_n as i64 / dst_n as i64) as i32;
        if b <= a {
            b = a + 1;
        }
        v.push((a, b.min(src_n)));
    }
    v
}

/// Box-filter downsample whole src into dst (dst size defines the scale).
pub fn canvas_downsample(dst: &mut Canvas, src: &Canvas) {
    let xs = resample_spans(dst.w, src.w);
    let ys = resample_spans(dst.h, src.h);
    for y in 0..dst.h {
        let (sy0, sy1) = ys[y as usize];
        if (sy0 >> 6) != (sy1 >> 6) {
            work_pump();
        }
        for x in 0..dst.w {
            let (sx0, sx1) = xs[x as usize];
            let w = (sx1 - sx0) as usize;
            let mut sum = 0u32;
            for yy in sy0..sy1 {
                let at = (yy * src.stride + sx0) as usize;
                for &v in &src.px[at..at + w] {
                    sum += v as u32;
                }
            }
            let n = ((sy1 - sy0) * (sx1 - sx0)) as u32;
            dst.px[(y * dst.stride + x) as usize] = (sum + n / 2).checked_div(n).map_or(255, |v| v as u8);
        }
    }
}

/// Downsample keeping thin dark lines visible: each output pixel blends the box average
/// toward the box minimum (weight 0..1). Used for paper previews.
pub fn canvas_downsample_keep_lines(dst: &mut Canvas, src: &Canvas, weight: f32) {
    let xs = resample_spans(dst.w, src.w);
    let ys = resample_spans(dst.h, src.h);
    for y in 0..dst.h {
        let (sy0, sy1) = ys[y as usize];
        if (sy0 >> 6) != (sy1 >> 6) {
            work_pump();
        }
        for x in 0..dst.w {
            let (sx0, sx1) = xs[x as usize];
            let w = (sx1 - sx0) as usize;
            let (mut sum, mut mn) = (0u32, 255u8);
            for yy in sy0..sy1 {
                let at = (yy * src.stride + sx0) as usize;
                for &v in &src.px[at..at + w] {
                    sum += v as u32;
                    mn = mn.min(v);
                }
            }
            let n = ((sy1 - sy0) * (sx1 - sx0)) as u32;
            let avg = if n != 0 { sum as f32 / n as f32 } else { 255.0 };
            let v = lerpf(avg, mn as f32, weight);
            dst.px[(y * dst.stride + x) as usize] = v.round_ties_even() as i32 as u8;
        }
    }
}

// Rows compared eight bytes at a time: a slice's == is memcmp, which goes a byte at a time in the Kindle's C library
// (musl), and so did the search of a changed row's ends. On the Scribe an app's pass took 16.0 ms to compare the
// whole screen so and 5.9 a word at a time (issue #598).

/// Whether every pixel of `r` (cut to the canvas) in which `now` differs from `was` is black or white, 0 or 255, in
/// both: what a two-level refresh takes from one to the other (display.rs display_quick, issues #599, #651). A pixel
/// that is the same in both counts for nothing, whatever its gray. `was` and `now` are canvases of one size; false
/// when they are not, or hold no pixels there. True for a rect with nothing of it on the canvas.
///
/// Eight pixels at a time: a byte is 0 or 255 when each of its bits but the lowest is the bit below it, so
/// `v ^ (v << 1)` holds a bit above a byte's lowest (where the byte below's top bit lands) only in a gray one.
pub fn canvas_changed_two_level(was: &Canvas, now: &Canvas, r: Rect) -> bool {
    if (was.w, was.h) != (now.w, now.h) {
        return false;
    }
    let r = rect_intersect(r, Rect { x: 0, y: 0, w: now.w, h: now.h });
    if rect_is_empty(r) {
        return true;
    }
    let (x0, w) = (r.x as usize, r.w as usize);
    let short = |c: &Canvas| (c.stride.max(0) as usize) < x0 + w || c.px.len() < c.stride as usize * (r.y + r.h) as usize;
    if short(was) || short(now) {
        return false;
    }
    fn row(c: &Canvas, y: i32, x0: usize, w: usize) -> &[u8] {
        &c.px[y as usize * c.stride as usize + x0..][..w]
    }
    let level = |p: u8| p == 0 || p == 255;
    (r.y..r.y + r.h).all(|y| {
        let (a, b) = (row(was, y, x0, w).chunks_exact(8), row(now, y, x0, w).chunks_exact(8));
        a.remainder().iter().zip(b.remainder()).all(|(&p, &q)| p == q || (level(p) && level(q)))
            && a.zip(b).all(|(p, q)| {
                let (p, q) = (row_word(p), row_word(q));
                p == q || (gray_bits(p) | gray_bits(q)) & unlike_bytes(p, q) == 0
            })
    })
}

const BYTES_LOW: u64 = 0x0101_0101_0101_0101;

/// A word with a bit set in each of its bytes that is a gray, neither 0 nor 255, and none in the others.
#[inline]
fn gray_bits(v: u64) -> u64 {
    (v ^ (v << 1)) & !BYTES_LOW
}

/// A word whose bytes are 255 where `p` and `q` have unlike bytes and 0 where they are the same.
#[inline]
fn unlike_bytes(p: u64, q: u64) -> u64 {
    let d = p ^ q;
    let low7 = !(BYTES_LOW << 7);
    // (a byte's top bit set when any bit of it is: its low seven carried up into it, or its own)
    ((((d & low7) + low7) | d) >> 7 & BYTES_LOW) * 255
}

/// Eight bytes of a row, from `chunks_exact(8)`, as one word.
#[inline]
fn row_word(b: &[u8]) -> u64 {
    <[u8; 8]>::try_from(b).map_or(0, u64::from_ne_bytes)
}

/// Whether two rows of the same length hold the same bytes.
fn bytes_same(a: &[u8], b: &[u8]) -> bool {
    let (wa, wb) = (a.chunks_exact(8), b.chunks_exact(8));
    wa.remainder() == wb.remainder() && wa.zip(wb).all(|(p, q)| row_word(p) == row_word(q))
}

/// The first place where two rows of the same length differ.
fn first_unlike(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len() - a.len() % 8;
    let from = a[..n].chunks_exact(8).zip(b[..n].chunks_exact(8)).position(|(p, q)| row_word(p) != row_word(q));
    (from.map_or(n, |k| 8 * k)..a.len()).find(|&x| a[x] != b[x])
}

/// The last place where two rows of the same length differ.
fn last_unlike(a: &[u8], b: &[u8]) -> Option<usize> {
    let n = a.len() - a.len() % 8;
    if let Some(x) = (n..a.len()).rev().find(|&x| a[x] != b[x]) {
        return Some(x);
    }
    let k = a[..n].chunks_exact(8).zip(b[..n].chunks_exact(8)).rposition(|(p, q)| row_word(p) != row_word(q))?;
    (8 * k..8 * k + 8).rev().find(|&x| a[x] != b[x])
}

/// The smallest rect that holds every pixel of `at` in which `now` differs from `was`, in `now`'s pixels: `was` is what
/// that part of `now` held before (a copy of the part, as kithost.rs kit_keep makes one, or of the whole canvas when
/// `at` is all of it). Empty when nothing differs; the whole of `at` when `was` is not the part's size or the part is
/// not inside `now`. (What a frame drawn again changed of the one before it, or of a part of it.)
pub fn canvas_changed_rect(was: &Canvas, now: &Canvas, at: Rect) -> Rect {
    let (w, h) = (at.w.max(0) as usize, at.h.max(0) as usize);
    let (ws, ns) = (was.stride.max(0) as usize, now.stride.max(0) as usize);
    let inside = at.x >= 0 && at.y >= 0 && at.x as i64 + at.w as i64 <= now.w as i64 && at.y as i64 + at.h as i64 <= now.h as i64;
    if (was.w, was.h) != (at.w, at.h) || !inside || ws < w || ns < at.x as usize + w || was.px.len() < ws * h || now.px.len() < ns * (at.y as usize + h) {
        return at;
    }
    let (ax, ay) = (at.x as usize, at.y as usize);
    let before = |y: usize| &was.px[y * ws..y * ws + w];
    let after = |y: usize| &now.px[(ay + y) * ns + ax..(ay + y) * ns + ax + w];
    let differs = |y: &usize| !bytes_same(before(*y), after(*y));
    let Some(y0) = (0..h).find(differs) else { return RECT_EMPTY };
    let y1 = (y0..h).rev().find(differs).unwrap_or(y0);
    let (mut x0, mut x1) = (w, 0);
    for y in y0..=y1 {
        let (ra, rb) = (before(y), after(y));
        if let Some(x) = first_unlike(&ra[..x0], &rb[..x0]) {
            x0 = x;
        }
        if let Some(x) = last_unlike(&ra[x1..], &rb[x1..]) {
            x1 += x;
        }
    }
    Rect { x: at.x + x0 as i32, y: at.y + y0 as i32, w: (x1 + 1 - x0) as i32, h: (y1 + 1 - y0) as i32 }
}

/// `canvas_changed_rect` for a part of the canvas: the smallest rect that holds every pixel of `at` in which `now`
/// differs from `was`, two canvases of one size. The whole of `at` when they are not, or `at` is not inside them.
pub fn canvas_changed_in(was: &Canvas, now: &Canvas, at: Rect) -> Rect {
    let whole = Rect { x: 0, y: 0, w: now.w, h: now.h };
    let short = |c: &Canvas| c.stride < c.w || (c.px.len() as i64) < c.stride as i64 * c.h as i64;
    if (was.w, was.h) != (now.w, now.h) || short(was) || short(now) || !rect_contains_rect(whole, at) {
        return at;
    }
    if rect_is_empty(at) {
        return RECT_EMPTY;
    }
    fn row(c: &Canvas, y: i32, at: Rect) -> &[u8] {
        &c.px[y as usize * c.stride as usize + at.x as usize..][..at.w as usize]
    }
    let mut r = RECT_EMPTY;
    for y in at.y..at.y + at.h {
        let (a, b) = (row(was, y, at), row(now, y, at));
        if let (false, Some(x0), Some(x1)) = (bytes_same(a, b), first_unlike(a, b), last_unlike(a, b)) {
            r = rect_union(r, Rect { x: at.x + x0 as i32, y, w: (x1 + 1 - x0) as i32, h: 1 });
        }
    }
    r
}

/// What changed in `within`, taken apart where the changes lie far apart: the parts of it in which `now` differs from
/// `was`, top to bottom, in `now`'s pixels. `was` is what the part `at` of `now` held before, as for
/// canvas_changed_rect, and `within` a box inside `at` that holds every pixel that differs (canvas_changed_rect's
/// answer for the two).
///
/// Its rows are taken in bands: a band ends where `gap` rows or more in a row are the same in both (a gap under 1 is
/// 1), and each band is the box of what differs in its rows, with columns of its own. Then, top to bottom, a band is
/// joined to the part before it while the box of the two stays under `under` pixels; and while more than `most` parts
/// remain (at least 1), the two nearest neighbours (the fewest rows between them; the topmost two of those) are joined
/// into their box. None when nothing differs; `within` whole, as one part, when `was` is not `at`'s size, `at` is not
/// inside `now`, or `within` is not inside `at`.
///
/// Its work is that of `within` alone: each of its rows compared once, and a row that differs searched from its ends
/// no further than its band's columns so far, as canvas_changed_rect searches.
pub fn canvas_changed_bands(
    was: &Canvas,
    now: &Canvas,
    at: Rect,
    within: Rect,
    gap: i32,
    under: i64,
    most: usize,
) -> Vec<Rect> {
    if rect_is_empty(within) {
        return Vec::new();
    }
    let (ws, ns) = (was.stride.max(0) as usize, now.stride.max(0) as usize);
    let (aw, ah) = (at.w.max(0) as usize, at.h.max(0) as usize);
    let inside = at.x >= 0 && at.y >= 0;
    let inside = inside && at.x as i64 + at.w as i64 <= now.w as i64 && at.y as i64 + at.h as i64 <= now.h as i64;
    if (was.w, was.h) != (at.w, at.h)
        || !inside
        || !rect_contains_rect(at, within)
        || ws < aw
        || ns < at.x as usize + aw
        || was.px.len() < ws * ah
        || now.px.len() < ns * (at.y as usize + ah)
    {
        return vec![within];
    }
    let (w, h) = (within.w as usize, within.h as usize);
    let (ox, oy) = ((within.x - at.x) as usize, (within.y - at.y) as usize);
    let (nx, ny) = (within.x as usize, within.y as usize);
    let before = |y: usize| &was.px[(oy + y) * ws + ox..][..w];
    let after = |y: usize| &now.px[(ny + y) * ns + nx..][..w];
    let gap = gap.max(1) as usize;
    // each band: its first and last rows that differ and its first and last columns that differ, all within's
    let mut bands: Vec<(usize, usize, usize, usize)> = Vec::new();
    for y in 0..h {
        let (ra, rb) = (before(y), after(y));
        if ra == rb {
            continue;
        }
        match bands.last_mut() {
            // (fewer than `gap` rows the same since the band's last that differs)
            Some(b) if y - b.1 <= gap => {
                if let Some(x) = (0..b.2).find(|&x| ra[x] != rb[x]) {
                    b.2 = x;
                }
                if let Some(x) = (b.3 + 1..w).rev().find(|&x| ra[x] != rb[x]) {
                    b.3 = x;
                }
                b.1 = y;
            }
            _ => {
                let x0 = (0..w).find(|&x| ra[x] != rb[x]).unwrap_or(0);
                let x1 = (x0..w).rev().find(|&x| ra[x] != rb[x]).unwrap_or(x0);
                bands.push((y, y, x0, x1));
            }
        }
    }
    let area = |r: Rect| r.w as i64 * r.h as i64;
    let mut parts: Vec<Rect> = Vec::with_capacity(bands.len());
    for (y0, y1, x0, x1) in bands {
        let (x, y) = (within.x + x0 as i32, within.y + y0 as i32);
        let band = Rect { x, y, w: (x1 + 1 - x0) as i32, h: (y1 + 1 - y0) as i32 };
        match parts.last_mut() {
            Some(last) if area(rect_union(*last, band)) < under => *last = rect_union(*last, band),
            _ => parts.push(band),
        }
    }
    while parts.len() > most.max(1) {
        let apart = |k: usize| parts[k].y - (parts[k - 1].y + parts[k - 1].h);
        let k = (1..parts.len()).min_by_key(|&k| apart(k)).unwrap_or(1);
        parts[k - 1] = rect_union(parts[k - 1], parts[k]);
        parts.remove(k);
    }
    parts
}

/// Scales src into box keeping its aspect (box filter down, nearest up), centered in box.
pub fn canvas_blit_fit(dst: &mut Canvas, src: &Canvas, box_: Rect) {
    let sc = (box_.w as f32 / src.w as f32).min(box_.h as f32 / src.h as f32);
    let w = (src.w as f32 * sc) as i32;
    let h = (src.h as f32 * sc) as i32;
    let ox = box_.x + (box_.w - w) / 2;
    let oy = box_.y + (box_.h - h) / 2;
    let clip = rect_intersect(Rect { x: ox, y: oy, w, h }, dst.clip);
    // As in canvas_downsample: an output column's source span is the same on every row. A float
    // edge can put a span's end before its start, or both past the source: each end is clamped to
    // 0..=the source's size with the start first, so a span's length is 0 and never a wrap.
    let mut xs: Vec<(i32, i32)> = Vec::with_capacity(clip.w.max(0) as usize);
    for x in clip.x..clip.x + clip.w {
        let sx0 = (((x - ox) as f32 / sc) as i32).min(src.w).max(0);
        let mut sx1 = (((x - ox + 1) as f32 / sc) as i32).max(0);
        if sx1 <= sx0 {
            sx1 = sx0 + 1;
        }
        xs.push((sx0, sx1.min(src.w).max(sx0)));
    }
    for y in clip.y..clip.y + clip.h {
        let sy0 = (((y - oy) as f32 / sc) as i32).min(src.h).max(0);
        let mut sy1 = (((y - oy + 1) as f32 / sc) as i32).max(0);
        if sy1 <= sy0 {
            sy1 = sy0 + 1;
        }
        let sy1 = sy1.min(src.h).max(sy0);
        for (i, x) in (clip.x..clip.x + clip.w).enumerate() {
            let (sx0, sx1) = xs[i];
            let w = (sx1 - sx0) as usize;
            let mut sum = 0u32;
            for yy in sy0..sy1 {
                let at = (yy * src.stride + sx0) as usize;
                for &v in &src.px[at..at + w] {
                    sum += v as u32;
                }
            }
            let n = (sy1 - sy0) as u32 * (sx1 - sx0) as u32;
            dst.px[(y * dst.stride + x) as usize] = sum.checked_div(n).map_or(255, |v| v as u8);
        }
    }
}

/// Invert a rect (used for pressed/selected feedback).
pub fn canvas_invert(c: &mut Canvas, r: Rect) {
    let r = rect_intersect(r, c.clip);
    for y in r.y..r.y + r.h {
        let at = (y * c.stride + r.x) as usize;
        for p in &mut c.px[at..at + r.w as usize] {
            *p = 255 - *p;
        }
    }
}

/// Square tiles of a canvas (MASK_TILE px, from its top left) marked to be drawn again: where taking a
/// stroke off a page can change it (page_render_tiles). A brush given one (BrushState.mask) draws only
/// the pixels of its marked tiles, each exactly as it would without it.
#[derive(Clone, Debug, Default)]
pub struct TileMask {
    /// the canvas's size
    pub w: i32,
    pub h: i32,
    cols: i32,
    rows: i32,
    /// per tile, row after row: marked
    on: Vec<bool>,
    /// marked tiles above and left of each tile corner, (cols + 1) x (rows + 1): whether a rect meets
    /// one is four reads (tile_mask_seal fills it)
    sum: Vec<u32>,
    /// the marked tiles, on the canvas
    bounds: Rect,
}
/// Half the history's patch tile (history.rs PATCH_TILE): taking a stroke off the owner's dense page
/// drew again 10 to 25% faster than with 32 px tiles; 8 px tiles gained little more.
pub const MASK_TILE: i32 = 16;

/// A mask of no tiles for a w x h canvas, or None when the memory is not there.
pub fn tile_mask_new(w: i32, h: i32) -> Option<TileMask> {
    let (cols, rows) = ((w.max(0) + MASK_TILE - 1) / MASK_TILE, (h.max(0) + MASK_TILE - 1) / MASK_TILE);
    let n = cols as usize * rows as usize;
    let mut on = Vec::new();
    let mut sum = Vec::new();
    if on.try_reserve_exact(n).is_err() || sum.try_reserve_exact((cols as usize + 1) * (rows as usize + 1)).is_err() {
        return None;
    }
    on.resize(n, false);
    Some(TileMask { w, h, cols, rows, on, sum, bounds: RECT_EMPTY })
}
/// Marks the tiles r meets (on the canvas).
pub fn tile_mask_mark(m: &mut TileMask, r: Rect) {
    let r = rect_intersect(r, Rect { x: 0, y: 0, w: m.w, h: m.h });
    if rect_is_empty(r) {
        return;
    }
    for ty in r.y / MASK_TILE..=(r.y + r.h - 1) / MASK_TILE {
        let row = (ty * m.cols) as usize;
        m.on[row + (r.x / MASK_TILE) as usize..=row + ((r.x + r.w - 1) / MASK_TILE) as usize].fill(true);
    }
    let (x0, y0) = (r.x / MASK_TILE * MASK_TILE, r.y / MASK_TILE * MASK_TILE);
    let t = Rect { x: x0, y: y0, w: ((r.x + r.w - 1) / MASK_TILE + 1) * MASK_TILE - x0, h: ((r.y + r.h - 1) / MASK_TILE + 1) * MASK_TILE - y0 };
    m.bounds = rect_union(m.bounds, rect_intersect(t, Rect { x: 0, y: 0, w: m.w, h: m.h }));
    m.sum.clear();
}
/// Done marking: tile_mask_hits works from here on.
pub fn tile_mask_seal(m: &mut TileMask) {
    let w = m.cols as usize + 1;
    m.sum.clear();
    m.sum.resize(w * (m.rows as usize + 1), 0); // (reserved by tile_mask_new)
    for ty in 0..m.rows as usize {
        let mut across = 0;
        for tx in 0..m.cols as usize {
            across += m.on[ty * m.cols as usize + tx] as u32;
            m.sum[(ty + 1) * w + tx + 1] = m.sum[ty * w + tx + 1] + across;
        }
    }
}
/// The marked tiles' bounds (empty: none marked).
pub fn tile_mask_bounds(m: &TileMask) -> Rect {
    m.bounds
}
/// How many marked tiles r meets (sealed masks only).
pub fn tile_mask_count(m: &TileMask, r: Rect) -> u32 {
    let r = rect_intersect(r, m.bounds);
    if rect_is_empty(r) {
        return 0;
    }
    let w = m.cols as usize + 1;
    let (x0, x1) = ((r.x / MASK_TILE) as usize, ((r.x + r.w - 1) / MASK_TILE) as usize + 1);
    let (y0, y1) = ((r.y / MASK_TILE) as usize, ((r.y + r.h - 1) / MASK_TILE) as usize + 1);
    m.sum[y1 * w + x1] + m.sum[y0 * w + x0] - m.sum[y0 * w + x1] - m.sum[y1 * w + x0]
}
/// Whether r meets a marked tile (sealed masks only).
#[inline]
pub fn tile_mask_hits(m: &TileMask, r: Rect) -> bool {
    tile_mask_count(m, r) != 0
}
/// The first run of row y's pixels from x0 to before x1 that lie in marked tiles, as (from, to), to
/// excluded; None when there is none (y on the canvas, 0 <= x0 and x1 <= w).
pub fn tile_mask_run(m: &TileMask, y: i32, x0: i32, x1: i32) -> Option<(i32, i32)> {
    if x0 >= x1 {
        return None;
    }
    let row = &m.on[(y / MASK_TILE * m.cols) as usize..][..m.cols as usize];
    let (mut tx, last) = (x0 / MASK_TILE, (x1 - 1) / MASK_TILE);
    while tx <= last && !row[tx as usize] {
        tx += 1;
    }
    if tx > last {
        return None;
    }
    let from = x0.max(tx * MASK_TILE);
    while tx <= last && row[tx as usize] {
        tx += 1;
    }
    Some((from, x1.min(tx * MASK_TILE)))
}

/// The block a live brush's solid shadow keeps (brush.rs SolidShadow; its SHADOW_TILE): at a stroke's first touch of a
/// block the brush copies the whole block from its canvas, aligned to the page and whatever its clip or mask, and from
/// then on works out a solid stroke's deposit, the Shader's wash and the solid erase against that copy. So a canvas filled
/// lazily under a live brush must be valid in whole blocks of SHADOW_TILE px before the stroke first reaches them: a
/// MASK_TILE filled later inside a block already copied leaves the copy holding what was there before
/// (tile_mask_round_blocks gives the blocks a mask meets). It must equal brush.rs's own constant.
pub const SHADOW_TILE: i32 = 64;

// The marked tiles' bounds worked out again from the tiles, and the sums sealed: after the tiles change all at once.
fn tile_mask_refresh(m: &mut TileMask) {
    let (mut x0, mut y0, mut x1, mut y1) = (m.cols, m.rows, -1, -1);
    for ty in 0..m.rows {
        let row = &m.on[(ty * m.cols) as usize..][..m.cols as usize];
        if let (Some(a), Some(b)) = (row.iter().position(|&t| t), row.iter().rposition(|&t| t)) {
            (x0, x1) = (x0.min(a as i32), x1.max(b as i32));
            (y0, y1) = (y0.min(ty), ty);
        }
    }
    m.bounds = if x1 < 0 {
        RECT_EMPTY
    } else {
        let t = Rect { x: x0 * MASK_TILE, y: y0 * MASK_TILE, w: (x1 - x0 + 1) * MASK_TILE, h: (y1 - y0 + 1) * MASK_TILE };
        rect_intersect(t, Rect { x: 0, y: 0, w: m.w, h: m.h })
    };
    tile_mask_seal(m);
}

// dst's tiles each set from its own and src's by f, then sealed. Masks of two sizes: false, dst as it was.
fn tile_mask_combine(dst: &mut TileMask, src: &TileMask, f: impl Fn(bool, bool) -> bool) -> bool {
    if (dst.w, dst.h) != (src.w, src.h) {
        return false;
    }
    for (d, &s) in dst.on.iter_mut().zip(&src.on) {
        *d = f(*d, s);
    }
    tile_mask_refresh(dst);
    true
}
/// Marks in dst every tile src marks too (dst or src), sealed. False, and dst as it was, for masks of two sizes.
pub fn tile_mask_or(dst: &mut TileMask, src: &TileMask) -> bool {
    tile_mask_combine(dst, src, |d, s| d | s)
}
/// Keeps in dst only the tiles src marks too (dst and src), sealed. False, and dst as it was, for masks of two sizes.
pub fn tile_mask_and(dst: &mut TileMask, src: &TileMask) -> bool {
    tile_mask_combine(dst, src, |d, s| d & s)
}
/// Takes out of dst the tiles src marks (dst and not src), sealed. False, and dst as it was, for masks of two sizes.
pub fn tile_mask_andnot(dst: &mut TileMask, src: &TileMask) -> bool {
    tile_mask_combine(dst, src, |d, s| d & !s)
}
/// Whether any tile is marked.
pub fn tile_mask_any(m: &TileMask) -> bool {
    !rect_is_empty(m.bounds)
}
/// No tile marked, sealed.
pub fn tile_mask_clear(m: &mut TileMask) {
    m.on.fill(false);
    m.bounds = RECT_EMPTY;
    tile_mask_seal(m);
}
/// Marks every tile of each SHADOW_TILE block (aligned to the canvas's top left, as the page's) that has a marked tile,
/// sealed: what a canvas filled lazily under a live brush must hold valid (SHADOW_TILE).
pub fn tile_mask_round_blocks(m: &mut TileMask) {
    let k = (SHADOW_TILE / MASK_TILE) as usize;
    let (cols, rows) = (m.cols as usize, m.rows as usize);
    for by in (0..rows).step_by(k) {
        for bx in (0..cols).step_by(k) {
            let (ys, xs) = (by..(by + k).min(rows), bx..(bx + k).min(cols));
            if ys.clone().any(|ty| m.on[ty * cols..][xs.clone()].iter().any(|&t| t)) {
                for ty in ys {
                    m.on[ty * cols..][xs.clone()].fill(true);
                }
            }
        }
    }
    tile_mask_refresh(m);
}

/// The pixels of r (on the canvas) in m's marked tiles, as rects that do not overlap: row band by row band of tiles, each
/// band's runs of marked tiles left to right (tile_mask_run). What a masked drawing draws, and a masked copy copies.
pub fn tile_mask_runs(m: &TileMask, r: Rect) -> TileRuns<'_> {
    let r = rect_intersect(r, rect_intersect(m.bounds, Rect { x: 0, y: 0, w: m.w, h: m.h }));
    TileRuns { m, r, y: r.y, x: r.x }
}
/// tile_mask_runs' rects, one at a time.
pub struct TileRuns<'m> {
    m: &'m TileMask,
    r: Rect,
    /// the band's top, and where in it the next run is looked for
    y: i32,
    x: i32,
}
impl Iterator for TileRuns<'_> {
    type Item = Rect;
    fn next(&mut self) -> Option<Rect> {
        while !rect_is_empty(self.r) && self.y < self.r.y + self.r.h {
            let h = ((self.y / MASK_TILE + 1) * MASK_TILE).min(self.r.y + self.r.h) - self.y;
            if let Some((a, b)) = tile_mask_run(self.m, self.y, self.x, self.r.x + self.r.w) {
                self.x = b;
                return Some(Rect { x: a, y: self.y, w: b - a, h });
            }
            self.y += h;
            self.x = self.r.x;
        }
        None
    }
}

/// Copies onto dst the pixels of src in the tiles mask marks (dst, src and the mask of one size; within dst's clip):
/// the syncs of canvases drawn in tiles.
pub fn canvas_copy_tiles(dst: &mut Canvas, src: &Canvas, mask: &TileMask) {
    if (dst.w, dst.h) != (src.w, src.h) || (mask.w, mask.h) != (src.w, src.h) {
        return;
    }
    for q in tile_mask_runs(mask, dst.clip) {
        canvas_blit(dst, src, q, q.x, q.y);
    }
}

/// A canvas's pixels kept by tile (MASK_TILE px, as TileMask's), each tile only once something is put in it: a copy of
/// the parts of a page that are needed, without a canvas of its whole size.
#[derive(Clone, Debug, Default)]
pub struct TileStore {
    /// the canvas's size
    pub w: i32,
    pub h: i32,
    cols: i32,
    /// per tile, row after row: its MASK_TILE x MASK_TILE pixels, or None
    tiles: Vec<Option<Box<[u8]>>>,
    /// the tiles held
    held: usize,
}
/// A store of no tiles for a w x h canvas, or None when the memory is not there.
pub fn tile_store_new(w: i32, h: i32) -> Option<TileStore> {
    let (cols, rows) = ((w.max(0) + MASK_TILE - 1) / MASK_TILE, (h.max(0) + MASK_TILE - 1) / MASK_TILE);
    let mut tiles = Vec::new();
    tiles.try_reserve_exact(cols as usize * rows as usize).ok()?;
    tiles.resize(cols as usize * rows as usize, None);
    Some(TileStore { w, h, cols, tiles, held: 0 })
}
/// Copies src's pixels over r (src of the store's size) into the store, taking the tiles r meets that it does not hold
/// yet (their pixels outside r 255 until put). False when the memory for a tile is not there: then the tiles taken so
/// far hold what was put.
pub fn tile_store_put(st: &mut TileStore, src: &Canvas, r: Rect) -> bool {
    let r = rect_intersect(r, Rect { x: 0, y: 0, w: st.w.min(src.w), h: st.h.min(src.h) });
    if rect_is_empty(r) {
        return true;
    }
    let t = MASK_TILE as usize;
    for ty in r.y / MASK_TILE..=(r.y + r.h - 1) / MASK_TILE {
        for tx in r.x / MASK_TILE..=(r.x + r.w - 1) / MASK_TILE {
            let slot = &mut st.tiles[(ty * st.cols + tx) as usize];
            if slot.is_none() {
                let mut v = Vec::new();
                if v.try_reserve_exact(t * t).is_err() {
                    return false;
                }
                v.resize(t * t, 255u8);
                *slot = Some(v.into_boxed_slice());
                st.held += 1;
            }
            let Some(tile) = slot.as_deref_mut() else { continue };
            let q = rect_intersect(r, Rect { x: tx * MASK_TILE, y: ty * MASK_TILE, w: MASK_TILE, h: MASK_TILE });
            for y in q.y..q.y + q.h {
                let from = (y * src.stride + q.x) as usize;
                let to = (y - ty * MASK_TILE) as usize * t + (q.x - tx * MASK_TILE) as usize;
                tile[to..to + q.w as usize].copy_from_slice(&src.px[from..from + q.w as usize]);
            }
        }
    }
    true
}
/// Copies onto dst (a canvas of the store's size, within its clip) the pixels of r in the tiles the store holds.
pub fn tile_store_get(st: &TileStore, dst: &mut Canvas, r: Rect) {
    let r = rect_intersect(rect_intersect(r, dst.clip), Rect { x: 0, y: 0, w: st.w.min(dst.w), h: st.h.min(dst.h) });
    if rect_is_empty(r) {
        return;
    }
    let t = MASK_TILE as usize;
    for ty in r.y / MASK_TILE..=(r.y + r.h - 1) / MASK_TILE {
        for tx in r.x / MASK_TILE..=(r.x + r.w - 1) / MASK_TILE {
            let Some(tile) = st.tiles[(ty * st.cols + tx) as usize].as_deref() else { continue };
            let q = rect_intersect(r, Rect { x: tx * MASK_TILE, y: ty * MASK_TILE, w: MASK_TILE, h: MASK_TILE });
            for y in q.y..q.y + q.h {
                let to = (y * dst.stride + q.x) as usize;
                let from = (y - ty * MASK_TILE) as usize * t + (q.x - tx * MASK_TILE) as usize;
                dst.px[to..to + q.w as usize].copy_from_slice(&tile[from..from + q.w as usize]);
            }
        }
    }
}
/// Whether the store holds the tile of pixel (x, y).
pub fn tile_store_holds(st: &TileStore, x: i32, y: i32) -> bool {
    x >= 0 && y >= 0 && x < st.w && y < st.h && st.tiles[(y / MASK_TILE * st.cols + x / MASK_TILE) as usize].is_some()
}
/// The bytes of the tiles the store holds.
pub fn tile_store_bytes(st: &TileStore) -> usize {
    st.held * (MASK_TILE * MASK_TILE) as usize
}
/// Lets every tile go.
pub fn tile_store_clear(st: &mut TileStore) {
    st.tiles.fill(None);
    st.held = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: i32, h: i32) -> Canvas {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, w, h), 0);
        c
    }

    // What changed between two frames: nothing; one pixel; the box around pixels far apart; the edges; and the
    // whole of the second when the two are not the same size. And what changed in a part of a frame.
    #[test]
    fn the_changed_rect_holds_every_changed_pixel_and_no_more() {
        let a = canvas(40, 30);
        let all = Rect { x: 0, y: 0, w: 40, h: 30 };
        let mut b = a.clone();
        assert_eq!(canvas_changed_rect(&a, &b, all), RECT_EMPTY);
        b.px[(7 * b.stride + 5) as usize] = 0;
        assert_eq!(canvas_changed_rect(&a, &b, all), Rect { x: 5, y: 7, w: 1, h: 1 });
        b.px[(20 * b.stride + 31) as usize] = 9;
        assert_eq!(canvas_changed_rect(&a, &b, all), Rect { x: 5, y: 7, w: 27, h: 14 });
        b.px[(12 * b.stride + 2) as usize] = 9;
        assert_eq!(canvas_changed_rect(&a, &b, all), Rect { x: 2, y: 7, w: 30, h: 14 });
        assert_eq!(canvas_changed_rect(&b, &a, all), Rect { x: 2, y: 7, w: 30, h: 14 });
        let mut c = a.clone();
        c.px[0] = 1;
        c.px[(29 * c.stride + 39) as usize] = 1;
        assert_eq!(canvas_changed_rect(&a, &c, all), Rect { x: 0, y: 0, w: 40, h: 30 });
        canvas_fill(&mut c, Rect { x: 0, y: 0, w: 40, h: 30 }, 255);
        canvas_fill(&mut c, Rect { x: 10, y: 4, w: 6, h: 3 }, 100);
        assert_eq!(canvas_changed_rect(&a, &c, all), Rect { x: 10, y: 4, w: 6, h: 3 });
        assert_eq!(canvas_changed_rect(&canvas(40, 31), &a, all), Rect { x: 0, y: 0, w: 40, h: 30 });
        assert_eq!(canvas_changed_rect(&Canvas::default(), &Canvas::default(), RECT_EMPTY), RECT_EMPTY);
        // a part of the canvas, at an offset: `was` a copy of that part; what changed outside it is not counted, and a
        // part that is not inside the canvas, or a copy of another size, is the whole part
        let part = Rect { x: 8, y: 3, w: 12, h: 9 };
        let mut kept = canvas(12, 9);
        canvas_blit(&mut kept, &c, part, 0, 0);
        assert_eq!(canvas_changed_rect(&kept, &c, part), RECT_EMPTY);
        c.px[(5 * c.stride + 19) as usize] = 7;
        c.px[(0 * c.stride + 0) as usize] = 7;
        assert_eq!(canvas_changed_rect(&kept, &c, part), Rect { x: 19, y: 5, w: 1, h: 1 });
        c.px[(11 * c.stride + 8) as usize] = 7;
        assert_eq!(canvas_changed_rect(&kept, &c, part), Rect { x: 8, y: 5, w: 12, h: 7 });
        assert_eq!(canvas_changed_rect(&kept, &c, Rect { x: 30, y: 25, w: 12, h: 9 }), Rect { x: 30, y: 25, w: 12, h: 9 });
        assert_eq!(canvas_changed_rect(&canvas(12, 8), &c, part), part);
    }

    /// The changed rect of a part of two canvases of one size: what canvas_changed_rect finds with a copy of that part.
    #[test]
    fn what_changed_in_a_part_is_the_box_of_what_differs_there() {
        let mut was = canvas(60, 40);
        for (k, p) in was.px.iter_mut().enumerate() {
            *p = (k * 31 % 251) as u8;
        }
        let mut seed = 77u32;
        let mut next = move |n: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % n as u32) as i32
        };
        let (mut some, mut none) = (0, 0);
        for _ in 0..600 {
            let mut now = was.clone();
            for _ in 0..next(12) {
                let at = next(60 * 40) as usize;
                now.px[at] ^= 1 + next(255) as u8;
            }
            let (x, y) = (next(60), next(40));
            let at = Rect { x, y, w: 1 + next(60 - x), h: 1 + next(40 - y) };
            let mut part = canvas(at.w, at.h);
            canvas_blit(&mut part, &was, at, 0, 0);
            let r = canvas_changed_in(&was, &now, at);
            assert_eq!(r, canvas_changed_rect(&part, &now, at), "{at:?}");
            some += !rect_is_empty(r) as i32;
            none += rect_is_empty(r) as i32;
        }
        assert!(some > 100 && none > 100, "{some} {none}");
        let all = Rect { x: 0, y: 0, w: 60, h: 40 };
        assert_eq!(canvas_changed_in(&was, &was, RECT_EMPTY), RECT_EMPTY);
        assert_eq!(canvas_changed_in(&canvas(60, 39), &was, all), all, "two sizes: the whole of it");
        let past = Rect { x: 30, y: 30, w: 31, h: 5 };
        assert_eq!(canvas_changed_in(&was, &was, past), past, "not inside them");
    }

    // The bands of a change, each with columns of its own, as the box canvas_changed_rect finds holds them (`within`),
    // with no joining (`under` 1: any two together are 1 pixel or more) and room for all (`most`).
    fn bands(was: &Canvas, now: &Canvas, gap: i32) -> Vec<Rect> {
        let all = Rect { x: 0, y: 0, w: now.w, h: now.h };
        canvas_changed_bands(was, now, all, canvas_changed_rect(was, now, all), gap, 1, usize::MAX)
    }

    // Nothing changed: no part. One change: one part, its box. Two far apart: two parts, each with its own columns,
    // top to bottom, and the same the other way (what was is what is).
    #[test]
    fn the_bands_of_a_change_are_its_parts_far_apart_each_its_own_box() {
        let a = canvas(60, 200);
        let all = Rect { x: 0, y: 0, w: 60, h: 200 };
        let mut b = a.clone();
        assert_eq!(bands(&a, &b, 16), Vec::<Rect>::new());
        assert_eq!(canvas_changed_bands(&a, &b, all, RECT_EMPTY, 16, 1, 4), Vec::<Rect>::new());
        canvas_fill(&mut b, Rect { x: 4, y: 10, w: 8, h: 5 }, 0);
        assert_eq!(bands(&a, &b, 16), vec![Rect { x: 4, y: 10, w: 8, h: 5 }]);
        canvas_fill(&mut b, Rect { x: 40, y: 150, w: 12, h: 30 }, 90);
        let two = vec![Rect { x: 4, y: 10, w: 8, h: 5 }, Rect { x: 40, y: 150, w: 12, h: 30 }];
        assert_eq!(bands(&a, &b, 16), two);
        assert_eq!(bands(&b, &a, 16), two);
        // (rows that differ in one column and another, in one band: its box holds both)
        canvas_fill(&mut b, Rect { x: 30, y: 16, w: 2, h: 2 }, 0);
        let joined = Rect { x: 4, y: 10, w: 28, h: 8 };
        assert_eq!(bands(&a, &b, 16), vec![joined, Rect { x: 40, y: 150, w: 12, h: 30 }]);
        // (a band's columns grow from either side as its rows go down)
        canvas_fill(&mut b, Rect { x: 1, y: 20, w: 1, h: 1 }, 0);
        canvas_fill(&mut b, Rect { x: 58, y: 22, w: 1, h: 1 }, 0);
        assert_eq!(bands(&a, &b, 16), vec![Rect { x: 1, y: 10, w: 58, h: 13 }, Rect { x: 40, y: 150, w: 12, h: 30 }]);
    }

    // `gap` rows the same part two bands; one fewer does not. A gap under 1 is 1: rows next to each other are one band.
    #[test]
    fn a_band_ends_at_gap_rows_the_same_and_no_sooner() {
        let a = canvas(30, 100);
        for gap in [1, 2, 16] {
            let mut b = a.clone();
            canvas_fill(&mut b, Rect { x: 2, y: 10, w: 4, h: 3 }, 0);
            // (just under: gap - 1 rows the same between)
            canvas_fill(&mut b, Rect { x: 20, y: 13 + gap - 1, w: 4, h: 2 }, 0);
            assert_eq!(bands(&a, &b, gap), vec![Rect { x: 2, y: 10, w: 22, h: 3 + gap - 1 + 2 }], "gap {gap}");
            let mut c = a.clone();
            canvas_fill(&mut c, Rect { x: 2, y: 10, w: 4, h: 3 }, 0);
            // (just over: gap rows the same between)
            canvas_fill(&mut c, Rect { x: 20, y: 13 + gap, w: 4, h: 2 }, 0);
            let apart = vec![Rect { x: 2, y: 10, w: 4, h: 3 }, Rect { x: 20, y: 13 + gap, w: 4, h: 2 }];
            assert_eq!(bands(&a, &c, gap), apart, "gap {gap}");
        }
        let mut b = a.clone();
        canvas_fill(&mut b, Rect { x: 2, y: 10, w: 4, h: 1 }, 0);
        canvas_fill(&mut b, Rect { x: 9, y: 11, w: 4, h: 1 }, 0);
        canvas_fill(&mut b, Rect { x: 9, y: 13, w: 4, h: 1 }, 0);
        let one_row_apart = vec![Rect { x: 2, y: 10, w: 11, h: 2 }, Rect { x: 9, y: 13, w: 4, h: 1 }];
        assert_eq!(bands(&a, &b, 0), one_row_apart);
        assert_eq!(bands(&a, &b, -5), one_row_apart);
    }

    // Neighbours are joined, top to bottom, while the box of the two stays under `under`; past `most` parts the two
    // with the fewest rows between are joined (the topmost two of a tie), until `most` remain.
    #[test]
    fn bands_are_joined_under_an_area_and_down_to_the_most() {
        let a = canvas(100, 400);
        let all = Rect { x: 0, y: 0, w: 100, h: 400 };
        let mut b = a.clone();
        // six 10 x 10 squares, the rows between them 40, 30, 40, 50 and 30
        let ys = [0, 50, 90, 140, 200, 240];
        for &y in &ys {
            canvas_fill(&mut b, Rect { x: 10, y, w: 10, h: 10 }, 0);
        }
        let within = canvas_changed_rect(&a, &b, all);
        let sq = |y: i32| Rect { x: 10, y, w: 10, h: 10 };
        let squares: Vec<Rect> = ys.iter().map(|&y| sq(y)).collect();
        let tall = |y: i32, h: i32| Rect { x: 10, y, w: 10, h };
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1, 6), squares);
        // (two 30 rows apart make a box of 10 x 50 = 500: under 501 they are one, under 500 not)
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 500, 6), squares);
        let joined = vec![sq(0), tall(50, 50), sq(140), tall(200, 50)];
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 501, 6), joined);
        // (under 1001: the first three are one, 10 x 100; a fourth would make 1500. Then the next two, 700; a third
        // would make 1100)
        let runs = vec![tall(0, 100), tall(140, 70), sq(240)];
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1001, 6), runs);
        // at most five: the two 30 rows apart nearest the top are joined; at most four: the other two as well
        let five = vec![sq(0), tall(50, 50), sq(140), sq(200), sq(240)];
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1, 5), five);
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1, 4), joined);
        // (then the two 40 apart nearest the top, and so on, down to one: the box of them all; none asked is one)
        let three = vec![tall(0, 100), sq(140), tall(200, 50)];
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1, 3), three);
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1, 1), vec![tall(0, 250)]);
        assert_eq!(canvas_changed_bands(&a, &b, all, within, 16, 1, 0), vec![tall(0, 250)]);
    }

    // A part of the canvas, at an offset, as kit_keep copies one: `was` the copy of the part, the parts in the canvas's
    // pixels. A copy of another size, a part not inside the canvas, or a box not inside the part: the box, as one part.
    #[test]
    fn bands_of_a_part_are_in_the_canvas_pixels() {
        let mut c = canvas(80, 120);
        canvas_fill(&mut c, Rect { x: 70, y: 0, w: 10, h: 10 }, 0);
        let part = Rect { x: 20, y: 30, w: 50, h: 80 };
        let mut kept = canvas(50, 80);
        canvas_blit(&mut kept, &c, part, 0, 0);
        assert_eq!(canvas_changed_bands(&kept, &c, part, part, 16, 1, 4), Vec::<Rect>::new());
        canvas_fill(&mut c, Rect { x: 0, y: 0, w: 80, h: 31 }, 5); // (outside but one row: not counted)
        canvas_fill(&mut c, Rect { x: 60, y: 100, w: 15, h: 3 }, 5);
        let within = canvas_changed_rect(&kept, &c, part);
        assert_eq!(within, Rect { x: 20, y: 30, w: 50, h: 73 });
        let parts = vec![Rect { x: 20, y: 30, w: 50, h: 1 }, Rect { x: 60, y: 100, w: 10, h: 3 }];
        assert_eq!(canvas_changed_bands(&kept, &c, part, within, 16, 1, 4), parts);
        // (a box inside the part, smaller than all that changed: only what is in it)
        let inner = Rect { x: 50, y: 90, w: 20, h: 20 };
        assert_eq!(canvas_changed_bands(&kept, &c, part, inner, 16, 1, 4), vec![Rect { x: 60, y: 100, w: 10, h: 3 }]);
        assert_eq!(canvas_changed_bands(&canvas(50, 79), &c, part, within, 16, 1, 4), vec![within]);
        let outside = Rect { x: 40, y: 50, w: 50, h: 80 };
        assert_eq!(canvas_changed_bands(&kept, &c, outside, within, 16, 1, 4), vec![within]);
        let past = Rect { x: 10, y: 30, w: 60, h: 10 };
        assert_eq!(canvas_changed_bands(&kept, &c, part, past, 16, 1, 4), vec![past]);
    }

    /// What a two-level refresh takes from one canvas to the other: only the pixels that differ count, and each of
    /// them must be 0 or 255 in both.
    #[test]
    fn a_change_is_two_level_by_the_pixels_that_change_and_no_others() {
        let mut was = canvas(41, 6);
        let all = Rect { x: 0, y: 0, w: 41, h: 6 };
        let two = |a: &Canvas, b: &Canvas, r: Rect| canvas_changed_two_level(a, b, r);
        assert!(two(&was, &was, all));
        // grays all over, the same in both, count for nothing
        for (k, p) in was.px.iter_mut().enumerate() {
            if k % 41 % 3 == 1 {
                *p = (k * 7 % 256) as u8;
            }
        }
        assert!(two(&was, &was.clone(), all));
        let mut now = was.clone();
        for x in (0..41).step_by(3) {
            now.px[(2 * now.stride + x) as usize] = 0; // (white before)
        }
        assert!(two(&was, &now, all) && two(&now, &was, all), "white to black and back, beside grays");
        assert!(two(&was, &now, Rect { x: -5, y: -5, w: 100, h: 100 }), "cut to the canvas");
        assert!(two(&was, &now, Rect { x: 60, y: 0, w: 5, h: 5 }), "nothing of it on the canvas");
        // each gray a pixel comes to or goes from, at each place of a word and in the bytes past the last whole one, is
        // seen; and not outside the rect
        let plain = canvas(41, 6);
        for gray in [1u8, 2, 64, 127, 128, 129, 191, 253, 254] {
            for x in 0..41 {
                for (from, to) in [(0u8, gray), (255, gray), (gray, 0), (gray, 255), (gray, gray ^ 3)] {
                    let (mut a, mut b) = (plain.clone(), plain.clone());
                    let at = (2 * a.stride + x) as usize;
                    (a.px[at], b.px[at]) = (from, to);
                    assert!(!two(&a, &b, all), "{from} to {to} at {x}");
                    assert!(!two(&a, &b, Rect { x, y: 2, w: 1, h: 1 }));
                    assert!(two(&a, &b, Rect { x: 0, y: 3, w: 41, h: 3 }), "{from} to {to} at {x}: not in the rect");
                    if x > 0 {
                        assert!(two(&a, &b, Rect { x: 0, y: 0, w: x, h: 6 }));
                    }
                }
            }
        }
        let empty = Canvas { w: 41, h: 6, stride: 41, ..Canvas::default() };
        assert!(!two(&empty, &plain, all) && !two(&plain, &empty, all), "no pixels: not known");
        assert!(!two(&canvas(41, 5), &plain, all), "two sizes");
    }

    /// The same, a pixel at a time over random rows: grays and levels, changed and not.
    #[test]
    fn a_change_is_two_level_a_word_at_a_time_as_a_pixel_at_a_time() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u32
        };
        let (mut yes, mut no) = (0, 0);
        for _ in 0..4000 {
            let (mut a, mut b) = (canvas(21, 1), canvas(21, 1));
            for x in 0..21 {
                a.px[x] = [0, 255, 90, 1, 254][next() as usize % 5];
                // (mostly the same, or a level to a level; now and then anything)
                b.px[x] = match next() % 24 {
                    0 => (next() % 256) as u8,
                    1..=5 if a.px[x] == 0 || a.px[x] == 255 => 255 - a.px[x],
                    _ => a.px[x],
                };
            }
            let level = |p: u8| p == 0 || p == 255;
            let want = a.px.iter().zip(&b.px).all(|(&p, &q)| p == q || (level(p) && level(q)));
            assert_eq!(canvas_changed_two_level(&a, &b, Rect { x: 0, y: 0, w: 21, h: 1 }), want, "{:?} {:?}", a.px, b.px);
            yes += want as i32;
            no += !want as i32;
        }
        assert!(yes > 500 && no > 500, "{yes} {no}");
    }

    /// The changed rect, a pixel at a time: what the word-wise compare must answer (issue #598).
    fn changed_by_pixels(was: &Canvas, now: &Canvas, at: Rect) -> Rect {
        let mut r = RECT_EMPTY;
        for y in 0..at.h {
            for x in 0..at.w {
                if was.px[(y * was.stride + x) as usize] != now.px[((at.y + y) * now.stride + at.x + x) as usize] {
                    r = rect_union(r, Rect { x: at.x + x, y: at.y + y, w: 1, h: 1 });
                }
            }
        }
        r
    }

    #[test]
    fn the_changed_rect_a_word_at_a_time_is_the_one_a_pixel_at_a_time() {
        // widths on both sides of a word, parts at odd places, changes at a row's first and last bytes, in its last
        // whole word and in the bytes after it
        let mut seed = 0x2545_f491_u32;
        let mut next = |n: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed % n as u32) as i32
        };
        for (w, h) in [(1, 1), (7, 3), (8, 2), (9, 5), (15, 4), (16, 6), (17, 7), (31, 9), (40, 30), (67, 11)] {
            let screen = canvas(w + 9, h + 4);
            for _ in 0..60 {
                let at = Rect { x: next(10), y: next(5), w, h };
                let mut kept = canvas(w, h);
                canvas_blit(&mut kept, &screen, at, 0, 0);
                let mut now = screen.clone();
                for _ in 0..next(4) {
                    let x = [0, w - 1, (w / 8) * 8 - 1, (w / 8) * 8, next(w)][next(5) as usize].clamp(0, w - 1);
                    let y = next(h);
                    now.px[((at.y + y) * now.stride + at.x + x) as usize] = next(255) as u8;
                }
                // (and a change at the screen's corner, counted only when the part holds it)
                now.px[0] = 3;
                let want = changed_by_pixels(&kept, &now, at);
                assert_eq!(canvas_changed_rect(&kept, &now, at), want, "{w}x{h} at {at:?}");
            }
        }
    }

    fn at(c: &Canvas, x: i32, y: i32) -> u8 {
        c.px[(y * c.stride + x) as usize]
    }

    #[test]
    fn fill_stays_inside_clip_and_bounds() {
        let mut c = canvas(20, 10);
        canvas_set_clip(&mut c, Rect { x: 5, y: 2, w: 100, h: 3 ,
            },
        );
        assert_eq!(c.clip, Rect { x: 5, y: 2, w: 15, h: 3 });
        canvas_fill(&mut c, Rect { x: -4, y: 0, w: 200, h: 200 ,
            }, 7,
        );
        let dark = c.px.iter().filter(|&&p| p == 7).count();
        assert_eq!(dark, 15 * 3);
        assert_eq!(at(&c, 4, 3), 255);
        assert_eq!(at(&c, 5, 3), 7);
        assert_eq!(at(&c, 19, 4), 7);
        assert_eq!(at(&c, 19, 5), 255);
    }

    #[test]
    fn blit_is_clipped_on_both_sides() {
        let mut src = canvas(8, 8);
        canvas_fill(&mut src, Rect { x: 0, y: 0, w: 8, h: 8 ,
            }, 10,
        );
        canvas_fill(&mut src, Rect { x: 4, y: 4, w: 4, h: 4 ,
            }, 20,
        );
        let mut dst = canvas(10, 10);
        // the source rect hangs out of the source; the destination hangs out of the canvas
        canvas_blit(&mut dst, &src, Rect { x: 2, y: 2, w: 20, h: 20 ,
            }, -1, 6,
        );
        assert_eq!(at(&dst, 0, 6), 10);
        assert_eq!(at(&dst, 2, 8), 20);
        assert_eq!(at(&dst, 4, 9), 20);
        assert_eq!(at(&dst, 5, 9), 255);
        assert_eq!(at(&dst, 6, 6), 255);
        assert_eq!(at(&dst, 0, 5), 255);
    }

    #[test]
    fn rounded_rect_leaves_its_corner_and_keeps_its_middle() {
        let mut c = canvas(40, 40);
        canvas_round_rect(&mut c, Rect { x: 5, y: 5, w: 30, h: 30 ,
            }, 10, 0, true, 0,
        );
        assert_eq!(at(&c, 5, 5), 255);
        assert_eq!(at(&c, 20, 20), 0);
        assert_eq!(at(&c, 20, 5), 0);
        // a radius past half the side is cut to it, a negative one to none
        let mut d = canvas(40, 40);
        canvas_round_rect(&mut d, Rect { x: 5, y: 5, w: 30, h: 30 ,
            }, -4, 0, true, 0,
        );
        assert_eq!(at(&d, 5, 5), 0);
        canvas_round_rect(&mut d, Rect { x: 0, y: 0, w: 0, h: 9 ,
            }, 3, 128, true, 0,
        );
        assert_eq!(at(&d, 0, 0), 255);
    }

    #[test]
    fn outline_of_a_thick_stroke_is_a_fill() {
        let mut c = canvas(10, 10);
        canvas_rect_outline(&mut c, Rect { x: 1, y: 1, w: 6, h: 6 ,
            }, 3, 0,
        );
        assert_eq!(at(&c, 4, 4), 0);
        let mut d = canvas(10, 10);
        canvas_rect_outline(&mut d, Rect { x: 1, y: 1, w: 8, h: 8 ,
            }, 2, 0,
        );
        assert_eq!(at(&d, 1, 1), 0);
        assert_eq!(at(&d, 5, 5), 255);
    }

    #[test]
    fn downsample_rounds_the_box_average() {
        let mut src = canvas(2, 2);
        src.px.copy_from_slice(&[0, 0, 0, 255]);
        let mut dst = canvas(1, 1);
        canvas_downsample(&mut dst, &src);
        assert_eq!(dst.px[0], ((255 + 2) / 4) as u8);
        // the keep-lines version pulls the average toward the darkest pixel
        let mut keep = canvas(1, 1);
        canvas_downsample_keep_lines(&mut keep, &src, 1.0);
        assert_eq!(keep.px[0], 0);
        canvas_downsample_keep_lines(&mut keep, &src, 0.0);
        assert_eq!(keep.px[0], 64);
    }

    #[test]
    fn deposit_only_darkens_and_restore_only_lightens() {
        let mut c = canvas(4, 4);
        c.px[0] = 100;
        canvas_deposit_px(&mut c, 0, 0, 200, 1.0);
        assert_eq!(c.px[0], 100);
        canvas_deposit_px(&mut c, 0, 0, 0, 0.5);
        assert_eq!(c.px[0], 50);
        canvas_restore_px(&mut c, 0, 0, 40, 1.0);
        assert_eq!(c.px[0], 50);
        canvas_restore_px(&mut c, 0, 0, 250, 0.5);
        assert_eq!(c.px[0], 150);
        canvas_restore_px(&mut c, 0, 0, 250, 0.999);
        assert_eq!(c.px[0], 250);
        // outside the clip nothing happens
        canvas_set_clip(&mut c, Rect { x: 1, y: 1, w: 1, h: 1 ,
            },
        );
        canvas_deposit_px(&mut c, 0, 0, 0, 1.0);
        assert_eq!(c.px[0], 250);
    }

    // The run lengths along one row or column of the canvas, from x0 to x1 (exclusive): (dark?, length).
    fn runs(c: &Canvas, x0: i32, y0: i32, dx: i32, dy: i32, n: i32) -> Vec<(bool, i32)> {
        let mut out: Vec<(bool, i32)> = Vec::new();
        for i in 0..n {
            let dark = at(c, x0 + i * dx, y0 + i * dy) == 0;
            match out.last_mut() {
                Some(l) if l.0 == dark => l.1 += 1,
                _ => out.push((dark, 1)),
            }
        }
        out
    }

    #[test]
    fn the_link_band_is_a_dither_anchored_to_the_canvas() {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 40, 30), 0);
        canvas_fill(&mut c, Rect { x: 0, y: 0, w: 40, h: 30 }, 128);
        canvas_dither_rect(&mut c, Rect { x: 5, y: 5, w: 20, h: 12 }, 4, 1);
        let px = |c: &Canvas, x: i32, y: i32| c.px[(y * c.stride + x) as usize];
        // the band: black where x + y is even, white where odd, edges and corners alike
        for (x, y) in [(5, 5), (6, 5), (24, 16), (23, 16), (5, 10), (8, 8)] {
            assert_eq!(px(&c, x, y), if (x / DITHER_CELL + y / DITHER_CELL) % 2 == 0 { 0 } else { 255 }, "{x},{y}");
        }
        // the halo outside it, the inside untouched
        assert_eq!(px(&c, 4, 10), 255);
        assert_eq!(px(&c, 15, 11), 128);
        // a polyline drawn in two pieces is the polyline drawn whole
        let pts = [(3.0, 3.0), (30.0, 3.0), (30.0, 25.0)];
        let (mut a, mut b) = (Canvas::default(), Canvas::default());
        assert_eq!(canvas_init(&mut a, 40, 30), 0);
        assert_eq!(canvas_init(&mut b, 40, 30), 0);
        canvas_dither_poly(&mut a, &pts, 4, 0);
        canvas_dither_poly(&mut b, &pts[..2], 4, 0);
        canvas_dither_poly(&mut b, &pts[1..], 4, 0);
        assert!(a.px == b.px);
        assert!(a.px.iter().all(|&v| v == 0 || v == 255));
    }

    #[test]
    fn the_darkening_dither_keeps_ink_and_blackens_only_the_checkers_black_squares() {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 8, 4), 0);
        canvas_fill(&mut c, Rect { x: 0, y: 0, w: 8, h: 4 }, 255);
        canvas_fill(&mut c, Rect { x: 2, y: 0, w: 2, h: 2 }, 0); // ink where the checker is white
        canvas_fill(&mut c, Rect { x: 4, y: 0, w: 2, h: 2 }, 120); // gray where it is black
        canvas_set_clip(&mut c, Rect { x: 0, y: 0, w: 7, h: 4 });
        canvas_darken_dither(&mut c, Rect { x: -3, y: 0, w: 20, h: 4 });
        let row = |y: usize| c.px[y * 8..y * 8 + 8].to_vec();
        assert_eq!(row(0), [0, 0, 0, 0, 0, 0, 255, 255]); // (the last column is outside the clip)
        assert_eq!(row(2), [255, 255, 0, 0, 255, 255, 0, 255]);
    }

    #[test]
    fn a_dashed_rect_has_its_dashes_and_gaps_and_solid_corners() {
        // 5 dashes of 4 and 4 gaps of 3 make exactly 32 px: every edge of a 32 x 32 box is that.
        let mut c = canvas(60, 60);
        let r = Rect { x: 10, y: 10, w: 32, h: 32 ,
        };
        canvas_dash_rect(&mut c, r, 2, 4, 3, 2);
        let want = vec![(true, 4), (false, 3), (true, 4), (false, 3), (true, 4), (false, 3), (true, 4), (false, 3), (true, 4),
        ];
        assert_eq!(runs(&c, r.x, r.y, 1, 0, 32), want); // the top edge's first row
        assert_eq!(runs(&c, r.x, r.y + r.h - 1, 1, 0, 32), want); // the bottom edge's last row
        assert_eq!(runs(&c, r.x, r.y, 0, 1, 32), want); // the left edge
        assert_eq!(runs(&c, r.x + r.w - 1, r.y, 0, 1, 32), want); // the right edge
        // The dashes are 2 px thick: the second row of the top edge is the same, the third is not on.
        assert_eq!(runs(&c, r.x, r.y + 1, 1, 0, 32), want);
        assert_eq!(at(&c, r.x + 5, r.y + 2), 255);
        // The four corners are solid (2 x 2 each).
        for (cx, cy) in [(r.x, r.y), (r.x + r.w - 2, r.y), (r.x, r.y + r.h - 2), (r.x + r.w - 2, r.y + r.h - 2),
        ] {
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                assert_eq!(at(&c, cx + dx, cy + dy), 0);
            }
        }
        // The halo: 2 px of white on both sides of an edge's gap. (Over a dark page it shows.)
        let mut d = canvas(60, 60);
        canvas_fill(&mut d, Rect { x: 0, y: 0, w: 60, h: 60 ,
            }, 100,
        );
        canvas_dash_rect(&mut d, r, 2, 4, 3, 2);
        assert_eq!(at(&d, r.x + 5, r.y - 1), 255);
        assert_eq!(at(&d, r.x + 5, r.y - 2), 255);
        assert_eq!(at(&d, r.x + 5, r.y - 3), 100);
        assert_eq!(at(&d, r.x + 5, r.y + 2), 255); // inside: the halo
        assert_eq!(at(&d, r.x + 5, r.y + 3), 255);
        assert_eq!(at(&d, r.x + 5, r.y + 4), 100);
        assert_eq!(at(&d, r.x + 5, r.y), 255); // the gap itself is white
        assert_eq!(at(&d, r.x + 1, r.y), 0); // the dash is black
        // Only 0 and 255 land on the page where the dashes are.
        assert!(d.px.iter().all(|&p| p == 0 || p == 100 || p == 255));
        // An edge that does not fit whole dashes and gaps is stretched to: both ends are still dashes.
        let mut e = canvas(120, 40);
        let r2 = Rect { x: 5, y: 5, w: 101, h: 30 ,
        };
        canvas_dash_rect(&mut e, r2, 2, 16, 12, 0);
        let top = runs(&e, r2.x, r2.y, 1, 0, 101);
        assert_eq!(top.first(), Some(&(true, 16)));
        assert_eq!(top.last(), Some(&(true, 16)));
        assert!(top.iter().filter(|r| r.0).all(|r| r.1 == 16));
        assert!(top.iter().filter(|r| !r.0).all(|r| (10..=14).contains(&r.1)));
        // A box too small for two dashes is a solid outline.
        let mut f = canvas(40, 40);
        canvas_dash_rect(&mut f, Rect { x: 4, y: 4, w: 20, h: 20 ,
            }, 2, 16, 12, 0,
        );
        assert_eq!(runs(&f, 4, 4, 1, 0, 20), vec![(true, 20)]);
        assert_eq!(runs(&f, 4, 4, 0, 1, 20), vec![(true, 20)]);
    }

    #[test]
    fn a_dashed_rect_is_clipped() {
        let mut c = canvas(50, 50);
        canvas_set_clip(&mut c, Rect { x: 20, y: 20, w: 10, h: 10 ,
            },
        );
        canvas_dash_rect(&mut c, Rect { x: 5, y: 5, w: 40, h: 40 ,
            }, 2, 4, 3, 2,
        );
        // Nothing outside the clip changed: the screen is still all white and nothing dark is there.
        assert!(c.px.iter().all(|&p| p == 255));
        let mut d = canvas(50, 50);
        canvas_set_clip(&mut d, Rect { x: 0, y: 0, w: 12, h: 50 ,
            },
        );
        canvas_dash_rect(&mut d, Rect { x: 5, y: 5, w: 40, h: 40 ,
            }, 2, 4, 3, 2,
        );
        for y in 0..50 {
            for x in 12..50 {
                assert_eq!(at(&d, x, y), 255);
            }
        }
        assert_eq!(at(&d, 5, 5), 0);
        assert_eq!(at(&d, 5, 44), 0);
        // A rect with no area draws nothing.
        let mut e = canvas(10, 10);
        canvas_dash_rect(&mut e, RECT_EMPTY, 2, 4, 3, 2);
        assert!(e.px.iter().all(|&p| p == 255));
    }

    #[test]
    fn invert_and_lines() {
        let mut c = canvas(6, 6);
        canvas_fill(&mut c, Rect { x: 0, y: 0, w: 3, h: 6 ,
            }, 30,
        );
        canvas_invert(&mut c, Rect { x: 1, y: 1, w: 4, h: 2 ,
            },
        );
        assert_eq!(at(&c, 1, 1), 225);
        assert_eq!(at(&c, 4, 2), 0);
        assert_eq!(at(&c, 0, 1), 30);
        canvas_hline(&mut c, 5, 1, 4, 1, 9);
        assert_eq!(at(&c, 1, 4), 9);
        assert_eq!(at(&c, 4, 4), 9);
        assert_eq!(at(&c, 5, 4), 255);
        canvas_vline(&mut c, 5, 5, 0, 1, 8);
        assert_eq!(at(&c, 5, 0), 8);
        assert_eq!(at(&c, 5, 4), 8);
        assert_eq!(at(&c, 5, 5), 255);
    }

    // canvas_dash_poly: the pattern measured along a path with a corner; a path drawn in two pieces with the
    // returned phase is the whole path pixel for pixel; the clip; only 0 and 255.
    #[test]
    fn a_dashed_polyline_keeps_its_pattern_across_corners_and_pieces() {
        // A 1 px pen: along the top row x 10..29 the samples t 0..19 ink where t mod 7 < 4, then down x 30
        // the pattern goes on from 20.
        let mut c = canvas(60, 60);
        let ph = canvas_dash_poly(&mut c, &[(10.0, 10.0), (30.0, 10.0), (30.0, 30.0)], 1, 4, 3, 0, 0,
        );
        assert_eq!(ph, 40 % 7);
        for t in 0..20 {
            assert_eq!(at(&c, 10 + t, 10) == 0, t % 7 < 4, "top t {t}");
            assert_eq!(at(&c, 30, 10 + t) == 0, (20 + t) % 7 < 4, "down t {t}");
        }
        assert_eq!(at(&c, 30, 30), 255); // the final point is the next piece's
        // A 2 px pen: the dashes along a straight run are exactly 4 long and the gaps exactly 3.
        let mut d = canvas(80, 20);
        canvas_dash_poly(&mut d, &[(10.0, 10.0), (60.0, 10.0)], 2, 4, 3, 0, 0);
        let row = runs(&d, 9, 10, 1, 0, 49);
        assert_eq!(&row[..6], &[(true, 4), (false, 3), (true, 4), (false, 3), (true, 4), (false, 3)]);
        assert_eq!(runs(&d, 9, 9, 1, 0, 49), row); // two rows thick
        assert_eq!(at(&d, 10, 11), 255);
        // The phase starts the pattern part way in.
        let mut e = canvas(40, 10);
        canvas_dash_poly(&mut e, &[(5.0, 5.0), (30.0, 5.0)], 1, 4, 3, 0, 5);
        assert_eq!(at(&e, 5, 5), 255); // 5 and 6 are the gap
        assert_eq!(at(&e, 6, 5), 255);
        assert_eq!(at(&e, 7, 5), 0); // 7 = a new dash
        // A ring of float points, whole and in two pieces, at the lasso's sizes.
        let ring: Vec<(f32, f32)> = (0..=60)
            .map(|i| {
                let a = i as f32 * std::f32::consts::TAU / 60.0;
                (100.0 + 70.3 * a.cos(), 100.0 + 55.7 * a.sin())
            })
            .collect();
        let mut whole = canvas(200, 200);
        let pw = canvas_dash_poly(&mut whole, &ring, 4, 12, 8, 0, 3);
        let mut parts = canvas(200, 200);
        let p1 = canvas_dash_poly(&mut parts, &ring[..=23], 4, 12, 8, 0, 3);
        let p2 = canvas_dash_poly(&mut parts, &ring[23..], 4, 12, 8, 0, p1);
        assert_eq!(pw, p2);
        assert!(whole.px == parts.px);
        assert!(whole.px.contains(&0) && whole.px.iter().all(|&p| p == 0 || p == 255));
        // With a halo over a gray page: only the page's gray, 0 and 255.
        let mut g = canvas(200, 200);
        canvas_fill(&mut g, Rect { x: 0, y: 0, w: 200, h: 200 ,
            }, 100,
        );
        canvas_dash_poly(&mut g, &ring, 4, 12, 8, 2, 0);
        assert!(g.px.iter().all(|&p| p == 0 || p == 100 || p == 255));
        assert!(g.px.contains(&255) && g.px.contains(&0));
        // The clip: nothing lands outside it.
        let mut k = canvas(200, 200);
        canvas_set_clip(&mut k, Rect { x: 0, y: 0, w: 100, h: 200 ,
            },
        );
        canvas_dash_poly(&mut k, &ring, 4, 12, 8, 2, 0);
        for y in 0..200 {
            for x in 100..200 {
                assert_eq!(at(&k, x, y), 255);
            }
        }
        assert!(k.px.contains(&0));
        // Fewer than two points, or no pen: nothing drawn, the phase kept (and wrapped).
        let mut n = canvas(20, 20);
        assert_eq!(canvas_dash_poly(&mut n, &[(5.0, 5.0)], 2, 4, 3, 0, 9), 2);
        assert_eq!(canvas_dash_poly(&mut n, &[(5.0, 5.0), (15.0, 5.0)], 0, 4, 3, 0, 0), 3);
        assert_eq!(canvas_dash_poly(&mut n, &[], 2, 4, 3, 0, -1), 6);
        assert!(n.px.iter().all(|&p| p == 255));
    }

    // The resamplers as they were, to prove the hoisted spans left every pixel where it was.
    fn ref_downsample(dst: &mut Canvas, src: &Canvas) {
        for y in 0..dst.h {
            let sy0 = (y as i64 * src.h as i64 / dst.h as i64) as i32;
            let mut sy1 = ((y + 1) as i64 * src.h as i64 / dst.h as i64) as i32;
            if sy1 <= sy0 {
                sy1 = sy0 + 1;
            }
            for x in 0..dst.w {
                let sx0 = (x as i64 * src.w as i64 / dst.w as i64) as i32;
                let mut sx1 = ((x + 1) as i64 * src.w as i64 / dst.w as i64) as i32;
                if sx1 <= sx0 {
                    sx1 = sx0 + 1;
                }
                let (mut sum, mut n) = (0u32, 0u32);
                let mut yy = sy0;
                while yy < sy1 && yy < src.h {
                    let mut xx = sx0;
                    while xx < sx1 && xx < src.w {
                        sum += src.px[(yy * src.stride + xx) as usize] as u32;
                        n += 1;
                        xx += 1;
                    }
                    yy += 1;
                }
                dst.px[(y * dst.stride + x) as usize] = (sum + n / 2).checked_div(n).map_or(255, |v| v as u8);
            }
        }
    }
    fn ref_downsample_keep_lines(dst: &mut Canvas, src: &Canvas, weight: f32) {
        for y in 0..dst.h {
            let sy0 = (y as i64 * src.h as i64 / dst.h as i64) as i32;
            let mut sy1 = ((y + 1) as i64 * src.h as i64 / dst.h as i64) as i32;
            if sy1 <= sy0 {
                sy1 = sy0 + 1;
            }
            for x in 0..dst.w {
                let sx0 = (x as i64 * src.w as i64 / dst.w as i64) as i32;
                let mut sx1 = ((x + 1) as i64 * src.w as i64 / dst.w as i64) as i32;
                if sx1 <= sx0 {
                    sx1 = sx0 + 1;
                }
                let (mut sum, mut n) = (0u32, 0u32);
                let mut mn = 255u8;
                let mut yy = sy0;
                while yy < sy1 && yy < src.h {
                    let mut xx = sx0;
                    while xx < sx1 && xx < src.w {
                        let v = src.px[(yy * src.stride + xx) as usize];
                        sum += v as u32;
                        n += 1;
                        if v < mn {
                            mn = v;
                        }
                        xx += 1;
                    }
                    yy += 1;
                }
                let avg = if n != 0 { sum as f32 / n as f32 } else { 255.0 };
                let v = lerpf(avg, mn as f32, weight);
                dst.px[(y * dst.stride + x) as usize] = v.round_ties_even() as i32 as u8;
            }
        }
    }
    fn ref_blit_fit(dst: &mut Canvas, src: &Canvas, box_: Rect) {
        let sc = (box_.w as f32 / src.w as f32).min(box_.h as f32 / src.h as f32);
        let w = (src.w as f32 * sc) as i32;
        let h = (src.h as f32 * sc) as i32;
        let ox = box_.x + (box_.w - w) / 2;
        let oy = box_.y + (box_.h - h) / 2;
        let clip = rect_intersect(Rect { x: ox, y: oy, w, h }, dst.clip);
        for y in clip.y..clip.y + clip.h {
            let sy0 = ((y - oy) as f32 / sc) as i32;
            let mut sy1 = ((y - oy + 1) as f32 / sc) as i32;
            if sy1 <= sy0 {
                sy1 = sy0 + 1;
            }
            for x in clip.x..clip.x + clip.w {
                let sx0 = ((x - ox) as f32 / sc) as i32;
                let mut sx1 = ((x - ox + 1) as f32 / sc) as i32;
                if sx1 <= sx0 {
                    sx1 = sx0 + 1;
                }
                let (mut sum, mut n) = (0u32, 0u32);
                let mut yy = sy0;
                while yy < sy1 && yy < src.h {
                    let mut xx = sx0;
                    while xx < sx1 && xx < src.w {
                        sum += src.px[(yy * src.stride + xx) as usize] as u32;
                        n += 1;
                        xx += 1;
                    }
                    yy += 1;
                }
                dst.px[(y * dst.stride + x) as usize] = sum.checked_div(n).map_or(255, |v| v as u8);
            }
        }
    }

    #[test]
    fn resampling_keeps_every_pixel_of_the_old_loops() {
        let mut seed = 0x1234_5678u32;
        let mut next = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        };
        let sizes = [(1, 1), (2, 3), (7, 5), (37, 23), (120, 80)];
        let dsts = [(1, 1), (3, 2), (5, 9), (31, 17), (64, 40), (200, 120)];
        for &(sw, sh) in &sizes {
            let mut src = Canvas::default();
            assert_eq!(canvas_init(&mut src, sw, sh), 0);
            for p in src.px.iter_mut() {
                *p = next();
            }
            for &(dw, dh) in &dsts {
                let mut a = Canvas::default();
                let mut b = Canvas::default();
                assert_eq!(canvas_init(&mut a, dw, dh), 0);
                assert_eq!(canvas_init(&mut b, dw, dh), 0);
                canvas_downsample(&mut a, &src);
                ref_downsample(&mut b, &src);
                assert!(a.px == b.px, "downsample {sw}x{sh} -> {dw}x{dh}");
                for weight in [0.0, 0.35, 1.0] {
                    canvas_downsample_keep_lines(&mut a, &src, weight);
                    ref_downsample_keep_lines(&mut b, &src, weight);
                    assert!(a.px == b.px, "keep lines {weight} {sw}x{sh} -> {dw}x{dh}");
                }
                // A fitted box at an offset, partly outside the destination and its clip.
                let bx = Rect { x: 1, y: 2, w: (dw - 3).max(1), h: (dh - 4).max(1) };
                canvas_set_clip(&mut a, Rect { x: 1, y: 0, w: (dw - 2).max(1), h: dh });
                canvas_set_clip(&mut b, Rect { x: 1, y: 0, w: (dw - 2).max(1), h: dh });
                canvas_blit_fit(&mut a, &src, bx);
                ref_blit_fit(&mut b, &src, bx);
                assert!(a.px == b.px, "blit fit {sw}x{sh} -> {dw}x{dh}");
            }
        }
    }
}

#[cfg(test)]
mod slash_tests {
    use super::*;
    #[test]
    fn slash_stays_in_its_rect_and_clip_and_has_binary_pixels() {
        let mut c = Canvas::default(); assert_eq!(canvas_init(&mut c, 48, 48), 0);
        let r = Rect { x: 8, y: 8, w: 32, h: 32 };
        canvas_slash(&mut c, r, 4);
        assert_eq!(c.px[(24 * c.stride + 24) as usize], 0);
        assert_eq!(c.px[(12 * c.stride + 12) as usize], 255);
        assert!(c.px.iter().all(|&p| p == 0 || p == 255));
        let black = c.px.iter().filter(|&&p| p == 0).count();
        assert!(black > 120 && black < 200);
        for y in 0..c.h { for x in 0..c.w {
            if !rect_contains(r, x, y) { assert_eq!(c.px[(y*c.stride+x) as usize], 255); }
        }}
        canvas_fill(&mut c, Rect { x:0, y:0, w:48, h:48 }, 255);
        canvas_set_clip(&mut c, Rect { x:0, y:0, w:24, h:48 });
        canvas_slash(&mut c, r, 4);
        for y in 0..48 { for x in 24..48 { assert_eq!(c.px[(y*48+x) as usize], 255); }}
    }
}

#[cfg(test)]
mod map_primitive_tests {
    use super::*;
    #[test]
    fn line_row_spans_match_the_old_coverage_pixel_for_pixel() {
        let mut state = 12345u32;
        let mut next = || { state = state.wrapping_mul(1664525).wrapping_add(1013904223); state as f32 / u32::MAX as f32 };
        for _ in 0..300 {
            let mut a = Canvas::default(); canvas_init(&mut a, 240, 240);
            for (i, pixel) in a.px.iter_mut().enumerate() { *pixel = (i % 256) as u8; }
            canvas_set_clip(&mut a, Rect { x: 10, y: 8, w: 220, h: 222 });
            let mut b = a.clone();
            let (x0,y0,x1,y1,w) = (next()*320.0-40.0,next()*320.0-40.0,next()*320.0-40.0,next()*320.0-40.0,next()*12.0+0.1);
            canvas_line_aa(&mut a, x0,y0,x1,y1,w,31);
            canvas_line_aa_reference(&mut b, x0,y0,x1,y1,w,31);
            assert_eq!(a.px,b.px,"line {x0},{y0} -> {x1},{y1}, width {w}");
        }
    }
    #[test]
    fn bayer_discs_have_the_requested_binary_coverage() {
        for level in 0..=4 {
            let mut c = Canvas::default(); canvas_init(&mut c, 160,160);
            canvas_disc_pattern(&mut c,80.0,80.0,64.0,level);
            assert!(c.px.iter().all(|&p| p==0 || p==255));
            let black = c.px.iter().filter(|&&p| p==0).count() as f32;
            let area = std::f32::consts::PI*64.0*64.0;
            assert!((black/area-level as f32*0.25).abs()<1.0/16.0);
            assert_eq!(c.px[0],255);
        }
    }
}
