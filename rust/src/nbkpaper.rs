//! A Kindle notebook's layouts as image papers (issue #480): the drawing a Scribe template holds
//! (nbk.rs, `NbkLayout`) drawn into the picture of an image paper of the page's size, placed on the
//! page as the page's ink is, so the ink the import writes sits on its lines.
//!
//! The drawing is the template's own vector graphic (paths, filled and stroked as SVG draws them),
//! drawn with vello_cpu, the rasterizer hayro already brings for the PDF import. Only what nbk.rs read
//! and bounded reaches it, and the drawing is bounded again here (NBK_PAPER_MAX_LENGTH,
//! NBK_PAPER_MAX_DASHES) before anything is drawn. It is drawn a band of rows at a time, so it holds
//! the picture (one byte a pixel) and one band.

use crate::bgimage::BgPicture;
use crate::nbk::{NbkCap, NbkJoin, NbkLayout, NbkPaint, NbkSeg};
use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::kurbo::{Affine, BezPath, Cap, Join, Point, Stroke};
use hayro::vello_cpu::peniko::Fill;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};

/// The rows drawn at a time.
const BAND_ROWS: i32 = 256;
/// The most outline a drawing may have, in page pixels: its paths' lengths (a curve by its control
/// points, which is never less) and four widths of a stroke's pen for each piece of it. The Scribe's
/// templates have under half a million; this is a page's width some two thousand times over.
pub const NBK_PAPER_MAX_LENGTH: f64 = 4_194_304.0;
/// The most dashes a drawing's dashed strokes may make, in all.
pub const NBK_PAPER_MAX_DASHES: f64 = 200_000.0;

/// Why a layout is not drawn, as the import logs it.
pub const NBK_PAPER_BOUND: &str = "its drawing is past a bound";
pub const NBK_PAPER_MEMORY: &str = "out of memory";

/// Where a layout's box lands on a page of pw x ph whose ink is on a canvas of canvas_w x canvas_h: the
/// box fitted to the canvas with its aspect kept and centred, then the canvas scaled to the page as the
/// page's ink is (each axis on its own).
pub fn layout_transform(l: &NbkLayout, canvas_w: f64, canvas_h: f64, pw: i32, ph: i32) -> Affine {
    let s = (canvas_w / l.w).min(canvas_h / l.h);
    let (ox, oy) = ((canvas_w - l.w * s) / 2.0, (canvas_h - l.h * s) / 2.0);
    Affine::scale_non_uniform(pw as f64 / canvas_w, ph as f64 / canvas_h) * Affine::translate((ox, oy)) * Affine::scale(s)
}

fn bez(path: &[NbkSeg]) -> BezPath {
    let mut b = BezPath::new();
    for seg in path {
        match *seg {
            NbkSeg::Move(x, y) => b.move_to((x, y)),
            NbkSeg::Line(x, y) => b.line_to((x, y)),
            NbkSeg::Quad(x1, y1, x, y) => b.quad_to((x1, y1), (x, y)),
            NbkSeg::Cubic(x1, y1, x2, y2, x, y) => b.curve_to((x1, y1), (x2, y2), (x, y)),
            NbkSeg::Close => b.close_path(),
        }
    }
    b
}

/// A path's length (a curve by its control points), in the box's pixels, and how many pieces it has.
fn outline(path: &[NbkSeg]) -> (f64, usize) {
    let mut at = Point::ZERO;
    let mut start = Point::ZERO;
    let mut len = 0.0;
    for seg in path {
        let pts: &[(f64, f64)] = &match *seg {
            NbkSeg::Move(x, y) => {
                at = Point::new(x, y);
                start = at;
                continue;
            }
            NbkSeg::Line(x, y) => [(x, y), (x, y), (x, y)],
            NbkSeg::Quad(x1, y1, x, y) => [(x1, y1), (x, y), (x, y)],
            NbkSeg::Cubic(x1, y1, x2, y2, x, y) => [(x1, y1), (x2, y2), (x, y)],
            NbkSeg::Close => [(start.x, start.y), (start.x, start.y), (start.x, start.y)],
        };
        for &(x, y) in pts {
            let p = Point::new(x, y);
            len += at.distance(p);
            at = p;
        }
    }
    (len, path.len())
}

/// A colour as vello draws it: the notebook's ARGB, its alpha times the opacity.
fn colour(p: NbkPaint) -> AlphaColor<Srgb> {
    let a = ((p.argb >> 24) as f64 * p.opacity).round().clamp(0.0, 255.0) as u8;
    AlphaColor::from_rgba8((p.argb >> 16) as u8, (p.argb >> 8) as u8, p.argb as u8, a)
}

fn pen(p: &crate::nbk::NbkPen) -> Stroke {
    let cap = match p.cap {
        NbkCap::Butt => Cap::Butt,
        NbkCap::Round => Cap::Round,
        NbkCap::Square => Cap::Square,
    };
    let join = match p.join {
        NbkJoin::Miter => Join::Miter,
        NbkJoin::Round => Join::Round,
        NbkJoin::Bevel => Join::Bevel,
    };
    let s = Stroke::new(p.width).with_caps(cap).with_join(join).with_miter_limit(p.miter_limit);
    if p.dashes.is_empty() {
        s
    } else {
        s.with_dashes(p.dash_offset, p.dashes.iter().copied())
    }
}

/// Rec. 709 luma, as a gray screen shows a picture (docs/FORMAT.md, Image papers).
fn luma(r: u8, g: u8, b: u8) -> u8 {
    ((2126 * r as u32 + 7152 * g as u32 + 722 * b as u32 + 5000) / 10000) as u8
}

/// The picture of layout l for a page of pw x ph whose ink is on a canvas of canvas_w x canvas_h: 8-bit
/// gray, white where the layout draws nothing. An error when the drawing is past a bound or the memory
/// is not there.
pub fn layout_picture(l: &NbkLayout, canvas_w: f64, canvas_h: f64, pw: i32, ph: i32) -> Result<BgPicture, &'static str> {
    if !(1..=8192).contains(&pw) || !(1..=8192).contains(&ph) || !(canvas_w > 0.0 && canvas_h > 0.0) || !(l.w > 0.0 && l.h > 0.0) {
        return Err(NBK_PAPER_BOUND);
    }
    let tr = layout_transform(l, canvas_w, canvas_h, pw, ph);
    // (the box's pixels to the page's: lengths scale by the larger axis at most)
    let c = tr.as_coeffs();
    let scale = c[0].abs().max(c[3].abs());
    let mut length = 0.0;
    let mut dashes = 0.0;
    let mut paths = Vec::new();
    if paths.try_reserve_exact(l.shapes.len()).is_err() {
        return Err(NBK_PAPER_MEMORY);
    }
    for s in &l.shapes {
        let (len, pieces) = outline(&s.path);
        length += len * scale;
        if let Some(p) = &s.stroke {
            length += 4.0 * p.width * scale * pieces as f64;
            let period: f64 = p.dashes.iter().sum();
            if period > 0.0 {
                dashes += (len / period + 1.0) * p.dashes.len() as f64 / 2.0;
            }
        }
        if !(length <= NBK_PAPER_MAX_LENGTH && dashes <= NBK_PAPER_MAX_DASHES) {
            return Err(NBK_PAPER_BOUND);
        }
        paths.push(bez(&s.path));
    }
    let (w, h) = (pw as usize, ph as usize);
    let mut px: Vec<u8> = Vec::new();
    if px.try_reserve_exact(w * h).is_err() {
        return Err(NBK_PAPER_MEMORY);
    }
    let band = BAND_ROWS.min(ph);
    let mut ctx = RenderContext::new(pw as u16, band as u16);
    let mut pix = Pixmap::new(pw as u16, band as u16);
    let mut res = Resources::default();
    let white = AlphaColor::from_rgba8(255, 255, 255, 255);
    let mut y0 = 0;
    while y0 < ph {
        let bh = band.min(ph - y0);
        ctx.reset_and_resize(pw as u16, bh as u16);
        pix.resize(pw as u16, bh as u16);
        ctx.set_transform(Affine::translate((0.0, -(y0 as f64))) * tr);
        ctx.set_fill_rule(Fill::NonZero);
        for (s, path) in l.shapes.iter().zip(&paths) {
            if let Some(f) = s.fill {
                ctx.set_paint(colour(f));
                ctx.fill_path(path);
            }
            if let Some(p) = &s.stroke {
                if p.width > 0.0 {
                    ctx.set_stroke(pen(p));
                    ctx.set_paint(colour(p.paint));
                    ctx.stroke_path(path);
                }
            }
        }
        ctx.flush();
        ctx.render_with(&mut pix, &mut res, RasterizerSettings { target_init: TargetInit::Clear(white), ..Default::default() });
        // (drawn over opaque white: every pixel is opaque, so its premultiplied channels are its own)
        px.extend(pix.data_as_u8_slice().chunks_exact(4).map(|p| luma(p[0], p[1], p[2])));
        y0 += bh;
    }
    Ok(BgPicture { px, w: pw, h: ph, ch: 1 })
}
