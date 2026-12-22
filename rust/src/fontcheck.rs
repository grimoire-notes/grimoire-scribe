//! Your own fonts, read safely (2.1.0-beta.2, lane L10; DESIGN.md "Your own fonts", 3.7, 4.2 and 4.3). Rust only.
//!
//! A font file someone copied into grimoire/fonts is untrusted bytes. stb_truetype, which draws the embedded
//! fonts, "does no range checking of the offsets found in the file" (its own header), so it never opens such a
//! file. Three parts here keep it so:
//!
//! - the safe face (`Outliner`, `rasterize`, `SafeFace`): skrifa, a parser without unsafe code, reads the
//!   tables; each glyph's outline comes out in font units as stb's own vertex list, under the caps (points, box,
//!   draw memory), and stb's rasterizer alone draws it: the anti-aliasing of the built-in fonts, and no byte of
//!   the file ever reaches stb's parser. The check and font.rs draw through the very same functions.
//! - the worker's side (`worker_run`, `WorkKind::Font` of sandbox.rs): the check. It takes one font's bytes on
//!   fd 5 and answers on fd 4: what the face is (metrics, weight, names), then every glyph the cmap maps,
//!   drawn through the very faces the UI will make (`SafeFace`: the regular, and the bold by the weight axis)
//!   at the UI's largest size, which is timed against the glyph limit, and at its smallest, in slices of CPU
//!   time resumed by glyph index, then a preview of the font's name in itself. It never logs.
//! - the writer's side (`check_font`): one font through as many workers as it takes slices, every record
//!   validated, into a verdict (`Verdict`, the `.font` file's text) or a reason to mark the file.
//!
//! Commands (writer to worker, one line; `F` is followed by `len` bytes):
//!   `F <len> <start> <px> <slice ms> <scale> <most> <glyph us>`   check the font from glyph index `start`; `px`
//!                                       is the preview's size; `scale` and `most` are 0 for the first slice,
//!                                       which settles them, and what it settled for the slices after it;
//!                                       `glyph us` is the CPU time one glyph's draw may take, in microseconds
//!   `T <len> <w> <h> <glyph us>`        Files' preview of the font (2.2): the face opened, the sample's glyphs
//!                                       walked as the check walks a glyph (each draw held to `glyph us`), then
//!                                       the fixed sample drawn in it on a w x h picture; answered `P <w> <h>`
//!                                       with the pixels, then `D <cpu ms>`, or an `E` record. No verdict comes
//!                                       of it: a sample says nothing of the check
//!   `H <hook> <n>`                      a test hook (headless and test builds only: `crash`, `hang`, `trap` at
//!                                       glyph index n; at 0, the sample's too)
//!   `H <hook> <n> <us>`                 the test charge (the same builds: `slow`, `slowonce`, `slowbold`,
//!                                       `slowfrom`: glyph n's draw is counted `us` microseconds dearer)
//!   `Q`                                 end
//!
//! Records (worker to writer, text lines of a fixed grammar; numbers are decimal, without sign):
//!   `B <version> <protocol>`, `S <0|1|2>` the handshake, as every worker's
//!   `F face <upem> <ascent> <descent> <scale> <weight> <italic> <mapped> <pitch> <most>`   (descent as a
//!                                       magnitude; scale in thousandths; pitch in thousandths of a font unit, 0
//!                                       for a font that is no pixel font; most as FaceFacts::most_pm)
//!   `F wght <min> <default> <max> <bold at>`   only for a font with a weight axis
//!   `F cover <6 counts>`, `F lacks <bits>`, `F family <hex>`, `F style <hex>`
//!   `K <glyph>`                         a glyph that failed: it comes from Terminess
//!   `K <glyph> slow <us>`               a glyph (no letter or digit) whose draw took `us`, over the limit: it
//!                                       comes from Terminess too
//!   `G <next>`                          still working (the watchdog's sign of life)
//!   `N <next> <cpu ms> <slowest us> <letters us>`   the slice is over, more to do; the dearest draw among its
//!                                       glyphs that draw, and its letters' and digits' draws in all
//!   `P <w> <h>` then w * h bytes        the preview, top row first
//!   `D <cpu ms> <slowest us> <letters us>`   done (the last slice's figures)
//!   `E bad <n>`                         the font is at fault (n: `Refuse`)
//!   `E slow <glyph> <us>`               a letter's or a digit's draw took `us`, over the limit
//!   `E mem`, `E protocol`, `E sandbox <step>`, `E sigsys <call>`, `E panic`

use crate::ffi_stb::*;
use crate::prelude::*;
use crate::sandbox::*;
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::pen::PathStyle;
use skrifa::outline::{DrawSettings, OutlineGlyphCollection, OutlineGlyphFormat, OutlinePen};
use skrifa::raw::types::Tag;
use skrifa::raw::FontRef;
use skrifa::string::StringId;
use skrifa::{GlyphId, MetadataProvider};
use std::rc::Rc;

// ---- the caps (DESIGN.md 4.3, one table) ----

/// A font file bigger than this is not taken ("Too big (over 24 MB).").
pub const FONT_FILE_MAX: usize = 24 << 20;
/// The font files the UI holds at once, all together.
pub const FONT_LOADED_MAX: usize = 32 << 20;
/// Files of the fonts folder looked at (one folder level).
pub const FONT_FILES_MAX: usize = 200;
/// A glyph with more points than this is not drawn.
pub const FONT_POINTS_MAX: usize = 4096;
/// A glyph's box is at most this many line heights each way, and as close to the origin.
pub const FONT_BOX_LINES: i32 = 4;
/// skrifa's memory for one outline (its composite stack, its deltas): a glyph that needs more is not drawn.
pub const FONT_DRAW_MEMORY: usize = 256 << 10;
/// The smallest and the largest line height the UI draws a custom font at; outside them a glyph comes from
/// Terminess. The check draws every glyph at both.
pub const FONT_PX_MIN: f32 = 8.0;
pub const FONT_PX_MAX: f32 = 160.0;
/// The line height a glyph's draw is timed at: the largest font.rs may ask for (`own_px`), so the limit holds
/// for every draw the UI can make.
pub const FONT_TIME_PX: f32 = FONT_PX_MAX;
/// The most glyphs of a font that may fail and come from Terminess: 1% of the 65,535 a font can hold.
pub const FONT_SKIP_MAX: usize = 656;
/// Characters of a family or style name kept.
pub const FONT_NAME_CHARS: usize = 64;
/// The most a `cover` count says (characters a font has of one script).
pub const FONT_COVER_MAX: i32 = 100_000;
/// The line a font's own em of kana and kanji is drawn at: DotGothic16's em over its line, so Japanese takes
/// the room it takes today whatever face draws it.
pub const FONT_CJK_EM: f32 = 0.691;
/// Terminess's capital height over its line: a custom font's letters are drawn about this big (its scale).
pub const FONT_CAP_OF_LINE: f32 = 0.592;
/// The preview's width, in text sizes.
const PREVIEW_EMS: f32 = 20.0;
/// A pixel font's line is this many of its design pixels high (#628). Fewer is no text face; more, and a design
/// pixel would be no screen pixel at the sizes text is read at.
pub const FONT_ROWS_MIN: i32 = 6;
pub const FONT_ROWS_MAX: i32 = 64;
/// The UI's text sizes to its body text's (ui.rs: 34, 44 and 64 at 300 dpi), which a check is told: the string fit
/// of a pixel font is measured at each, since each snaps to blocks of its own.
const TEXT_SIZES: [f32; 3] = [34.0 / 44.0, 1.0, 64.0 / 44.0];
/// The body text the check of these tests is for (300 dpi).
#[cfg(not(feature = "kindle"))]
const TEST_TEXT_PX: f32 = 44.0;

// ---- outlines, under the caps ----

/// Why a glyph is not drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlyphErr {
    /// the font has no such outline, or skrifa could not read it
    Draw,
    /// more points than FONT_POINTS_MAX
    Points,
    /// a point outside the box
    Box,
    /// it needs more draw memory than FONT_DRAW_MEMORY
    Memory,
}

/// An outline's box in font units, over every point and control point (so no ink is outside it).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnitBox {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

/// The pen skrifa draws into: stb's vertices, in whole font units. A TrueType outline at its default location
/// comes out as stb's own stbtt_GetGlyphShape makes it (the contour's start as hb-draw and stb find it, an
/// implied point between two control points rounded down, a closing line where the contour does not end at
/// its start), so stb's rasterizer draws the very bitmap it draws for an embedded font. Any other outline
/// (CFF, a variable font away from its default) is rounded to the nearest unit.
struct CapPen<'a> {
    v: &'a mut Vec<stbtt_vertex>,
    points: usize,
    limit: f32,
    floor: bool,
    err: Option<GlyphErr>,
    start: (i16, i16),
    at: (i16, i16),
    open: bool,
    b: UnitBox,
    any: bool,
}

impl CapPen<'_> {
    fn unit(&mut self, v: f32) -> i16 {
        if !v.is_finite() {
            self.err.get_or_insert(GlyphErr::Box);
            return 0;
        }
        let r = if self.floor { v.floor() } else { v.round_ties_even() };
        if r.abs() > self.limit {
            self.err.get_or_insert(GlyphErr::Box);
            return 0;
        }
        r as i16
    }
    fn grow(&mut self, x: i16, y: i16) {
        let (x, y) = (x as i32, y as i32);
        if !self.any {
            self.b = UnitBox { x0: x, y0: y, x1: x, y1: y };
            self.any = true;
            return;
        }
        self.b.x0 = self.b.x0.min(x);
        self.b.y0 = self.b.y0.min(y);
        self.b.x1 = self.b.x1.max(x);
        self.b.y1 = self.b.y1.max(y);
    }
    fn push(&mut self, kind: u8, pts: [(f32, f32); 3], n: usize) {
        if self.err.is_some() {
            return;
        }
        self.points += n;
        if self.points > FONT_POINTS_MAX {
            self.err = Some(GlyphErr::Points);
            return;
        }
        let mut u = [(0i16, 0i16); 3];
        for i in 0..n {
            u[i] = (self.unit(pts[i].0), self.unit(pts[i].1));
            self.grow(u[i].0, u[i].1);
        }
        if self.err.is_some() {
            return;
        }
        // (the end point is the last of pts; the control points before it)
        let end = u[n - 1];
        let (c0, c1) = match n {
            2 => (u[0], (0, 0)),
            3 => (u[0], u[1]),
            _ => ((0, 0), (0, 0)),
        };
        self.v.push(stbtt_vertex { x: end.0, y: end.1, cx: c0.0, cy: c0.1, cx1: c1.0, cy1: c1.1, kind, padding: 0 });
        self.at = end;
    }
    // A contour that does not end where it started gets the closing line stb's own shapes carry.
    fn close_contour(&mut self) {
        if self.open && self.at != self.start && self.err.is_none() {
            let s = self.start;
            self.push(STBTT_VLINE, [(s.0 as f32, s.1 as f32), (0.0, 0.0), (0.0, 0.0)], 1);
        }
        self.open = false;
    }
}

impl OutlinePen for CapPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.close_contour();
        self.push(STBTT_VMOVE, [(x, y), (0.0, 0.0), (0.0, 0.0)], 1);
        self.start = self.at;
        self.open = true;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.push(STBTT_VLINE, [(x, y), (0.0, 0.0), (0.0, 0.0)], 1);
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.push(STBTT_VCURVE, [(cx0, cy0), (x, y), (0.0, 0.0)], 2);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.push(STBTT_VCUBIC, [(cx0, cy0), (cx1, cy1), (x, y)], 3);
    }
    fn close(&mut self) {
        self.close_contour();
    }
}

/// What turns a glyph into stb's vertices: skrifa's draw memory (one buffer, reused) and the vertex list.
pub struct Outliner {
    mem: Vec<u8>,
    pub verts: Vec<stbtt_vertex>,
}

impl Outliner {
    /// None without the memory for it.
    pub fn new() -> Option<Outliner> {
        let mut mem = Vec::new();
        mem.try_reserve_exact(FONT_DRAW_MEMORY).ok()?;
        mem.resize(FONT_DRAW_MEMORY, 0);
        let mut verts = Vec::new();
        verts.try_reserve_exact(FONT_POINTS_MAX + 64).ok()?;
        Some(Outliner { mem, verts })
    }

    /// Glyph `gid`'s outline at `coords` into `self.verts`, in font units, under the caps for a font whose
    /// line is `line` units high: its box, None for a glyph with no ink (a space), or why it is not drawn.
    pub fn outline(&mut self, glyphs: &OutlineGlyphCollection, gid: u32, coords: &[NormalizedCoord], line: i32) -> Result<Option<UnitBox>, GlyphErr> {
        self.verts.clear();
        let Some(glyph) = glyphs.get(GlyphId::new(gid)) else { return Err(GlyphErr::Draw) };
        if glyph.draw_memory_size(skrifa::outline::Hinting::None) > FONT_DRAW_MEMORY {
            return Err(GlyphErr::Memory);
        }
        let default = coords.iter().all(|c| *c == NormalizedCoord::ZERO);
        let limit = ((FONT_BOX_LINES as i64 * line.max(1) as i64).min(i16::MAX as i64)) as f32;
        let mut pen = CapPen {
            v: &mut self.verts,
            points: 0,
            limit,
            floor: default && glyph.format() == OutlineGlyphFormat::Glyf,
            err: None,
            start: (0, 0),
            at: (0, 0),
            open: false,
            b: UnitBox::default(),
            any: false,
        };
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::new(coords))
            .with_memory(Some(&mut self.mem[..]))
            .with_path_style(PathStyle::HarfBuzz);
        let drawn = glyph.draw(settings, &mut pen);
        pen.close_contour();
        let (err, any, b) = (pen.err, pen.any, pen.b);
        if let Some(e) = err {
            return Err(e);
        }
        if let Err(e) = drawn {
            return Err(if matches!(e, skrifa::outline::DrawError::InsufficientMemory) { GlyphErr::Memory } else { GlyphErr::Draw });
        }
        if !any {
            return Ok(None);
        }
        let span = FONT_BOX_LINES as i64 * line.max(1) as i64;
        if (b.x1 - b.x0) as i64 > span || (b.y1 - b.y0) as i64 > span {
            return Err(GlyphErr::Box);
        }
        Ok(Some(b))
    }
}

/// A glyph's 8-bit coverage, top row first, and where its corner goes from the pen on the baseline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bitmap {
    pub px: Vec<u8>,
    pub w: i32,
    pub h: i32,
    pub xoff: i32,
    pub yoff: i32,
}

/// The vertices (font units, box `b`) drawn at `scale` px a unit by stb's own rasterizer, as
/// stbtt_GetGlyphBitmap draws an embedded font's glyph: the same flatness, the box rounded out to whole
/// pixels. None for a scale or a size no font of ours has (the caps keep every real call far inside them),
/// or without the memory.
pub fn rasterize(verts: &mut [stbtt_vertex], b: UnitBox, scale: f32) -> Option<Bitmap> {
    if !(scale.is_finite() && scale > 0.0) || verts.is_empty() || verts.len() > FONT_POINTS_MAX + 64 {
        return None;
    }
    let ix0 = (b.x0 as f32 * scale + 0.0).floor();
    let iy0 = (-(b.y1 as f32) * scale + 0.0).floor();
    let ix1 = (b.x1 as f32 * scale + 0.0).ceil();
    let iy1 = (-(b.y0 as f32) * scale + 0.0).ceil();
    let side = 8.0 * FONT_PX_MAX;
    if !(ix0.abs() <= side && iy0.abs() <= side && ix1.abs() <= side && iy1.abs() <= side) {
        return None;
    }
    let (ix0, iy0, ix1, iy1) = (ix0 as i32, iy0 as i32, ix1 as i32, iy1 as i32);
    let (w, h) = (ix1 - ix0, iy1 - iy0);
    let mut out = Bitmap { px: Vec::new(), w, h, xoff: ix0, yoff: iy0 };
    if w <= 0 || h <= 0 {
        out.w = w.max(0);
        out.h = h.max(0);
        return Some(out);
    }
    let n = w as usize * h as usize;
    out.px.try_reserve_exact(n).ok()?;
    out.px.resize(n, 0);
    let mut bm = stbtt__bitmap { w, h, stride: w, pixels: out.px.as_mut_ptr() };
    // SAFETY: bm describes out.px, w * h bytes we own, which stb fills row by row and never grows; verts is our
    // own slice of plain vertices (stb reads it, and keeps no pointer past the call); no font data is involved.
    unsafe {
        stbtt_Rasterize(&mut bm, 0.35, verts.as_mut_ptr(), verts.len() as libc::c_int, scale, scale, 0.0, 0.0, ix0, iy0, 1, std::ptr::null_mut());
    }
    Some(out)
}

// ---- a pixel font's grid (#628) ----

/// How many screen pixels a design pixel takes when a pixel font whose line is `rows` design pixels high is drawn at
/// a line height of `px`: the nearest whole number, one at the least, and such that the line stays among the sizes
/// the check draws (FONT_PX_MIN to FONT_PX_MAX). None: the text is drawn smooth, at the size asked, as an outline
/// font's is. That is for a size the check did not draw, and for one so small that even one screen pixel a design
/// pixel would make the line more than a third too high (a font of 48 rows in 34 px text): a third is the most that
/// taking the nearest whole number adds to any larger size, and the screens have no room for more.
pub fn grid_blocks(rows: f32, px: f32) -> Option<i32> {
    if !(rows >= 1.0 && rows <= FONT_PX_MAX && (FONT_PX_MIN..=FONT_PX_MAX).contains(&px)) {
        return None;
    }
    let (least, most) = ((FONT_PX_MIN / rows).ceil(), (FONT_PX_MAX / rows).floor());
    let k = (px / rows).round_ties_even().min(most).max(least).max(1.0);
    (k * rows * 0.75 <= px).then_some(k as i32)
}

/// How a pixel font's text is set in whole blocks: what font.rs keeps of a font of the owner's own beside its scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grid {
    /// the design pixels of its line (they need not be whole), 0 for a font that is no pixel font
    pub rows: f32,
    /// the tallest line its blocks may make, and the least they are read at, each to the line height the text is drawn
    /// at; 0: any `grid_blocks` gives
    pub most: f32,
    pub least: f32,
}

impl Grid {
    /// The grid of a font of `rows` design pixels a line whose strings fit at `most_pm` thousandths of the size asked
    /// (`FaceFacts::most_pm`, 0 for no bound), at a scale of `scale_pm`.
    fn new(rows: f32, most_pm: i32, scale_pm: i32) -> Grid {
        let of_drawn = |asked: f32| if most_pm == 0 { 0.0 } else { asked * 1000.0 / scale_pm.max(1) as f32 };
        Grid { rows, most: of_drawn(most_pm as f32 / 1000.0), least: of_drawn(crate::font::STEP_DOWN_MIN) }
    }
    /// How many screen pixels a design pixel takes at a line height of `px` (the size asked, times the font's scale):
    /// `grid_blocks`' number, or, where the line of that would be taller than the font's strings fit the screens at, the
    /// largest under it that is not, while that is still a size to read. None: the text is drawn smooth, at `px`.
    pub fn blocks(&self, px: f32) -> Option<i32> {
        let mut k = grid_blocks(self.rows, px)?;
        if self.most > 0.0 {
            // (a two-thousandth: the numbers are thousandths)
            while k as f32 * self.rows > px * self.most * 1.0005 {
                k -= 1;
            }
            if k < 1 || k as f32 * self.rows < px * self.least {
                return None;
            }
        }
        Some(k)
    }
}

/// How far a point may lie from the grid of `pitch` font units a design pixel: rounding to whole units, one unit or
/// a fiftieth of the pitch, and never a quarter of the pitch or more (a pitch of a unit or two leaves rounding no
/// room at all).
fn pitch_slack(pitch: f64) -> f64 {
    (pitch / 50.0).max(1.0).min(pitch / 4.0)
}

/// The design pixel `v` font units from the origin, None between two.
fn on_pitch(v: i32, pitch: f64) -> Option<i32> {
    let n = (v as f64 / pitch).round_ties_even();
    ((v as f64 - n * pitch).abs() <= pitch_slack(pitch)).then_some(n as i32)
}

/// What the check gathers of the letters' and digits' outlines to find their grid.
struct GridMarks {
    /// every side so far is horizontal or vertical (give or take a unit)
    square: bool,
    /// some side is not quite: it goes a unit across as well (a font tool's rounding, where a unit is less than a
    /// design pixel)
    askew: bool,
    /// one bit per distance: the points' from the baseline and from the pen, and the sides' lengths
    at: Vec<u64>,
    sides: Vec<u64>,
}

impl GridMarks {
    fn new() -> GridMarks {
        let words = (i16::MAX as usize + 1).div_ceil(64) * 2;
        GridMarks { square: true, askew: false, at: vec![0; words], sides: vec![0; words] }
    }

    /// One outline, as `Outliner::outline` leaves it.
    fn add(&mut self, verts: &[stbtt_vertex]) {
        let mut from = (0i32, 0i32);
        for v in verts {
            let to = (v.x as i32, v.y as i32);
            if v.kind != STBTT_VMOVE {
                let (dx, dy) = ((to.0 - from.0).abs(), (to.1 - from.1).abs());
                if v.kind != STBTT_VLINE || (dx > 1 && dy > 1) {
                    self.square = false;
                    return;
                }
                self.askew |= dx.min(dy) != 0;
                set_bit(&mut self.sides, dx.max(dy) as u32);
            }
            set_bit(&mut self.at, to.0.unsigned_abs());
            set_bit(&mut self.at, to.1.unsigned_abs());
            from = to;
        }
    }

    /// The pitch of the letters' grid in thousandths of a font unit, 0 when they have none: the largest that every
    /// point sits on, for a line of `line` units FONT_ROWS_MIN to FONT_ROWS_MAX design pixels high, and that some
    /// side of a letter is one of long. (Any outlines whose numbers share a divisor sit on some pitch, a letter half
    /// a pixel off on half of the font's own: a design pixel is one the letters are drawn in.)
    fn pitch_milli(&self, line: i32) -> i32 {
        if !self.square {
            return 0;
        }
        // (from the farthest point down: a pitch that is wrong is wrong there first)
        let at: Vec<i32> = (1..self.at.len() as u32 * 64).rev().filter(|&i| bit(&self.at, i)).map(|i| i as i32).collect();
        // (a line of FONT_ROWS_MAX and a box of FONT_BOX_LINES lines hold 256 design pixels each way, each at three
        // units at the most)
        let Some(&far) = at.first().filter(|_| at.len() <= 1024) else { return 0 };
        let holds = |p: f64| at.iter().all(|&v| on_pitch(v, p).is_some());
        // The pitch the points fit best, in whole thousandths, as near `p` as the next step: of those at which every point
        // is within the slack of the design pixel it is nearest at `p`, and not at the edge of them, where a thousandth is
        // too much. There may be room for very few, less than a step: a tool that rounds down brings a point over the
        // baseline nearer to it and one under it farther away.
        let near = |p: f64| {
            let slack = pitch_slack(p);
            let (mut lo, mut hi, mut vn, mut nn) = (0.0f64, f64::MAX, 0.0f64, 0.0f64);
            for &v in &at {
                let (v, n) = (v as f64, (v as f64 / p).round_ties_even());
                // (a step moves a point by half the slack at the most)
                if (v - n * p).abs() > slack * if n == 0.0 { 1.0 } else { 1.5 } {
                    return None;
                }
                if n != 0.0 {
                    (lo, hi) = (lo.max((v - slack) / n), hi.min((v + slack) / n));
                    vn += v * n;
                    nn += n * n;
                }
            }
            let edge = (hi - lo) / 4.0;
            let milli = |best: f64| (best * 1000.0).round_ties_even() as i32;
            (edge >= 0.0 && nn > 0.0).then(|| milli((vn / nn).clamp(lo + edge, hi - edge))).filter(|&m| holds(m as f64 / 1000.0))
        };
        let mut p = line as f64 / FONT_ROWS_MIN as f64 * 1.005;
        let least = line as f64 / FONT_ROWS_MAX as f64 / 1.005;
        while p >= least {
            if let Some(milli) = near(p) {
                let best = milli as f64 / 1000.0;
                let pixel_long = |i: u32| bit(&self.sides, i) && (i as f64 - best).abs() <= 2.0 * pitch_slack(best) && i as f64 > best / 2.0;
                // (in a font of a unit or so a design pixel, a side that goes a unit across is a slanted one)
                let straight = !self.askew || 2.0 * pitch_slack(best) >= 1.0;
                let found = straight && rows_ok(line, milli) && (1..self.sides.len() as u32 * 64).any(pixel_long);
                return if found { milli } else { 0 };
            }
            // (half of the least room a pitch that holds has round it, at the farthest point)
            p -= p * pitch_slack(p) / (2.0 * far as f64);
        }
        0
    }
}

/// Whether a line of `line` units is FONT_ROWS_MIN to FONT_ROWS_MAX design pixels of `pitch_milli` thousandths of a
/// unit high (give or take a two-hundredth: the pitch is measured).
fn rows_ok(line: i32, pitch_milli: i32) -> bool {
    let rows = line as f64 * 1000.0 / pitch_milli.max(1) as f64;
    pitch_milli > 0 && (FONT_ROWS_MIN as f64 / 1.005..=FONT_ROWS_MAX as f64 * 1.005).contains(&rows)
}

/// The outline moved onto the grid of `pitch`, in design pixels: its box there. None, and nothing is changed, when it
/// is not all horizontal and vertical lines between points of the grid.
fn snap_to_grid(verts: &mut [stbtt_vertex], pitch: f32) -> Option<UnitBox> {
    let pitch = pitch as f64;
    let at = |v: &stbtt_vertex| Some((on_pitch(v.x as i32, pitch)?, on_pitch(v.y as i32, pitch)?));
    let mut b: Option<UnitBox> = None;
    let mut from = (0, 0);
    for v in verts.iter() {
        let (x, y) = at(v)?;
        if v.kind != STBTT_VMOVE && (v.kind != STBTT_VLINE || (x != from.0 && y != from.1)) {
            return None;
        }
        from = (x, y);
        let u = b.get_or_insert(UnitBox { x0: x, y0: y, x1: x, y1: y });
        *u = UnitBox { x0: u.x0.min(x), y0: u.y0.min(y), x1: u.x1.max(x), y1: u.y1.max(y) };
    }
    for v in verts.iter_mut() {
        let (x, y) = at(v)?;
        (v.x, v.y) = (x as i16, y as i16);
    }
    b
}

/// An outline of a pixel font (font units, box `b`) at `k` screen pixels a design pixel: in whole blocks (true) when
/// it is on the font's grid, by the code that draws the embedded pixel faces (font.rs, `blow_up`), smooth at that very
/// size (false) when it is not, as an icon patched into the font is not. None as `rasterize`.
fn rasterize_blocks(verts: &mut [stbtt_vertex], b: UnitBox, pitch: f32, k: i32) -> Option<(Bitmap, bool)> {
    let Some(grid) = snap_to_grid(verts, pitch) else { return rasterize(verts, b, k as f32 / pitch).map(|b| (b, false)) };
    let small = rasterize(verts, grid, 1.0)?;
    let (px, w, h) = crate::font::blow_up(&small.px, small.w, small.h, k).unwrap_or_default();
    Some((Bitmap { px, w, h, xoff: small.xoff * k, yoff: small.yoff * k }, true))
}

// ---- what the check learns of a face ----

/// What the check learned of a font that passed, and what font.rs draws it by: the `.font` verdict's lines.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FaceFacts {
    /// font units per em
    pub upem: i32,
    /// the line box, font units: above the baseline, and below it (0 or negative). Sanitized by the check.
    pub ascent: i32,
    pub descent: i32,
    /// a pixel font's grid (#628): the font units one of its design pixels takes, in thousandths. 0: it has none, and
    /// is drawn smooth
    pub pitch_milli: i32,
    /// a pixel font's whose strings do not fit the screens in whole blocks at every size of the UI's text, whatever its
    /// scale: the tallest line, in thousandths of the size asked, they fit at (850, the least scale, at least). Its
    /// blocks make no taller one (`Grid::blocks`). 0: they fit, or it has no grid
    pub most_pm: i32,
    /// how much bigger than asked its text is drawn, in thousandths (850 to 1250)
    pub scale_pm: i32,
    /// its weight class (100 to 1000), and whether it is italic or oblique
    pub weight: i32,
    pub italic: bool,
    /// its weight axis, if it has one: least, default, most
    pub wght: Option<(i32, i32, i32)>,
    /// the weight its bold is drawn at through the axis (0: none)
    pub bold_at: i32,
    /// glyphs the cmap maps, and how many of them failed
    pub mapped: i32,
    /// the glyphs that failed, in order: they come from Terminess
    pub skip: Vec<u16>,
    pub family: String,
    pub style: String,
    /// bit i: the strings of language i (i18n_language_code) need letters this font lacks
    pub lacks: u32,
    /// how many characters it has of Latin-1, Latin Extended-A, Greek, Cyrillic, kana and kanji
    pub cover: [i32; 6],
}

impl FaceFacts {
    /// The line's height in font units (ascent to descent).
    pub fn line(&self) -> i32 {
        self.ascent - self.descent
    }
    /// The font units a design pixel takes, 0 for a font that is no pixel font.
    pub fn pitch(&self) -> f32 {
        self.pitch_milli as f32 / 1000.0
    }
    /// The design pixels of a pixel font's line (they need not be whole), 0 for any other font.
    pub fn rows(&self) -> f32 {
        if self.pitch_milli == 0 {
            0.0
        } else {
            self.line() as f32 / self.pitch()
        }
    }
    /// How its text is set in whole blocks.
    pub fn grid(&self) -> Grid {
        Grid::new(self.rows(), self.most_pm, self.scale_pm)
    }
    /// Whether a Bold file counts as this font's bold: any for a font that is no pixel font, and for one that is, a
    /// pixel font whose line is as many design pixels high (give or take a two-hundredth, as they are measured). Any
    /// other's letters would be of another size, or blurred beside sharp ones.
    pub fn takes_bold(&self, bold: &FaceFacts) -> bool {
        self.pitch_milli == 0 || (bold.pitch_milli != 0 && (bold.rows() - self.rows()).abs() <= self.rows() / 200.0)
    }
    /// Whether the numbers are ones a font can have: the UI checks them again before it draws by them.
    pub fn sane(&self) -> bool {
        (16..=16384).contains(&self.upem)
            && self.ascent > 0
            && self.descent <= 0
            && (self.upem / 8..=self.upem * 8).contains(&self.line())
            && (850..=1250).contains(&self.scale_pm)
            && self.skip.len() <= FONT_SKIP_MAX
            && self.skip.windows(2).all(|w| w[0] < w[1])
            && (0..=1000).contains(&self.bold_at)
            && (self.pitch_milli == 0 || (rows_ok(self.line(), self.pitch_milli) && self.wght.is_none() && self.bold_at == 0))
            && (self.most_pm == 0 || (self.pitch_milli != 0 && (SCALE_PM_MIN..=SCALE_PM_MAX).contains(&self.most_pm)))
    }
}

/// Why a font is refused, as the worker's `E bad <n>` numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refuse {
    /// not a font skrifa reads, no outlines, letters that draw nothing, too many broken glyphs
    Unreadable = 0,
    /// no Unicode cmap, a symbol font, a printable ASCII character missing
    NoLatin = 1,
    /// a WOFF or WOFF2 file
    Format = 2,
}

/// The normalized location of the axes for weight `wght` (every other axis at its default).
fn location_for(font: &FontRef, wght: f32) -> Vec<NormalizedCoord> {
    font.axes().location([("wght", wght)]).coords().to_vec()
}

/// A parsed face with what the walk needs.
struct Opened<'a> {
    font: FontRef<'a>,
    glyphs: OutlineGlyphCollection<'a>,
    facts: FaceFacts,
    /// one bit per glyph id: the cmap maps to it
    mapped: Vec<u64>,
    /// by glyph id: the first character the cmap maps to it (0 for a glyph nothing maps to)
    first_cp: Vec<u32>,
    /// the glyphs of A to Z, a to z and 0 to 9, in order
    letters: Vec<u32>,
}

fn bit(set: &[u64], i: u32) -> bool {
    set.get((i / 64) as usize).is_some_and(|w| w >> (i % 64) & 1 == 1)
}

fn set_bit(set: &mut [u64], i: u32) {
    if let Some(w) = set.get_mut((i / 64) as usize) {
        *w |= 1 << (i % 64);
    }
}

/// The ink a bitmap has inside the line box, in 255ths of a pixel of coverage.
fn ink_in_line(bm: &Bitmap, asc_px: i32, desc_px: i32) -> u64 {
    let mut sum = 0u64;
    for r in 0..bm.h {
        let y = bm.yoff + r;
        if y < -asc_px || y >= desc_px {
            continue;
        }
        let row = &bm.px[(r * bm.w) as usize..((r + 1) * bm.w) as usize];
        sum += row.iter().map(|&p| p as u64).sum::<u64>();
    }
    sum
}

fn name_of(font: &FontRef, ids: [StringId; 2]) -> String {
    for id in ids {
        if let Some(s) = font.localized_strings(id).english_or_first() {
            let t: String = s.chars().filter(|c| !c.is_control()).take(FONT_NAME_CHARS).collect();
            let t = t.trim().to_string();
            if !t.is_empty() {
                return t;
            }
        }
    }
    String::new()
}

/// The first part of the check: the face read, its letters looked at, its line and scale settled. Every
/// slice runs it (it is quick), and the first one reports it. `settled` is the scale and the tallest line of blocks
/// (`scale_pm`, `most_pm`) it settled, None for the first; `px` is the UI's body text on this screen, which a pixel
/// font's are settled for.
fn open_face<'a>(data: &'a [u8], out: &mut Outliner, settled: Option<(i32, i32)>, px: f32) -> Result<Opened<'a>, Refuse> {
    if data.len() >= 4 && (&data[..4] == b"wOFF" || &data[..4] == b"wOF2") {
        return Err(Refuse::Format);
    }
    // (an sfnt, or the first face of a collection)
    let font = FontRef::from_index(data, 0).map_err(|_| Refuse::Unreadable)?;
    let cmap = font.charmap();
    if !cmap.has_map() || cmap.is_symbol() {
        return Err(Refuse::NoLatin);
    }
    let glyphs = font.outline_glyphs();
    if glyphs.format().is_none() {
        return Err(Refuse::Unreadable);
    }
    let m = font.metrics(Size::unscaled(), LocationRef::default());
    let upem = m.units_per_em as i32;
    if !(16..=16384).contains(&upem) {
        return Err(Refuse::Unreadable);
    }
    let nglyphs = (m.glyph_count as u32).max(1);
    // The letters: all of printable ASCII, each a glyph of the font.
    let mut ascii = [0u32; 0x7F];
    for cp in 0x20u32..0x7F {
        match cmap.map(cp).map(|g| g.to_u32()) {
            Some(g) if g != 0 && g < nglyphs => ascii[cp as usize] = g,
            _ => return Err(Refuse::NoLatin),
        }
    }
    // The line: the font's own, unless it is far from what its letters reach (a font whose tables say ten
    // lines of air, or none): then what they reach. Above: the capitals, the digits, the tall small letters,
    // and the accented capitals it has; below: g j p q y and the cedillas.
    let limit_line = upem * 8;
    let reach = |out: &mut Outliner, glyph: u32, need: bool, top: &mut i32, bottom: &mut i32| -> Result<(), Refuse> {
        match out.outline(&glyphs, glyph, &[], limit_line) {
            Ok(Some(b)) => {
                *top = (*top).max(b.y1);
                *bottom = (*bottom).min(b.y0);
            }
            Ok(None) => {}
            // (a letter that does not draw refuses the font; an accented one is only left out of the measure)
            Err(_) if need => return Err(Refuse::Unreadable),
            Err(_) => {}
        }
        Ok(())
    };
    let (mut top, mut bottom, mut unused) = (0, 0, 0);
    for &c in b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789" {
        reach(out, ascii[c as usize], true, &mut top, &mut unused)?;
    }
    if top <= 0 {
        return Err(Refuse::Unreadable); // capitals that reach nowhere
    }
    let caps = top;
    for &c in b"bdfhkl" {
        reach(out, ascii[c as usize], true, &mut top, &mut unused)?;
    }
    for &c in b"gjpqy" {
        reach(out, ascii[c as usize], true, &mut unused, &mut bottom)?;
    }
    let extra = |cp: u32| cmap.map(cp).map(|g| g.to_u32()).filter(|&g| g != 0 && g < nglyphs);
    for g in (0xC0u32..=0xDE).filter_map(extra) {
        reach(out, g, false, &mut top, &mut unused)?;
    }
    for g in [0xC7u32, 0xE7].into_iter().filter_map(extra) {
        reach(out, g, false, &mut unused, &mut bottom)?;
    }
    let fin = |v: f32| if v.is_finite() { v.round_ties_even().clamp(-1.0e6, 1.0e6) as i32 } else { 0 };
    let (mut ascent, mut descent) = (fin(m.ascent), fin(m.descent).min(0));
    let far = |decl: i32, real: i32| decl <= 0 || decl as i64 * 2 > real as i64 * 3 || decl as i64 * 3 < real as i64 * 2;
    if far(ascent, top) {
        ascent = top;
    }
    if bottom < 0 {
        if far(-descent, -bottom) {
            descent = bottom;
        }
    } else if -(descent as i64) > caps as i64 {
        // (letters without a tail, and a descent deeper than the capitals are tall: a quarter of them)
        descent = -(caps / 4);
    }
    let line = ascent - descent;
    if !(upem / 8..=upem * 8).contains(&line) {
        return Err(Refuse::Unreadable);
    }
    // The locations the UI uses: the default, and the bold's when the font has a weight axis that reaches a
    // bolder weight (700, or its heaviest when that is lighter, if it is at least 100 above the default).
    let mut locations: Vec<Vec<NormalizedCoord>> = vec![Vec::new()];
    let (mut wght, mut bold_at) = (None, 0);
    // (a font with a weight axis has no grid: its bold is another outline of the same letters)
    let mut marks = None;
    if font.axes().get_by_tag(Tag::new(b"wght")).is_none() {
        marks = Some(GridMarks::new());
    }
    if let Some(ax) = font.axes().get_by_tag(Tag::new(b"wght")) {
        let (lo, def, hi) = (fin(ax.min_value()), fin(ax.default_value()), fin(ax.max_value()));
        if lo <= def && def <= hi && (1..=1000).contains(&lo) && hi <= 1000 {
            wght = Some((lo, def, hi));
            let at = hi.min(700);
            if at >= def + 100 {
                bold_at = at;
                locations.push(location_for(&font, at as f32));
            }
        }
    }
    let attrs = font.attributes();
    let weight = fin(attrs.weight.value()).clamp(1, 1000);
    let italic = !matches!(attrs.style, skrifa::attribute::Style::Normal);
    // Every letter and digit must put ink inside the line box at the smallest and the largest size: a font
    // whose letters are there and draw nothing never reaches a screen. (An eighth of a pixel of coverage at the
    // smallest size, which the thinnest stem of a real font passes, and sixteen pixels at the largest.)
    for cp in (b'A'..=b'Z').chain(b'a'..=b'z').chain(b'0'..=b'9') {
        for loc in &locations {
            let Ok(Some(b)) = out.outline(&glyphs, ascii[cp as usize], loc, line) else { return Err(Refuse::Unreadable) };
            if let Some(m) = marks.as_mut() {
                m.add(&out.verts);
            }
            for (px, need) in [(FONT_PX_MIN, 32u64), (FONT_PX_MAX, 16 * 255)] {
                let scale = px / line as f32;
                let (asc_px, desc_px) = ((ascent as f32 * scale).ceil() as i32, (-descent as f32 * scale).ceil() as i32);
                match rasterize(&mut out.verts, b, scale) {
                    Some(bm) if ink_in_line(&bm, asc_px, desc_px) >= need => {}
                    _ => return Err(Refuse::Unreadable),
                }
            }
        }
    }
    // The glyphs the cmap maps (a glyph nothing maps to is never drawn: Grimoire shapes nothing), and what
    // the font covers.
    let mut mapped = vec![0u64; nglyphs.div_ceil(64) as usize];
    let mut first_cp = vec![0u32; nglyphs as usize];
    let mut count = 0;
    let mut cover = [0i32; 6];
    // (each character through `map`, as the UI asks: on cmap groups that overlap, the group a walk of `mappings`
    // names can differ from the glyph `map` finds, and the UI would be the first to outline that glyph)
    for (cp, _) in cmap.mappings() {
        let Some(g) = cmap.map(cp) else { continue };
        let g = g.to_u32();
        if g == 0 || g >= nglyphs {
            continue;
        }
        let w = &mut mapped[(g / 64) as usize];
        if *w >> (g % 64) & 1 == 0 {
            *w |= 1 << (g % 64);
            count += 1;
            first_cp[g as usize] = cp;
        }
        let k = match cp {
            0xA0..=0xFF => 0,
            0x100..=0x17F => 1,
            0x370..=0x3FF => 2,
            0x400..=0x45F => 3,
            0x3040..=0x30FF => 4,
            0x4E00..=0x9FFF => 5,
            _ => continue,
        };
        cover[k] = cover[k].saturating_add(1);
    }
    let family = name_of(&font, [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]);
    let style = name_of(&font, [StringId::TYPOGRAPHIC_SUBFAMILY_NAME, StringId::SUBFAMILY_NAME]);
    let pitch_milli = marks.map_or(0, |m| m.pitch_milli(line));
    let mut facts = FaceFacts { upem, ascent, descent, pitch_milli, scale_pm: 1000, weight, italic, wght, bold_at, mapped: count, family, style, cover, ..Default::default() };
    // Its scale: capitals as tall as Terminess's, then smaller until its text is no wider than Terminess's.
    // (The first slice settles it; the ones after it are told.)
    if let Some((scale_pm, most_pm)) = settled {
        facts.scale_pm = scale_pm.clamp(SCALE_PM_MIN, SCALE_PM_MAX);
        facts.most_pm = if pitch_milli != 0 { most_pm } else { 0 };
    } else {
        let cap = out.outline(&glyphs, ascii[b'H' as usize], &[], line).ok().flatten().map_or(caps, |b| b.y1).max(1);
        let k = (FONT_CAP_OF_LINE * line as f32 / cap as f32).clamp(0.85, 1.25);
        (facts.scale_pm, facts.most_pm, facts.lacks) = fit_strings(&font, &facts, (k * 1000.0).round() as i32, px);
    }
    let mut letters: Vec<u32> = (b'A'..=b'Z').chain(b'a'..=b'z').chain(b'0'..=b'9').map(|c| ascii[c as usize]).collect();
    letters.sort_unstable();
    letters.dedup();
    Ok(Opened { font, glyphs, facts, mapped, first_cp, letters })
}

/// The least and the greatest scale of a custom font, in thousandths.
const SCALE_PM_MIN: i32 = 850;
const SCALE_PM_MAX: i32 = 1250;

/// A custom font's text against Terminess's, over every string of every language Grimoire speaks: the scale
/// (thousandths, from `start` down to 850) at which 95 of 100 strings are no wider than Terminess draws them,
/// and which languages need letters the font lacks (Japanese's kana and kanji never count: every font takes
/// them from the Japanese face). Advances only, as font.rs measures: no glyph is drawn. A pixel font's are what
/// it draws them at, whole blocks a design pixel (#628): the strings must fit at the size each of the UI's text
/// sizes snaps to at that scale (TEXT_SIZES, for a body text of `body` px). A whole number of blocks may be too wide
/// at one of those sizes at every scale (a font of 12 x 24 in 44 px text: one block a design pixel is far too small,
/// two are a line of 48 px). Then the tallest line the strings fit at (`FaceFacts::most_pm`, the second number
/// returned; 0 where they fit) bounds the blocks: a size takes fewer, or where those would be too small to read is
/// drawn smooth, as a font without a grid is, and the scale is the largest within the bound at which the fewest sizes
/// are smooth.
fn fit_strings(font: &FontRef, facts: &FaceFacts, start: i32, body: f32) -> (i32, i32, u32) {
    let cmap = font.charmap();
    let gm = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let line = facts.line() as f32;
    // (a size at which a pixel is a thousandth of a line: widths in whole units either way)
    let px = 1000.0;
    let _ = font_init();
    let mut own = std::collections::HashMap::<u32, Option<f32>>::new();
    let mut advance = |cp: u32| -> Option<f32> {
        *own.entry(cp).or_insert_with(|| {
            let g = cmap.map(cp).filter(|g| g.to_u32() != 0)?;
            let a = gm.advance_width(g)?;
            if !(a.is_finite() && a >= 0.0 && a <= FONT_BOX_LINES as f32 * line) {
                return None;
            }
            // (a pixel font's advance in whole design pixels, as a share of its line)
            let share = if facts.pitch_milli != 0 { (a / facts.pitch()).round_ties_even() / facts.rows() } else { a / line };
            Some(share * px)
        })
    };
    // (what Terminess, or the Japanese face behind it, takes for a character, as font.rs lays it out)
    let mut theirs = std::collections::HashMap::<u32, f32>::new();
    let mut terminess = |ch: char| -> f32 {
        *theirs.entry(ch as u32).or_insert_with(|| {
            let mut buf = [0u8; 4];
            font_measure(FontFace::Fixed, px, ch.encode_utf8(&mut buf)) as f32
        })
    };
    // each string: what the font's own glyphs take at scale 1, what the borrowed ones take, Terminess's width
    // (character by character, so a string drawn all in borrowed glyphs is exactly as wide either way)
    let mut rows: Vec<(f32, f32, f32)> = Vec::new();
    let mut lacks = 0u32;
    let mut one = |s: &str, lang: usize, rows: &mut Vec<(f32, f32, f32)>| {
        if s.chars().count() < 3 {
            return;
        }
        let (mut a, mut b, mut t) = (0.0f32, 0.0f32, 0.0f32);
        for ch in s.chars() {
            let cp = ch as u32;
            if cp < 0x20 {
                continue;
            }
            let w = terminess(ch);
            t += w;
            match advance(cp).filter(|_| !crate::font::cjk(cp)) {
                Some(own) => a += own,
                None => {
                    b += w;
                    if cp > 0x20 && !crate::font::cjk(cp) {
                        lacks |= 1 << lang;
                    }
                }
            }
        }
        if t > 0.0 {
            rows.push((a, b, t));
        }
    };
    for lang in 0..i18n_language_count().min(16) {
        let Some(code) = i18n_language_code(lang) else { continue };
        if lang == 0 {
            // the English: every catalog's msgids (the same in each), from the first that reads
            for other in 1..i18n_language_count() {
                let Some(oc) = i18n_language_code(other) else { continue };
                if i18n_walk(oc, &mut |e: &I18nEntry| {
                    one(e.id, 0, &mut rows);
                    if let Some(p) = e.id_plural {
                        one(p, 0, &mut rows);
                    }
                }) >= 0
                {
                    break;
                }
            }
            continue;
        }
        i18n_walk(code, &mut |e: &I18nEntry| {
            for form in e.str.split('\0') {
                one(form, lang as usize, &mut rows);
            }
        });
    }
    let start = start.clamp(SCALE_PM_MIN, SCALE_PM_MAX);
    if rows.is_empty() {
        return (start, 0, lacks);
    }
    // Whether the strings fit drawn `k` times as large as asked.
    let fits = |k: f32| rows.iter().filter(|(a, b, t)| a * k + b <= *t).count() * 100 >= rows.len() * 95;
    // Whether they do at each text size: drawn larger than asked by the scale, or as its blocks come out.
    let all_fit = |pm: i32| {
        let k = pm as f32 / 1000.0;
        fits(TEXT_SIZES.map(|s| grid_blocks(facts.rows(), body * s * k).map_or(k, |n| n as f32 * facts.rows() / (body * s))).into_iter().fold(0.0, f32::max))
    };
    let mut pm = start;
    while pm > SCALE_PM_MIN && !all_fit(pm) {
        pm -= 10;
    }
    pm = pm.max(SCALE_PM_MIN);
    if facts.pitch_milli == 0 || all_fit(pm) {
        return (pm, 0, lacks);
    }
    // (the tallest line they fit at, by halves: a taller one is wider)
    let (mut most, mut over) = (SCALE_PM_MIN, SCALE_PM_MAX + 1);
    while over - most > 1 {
        let mid = (most + over) / 2;
        if fits(mid as f32 / 1000.0) {
            most = mid;
        } else {
            over = mid;
        }
    }
    let smooth = |pm: i32| TEXT_SIZES.iter().filter(|&s| Grid::new(facts.rows(), most, pm).blocks(body * s * pm as f32 / 1000.0).is_none()).count();
    let mut at = start.min(most);
    (pm, at) = (at, at - 10);
    while at >= SCALE_PM_MIN {
        if smooth(at) < smooth(pm) {
            pm = at;
        }
        at -= 10;
    }
    (pm, most, lacks)
}

/// The check's reading of a font, in this very process: for the tests (the headless and host builds only; the
/// Kindle's binary has no such function). Grimoire itself never reads a file of the owner's this way: the
/// worker does (check_font). The glyph walk is left to `glyph_fails`.
#[cfg(not(feature = "kindle"))]
pub fn facts_in_process(data: &[u8]) -> Result<FaceFacts, Refuse> {
    let mut out = Outliner::new().ok_or(Refuse::Unreadable)?;
    Ok(open_face(data, &mut out, None, TEST_TEXT_PX)?.facts)
}

/// The glyphs the cmap maps that fail the walk, in this very process: for the tests, as facts_in_process.
#[cfg(not(feature = "kindle"))]
pub fn glyphs_failing_in_process(data: &[u8]) -> Result<Vec<u32>, Refuse> {
    Ok(glyphs_slow_in_process(data, u64::MAX, None)?.0)
}

/// The walk in this very process with a glyph limit of `limit_us` and a test charge: the glyphs that fail it,
/// the ones whose draw is over the limit, and the dearest draw among the glyphs that draw. For the tests of
/// the walk's arithmetic, as facts_in_process.
#[cfg(not(feature = "kindle"))]
pub fn glyphs_slow_in_process(data: &[u8], limit_us: u64, hook: Option<TestSlow>) -> Result<(Vec<u32>, Vec<u32>, u64), Refuse> {
    let data = Rc::new(data.to_vec());
    let mut out = Outliner::new().ok_or(Refuse::Unreadable)?;
    let o = open_face(&data, &mut out, None, TEST_TEXT_PX)?;
    let faces = faces_of(&data, &o).ok_or(Refuse::Unreadable)?;
    TEST_SLOW.set(hook);
    TEST_CHARGE.set(0);
    let (mut broken, mut slow, mut sums) = (Vec::new(), Vec::new(), Sums::default());
    for g in (0..o.mapped.len() as u32 * 64).filter(|&g| bit(&o.mapped, g)) {
        match glyph_walk(&o, &faces, &mut out, g, limit_us, &mut sums) {
            Walked::Fine => {}
            Walked::Broken => broken.push(g),
            Walked::Slow(_) => slow.push(g),
        }
    }
    TEST_SLOW.set(None);
    TEST_CHARGE.set(0);
    Ok((broken, slow, sums.slowest_us))
}

// ---- the worker's side ----

fn say(s: &str) {
    write_all(FD_OUT, s.as_bytes());
}

fn write_all(fd: i32, mut b: &[u8]) {
    while !b.is_empty() {
        // SAFETY: write from a slice we own.
        let n = unsafe { libc::write(fd, b.as_ptr() as *const libc::c_void, b.len()) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n <= 0 {
            // the writer is gone: the parent-death signal is on its way
            // SAFETY: _exit ends the process at once.
            unsafe { libc::_exit(6) };
        }
        b = &b[n as usize..];
    }
}

fn read_line_fd(fd: i32) -> Option<String> {
    let mut line = Vec::new();
    loop {
        let mut b = [0u8; 1];
        // SAFETY: read one byte into a buffer we own.
        let n = unsafe { libc::read(fd, b.as_mut_ptr() as *mut libc::c_void, 1) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n <= 0 {
            return None;
        }
        if b[0] == b'\n' {
            return String::from_utf8(line).ok();
        }
        if line.len() > 200 {
            return None;
        }
        line.push(b[0]);
    }
}

fn read_bytes_fd(fd: i32, len: usize) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).ok()?;
    v.resize(len, 0);
    let mut got = 0;
    while got < len {
        // SAFETY: read into the part of v not yet filled.
        let n = unsafe { libc::read(fd, v[got..].as_mut_ptr() as *mut libc::c_void, len - got) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n <= 0 {
            return None;
        }
        got += n as usize;
    }
    Some(v)
}

/// A record's number: decimal digits, no sign, no leading zero, at most nine of them.
fn number(t: &str) -> Option<usize> {
    if t.is_empty() || t.len() > 9 || !t.bytes().all(|c| c.is_ascii_digit()) || (t.len() > 1 && t.starts_with('0')) {
        return None;
    }
    t.parse().ok()
}

/// This process's CPU time so far, in milliseconds (clock_gettime is on the worker's allow-list).
fn cpu_ms() -> u64 {
    // SAFETY: ts is written by clock_gettime before it is read.
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut ts) };
    ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000
}

/// This process's CPU time so far, in microseconds: the clock a glyph's draw is timed by (the same clock, the
/// same call as cpu_ms).
fn cpu_us() -> u64 {
    // SAFETY: ts is written by clock_gettime before it is read.
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut ts) };
    ts.tv_sec as u64 * 1_000_000 + ts.tv_nsec as u64 / 1000
}

/// The largest number a record carries (`number` reads nine digits).
const RECORD_MAX: u64 = 999_999_999;

/// The test charge (headless and test builds only; the Kindle's binary has none of it): a pretend cost, in
/// microseconds of CPU, that a glyph's draw is counted dearer by, so that a test decides what is "slow" and no
/// test compares a real clock with a real limit. Which draws it is added to:
#[cfg(not(feature = "kindle"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestSlowKind {
    /// every draw of the glyph
    Always,
    /// the first timed draw of the glyph only
    Once,
    /// the glyph's draws by a face away from the default location (the bold through the weight axis)
    Bold,
    /// every draw of every glyph from that index on
    From,
}

#[cfg(not(feature = "kindle"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestSlow {
    pub kind: TestSlowKind,
    pub glyph: u32,
    pub us: u64,
}

#[cfg(not(feature = "kindle"))]
thread_local! {
    static TEST_SLOW: std::cell::Cell<Option<TestSlow>> = const { std::cell::Cell::new(None) };
    /// the microseconds charged since the walk last took them
    static TEST_CHARGE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Adds the test charge for a draw of `gid` by a face (`away` from the default location or not), when the
/// hook names it. Called from `SafeFace::outline_into`, the UI's own function, on purpose: a walk that went
/// around `SafeFace` would no longer see the charge.
#[cfg(not(feature = "kindle"))]
fn test_charge(gid: u32, away: bool) {
    let Some(h) = TEST_SLOW.get() else { return };
    let hit = match h.kind {
        TestSlowKind::Always | TestSlowKind::Once => gid == h.glyph,
        TestSlowKind::Bold => gid == h.glyph && away,
        TestSlowKind::From => gid >= h.glyph,
    };
    if hit {
        TEST_CHARGE.set(TEST_CHARGE.get().saturating_add(h.us));
        if h.kind == TestSlowKind::Once {
            TEST_SLOW.set(None);
        }
    }
}

/// The test charge since it was last taken (always 0 in the Kindle's build).
fn take_test_charge() -> u64 {
    #[cfg(not(feature = "kindle"))]
    {
        TEST_CHARGE.replace(0)
    }
    #[cfg(feature = "kindle")]
    {
        0
    }
}

#[derive(Clone, Copy, Default)]
#[cfg_attr(feature = "kindle", allow(dead_code))]
struct Hooks {
    crash: Option<usize>,
    hang: Option<usize>,
    trap: Option<usize>,
}

#[cfg(not(feature = "kindle"))]
fn run_hooks(h: &Hooks, n: usize) {
    if h.crash == Some(n) {
        std::process::abort();
    }
    if h.hang == Some(n) {
        // a busy loop: a sleeping call is not on the allow-list
        let mut x = 0u64;
        loop {
            x = std::hint::black_box(x.wrapping_add(1));
        }
    }
    if h.trap == Some(n) {
        // SAFETY: getpid takes no arguments; it is not on the allow-list, so under the filter it never returns.
        unsafe { libc::getpid() };
    }
}
#[cfg(feature = "kindle")]
fn run_hooks(_h: &Hooks, _n: usize) {}

fn hex(s: &str) -> String {
    if s.is_empty() {
        return "-".to_string();
    }
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

/// The faces the UI will make of a font that passes (userfonts.rs's load): the regular, and the bold through
/// the weight axis when the font has that location. None when the regular cannot be made.
fn faces_of(data: &Rc<Vec<u8>>, o: &Opened) -> Option<Vec<SafeFace>> {
    let facts = Rc::new(o.facts.clone());
    let mut faces = vec![SafeFace::new(data.clone(), facts.clone(), false)?];
    if o.facts.bold_at != 0 {
        faces.extend(SafeFace::new(data.clone(), facts, true));
    }
    Some(faces)
}

/// What the walk found of one glyph.
enum Walked {
    Fine,
    /// it does not draw, or its advance is no number a line can hold
    Broken,
    /// it draws, in this many microseconds of CPU: more than a glyph may take
    Slow(u64),
}

/// What a slice's walk adds up, over the glyphs that draw: the dearest draw, and the letters' and digits'
/// draws in all (each glyph at the dearer of its faces), in microseconds of CPU.
#[derive(Default)]
struct Sums {
    slowest_us: u64,
    letters_us: u64,
}

/// One glyph through each face the UI will draw it by, as the UI draws it at first use (font.rs's own_glyph:
/// the face's lookup, its outline under the caps, stb's rasterizer), at the largest size and timed in CPU
/// time; then, not timed, at the smallest size from the same vertices. A draw over `limit_us` is measured
/// again, up to three times, and the smallest counts (one far over, four times the limit, is not tried again).
/// A glyph that does not draw is broken whatever it cost; a face over the limit ends the glyph's walk.
fn glyph_walk(o: &Opened, faces: &[SafeFace], out: &mut Outliner, gid: u32, limit_us: u64, sums: &mut Sums) -> Walked {
    let line = o.facts.line();
    let cp = o.first_cp.get(gid as usize).copied().unwrap_or(0);
    let (mut broken, mut slow, mut dearest) = (false, None, 0u64);
    for face in faces {
        let (mut best, mut tries) = (u64::MAX, 0);
        let drawn = loop {
            let t = cpu_us();
            // (the lookup's answer decides nothing here: it is run because the UI runs it)
            let _ = face.find(cp);
            let drawn = match face.outline_into(out, gid) {
                Ok(Some(b)) => rasterize(&mut out.verts, b, FONT_TIME_PX / line as f32).map(|_| Some(b)),
                Ok(None) => Some(None),
                Err(_) => None,
            };
            let cost = cpu_us().saturating_sub(t).saturating_add(take_test_charge());
            best = best.min(cost);
            tries += 1;
            if drawn.is_none() || best <= limit_us || cost > limit_us.saturating_mul(4) || tries >= 3 {
                break drawn;
            }
        };
        let small = match drawn {
            Some(Some(b)) => rasterize(&mut out.verts, b, FONT_PX_MIN / line as f32).is_some(),
            Some(None) => true,
            None => false,
        };
        if !small {
            broken = true;
            break;
        }
        dearest = dearest.max(best);
        if best > limit_us {
            slow = Some(best);
            break;
        }
    }
    // (its advance is what the UI measures by: a number a line can hold)
    let adv = o.font.glyph_metrics(Size::unscaled(), LocationRef::default()).advance_width(GlyphId::new(gid));
    if broken || !matches!(adv, Some(a) if a.is_finite() && a >= 0.0 && a <= (FONT_BOX_LINES * line) as f32) {
        return Walked::Broken;
    }
    sums.slowest_us = sums.slowest_us.max(dearest);
    if o.letters.binary_search(&gid).is_ok() {
        sums.letters_us = sums.letters_us.saturating_add(dearest);
    }
    match slow {
        Some(us) => Walked::Slow(us),
        None => Walked::Fine,
    }
}

/// The preview's line at a text size of `px`: the size it is drawn at, its pixels above and below the baseline, and the
/// picture's height, which the writer holds the worker to. The tallest scale's line and a little air; a pixel font's
/// blocks may make a taller one (#628), whose picture is that much higher.
fn preview_line(f: &FaceFacts, px: f32) -> (TextSize, i32, i32, i32) {
    let size = TextSize::of(f, (px * f.scale_pm as f32 / 1000.0).clamp(FONT_PX_MIN, FONT_PX_MAX));
    let (asc, desc) = (size.px(f.ascent as f32).round_ties_even() as i32, size.px(-f.descent as f32).round_ties_even() as i32);
    let mut h = (px * 1.25).ceil() as i32 + 8;
    if size.k != 0 {
        h = h.max(asc + desc + 8);
    }
    (size, asc, desc, h)
}

/// The preview: the font's family name drawn in the font itself at `px` (as text of that size is drawn, at
/// the font's scale, a pixel font in whole blocks), with its style when that is not plain Regular (the Bold and
/// the Italic of one family tell apart), black on white, cut at the last whole letter that fits. A name with no
/// letter of the font in it gives the alphabet's start instead.
fn preview(o: &Opened, out: &mut Outliner, px: f32) -> Option<(Vec<u8>, i32, i32)> {
    let f = &o.facts;
    let (size, asc, desc, h) = preview_line(f, px);
    let wmax = (px * PREVIEW_EMS) as i32;
    let base = (h - (asc + desc)) / 2 + asc;
    let mut px_out: Vec<u8> = Vec::new();
    px_out.try_reserve_exact(wmax as usize * h as usize).ok()?;
    px_out.resize(wmax as usize * h as usize, 255);
    let named = if f.style.is_empty() || f.style.eq_ignore_ascii_case("regular") { f.family.clone() } else { format!("{} {}", f.family, f.style) };
    let mut right = draw_text(o, out, &named, size, 0.0, base, (wmax, h), &mut px_out);
    if right == 0 {
        right = draw_text(o, out, "AaBbCc 123", size, 0.0, base, (wmax, h), &mut px_out);
    }
    // (cut to its ink, with a little air)
    let w = (right + 4).clamp(8, wmax);
    let mut cut = Vec::new();
    cut.try_reserve_exact(w as usize * h as usize).ok()?;
    for y in 0..h {
        cut.extend_from_slice(&px_out[(y * wmax) as usize..(y * wmax + w) as usize]);
    }
    Some((cut, w, h))
}

/// The size a line of the preview or the sample is drawn at.
#[derive(Clone, Copy)]
struct TextSize {
    /// pixels a font unit
    scale: f32,
    /// a pixel font's: the font units a design pixel takes, and the screen pixels it is drawn as (0: drawn smooth)
    pitch: f32,
    k: i32,
}

impl TextSize {
    /// The font at a line height of `px`: a pixel font at whole blocks a design pixel, as the UI draws it.
    fn of(f: &FaceFacts, px: f32) -> TextSize {
        match f.grid().blocks(px) {
            Some(k) => TextSize { scale: k as f32 / f.pitch(), pitch: f.pitch(), k },
            None => TextSize { scale: px / f.line() as f32, pitch: 0.0, k: 0 },
        }
    }
    /// Pixels for a distance in font units (whole design pixels of a pixel font).
    fn px(&self, units: f32) -> f32 {
        if self.k == 0 {
            return units * self.scale;
        }
        (units / self.pitch).round_ties_even() * self.k as f32
    }
}

/// Draws `text` in the face at `at`, from x `x0` on the baseline `base` of a w x h gray picture
/// (`size`), black over what is there; a glyph is drawn whole or not at all (the first whose advance would pass the
/// right edge ends the line). The x after its last ink, 0 when it drew none.
#[allow(clippy::too_many_arguments)]
fn draw_text(o: &Opened, out: &mut Outliner, text: &str, at: TextSize, x0: f32, base: i32, size: (i32, i32), px_out: &mut [u8]) -> i32 {
    let (wmax, h) = size;
    let cmap = o.font.charmap();
    let gm = o.font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let mut pen = x0;
    let mut right = 0;
    for ch in text.chars() {
        let Some(g) = cmap.map(ch as u32).map(|g| g.to_u32()).filter(|&g| g != 0 && bit(&o.mapped, g)) else { continue };
        let Some(adv) = gm.advance_width(GlyphId::new(g)).filter(|a| a.is_finite() && *a >= 0.0) else { continue };
        let next = pen + at.px(adv);
        if next.ceil() as i32 > wmax {
            break;
        }
        if let Ok(Some(b)) = out.outline(&o.glyphs, g, &[], o.facts.line()) {
            let bm = if at.k != 0 { rasterize_blocks(&mut out.verts, b, at.pitch, at.k).map(|g| g.0) } else { rasterize(&mut out.verts, b, at.scale) };
            if let Some(bm) = bm {
                let (gx, gy) = (pen.round_ties_even() as i32 + bm.xoff, base + bm.yoff);
                for r in 0..bm.h {
                    let y = gy + r;
                    if y < 0 || y >= h {
                        continue;
                    }
                    for c in 0..bm.w {
                        let x = gx + c;
                        if x < 0 || x >= wmax {
                            continue;
                        }
                        let a = bm.px[(r * bm.w + c) as usize] as i32;
                        let d = &mut px_out[(y * wmax + x) as usize];
                        *d = (*d as i32 - (*d as i32 * a + 127) / 255) as u8;
                        right = right.max(x + 1);
                    }
                }
            }
        }
        pen = next;
    }
    right
}

/// What Files' preview of a font shows (2.2, issue #145): these lines, fixed, in the font itself, each centred, at
/// this share of the picture's height as its line.
const SAMPLE_LINES: [(&str, f32); 2] = [("Aa", 0.40), ("Abc 123", 0.14)];

/// A font's sample for Files' Covers view: SAMPLE_LINES drawn in the font, black on a w x h white picture, each line
/// centred (a line too wide for it cut at its last whole letter). The face is opened at the scale 1000 (no string
/// fit: a sample is drawn at the size it asks for).
fn sample(o: &Opened, out: &mut Outliner, w: i32, h: i32) -> Option<Vec<u8>> {
    let f = &o.facts;
    let gm = o.font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let cmap = o.font.charmap();
    let mut px: Vec<u8> = Vec::new();
    px.try_reserve_exact(w as usize * h as usize).ok()?;
    px.resize(w as usize * h as usize, 255);
    let mut top = h as f32 * 0.18;
    for (text, share) in SAMPLE_LINES {
        let lpx = (h as f32 * share).clamp(FONT_PX_MIN, FONT_PX_MAX);
        let at = TextSize::of(f, lpx);
        let width: f32 = text
            .chars()
            .filter_map(|ch| cmap.map(ch as u32).filter(|g| g.to_u32() != 0 && bit(&o.mapped, g.to_u32())))
            .filter_map(|g| gm.advance_width(g).filter(|a| a.is_finite() && *a >= 0.0))
            .map(|a| at.px(a))
            .sum();
        let x0 = ((w as f32 - width) / 2.0).max(0.0).floor();
        let base = (top + at.px(f.ascent as f32)).round_ties_even() as i32;
        draw_text(o, out, text, at, x0, base, (w, h), &mut px);
        top += lpx * 1.3;
    }
    Some(px)
}

/// The check of one font from glyph index `start`, a glyph's draw held to `limit_us` of CPU: the records it
/// sends. It counts no skipped glyphs: the writer does, which alone sees every slice.
fn check_one(data: &Rc<Vec<u8>>, start: usize, px: f32, slice_ms: u64, settled: (i32, i32), limit_us: u64, hooks: &Hooks) {
    let t0 = cpu_ms();
    let Some(mut out) = Outliner::new() else {
        say("E mem\n");
        return;
    };
    let o = match open_face(data, &mut out, (start != 0).then_some(settled), px) {
        Ok(o) => o,
        Err(why) => {
            say(&format!("E bad {}\n", why as i32));
            return;
        }
    };
    let f = &o.facts;
    if start == 0 {
        say(&format!(
            "F face {} {} {} {} {} {} {} {} {}\n",
            f.upem, f.ascent, -f.descent, f.scale_pm, f.weight, f.italic as i32, f.mapped, f.pitch_milli, f.most_pm
        ));
        if let Some((lo, def, hi)) = f.wght {
            say(&format!("F wght {lo} {def} {hi} {}\n", f.bold_at));
        }
        say(&format!("F cover {} {} {} {} {} {}\n", f.cover[0], f.cover[1], f.cover[2], f.cover[3], f.cover[4], f.cover[5]));
        say(&format!("F lacks {}\n", f.lacks));
        say(&format!("F family {}\n", hex(&f.family)));
        say(&format!("F style {}\n", hex(&f.style)));
    }
    // The faces the UI will make of these bytes: the walk goes through them.
    let Some(faces) = faces_of(data, &o) else {
        say("E bad 0\n");
        return;
    };
    let nglyphs = o.mapped.len() as u32 * 64;
    let mut sums = Sums::default();
    let mut beat = cpu_ms();
    let mut gid = start as u32;
    while gid < nglyphs {
        if bit(&o.mapped, gid) {
            run_hooks(hooks, gid as usize);
            match glyph_walk(&o, &faces, &mut out, gid, limit_us, &mut sums) {
                Walked::Fine => {}
                Walked::Broken => say(&format!("K {gid}\n")),
                // (a letter or a digit that takes too long: not a font to read by, as one that does not draw)
                Walked::Slow(us) if o.letters.binary_search(&gid).is_ok() => {
                    say(&format!("E slow {gid} {}\n", us.min(RECORD_MAX)));
                    return;
                }
                Walked::Slow(us) => say(&format!("K {gid} slow {}\n", us.min(RECORD_MAX))),
            }
        }
        gid += 1;
        if gid.is_multiple_of(16) {
            let now = cpu_ms();
            if now.saturating_sub(t0) >= slice_ms && gid < nglyphs {
                say(&format!("N {gid} {} {} {}\n", now.saturating_sub(t0).min(RECORD_MAX), sums.slowest_us.min(RECORD_MAX), sums.letters_us.min(RECORD_MAX)));
                return;
            }
            if now.saturating_sub(beat) >= 1000 {
                beat = now;
                say(&format!("G {gid}\n"));
            }
        }
    }
    match preview(&o, &mut out, px) {
        Some((pixels, w, h)) => {
            say(&format!("P {w} {h}\n"));
            write_all(FD_OUT, &pixels);
        }
        None => {
            say("E mem\n");
            return;
        }
    }
    say(&format!("D {} {} {}\n", cpu_ms().saturating_sub(t0).min(RECORD_MAX), sums.slowest_us.min(RECORD_MAX), sums.letters_us.min(RECORD_MAX)));
}

/// The largest sample a `T` asks for: twice Files' preview (300 x 400) each way.
const SAMPLE_W_MAX: usize = 600;
const SAMPLE_H_MAX: usize = 800;

/// One font's sample (`T`): the records it sends. Before a glyph of the sample is drawn it goes through the
/// check's own walk (`glyph_walk`: the regular face the UI would make, the caps, its draw timed at the largest
/// size against `limit_us`), so a sample is held to the glyph limit a check is: a glyph over it ends the sample
/// (`E slow`), one that does not draw is left out of the picture. Nothing here is a check: no `F` record is
/// sent, and the writer makes no verdict of a sample.
fn sample_one(data: &Rc<Vec<u8>>, w: i32, h: i32, limit_us: u64) {
    let t0 = cpu_ms();
    let Some(mut out) = Outliner::new() else {
        say("E mem\n");
        return;
    };
    let mut o = match open_face(data, &mut out, Some((1000, 0)), 0.0) {
        Ok(o) => o,
        Err(why) => {
            say(&format!("E bad {}\n", why as i32));
            return;
        }
    };
    let Some(regular) = SafeFace::new(data.clone(), Rc::new(o.facts.clone()), false) else {
        say("E bad 0\n");
        return;
    };
    let cmap = o.font.charmap();
    let mut walked: Vec<u32> = Vec::new();
    let mut sums = Sums::default();
    for ch in SAMPLE_LINES.iter().flat_map(|(text, _)| text.chars()) {
        let Some(g) = cmap.map(ch as u32).map(|g| g.to_u32()).filter(|&g| g != 0 && bit(&o.mapped, g)) else { continue };
        if walked.contains(&g) {
            continue;
        }
        walked.push(g);
        match glyph_walk(&o, std::slice::from_ref(&regular), &mut out, g, limit_us, &mut sums) {
            Walked::Fine => {}
            Walked::Slow(us) => {
                say(&format!("E slow {g} {}\n", us.min(RECORD_MAX)));
                return;
            }
            // (it does not draw: not in the sample, as the UI would not draw it)
            Walked::Broken => {
                if let Some(word) = o.mapped.get_mut((g / 64) as usize) {
                    *word &= !(1 << (g % 64));
                }
            }
        }
    }
    match sample(&o, &mut out, w, h) {
        Some(pixels) => {
            say(&format!("P {w} {h}\n"));
            write_all(FD_OUT, &pixels);
            say(&format!("D {}\n", cpu_ms().saturating_sub(t0).min(RECORD_MAX)));
        }
        None => say("E mem\n"),
    }
}

/// The worker's loop (after sandbox.rs's steps): one font, in as many `F` commands as the writer sends, or its
/// sample (`T`, Files' preview).
pub fn worker_run(_l: &Limits) -> i32 {
    #[cfg_attr(feature = "kindle", allow(unused_mut))]
    let mut hooks = Hooks::default();
    while let Some(cmd) = read_line_fd(FD_IN) {
        let t: Vec<&str> = cmd.split(' ').collect();
        match t.as_slice() {
            ["F", len, start, px, slice, scale, most, glyph_us] => {
                let (Some(len), Some(start), Some(px), Some(slice), Some(scale), Some(most), Some(glyph_us)) =
                    (number(len), number(start), number(px), number(slice), number(scale), number(most), number(glyph_us))
                else {
                    say("E protocol\n");
                    return 1;
                };
                let in_range = |n: usize| (SCALE_PM_MIN as usize..=SCALE_PM_MAX as usize).contains(&n);
                let scale_ok = if start == 0 { scale == 0 && most == 0 } else { in_range(scale) && (most == 0 || in_range(most)) };
                if len == 0 || len > FONT_FILE_MAX || start > 65_535 || !(8..=400).contains(&px) || slice == 0 || !scale_ok || glyph_us == 0 {
                    say("E protocol\n");
                    return 1;
                }
                let Some(data) = read_bytes_fd(FD_IN, len) else {
                    return 1;
                };
                check_one(&Rc::new(data), start, px as f32, slice as u64, (scale as i32, most as i32), glyph_us as u64, &hooks);
            }
            #[cfg(not(feature = "kindle"))]
            ["H", hook, n, us] => {
                let kind = match *hook {
                    "slow" => Some(TestSlowKind::Always),
                    "slowonce" => Some(TestSlowKind::Once),
                    "slowbold" => Some(TestSlowKind::Bold),
                    "slowfrom" => Some(TestSlowKind::From),
                    _ => None,
                };
                let (Some(kind), Some(n), Some(us)) = (kind, number(n), number(us)) else {
                    say("E protocol\n");
                    return 1;
                };
                TEST_SLOW.set(Some(TestSlow { kind, glyph: n as u32, us: us as u64 }));
            }
            // (Files' preview, 2.2: the face opened, the sample's glyphs walked under the glyph limit, the sample
            // drawn; no walk of the font, no verdict)
            ["T", len, w, h, glyph_us] => {
                let (Some(len), Some(w), Some(h), Some(glyph_us)) = (number(len), number(w), number(h), number(glyph_us)) else {
                    say("E protocol\n");
                    return 1;
                };
                if len == 0 || len > FONT_FILE_MAX || !(8..=SAMPLE_W_MAX).contains(&w) || !(8..=SAMPLE_H_MAX).contains(&h) || glyph_us == 0 {
                    say("E protocol\n");
                    return 1;
                }
                let Some(data) = read_bytes_fd(FD_IN, len) else {
                    return 1;
                };
                run_hooks(&hooks, 0);
                sample_one(&Rc::new(data), w as i32, h as i32, glyph_us as u64);
            }
            #[cfg(not(feature = "kindle"))]
            ["H", hook, n] => {
                let Some(n) = number(n) else {
                    say("E protocol\n");
                    return 1;
                };
                match *hook {
                    "crash" => hooks.crash = Some(n),
                    "hang" => hooks.hang = Some(n),
                    "trap" => hooks.trap = Some(n),
                    _ => {
                        say("E protocol\n");
                        return 1;
                    }
                }
            }
            ["Q"] => return 0,
            _ => {
                say("E protocol\n");
                return 1;
            }
        }
    }
    0
}

/// What the worker warms up before the sandbox closes (sandbox.rs's step 1): the embedded fonts' tables, which
/// the string fit reads through font.rs.
pub fn warm_up() {
    let _ = font_init();
}

// ---- the writer's side ----

/// What a font came to.
#[derive(Debug)]
pub enum FontOut {
    /// it passed: what the check learned, and the preview (w x h gray pixels, top row first); how many of the
    /// glyphs it skips were too slow to draw, the dearest draw among the glyphs that draw, and the letters' and
    /// digits' draws in all (microseconds of CPU at FONT_TIME_PX)
    Passed { facts: FaceFacts, preview: Vec<u8>, w: i32, h: i32, slow: u32, slowest_us: u64, letters_us: u64 },
    /// the font is at fault: the same bytes give the same answer
    Refused(Refuse),
    /// it took longer than a font may ("Took too long to read.")
    Slow,
    /// its glyphs take longer to draw than a font's may: measured, so a second check must agree. A letter or a
    /// digit was over the limit (`letter`), or more glyphs than a font may skip were (`slow` of them)
    SlowGlyphs { letter: bool, slow: u32, slowest_us: u64 },
    /// the worker died or broke the protocol on it: it is marked bad
    Dead(&'static str),
    /// the memory was not there: another time it may be; nothing is marked
    Retry(&'static str),
    /// no worker can be had (a sandbox step failed, or it did not start): not the font's fault, nothing is
    /// marked, and the session checks no more fonts
    NoWorker(&'static str),
}

/// How long a worker may go without a record before it is killed: the table's number, or (headless and test
/// builds) GRIMOIRE_FONT_WATCHDOG_MS.
fn watchdog_ms() -> u64 {
    #[cfg(not(feature = "kindle"))]
    if let Some(v) = std::env::var("GRIMOIRE_FONT_WATCHDOG_MS").ok().and_then(|v| v.parse::<u64>().ok()).filter(|&v| v > 0) {
        return v;
    }
    s1::FONT_WATCHDOG_MS as u64
}

/// A slice's CPU time and the whole check's: the table's numbers, or (headless and test builds)
/// GRIMOIRE_FONT_SLICE_MS and GRIMOIRE_FONT_JOB_MS.
fn budget_ms() -> (u64, u64) {
    #[allow(unused_mut)]
    let (mut slice, mut job) = (s1::FONT_SLICE_CPU_SECS * 1000, s1::FONT_JOB_CPU_SECS * 1000);
    #[cfg(not(feature = "kindle"))]
    {
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<u64>().ok()).filter(|&v| v > 0);
        if let Some(v) = env("GRIMOIRE_FONT_SLICE_MS") {
            slice = v;
        }
        if let Some(v) = env("GRIMOIRE_FONT_JOB_MS") {
            job = v;
        }
    }
    (slice, job)
}

/// The CPU time one glyph's draw may take, in microseconds: the table's number on the Kindle. Any other build
/// has no figure for its CPU and takes 5 s, which no real font reaches, unless GRIMOIRE_FONT_GLYPH_US names one
/// (1 to 999999999; anything else is the default, before a worker hears of it).
fn glyph_limit_us() -> u64 {
    #[cfg(feature = "kindle")]
    {
        s1::FONT_GLYPH_CPU_MS * 1000
    }
    #[cfg(not(feature = "kindle"))]
    {
        std::env::var("GRIMOIRE_FONT_GLYPH_US").ok().and_then(|v| v.parse::<u64>().ok()).filter(|v| (1..=RECORD_MAX).contains(v)).unwrap_or(5_000_000)
    }
}

/// Whether `n` skipped glyphs are more than a font of `mapped` glyphs may have: over FONT_SKIP_MAX, or more
/// than one in a hundred. The one rule for glyphs that do not draw and glyphs too slow to draw, counted by the
/// writer across slices.
fn too_many(n: usize, mapped: i32) -> bool {
    n > FONT_SKIP_MAX || n * 100 > mapped.max(1) as usize
}

/// The limits of a font worker for a file of `len` bytes (4.3: its image, the file, 64 MiB).
pub fn limits(len: usize) -> Limits {
    Limits { as_bytes: s1::WORKER_IMAGE + len as u64 + s1::FONT_AS_MARGIN, cpu_secs: s1::FONT_CPU_SECS, mapped: false, file_len: 0 }
}

static SANDBOX_LINE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

enum Hello {
    Ready(Worker),
    No(&'static str),
}

fn start_worker(len: usize) -> Hello {
    start_worker_until(len, u64::MAX)
}

/// `start_worker`, its handshake waited for no longer than `until` (mono_ms): a preview's worker (font_sample).
fn start_worker_until(len: usize, until: u64) -> Hello {
    if session_broken() {
        return Hello::No("an earlier worker's sandbox step failed");
    }
    // a worker that is gone must never kill the writer with SIGPIPE
    // SAFETY: setting a signal's disposition to ignore.
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_IGN) };
    let mut w = match Worker::spawn(WorkKind::Font, None, &limits(len)) {
        Ok(w) => w,
        Err(SpawnErr::Sandbox(_)) => {
            session_set_broken();
            return Hello::No("a sandbox step failed");
        }
        Err(SpawnErr::Start) => return Hello::No("the worker did not start"),
    };
    let deadline = (mono_ms() + 15_000).min(until);
    let hello = (|| {
        let line = w.read_line(512, deadline).ok()?;
        if line != format!("B {}", build_id()).as_bytes() {
            return Some("the worker is another build");
        }
        let line = w.read_line(512, deadline).ok()?;
        let s = String::from_utf8_lossy(&line).into_owned();
        if s == "S 1" || (s == "S 0" && sandbox_line_ok(false)) || (s == "S 2" && sandbox_line_two_ok()) {
            return Some("");
        }
        if s == "S 0" {
            // (a worker without the steps where the sandbox is required: a sandbox failure, as a failed step is)
            session_set_broken();
            return Some("the worker is not sandboxed");
        }
        if let Some(step) = s.strip_prefix("E sandbox ") {
            if step.len() < 32 && step.bytes().all(|c| c.is_ascii_lowercase()) {
                qlog!("work: a font's worker could not close its sandbox (step %s)", step);
                session_set_broken();
                return Some("a sandbox step failed");
            }
        }
        if let Some(n) = sigsys_line(&line) {
            qlog!("work: a font's worker made call %d, which the sandbox does not allow", n as i32);
            return Some("the worker made a call the sandbox does not allow");
        }
        Some("no handshake")
    })();
    match hello {
        Some("") => {}
        Some(why) => {
            w.kill_and_reap();
            return Hello::No(why);
        }
        None => {
            w.kill_and_reap();
            return Hello::No("the worker did not answer");
        }
    }
    if !SANDBOX_LINE.swap(true, std::sync::atomic::Ordering::Relaxed) {
        qlog!("%s", &sandboxed_line());
    }
    #[cfg(not(feature = "kindle"))]
    for (var, hook) in [("GRIMOIRE_FONT_TEST_CRASH", "crash"), ("GRIMOIRE_FONT_TEST_HANG", "hang"), ("GRIMOIRE_FONT_TEST_TRAP", "trap")] {
        if let Some(n) = std::env::var(var).ok().and_then(|v| v.parse::<usize>().ok()) {
            w.send(&format!("H {hook} {n}\n"));
        }
    }
    // (the test charge: GRIMOIRE_FONT_TEST_SLOW=<slow|once|bold|from>:<glyph>:<us>)
    #[cfg(not(feature = "kindle"))]
    if let Ok(v) = std::env::var("GRIMOIRE_FONT_TEST_SLOW") {
        let p: Vec<&str> = v.split(':').collect();
        let hook = match p.first().copied() {
            Some("slow") => "slow",
            Some("once") => "slowonce",
            Some("bold") => "slowbold",
            Some("from") => "slowfrom",
            _ => "",
        };
        if let (false, 3, Some(n), Some(us)) = (hook.is_empty(), p.len(), p.get(1).and_then(|x| number(x)), p.get(2).and_then(|x| number(x))) {
            w.send(&format!("H {hook} {n} {us}\n"));
        }
    }
    Hello::Ready(w)
}

fn unhex(t: &str) -> Option<String> {
    if t == "-" {
        return Some(String::new());
    }
    if !t.len().is_multiple_of(2) || t.len() > FONT_NAME_CHARS * 8 || !t.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return None;
    }
    let bytes: Vec<u8> = (0..t.len() / 2).map(|i| u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
    // (cleaned as a page's name is: text, no control characters, cut to the cap)
    let s = String::from_utf8(bytes).ok()?;
    Some(s.chars().filter(|c| !c.is_control()).take(FONT_NAME_CHARS).collect::<String>().trim().to_string())
}

/// Checks one font (its whole bytes, at most FONT_FILE_MAX) through the sandboxed worker, a slice of CPU time
/// a worker, each a fresh exec that gets the bytes again and goes on from the glyph the one before reached.
/// `px` is the size the preview is drawn for (the UI's text size on this screen). Every record is validated:
/// a worker can only lie inside the grammar.
pub fn check_font(data: &[u8], px: i32) -> FontOut {
    if data.is_empty() || data.len() > FONT_FILE_MAX {
        return FontOut::Refused(Refuse::Unreadable);
    }
    let px = px.clamp(8, 400);
    let (slice_ms, job_ms) = budget_ms();
    let limit_us = glyph_limit_us();
    let mut facts: Option<FaceFacts> = None;
    // the glyphs that come from Terminess, in order: `broken` of them do not draw, `slow` take too long to
    let mut skip: Vec<u16> = Vec::new();
    let (mut broken, mut slow) = (0usize, 0usize);
    // the dearest draw the workers reported, and the letters' and digits' draws in all, across slices
    let (mut slowest_us, mut letters_us) = (0u64, 0u64);
    let mut next = 0usize;
    let mut spent = 0u64;
    let mut records = 0usize;
    // The writer bounds the check itself (security review 2026-11): the worker's own word for its CPU time, and a
    // watchdog that a record restarts, let a worker the font took over run slices for weeks (futex sleeps cost no
    // CPU). A check is at most the slices its budget holds, and a slice at most what RLIMIT_CPU lets a worker run
    // and one watchdog; the CPU the kernel counted for a slice's worker counts when it is more than it claimed.
    let max_slices = job_ms / slice_ms.max(1) + 2;
    let mut slices = 0u64;
    loop {
        slices += 1;
        if slices > max_slices {
            return FontOut::Slow;
        }
        let cpu0 = children_cpu_ms();
        let mut w = match start_worker(data.len()) {
            Hello::Ready(w) => w,
            Hello::No(why) => return FontOut::NoWorker(why),
        };
        let slice_end = mono_ms() + slice_ms.max(s1::FONT_CPU_SECS * 1000) + watchdog_ms();
        let mut deadline = (mono_ms() + watchdog_ms()).min(slice_end);
        let (scale, most) = facts.as_ref().map_or((0, 0), |f| (f.scale_pm, f.most_pm));
        if !(w.send(&format!("F {} {} {} {} {} {} {}\n", data.len(), next, px, slice_ms, scale, most, limit_us)) && w.send_bytes(data, deadline)) {
            let stalled = mono_ms() >= deadline;
            w.kill_and_reap();
            return if stalled { FontOut::Slow } else { FontOut::Dead("the worker ended") };
        }
        let started = next;
        // one slice's records (it ends at its N, with the CPU time the worker says it used)
        let claimed = loop {
            let line = match w.read_line(1024, deadline) {
                Ok(l) => l,
                Err(ReadErr::Timeout) => {
                    w.kill_and_reap();
                    return FontOut::Slow;
                }
                Err(_) => {
                    // (ended by its CPU limit, whose signal ends a process that does not catch it: a glyph
                    // that never ends is a slow font, not a broken worker)
                    let st = w.kill_and_reap();
                    let cpu = libc::WIFSIGNALED(st) && libc::WTERMSIG(st) == libc::SIGXCPU;
                    return if cpu { FontOut::Slow } else { FontOut::Dead("the worker ended") };
                }
            };
            deadline = (mono_ms() + watchdog_ms()).min(slice_end);
            records += 1;
            // (a check takes at most 200,000 record lines, each of at most 1,024 bytes: a font has 65,535 glyphs and at
            // most 656 skips, so far fewer)
            if records > 200_000 || !line.iter().all(|&c| (0x20..0x7f).contains(&c)) {
                w.kill_and_reap();
                return FontOut::Dead("the worker broke the protocol");
            }
            let s = String::from_utf8_lossy(&line).into_owned();
            let t: Vec<&str> = s.split(' ').collect();
            let num = |i: usize| t.get(i).and_then(|x| number(x)).map(|n| n as i64);
            let bad = |w: &mut Worker| {
                w.kill_and_reap();
                FontOut::Dead("the worker broke the protocol")
            };
            match (t[0], t.get(1).copied().unwrap_or(""), t.len()) {
                ("F", "face", 11) if started == 0 && facts.is_none() => {
                    let v: Vec<Option<i64>> = (2..11).map(num).collect();
                    if v.iter().any(|x| x.is_none()) {
                        return bad(&mut w);
                    }
                    let v: Vec<i64> = v.into_iter().flatten().collect();
                    let f = FaceFacts {
                        upem: v[0] as i32,
                        ascent: v[1] as i32,
                        descent: -(v[2] as i32),
                        scale_pm: v[3] as i32,
                        weight: (v[4] as i32).clamp(1, 1000),
                        italic: v[5] == 1,
                        mapped: (v[6] as i32).min(65_535),
                        pitch_milli: v[7] as i32,
                        most_pm: v[8] as i32,
                        ..Default::default()
                    };
                    if !f.sane() || v[5] > 1 || f.mapped < 1 {
                        return bad(&mut w);
                    }
                    facts = Some(f);
                }
                ("F", "wght", 6) => {
                    let (Some(f), Some(lo), Some(def), Some(hi), Some(at)) = (facts.as_mut(), num(2), num(3), num(4), num(5)) else { return bad(&mut w) };
                    if !(1 <= lo && lo <= def && def <= hi && hi <= 1000) || !(at == 0 || (def < at && at <= hi)) || f.wght.is_some() || f.pitch_milli != 0 {
                        return bad(&mut w);
                    }
                    f.wght = Some((lo as i32, def as i32, hi as i32));
                    f.bold_at = at as i32;
                }
                ("F", "cover", 8) => {
                    let Some(f) = facts.as_mut() else { return bad(&mut w) };
                    for i in 0..6 {
                        let Some(n) = num(2 + i) else { return bad(&mut w) };
                        f.cover[i] = n.min(FONT_COVER_MAX as i64) as i32;
                    }
                }
                ("F", "lacks", 3) => {
                    let (Some(f), Some(bits)) = (facts.as_mut(), num(2)) else { return bad(&mut w) };
                    f.lacks = (bits as u32) & 0xFFFF;
                }
                ("F", "family", 3) | ("F", "style", 3) => {
                    let (Some(f), Some(text)) = (facts.as_mut(), unhex(t[2])) else { return bad(&mut w) };
                    if t[1] == "family" {
                        f.family = text;
                    } else {
                        f.style = text;
                    }
                }
                ("K", _, 2) | ("K", _, 4) => {
                    let Some(g) = num(1).filter(|&g| (next as i64..=65_535).contains(&g)) else { return bad(&mut w) };
                    let Some(mapped) = facts.as_ref().map(|f| f.mapped) else { return bad(&mut w) };
                    if skip.last().is_some_and(|&l| l as i64 >= g) {
                        return bad(&mut w);
                    }
                    if t.len() == 4 {
                        let Some(us) = num(3).filter(|_| t[2] == "slow") else { return bad(&mut w) };
                        slowest_us = slowest_us.max(us as u64);
                        slow += 1;
                    } else {
                        broken += 1;
                    }
                    // More skipped glyphs than a font may have end the check at once, as a verdict and never
                    // as a broken worker: unreadable when the ones that do not draw are too many by
                    // themselves, else too slow. (Before the push: `skip` never passes FONT_SKIP_MAX.)
                    if too_many(broken + slow, mapped) {
                        w.kill_and_reap();
                        return if too_many(broken, mapped) { FontOut::Refused(Refuse::Unreadable) } else { FontOut::SlowGlyphs { letter: false, slow: slow as u32, slowest_us } };
                    }
                    skip.push(g as u16);
                }
                ("G", _, 2) => {
                    if num(1).is_none() {
                        return bad(&mut w);
                    }
                }
                ("N", _, 5) => {
                    let (Some(n), Some(ms), Some(dearest), Some(letters)) = (num(1), num(2), num(3), num(4)) else { return bad(&mut w) };
                    if facts.is_none() || n as usize <= next || n > 65_535 {
                        return bad(&mut w);
                    }
                    next = n as usize;
                    slowest_us = slowest_us.max(dearest as u64);
                    letters_us = letters_us.saturating_add(letters as u64);
                    break (ms as u64).max(1);
                }
                ("P", _, 3) => {
                    let (Some(f), Some(pw), Some(ph)) = (facts.as_ref(), num(1), num(2)) else { return bad(&mut w) };
                    if !(8..=(px as f32 * PREVIEW_EMS) as i64).contains(&pw) || ph != preview_line(f, px as f32).3 as i64 {
                        return bad(&mut w);
                    }
                    let n = pw as usize * ph as usize;
                    let mut pixels: Vec<u8> = Vec::new();
                    if pixels.try_reserve_exact(n).is_err() {
                        w.kill_and_reap();
                        return FontOut::Retry("out of memory");
                    }
                    pixels.resize(n, 0);
                    if w.read_exact(&mut pixels, mono_ms() + watchdog_ms()).is_err() {
                        w.kill_and_reap();
                        return FontOut::Dead("the worker ended while it sent the preview");
                    }
                    // then its last line, and it is done
                    let done = w.read_line(64, mono_ms() + watchdog_ms()).ok().map(|l| String::from_utf8_lossy(&l).into_owned()).unwrap_or_default();
                    let d: Vec<&str> = done.split(' ').collect();
                    let last = if d.len() == 4 && d[0] == "D" { number(d[1]).and(number(d[2])).zip(number(d[3])) } else { None };
                    w.send("Q\n");
                    w.finish(500);
                    let Some((dearest, letters)) = last else {
                        return FontOut::Dead("the worker broke the protocol");
                    };
                    slowest_us = slowest_us.max(dearest as u64);
                    letters_us = letters_us.saturating_add(letters as u64);
                    let mut f = f.clone();
                    // More than one glyph in a hundred skipped: not a font to read by. (The second lock: the
                    // `K` records already ended such a check.)
                    if too_many(skip.len(), f.mapped) {
                        return if too_many(broken, f.mapped) { FontOut::Refused(Refuse::Unreadable) } else { FontOut::SlowGlyphs { letter: false, slow: slow as u32, slowest_us } };
                    }
                    f.skip = skip;
                    return FontOut::Passed { facts: f, preview: pixels, w: pw as i32, h: ph as i32, slow: slow as u32, slowest_us, letters_us };
                }
                ("E", "bad", 3) => {
                    let why = match num(2) {
                        Some(0) => Refuse::Unreadable,
                        Some(1) => Refuse::NoLatin,
                        Some(2) => Refuse::Format,
                        _ => return bad(&mut w),
                    };
                    w.send("Q\n");
                    w.finish(500);
                    return FontOut::Refused(why);
                }
                ("E", "slow", 4) => {
                    let (Some(_), Some(us)) = (num(2).filter(|&g| (next as i64..=65_535).contains(&g)), num(3)) else { return bad(&mut w) };
                    if facts.is_none() {
                        return bad(&mut w);
                    }
                    w.send("Q\n");
                    w.finish(500);
                    return FontOut::SlowGlyphs { letter: true, slow: slow as u32 + 1, slowest_us: slowest_us.max(us as u64) };
                }
                ("E", "mem", 2) => {
                    w.kill_and_reap();
                    return FontOut::Retry("out of memory");
                }
                ("E", "sigsys", 3) => {
                    let n = num(2).unwrap_or(-1);
                    w.kill_and_reap();
                    qlog!("work: a font's worker made call %d, which the sandbox does not allow", n as i32);
                    return FontOut::Dead("the worker made a call the sandbox does not allow");
                }
                _ => return bad(&mut w),
            }
        };
        w.send("Q\n");
        w.finish(500);
        spent += claimed.max(children_cpu_ms().saturating_sub(cpu0));
        if spent >= job_ms {
            return FontOut::Slow;
        }
    }
}

/// A font's sample for Files' preview (2.2, issue #145), w x h gray pixels, by one sandboxed worker (`T`): the face
/// opened as the check opens it, the sample's glyphs each held to the check's glyph limit (`glyph_limit_us`),
/// SAMPLE_LINES drawn in it. One worker, the font worker's limits, its watchdog on each record, and none of it
/// (the handshake too) waited for past `until` (mono_ms: the preview's own time). Err says why not, as the check's
/// outcomes do: `Refused` (the font is at fault), `Slow` (the watchdog or the time ran out), `SlowGlyphs` (a glyph
/// of the sample is over the glyph limit), `Dead` (the worker ended or lied), `Retry` (no memory), `NoWorker`
/// (none can be had: not the font's fault). A sample is no check: nothing here reads or writes a verdict, and no
/// outcome of it is `Passed`.
pub fn font_sample(data: &[u8], w: i32, h: i32, until: u64) -> Result<Vec<u8>, FontOut> {
    if data.is_empty() || data.len() > FONT_FILE_MAX || !(8..=SAMPLE_W_MAX as i32).contains(&w) || !(8..=SAMPLE_H_MAX as i32).contains(&h) {
        return Err(FontOut::Refused(Refuse::Unreadable));
    }
    let mut wk = match start_worker_until(data.len(), until) {
        Hello::Ready(w) => w,
        Hello::No(why) => return Err(FontOut::NoWorker(why)),
    };
    let wait = || (mono_ms() + watchdog_ms()).min(until);
    let deadline = wait();
    if !(wk.send(&format!("T {} {w} {h} {}\n", data.len(), glyph_limit_us())) && wk.send_bytes(data, deadline)) {
        let stalled = mono_ms() >= deadline;
        wk.kill_and_reap();
        return Err(if stalled { FontOut::Slow } else { FontOut::Dead("the worker ended") });
    }
    let line = match wk.read_line(64, wait()) {
        Ok(l) => l,
        Err(ReadErr::Timeout) => {
            wk.kill_and_reap();
            return Err(FontOut::Slow);
        }
        Err(_) => {
            let st = wk.kill_and_reap();
            let cpu = libc::WIFSIGNALED(st) && libc::WTERMSIG(st) == libc::SIGXCPU;
            return Err(if cpu { FontOut::Slow } else { FontOut::Dead("the worker ended") });
        }
    };
    let s = String::from_utf8_lossy(&line).into_owned();
    let t: Vec<&str> = s.split(' ').collect();
    let broke = |wk: &mut Worker| {
        wk.kill_and_reap();
        Err(FontOut::Dead("the worker broke the protocol"))
    };
    if !line.iter().all(|&c| (0x20..0x7f).contains(&c)) {
        return broke(&mut wk);
    }
    match t.as_slice() {
        ["P", pw, ph] if number(pw) == Some(w as usize) && number(ph) == Some(h as usize) => {
            let mut px: Vec<u8> = Vec::new();
            if px.try_reserve_exact(w as usize * h as usize).is_err() {
                wk.kill_and_reap();
                return Err(FontOut::Retry("out of memory"));
            }
            px.resize(w as usize * h as usize, 0);
            match wk.read_exact(&mut px, wait()) {
                Ok(()) => {}
                Err(ReadErr::Timeout) => {
                    wk.kill_and_reap();
                    return Err(FontOut::Slow);
                }
                Err(_) => {
                    wk.kill_and_reap();
                    return Err(FontOut::Dead("the worker ended while it sent the sample"));
                }
            }
            let done = wk.read_line(64, wait()).ok().map(|l| String::from_utf8_lossy(&l).into_owned());
            let fine = done.as_deref().and_then(|d| d.strip_prefix("D ")).and_then(number).is_some();
            wk.send("Q\n");
            wk.finish(500);
            if fine {
                Ok(px)
            } else {
                Err(FontOut::Dead("the worker broke the protocol"))
            }
        }
        ["E", "bad", n] => {
            let why = match number(n) {
                Some(0) => Refuse::Unreadable,
                Some(1) => Refuse::NoLatin,
                Some(2) => Refuse::Format,
                _ => return broke(&mut wk),
            };
            wk.send("Q\n");
            wk.finish(500);
            Err(FontOut::Refused(why))
        }
        ["E", "slow", g, us] => {
            let (Some(_), Some(us)) = (number(g).filter(|&g| g <= 65_535), number(us)) else { return broke(&mut wk) };
            wk.send("Q\n");
            wk.finish(500);
            Err(FontOut::SlowGlyphs { letter: true, slow: 1, slowest_us: us as u64 })
        }
        ["E", "mem"] => {
            wk.kill_and_reap();
            Err(FontOut::Retry("out of memory"))
        }
        ["E", "sigsys", n] => {
            let n = number(n).map_or(-1, |n| n as i32);
            wk.kill_and_reap();
            qlog!("work: a font's worker made call %d, which the sandbox does not allow", n);
            Err(FontOut::Dead("the worker made a call the sandbox does not allow"))
        }
        _ => broke(&mut wk),
    }
}

/// The CPU time of this process's reaped children (the workers), in ms.
fn children_cpu_ms() -> u64 {
    // SAFETY: ru is written by getrusage before it is read.
    let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, &mut ru) };
    (ru.ru_utime.tv_sec as u64 + ru.ru_stime.tv_sec as u64) * 1000 + (ru.ru_utime.tv_usec as u64 + ru.ru_stime.tv_usec as u64) / 1000
}

// ---- the verdict: <key>.font, in the folder userfonts.rs keeps verdicts in ----

/// What the `.font` file says of a font file: the whole file's hash and size, and what the check found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// SHA-256 of the whole file, and its size: the UI loads a font only when the bytes it read are these
    pub hash: [u8; 32],
    pub size: u64,
    pub what: VerdictKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VerdictKind {
    Passed(FaceFacts),
    Refused(Refuse),
    Slow,
}

/// A `.font` file is at most this long (656 glyph numbers, two names, a dozen short lines).
pub const VERDICT_MAX: usize = 8 << 10;

/// The number in a `.font` file's first line. It stands for the text and for the check's rules together: a
/// verdict of another number is no verdict, and the font is checked again. Bump it whenever the text changes
/// or the rules do (what the check refuses, a limit it measures by).
pub const VERDICT_NUMBER: u32 = 3;

/// SHA-256 over a font's whole bytes (sha256.rs).
pub fn font_hash(data: &[u8]) -> [u8; 32] {
    crate::sha256::sha256(data)
}

impl Verdict {
    /// The file's text.
    pub fn to_text(&self) -> String {
        let mut s = format!("grimoire-font {VERDICT_NUMBER}\nhash={}\nsize={}\n", crate::sha256::hex32(&self.hash), self.size);
        match &self.what {
            VerdictKind::Refused(r) => {
                s.push_str(match r {
                    Refuse::Unreadable => "why=unreadable\n",
                    Refuse::NoLatin => "why=nolatin\n",
                    Refuse::Format => "why=format\n",
                });
            }
            VerdictKind::Slow => s.push_str("why=slow\n"),
            VerdictKind::Passed(f) => {
                s.push_str(&format!(
                    "ok=1\nupem={}\nascent={}\ndescent={}\npitch={}\nmost={}\nscale={}\nweight={}\nitalic={}\nmapped={}\n",
                    f.upem, f.ascent, -f.descent, f.pitch_milli, f.most_pm, f.scale_pm, f.weight, f.italic as i32, f.mapped
                ));
                if let Some((lo, def, hi)) = f.wght {
                    s.push_str(&format!("wght={lo} {def} {hi}\nbold={}\n", f.bold_at));
                }
                s.push_str(&format!("cover={} {} {} {} {} {}\n", f.cover[0], f.cover[1], f.cover[2], f.cover[3], f.cover[4], f.cover[5]));
                s.push_str(&format!("lacks={}\n", f.lacks));
                s.push_str(&format!("family={}\nstyle={}\n", f.family, f.style));
                // (always there, and the last line: a pass that lacks it is a text that was cut)
                s.push_str("skip=");
                s.push_str(&f.skip.iter().map(|g| g.to_string()).collect::<Vec<_>>().join(","));
                s.push('\n');
            }
        }
        s
    }

    /// Reads a `.font` file's bytes, strictly: every line known, every number in range, and the bytes exactly
    /// the text `to_text` writes for what they say (each line there once and in its place, a pass down to its
    /// `skip=` line, a refusal with nothing after its `why=`), or None (the font is then checked again). So a
    /// text cut short anywhere, a key given twice and a line out of place are each no verdict. Nothing here
    /// trusts the file, wherever it is kept: in a build without a folder of its own (userfonts.rs) it sits on
    /// storage a computer can write.
    pub fn parse(bytes: &[u8]) -> Option<Verdict> {
        if bytes.len() > VERDICT_MAX {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?;
        let mut lines = text.split('\n');
        if lines.next()? != format!("grimoire-font {VERDICT_NUMBER}") {
            return None;
        }
        let (mut hash, mut size, mut why, mut ok) = (None, None, None, false);
        let mut f = FaceFacts::default();
        let int = |v: &str| number(v).map(|n| n as i32);
        for l in lines {
            if l.is_empty() {
                continue;
            }
            let (k, v) = l.split_once('=')?;
            match k {
                "hash" => hash = Some(crate::sha256::unhex32(v)?),
                "size" => size = number(v).map(|n| n as u64),
                "why" => {
                    why = Some(match v {
                        "unreadable" => VerdictKind::Refused(Refuse::Unreadable),
                        "nolatin" => VerdictKind::Refused(Refuse::NoLatin),
                        "format" => VerdictKind::Refused(Refuse::Format),
                        "slow" => VerdictKind::Slow,
                        _ => return None,
                    })
                }
                "ok" if v == "1" => ok = true,
                "upem" => f.upem = int(v)?,
                "ascent" => f.ascent = int(v)?,
                "descent" => f.descent = -int(v)?,
                "pitch" => f.pitch_milli = int(v)?,
                "most" => f.most_pm = int(v)?,
                "scale" => f.scale_pm = int(v)?,
                "weight" => f.weight = int(v)?.clamp(1, 1000),
                "italic" => f.italic = int(v)? == 1,
                "mapped" => f.mapped = int(v)?,
                "wght" => {
                    let p: Vec<i32> = v.split(' ').map(int).collect::<Option<Vec<_>>>()?;
                    if p.len() != 3 || !(1 <= p[0] && p[0] <= p[1] && p[1] <= p[2] && p[2] <= 1000) {
                        return None;
                    }
                    f.wght = Some((p[0], p[1], p[2]));
                }
                "bold" => f.bold_at = int(v)?,
                "cover" => {
                    let p: Vec<i32> = v.split(' ').map(int).collect::<Option<Vec<_>>>()?;
                    if p.len() != 6 {
                        return None;
                    }
                    f.cover.copy_from_slice(&p);
                }
                "lacks" => f.lacks = int(v)? as u32 & 0xFFFF,
                "family" => f.family = v.chars().filter(|c| !c.is_control()).take(FONT_NAME_CHARS).collect(),
                "style" => f.style = v.chars().filter(|c| !c.is_control()).take(FONT_NAME_CHARS).collect(),
                "skip" => {
                    // (an empty list is a pass that skips no glyph)
                    for g in v.split(',').filter(|_| !v.is_empty()) {
                        let g = number(g).filter(|&g| g <= 65_535)? as u16;
                        f.skip.push(g);
                    }
                }
                _ => return None,
            }
        }
        let (hash, size) = (hash?, size?);
        if size == 0 || size > FONT_FILE_MAX as u64 {
            return None;
        }
        let what = match (ok, why) {
            (false, Some(w)) => w,
            (true, None) => {
                let axis_ok = match f.wght {
                    Some((_, def, hi)) => f.bold_at == 0 || (def < f.bold_at && f.bold_at <= hi),
                    None => f.bold_at == 0,
                };
                // (the ranges the writer holds a worker's figures to: check_font)
                let counts_ok = (1..=65_535).contains(&f.mapped) && f.cover.iter().all(|c| (0..=FONT_COVER_MAX).contains(c));
                if !f.sane() || !axis_ok || !counts_ok {
                    return None;
                }
                VerdictKind::Passed(f)
            }
            _ => return None,
        };
        // Exactly the text this version writes for it. What was read above is a verdict only when writing it
        // again gives these very bytes: every line there once and in its place, no number spelt another way,
        // nothing after a refusal's reason, and a pass whole down to its last line.
        let v = Verdict { hash, size, what };
        (v.to_text().as_bytes() == bytes).then_some(v)
    }
}

// ---- the face font.rs draws by ----

/// A checked font's face in the UI: the file's bytes (they passed the check: their hash is the verdict's),
/// read by skrifa for each glyph, with the caps applied again to every outline before stb draws it.
pub struct SafeFace {
    data: Rc<Vec<u8>>,
    coords: Vec<NormalizedCoord>,
    facts: Rc<FaceFacts>,
    /// how many glyphs the font says it has: the check walked no glyph past them, so none is drawn
    nglyphs: u32,
    /// code point to (glyph, advance in font units); (0, 0) for one the face does not draw
    look: std::collections::HashMap<u32, (u32, i32)>,
}

/// Lookups kept a face (a screen uses a few hundred characters; a name in kanji a few more).
const LOOKUPS_MAX: usize = 4096;

impl SafeFace {
    /// The face of `data` (the default location, or its bold through the weight axis), None when skrifa no
    /// longer reads the bytes as the check did or the facts are not a font's.
    pub fn new(data: Rc<Vec<u8>>, facts: Rc<FaceFacts>, bold: bool) -> Option<SafeFace> {
        if !facts.sane() || data.len() > FONT_FILE_MAX || (bold && facts.bold_at == 0) {
            return None;
        }
        let font = FontRef::from_index(&data, 0).ok()?;
        font.outline_glyphs().format()?;
        let coords = if bold { location_for(&font, facts.bold_at as f32) } else { Vec::new() };
        let nglyphs = (font.metrics(Size::unscaled(), LocationRef::default()).glyph_count as u32).max(1);
        Some(SafeFace { data, coords, facts, nglyphs, look: std::collections::HashMap::new() })
    }

    pub fn facts(&self) -> &FaceFacts {
        &self.facts
    }

    /// The bytes held (for the loaded-fonts cap; a bold through the axis shares its regular's).
    pub fn data(&self) -> &Rc<Vec<u8>> {
        &self.data
    }

    /// The glyph and advance (font units) of `cp`, None for a character this face does not draw: one the
    /// font lacks, or one whose glyph failed the check. Kept, so measuring never reads the cmap twice.
    pub fn glyph(&mut self, cp: u32) -> Option<(u32, i32)> {
        if let Some(&(g, a)) = self.look.get(&cp) {
            return (g != 0).then_some((g, a));
        }
        let found = self.find(cp);
        if self.look.len() >= LOOKUPS_MAX {
            self.look.clear();
        }
        self.look.insert(cp, found.unwrap_or((0, 0)));
        found
    }

    fn find(&self, cp: u32) -> Option<(u32, i32)> {
        let font = FontRef::from_index(&self.data, 0).ok()?;
        let g = font.charmap().map(cp)?.to_u32();
        if g == 0 || g >= self.nglyphs || g > 65_535 || self.facts.skip.binary_search(&(g as u16)).is_ok() {
            return None;
        }
        let adv = font.glyph_metrics(Size::unscaled(), LocationRef::new(&self.coords)).advance_width(GlyphId::new(g))?;
        let line = self.facts.line();
        if !(adv.is_finite() && adv >= 0.0 && adv <= (FONT_BOX_LINES * line) as f32) {
            return None;
        }
        Some((g, adv.round_ties_even() as i32))
    }

    /// Glyph `gid`'s outline at this face's location into `out.verts`, in font units, under the caps: its box,
    /// None for a glyph with no ink, or why it is not drawn. The bytes are read afresh at every call.
    pub(crate) fn outline_into(&self, out: &mut Outliner, gid: u32) -> Result<Option<UnitBox>, GlyphErr> {
        #[cfg(not(feature = "kindle"))]
        test_charge(gid, self.coords.iter().any(|c| *c != NormalizedCoord::ZERO));
        let font = FontRef::from_index(&self.data, 0).map_err(|_| GlyphErr::Draw)?;
        let glyphs = font.outline_glyphs();
        out.outline(&glyphs, gid, &self.coords, self.facts.line())
    }

    /// Glyph `gid` at a line height of `px`, outlined through `out` (the one outline buffer the UI keeps): its
    /// bitmap (empty for a glyph with no ink), None when the size is outside what the check drew or the outline
    /// does not pass the caps (nothing is drawn then). It must stay these two calls, `outline_into` and then
    /// `rasterize`: the check times them (glyph_walk), and what it timed is what this costs.
    pub fn bitmap(&self, out: &mut Outliner, gid: u32, px: f32) -> Option<Bitmap> {
        if !(FONT_PX_MIN..=FONT_PX_MAX).contains(&px) {
            return None;
        }
        match self.outline_into(out, gid) {
            Ok(None) => Some(Bitmap::default()),
            Ok(Some(b)) => rasterize(&mut out.verts, b, px / self.facts.line() as f32),
            Err(_) => None,
        }
    }

    /// Glyph `gid` of a pixel font at `k` screen pixels a design pixel (`grid_blocks`, so its line is among the sizes
    /// the check drew; any other is none): its bitmap, and whether it is in whole blocks (`rasterize_blocks`). The
    /// outline is read once, as `bitmap` reads it, and drawn once: at one pixel a design pixel and then blown up, which
    /// is less than what the check timed, or smooth. None as `bitmap`, and for a font that is no pixel font.
    pub fn bitmap_at_blocks(&self, out: &mut Outliner, gid: u32, k: i32) -> Option<(Bitmap, bool)> {
        if self.facts.pitch_milli == 0 || k < 1 || k as f32 * self.facts.rows() > FONT_PX_MAX * 1.005 {
            return None;
        }
        match self.outline_into(out, gid) {
            Ok(None) => Some((Bitmap::default(), true)),
            Ok(Some(b)) => rasterize_blocks(&mut out.verts, b, self.facts.pitch(), k),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_round_trip_and_parse_strictly() {
        let f = FaceFacts {
            upem: 1000,
            ascent: 950,
            descent: -250,
            pitch_milli: 0,
            most_pm: 0,
            scale_pm: 1040,
            weight: 400,
            italic: false,
            wght: Some((100, 400, 900)),
            bold_at: 700,
            mapped: 2400,
            skip: vec![3, 77, 4000],
            family: "Some Family".into(),
            style: "Regular".into(),
            lacks: 4,
            cover: [96, 128, 0, 0, 0, 0],
        };
        let hash: [u8; 32] = std::array::from_fn(|i| (i as u8).wrapping_mul(37).wrapping_add(0xab));
        let digits = crate::sha256::hex32(&hash);
        let v = Verdict { hash, size: 54321, what: VerdictKind::Passed(f) };
        let text = v.to_text();
        assert!(text.starts_with(&format!("grimoire-font 3\nhash={digits}\nsize=54321\n")), "{text}");
        assert_eq!(Verdict::parse(text.as_bytes()), Some(v.clone()));
        for (kind, word) in [(VerdictKind::Refused(Refuse::NoLatin), "nolatin"), (VerdictKind::Slow, "slow")] {
            let r = Verdict { hash: [7; 32], size: 2, what: kind };
            assert!(r.to_text().contains(word));
            assert_eq!(Verdict::parse(r.to_text().as_bytes()), Some(r));
        }
        // a line this version does not know, a number out of range, another header: not a verdict
        for bad in [
            text.replace("upem=1000", "upem=1000\nfuture=1"),
            text.replace("upem=1000", "upem=3"),
            text.replace("scale=1040", "scale=5000"),
            text.replace("skip=3,77,4000", "skip=77,3"),
            text.replace("skip=3,77,4000", "skip=70000"),
            text.replace("bold=700", "bold=300"),
            // (the number of an earlier version's text, and of a later one's)
            text.replace("grimoire-font 3", "grimoire-font 2"),
            text.replace("grimoire-font 3", "grimoire-font 4"),
            text.replace("grimoire-font 3", "grimoire-font 03"),
            text.replace("ok=1\n", ""),
            text.replace(&digits, "xyz"),
            // (the hash is the 64 lower-case hex digits of a SHA-256: not 16 digits, not 63 or 65, no capital)
            text.replace(&digits, &digits[..16]),
            text.replace(&digits, &digits[..63]),
            text.replace(&digits, &format!("{digits}0")),
            text.replace(&digits, &digits.replacen('b', "B", 1)),
            text.replace(&format!("hash={digits}\n"), ""),
            text.replace("size=54321", "size=0"),
            text.replace("ascent=950", "ascent=-950"),
            format!("{text}why=slow\n"),
        ] {
            assert_eq!(Verdict::parse(bad.as_bytes()), None, "{bad}");
        }
        assert_eq!(Verdict::parse(&vec![b'a'; VERDICT_MAX + 1]), None);
        assert_eq!(Verdict::parse(b""), None);
    }

    // A verdict is exactly a text this version writes. A text cut anywhere (at a line's end too) is none: a pass
    // ends with its `skip=` line, which is there with no glyph skipped as well. A key given twice, a line
    // missing, out of place or added, a refusal with anything after its reason, and the counts the writer
    // holds a worker to (`mapped`, `cover`, `italic`, `weight`, `lacks`) out of their ranges are none either.
    #[test]
    fn a_verdict_is_exactly_a_text_the_check_writes() {
        let hash: [u8; 32] = std::array::from_fn(|i| (i as u8).wrapping_mul(11).wrapping_add(5));
        let facts = |skip: Vec<u16>, axis: bool| FaceFacts {
            upem: 2048,
            ascent: 1900,
            descent: -500,
            pitch_milli: if axis { 0 } else { 184_615 },
            most_pm: if axis { 0 } else { 909 },
            scale_pm: 1000,
            weight: 400,
            italic: true,
            wght: axis.then_some((300, 400, 800)),
            bold_at: if axis { 700 } else { 0 },
            mapped: 65_535,
            skip,
            family: "A Family = of Its Own".into(),
            style: String::new(),
            lacks: 0xFFFF,
            cover: [FONT_COVER_MAX, 0, 1, 2, 3, 4],
        };
        let pass = |skip: Vec<u16>, axis: bool| Verdict { hash, size: FONT_FILE_MAX as u64, what: VerdictKind::Passed(facts(skip, axis)) };
        let texts: Vec<String> = vec![
            pass(vec![3, 77, 4000], true).to_text(),
            pass(Vec::new(), true).to_text(),
            pass(vec![65_535], false).to_text(),
            pass((0..FONT_SKIP_MAX as u16).collect(), false).to_text(),
            Verdict { hash, size: 1, what: VerdictKind::Refused(Refuse::Unreadable) }.to_text(),
            Verdict { hash, size: 1, what: VerdictKind::Refused(Refuse::Format) }.to_text(),
            Verdict { hash, size: 1, what: VerdictKind::Slow }.to_text(),
        ];
        for text in &texts {
            assert!(text.len() <= VERDICT_MAX);
            let v = Verdict::parse(text.as_bytes()).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(v.to_text(), *text);
            // cut anywhere: after any byte, so at every line's end too
            for cut in 0..text.len() {
                assert_eq!(Verdict::parse(&text.as_bytes()[..cut]), None, "cut at {cut} of {text}");
            }
            // one more line's end, a line given twice, a line left out, two lines the other way round
            assert_eq!(Verdict::parse(format!("{text}\n").as_bytes()), None);
            let lines: Vec<&str> = text.split_inclusive('\n').collect();
            for i in 0..lines.len() {
                let mut twice = lines.clone();
                twice.insert(i, lines[i]);
                assert_eq!(Verdict::parse(twice.concat().as_bytes()), None, "line {i} twice in {text}");
                let mut without = lines.clone();
                without.remove(i);
                assert_eq!(Verdict::parse(without.concat().as_bytes()), None, "line {i} left out of {text}");
                if i + 1 < lines.len() {
                    let mut swapped = lines.clone();
                    swapped.swap(i, i + 1);
                    assert_eq!(Verdict::parse(swapped.concat().as_bytes()), None, "lines {i} and {} swapped in {text}", i + 1);
                }
            }
        }
        // a pass says which glyphs it skips even when it skips none, in its last line
        assert!(texts[1].ends_with("\nstyle=\nskip=\n"), "{}", texts[1]);
        assert_eq!(Verdict::parse(texts[1].as_bytes()).map(|v| v.what), Some(VerdictKind::Passed(facts(Vec::new(), true))));
        // a refusal is its three lines after the first, and nothing of a face after them
        let slow = &texts[6];
        for more in ["upem=1000\n", "skip=\n", "skip=9,1\n", "ok=1\n", "why=slow\n", "why=unreadable\n"] {
            assert_eq!(Verdict::parse(format!("{slow}{more}").as_bytes()), None, "{more}");
        }
        // the counts, held to what the writer holds a worker's to
        let text = &texts[0];
        for (good, bad) in [
            ("mapped=65535", "mapped=65536"),
            ("mapped=65535", "mapped=0"),
            ("mapped=65535", "mapped=999999999"),
            ("cover=100000 0 1 2 3 4", "cover=100001 0 1 2 3 4"),
            ("cover=100000 0 1 2 3 4", "cover=100000 0 1 2 3 999999999"),
            ("cover=100000 0 1 2 3 4", "cover=100000 0 1 2 3"),
            ("italic=1", "italic=2"),
            ("weight=400", "weight=0"),
            ("weight=400", "weight=1001"),
            ("lacks=65535", "lacks=65536"),
            ("skip=3,77,4000", "skip=3,77,4000,"),
            ("skip=3,77,4000", "skip=3,,77,4000"),
            ("skip=3,77,4000", "skip=3,77,04000"),
            ("size=25165824", "size=025165824"),
            ("family=A Family = of Its Own", "family=A Family\t= of Its Own"),
        ] {
            assert!(text.contains(good), "{good}");
            assert_eq!(Verdict::parse(text.replace(good, bad).as_bytes()), None, "{bad}");
        }
        // a pixel font's pitch (#628), held to a line of 6 to 64 design pixels (here 2,400 units), and to a font
        // without a weight axis: a file that says otherwise would have the UI draw at a grid nobody found
        let grid = &texts[2];
        assert!(grid.contains("\npitch=184615\nmost=909\nscale="));
        for good in ["pitch=0", "pitch=400000", "pitch=37500"] {
            let v = Verdict::parse(grid.replace("pitch=184615", good).replace("most=909", "most=0").as_bytes()).map(|v| v.what);
            assert!(matches!(&v, Some(VerdictKind::Passed(f)) if format!("pitch={}", f.pitch_milli) == good), "{good}");
        }
        for bad in [
            "pitch=410000", "pitch=36900", "pitch=1", "pitch=999999999", "pitch=-184615", "pitch=99999999999999999999", "pitch=0184615",
            "pitch=184615.0", "pitch=+184615", "pitch= 184615", "pitch=", "pitch=184615 1", "pitch=nan",
        ] {
            assert_eq!(Verdict::parse(grid.replace("pitch=184615", bad).as_bytes()), None, "{bad}");
        }
        assert_eq!(Verdict::parse(text.replace("pitch=0", "pitch=184615").as_bytes()), None, "a grid and a weight axis");
        // the tallest line of its blocks: within the scales a font may have, 0 for none, and only beside a pitch
        for good in ["most=0", "most=850", "most=1250"] {
            assert!(Verdict::parse(grid.replace("most=909", good).as_bytes()).is_some(), "{good}");
        }
        for bad in ["most=849", "most=1251", "most=1", "most=-909", "most=0909", "most=909.5", "most=", "most=99999999999999999999"] {
            assert_eq!(Verdict::parse(grid.replace("most=909", bad).as_bytes()), None, "{bad}");
        }
        assert_eq!(Verdict::parse(grid.replace("pitch=184615", "pitch=0").as_bytes()), None, "a bound and no grid");
        // (a name is 64 characters at most, as the writer cuts it)
        let long = text.replace("family=A Family = of Its Own", &format!("family={}", "n".repeat(FONT_NAME_CHARS + 1)));
        assert_eq!(Verdict::parse(long.as_bytes()), None);
        let fits = text.replace("family=A Family = of Its Own", &format!("family={}", "n".repeat(FONT_NAME_CHARS)));
        assert!(Verdict::parse(fits.as_bytes()).is_some());
    }

    #[test]
    fn the_verdicts_hash_is_the_files_sha256() {
        // (FIPS 180-4's vector for "abc", which `shasum -a 256` gives too)
        assert_eq!(crate::sha256::hex32(&font_hash(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let v = Verdict { hash: font_hash(b"abc"), size: 3, what: VerdictKind::Slow };
        assert!(v.to_text().contains("\nhash=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n"));
    }

    // The verdict's number stands for the check's rules too, and the glyph limit is one of them: whoever changes
    // the limit bumps the number, so that fonts judged by the old limit are checked again.
    #[test]
    fn the_verdicts_number_follows_the_checks_rules() {
        assert_eq!(
            (VERDICT_NUMBER, s1::FONT_GLYPH_CPU_MS),
            (3, 20),
            "the glyph limit (sandbox.rs, s1::FONT_GLYPH_CPU_MS) and the verdict's number (VERDICT_NUMBER) move together: a change of the limit needs a bump of the number, and then both here"
        );
    }

    // The one rule for skipped glyphs, which the writer applies across slices: over FONT_SKIP_MAX, or more than
    // one in a hundred of the glyphs mapped.
    #[test]
    fn too_many_skipped_glyphs_end_a_check() {
        assert_eq!(FONT_SKIP_MAX, 656);
        // the cap by itself (a count of mapped glyphs no font has): 656 pass, the 657th does not
        assert!(!too_many(656, i32::MAX));
        assert!(too_many(657, i32::MAX));
        // in a font as big as a font can be, one in a hundred comes first: 655 pass
        assert!(!too_many(655, 65_535));
        assert!(too_many(656, 65_535) && too_many(657, 65_535));
        // one in a hundred: 40 of 4,095 pass, the 41st does not
        assert!(!too_many(40, 4095));
        assert!(too_many(41, 4095));
        assert!(!too_many(1, 100) && too_many(2, 100) && !too_many(2, 200));
        // a font of fewer than a hundred glyphs has room for none
        assert!(!too_many(0, 95));
        assert!(too_many(1, 95));
        assert!(too_many(1, 0) && !too_many(0, 0));
        // glyphs that do not draw alone, against those with the slow ones: 30 broken and 11 slow of 4,095 are
        // too many together (the font takes too long), and the broken ones alone are not (it is not unreadable)
        let (broken, slow, mapped) = (30, 11, 4095);
        assert!(too_many(broken + slow, mapped) && !too_many(broken, mapped));
        let (broken, slow, mapped) = (41, 0, 4095);
        assert!(too_many(broken + slow, mapped) && too_many(broken, mapped));
    }

    #[test]
    fn records_numbers_are_strict() {
        assert_eq!(number("0"), Some(0));
        assert_eq!(number("650"), Some(650));
        for bad in ["", "-1", "+1", "01", "1 ", "1e3", "9999999999"] {
            assert_eq!(number(bad), None, "{bad}");
        }
        assert_eq!(unhex("-").as_deref(), Some(""));
        assert_eq!(unhex("4e6f746f").as_deref(), Some("Noto"));
        assert_eq!(unhex("4E6F"), None);
        assert_eq!(unhex("4e6"), None);
        assert_eq!(unhex("ff"), None); // not UTF-8
        assert_eq!(unhex(&hex("Li\u{7}ne\n")).as_deref(), Some("Line"));
    }

    #[test]
    fn no_em_dash() {
        assert!(!include_str!("fontcheck.rs").contains('\u{2014}'));
    }
}
