//! layoutdraw.rs: Custom layouts drawn (#493): every block in its region, crisp at the page's own density and pure
//! in (layout, bindings, page size, dpi, pixel) like paper_render; the link slots a planner page declares; the
//! drawing's cost, bounded before it is drawn; previews; and the samples the renderer's fingerprint hashes.
//!
//! Three steps, each a pure function of the one before: the geometry (layout.rs lyt_solve: a box for every region
//! and repeat cell), then a list of primitives (LytPrim: rules, frames, the active tab's fill, circles, lines of text
//! and embedded papers, in page px), then pixels (lyt_render paints its region white and rasterizes exactly that list,
//! clipped to the region). The e-ink rules (DESIGN 1.6) are rules of the list: every gray a layout chooses is one of
//! the panel's levels, rules and frames are axis-aligned and drawn without anti-aliasing so their pixels are exactly
//! their gray, the only fill is black under white text, lines are at least 2 px at 300 dpi, and nothing is drawn in
//! the top band. Text (Terminess, FontFace::Fixed and FixedBold, the same in every theme) and circles are
//! anti-aliased as all Grimoire text is; an embedded paper draws exactly as it does on a page of its own.
//!
//! A block's link slots (lyt_links) come from the same per-block geometry as its drawing, so a planner's tab, day
//! cell or arrow is tapped exactly where it is drawn.
//!
//! Growing it: a new block is one LytBlockDef in layout.rs's registry plus one arm in Lay::block (and, if it links,
//! its links from the same function). A word this build lacks draws its `else` chain, else nothing: its frame and
//! caption still draw.

use crate::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytLink {
    pub rect: Rect,
    pub target: String,
}
/// One tab of a Tabs block as the page draws it (#527): its area, the target the layout gives it ("" for none: a
/// tab of a page outside a planner's span), and the label it prints. On a page that is not part of a generated
/// planner the editor makes each one without a page to go to an open link slot (its link made as a hand-drawn one,
/// in links.ini over this area).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytSlot {
    pub rect: Rect,
    pub target: String,
    pub label: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LytCost {
    pub segments: u32,
    pub dots: u32,
    pub glyphs: u32,
}
pub const LYT_COST_MAX: LytCost = LytCost { segments: 20_000, dots: 120_000, glyphs: 4_000 };

/// one thing lyt_render draws, in page px (what the e-ink tests read: grays, widths, fills); lyt_render rasterizes
/// exactly this list, clipped to its region
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LytPrim {
    /// axis-aligned rule, w px thick; dash: 0 solid, else on/off run length in px
    Line { x0: i32, y0: i32, x1: i32, y1: i32, w: i32, gray: u8, dash: i32 },
    /// outline, w px inside r
    Frame { r: Rect, w: i32, gray: u8 },
    /// solid fill: gray 0 (the active tab), or 255 in the background's run (its knockouts, #527) (1.6)
    Fill { r: Rect, gray: u8 },
    /// anti-aliased circle outline (round checkboxes, tracker circles)
    Circle { cx: i32, cy: i32, r: i32, w: i32, gray: u8 },
    /// one line of text in its box (anti-aliased glyphs)
    Text { r: Rect, face: FontFace, cap_px: i32, gray: u8, text: String },
    /// an embedded paper drawn as itself in r
    Paper { r: Rect, kind: PaperKind },
    /// a paper as the page's own paper (its phase that of a page of the canvas's size), shown only inside r: the
    /// page's background at its own spacing and weight (#527)
    Back { r: Rect, kind: PaperKind },
}

// How each primitive is drawn (lyt_render, and the tests that read the list):
// - Line: y0 == y1 is a horizontal rule over x0..x1 (either order), its w px from y0 down; else a vertical one over
//   y0..y1 at x0, its w px from x0 rightwards. A dashed one is `dash` px on and `dash` px off from its first end.
// - Frame: canvas_rect_outline (w px inside r). Fill: canvas_fill.
// - Circle: a ring centred on the pixel corner (cx, cy), outer radius r, w px wide (w >= r: a disc), anti-aliased.
// - Text: font_draw in `face` at the size whose capitals are cap_px tall, from r.x, its capitals centred down r,
//   clipped to r.
// - Paper: the paper `kind` with r as its page (paper_render_view at zoom 1 for the papers of rulings, paper_render
//   on a box-sized canvas for the dots, isometric and hexagon papers), clipped to r.
// - Back: the paper `kind` as the whole canvas's paper (paper_render_view at zoom 1 over the canvas, or paper_render
//   straight into it), clipped to r: pixel for pixel the paper as a page of its own draws it there.
//
// The list is the page's background first (its pattern, then the white knockouts around every region that hides it:
// the only fills of 255), then the embedded papers, then everything else the layout draws.

// ---- the palette, the widths, the text sizes ----

// The grays a layout chooses (DESIGN 1.6): each one of the panel's 16 levels, from paper.rs's palette.
/// heavy frames, the active tab, strong dots
const G_INK: u8 = 0;
/// heading text, weekend numbers, a dot grid's dots
const G_HEAD: u8 = 51;
/// a heading's rule, checkboxes, every 7th tracker column, strong rules
const G_STRONG: u8 = 68;
/// label text: captions, day numbers, hours, tabs
const G_LABEL: u8 = 85;
/// margin lines
const G_MARGIN: u8 = 102;
/// rules, grids, thin frames, separators, write-in lines
const G_RULE: u8 = 119;
/// sub-steps, tracker cells, leaders, a grid's lines
const G_FAINT: u8 = 136;
/// the paper, the active tab's text
const G_WHITE: u8 = 255;

/// Every gray a layout's own primitives use (DESIGN 1.6), for the tests.
#[doc(hidden)]
pub const LYT_GRAYS: [u8; 8] = [G_INK, G_HEAD, G_STRONG, G_LABEL, G_MARGIN, G_RULE, G_FAINT, G_WHITE];

/// capital heights, hundredths of a mm: small, medium, large (DESIGN 2.3)
const CAP_S: i64 = 240;
const CAP_M: i64 = 320;
const CAP_L: i64 = 450;
// Terminess, the face of FontFace::Fixed and FixedBold in every theme and with every font: its capitals are 645
// units tall in a line of 1,090 (ascent 878, descent 212), and the size font_draw takes is that line.
const TERM_CAP: i64 = 645;
const TERM_LINE: i64 = 1_090;

// The size font_draw takes for capitals `cap` px tall.
fn font_px(cap: i32) -> f32 {
    (cap as f64 * TERM_LINE as f64 / TERM_CAP as f64) as f32
}
fn measure(face: FontFace, cap: i32, s: &str) -> i32 {
    if s.is_empty() || cap <= 0 {
        return 0;
    }
    font_measure(face, font_px(cap), s)
}

// The width of n of Terminess's characters (one advance each: half its em, 500 of the capitals' 645) with capitals
// `cap` px tall, without measuring (Count draws nothing).
fn mono_w(cap: i32, n: i32) -> i32 {
    ((cap as i64 * 500 * n as i64 + TERM_CAP - 1) / TERM_CAP) as i32
}

/// The text a block prints in an area `w` x `h` px: capitals `cap` px tall, shrunk to fit the height (its whole
/// line) and the width, down to `min`; still too wide at `min`, cut to the whole words that fit, or nothing (never
/// wrapped, never an ellipsis: a layout's text is no message). (cap, text, width)
fn fit_text(face: FontFace, s: &str, cap: i32, min: i32, w: i32, h: i32) -> (i32, String, i32) {
    let mut cap = cap.max(1);
    let min = min.clamp(1, cap);
    let tall = (h.max(0) as i64 * TERM_CAP / TERM_LINE) as i32;
    if cap > tall {
        cap = tall.max(min);
    }
    if s.is_empty() || w <= 0 {
        return (cap, String::new(), 0);
    }
    let mut tw = measure(face, cap, s);
    if tw > w && cap > min {
        cap = ((cap as i64 * w as i64) / tw.max(1) as i64).clamp(min as i64, cap as i64) as i32;
        tw = measure(face, cap, s);
        while tw > w && cap > min {
            cap -= 1;
            tw = measure(face, cap, s);
        }
    }
    if tw <= w {
        return (cap, s.to_string(), tw);
    }
    // The longest run of whole words that fits, its trailing punctuation dropped; none when its first word does not
    // fit (a number cut short is another number: "10" is never printed "1").
    let mut best = "";
    for (i, ch) in s.char_indices() {
        if ch == ' ' {
            let t = s[..i].trim_end_matches([' ', ',', ';', ':', '-', '.']);
            if t.is_empty() {
                continue;
            }
            if measure(face, cap, t) > w {
                break;
            }
            best = t;
        }
    }
    (cap, best.to_string(), measure(face, cap, best))
}

// ---- link targets ----

fn t_day(d: CivilDate) -> String {
    format!("day:{}", civil_text(d))
}
fn t_week(d: CivilDate, ws: u8) -> String {
    format!("week:{}", civil_text(civil_week_start(d, ws)))
}
fn t_month(y: i32, m: u8) -> String {
    format!("month:{}", civil_month_text(y, m))
}
fn t_year(y: i32) -> String {
    format!("year:{y:04}")
}

/// Whether t is a link target a layout may name (DESIGN 2.5): index, notes, year:YYYY, month:YYYY-MM,
/// week:YYYY-MM-DD (the week's first day) or day:YYYY-MM-DD.
#[doc(hidden)]
pub fn lyt_target_ok(t: &str) -> bool {
    match t.split_once(':') {
        None => t == "index" || t == "notes",
        Some(("year", y)) => {
            y.len() == 4 && y.bytes().all(|c| c.is_ascii_digit()) && y.parse::<i32>().is_ok_and(|v| (CAL_YEAR_MIN..=CAL_YEAR_MAX).contains(&v))
        }
        Some(("month", m)) => civil_parse_month(m).is_some(),
        Some(("week", d)) | Some(("day", d)) => civil_parse(d).is_some(),
        _ => false,
    }
}

// ---- names ----

// A weekday's name (0 Monday .. 6) by its token ({weekday}, {wd}, {w1}), from the names the layout baked.
fn weekday_name(doc: &LytDoc, token: &str, wday: u8) -> String {
    let mut v = LytVars::default();
    v.set("wday", &wday.to_string());
    lyt_expand(doc, &v, token)
}
// A month's name (1 .. 12) by its token ({month}, {mon}).
fn month_name(doc: &LytDoc, token: &str, m: u8) -> String {
    let mut v = LytVars::default();
    v.set("mnum", &m.to_string());
    lyt_expand(doc, &v, token)
}

// ---- the parameters ----

// A block parameter of node n drawn as block b (its own word's, or its `else` block's): the value when b's
// definition takes it, else the definition's default.
fn bp<'n>(n: &'n LytNode, b: &LytBlockDef, key: &str) -> &'n str {
    let Some(d) = b.params.iter().find(|d| d.key == key) else { return n.param(key).unwrap_or("") };
    match n.param(key) {
        Some(v) if lyt_param_valid(&d.ty, v) => v,
        _ => d.default,
    }
}
fn bpi(n: &LytNode, b: &LytBlockDef, key: &str) -> i64 {
    bp(n, b, key).parse::<i64>().unwrap_or(0)
}
fn bpon(n: &LytNode, b: &LytBlockDef, key: &str) -> bool {
    bp(n, b, key) == "1"
}

// ---- whole cells ----

// `rows` rows (0: as many as fit) at `pitch` px in `h` px, never under `min`: (count, pitch, offset) with the rest
// split above and below.
fn rows_in(h: i32, pitch: i32, rows: i32, min: i32) -> (i32, i32, i32) {
    let (h, min) = (h.max(0), min.max(1));
    let mut pitch = pitch.max(min);
    let mut n = if rows <= 0 { h / pitch } else { rows };
    if n * pitch > h {
        let p = h / n.max(1);
        if p >= min {
            pitch = p;
        } else {
            pitch = min;
            n = h / min;
        }
    }
    (n, pitch, (h - n * pitch) / 2)
}

// A checklist's rows in `h` px from `top`: their n + 1 edges (the rule under each row on the edge below it). `rows`
// rows (0: as many as fit) at `pitch` px, never under `min`. When what is left under them would be under half a row,
// the rows tile the region exactly (a px or two each taller), so the last rule falls on the region's bottom edge and
// never a sliver above it (a double line with the divider there); else they start at the top and the rest stays white
// below the last one. Fitting as many as there is room for takes the nearest whole number of rows.
fn check_rows(top: i32, h: i32, pitch: i32, rows: i32, min: i32) -> Vec<i32> {
    let (mut n, p, _) = rows_in(h, pitch, rows, min);
    if n <= 0 {
        return Vec::new();
    }
    let rest = h - n * p;
    if rows <= 0 && rest >= p / 2 && h / (n + 1) >= min.max(1) {
        n += 1;
    }
    if rows <= 0 || rest < p / 2 {
        return edges(top, h, n);
    }
    (0..=n).map(|k| top + k * p).collect()
}

// `n` equal lengths tiling `len` px (the rest to the earlier ones, a px each).
fn tile(len: i32, n: usize) -> Vec<i32> {
    if n == 0 {
        return Vec::new();
    }
    let len = len.max(0);
    let (base, extra) = (len / n as i32, len % n as i32);
    (0..n).map(|i| base + (i < extra as usize) as i32).collect()
}

// The n + 1 edges of n rows (or columns) tiling `len` px from `start` exactly, a px apart at most: a table's
// lines (a schedule's, a month's, a tracker's) on its region's edges, where a line between regions meets them.
fn edges(start: i32, len: i32, n: i32) -> Vec<i32> {
    let (len, n) = (len.max(0) as i64, n.max(1) as i64);
    (0..=n).map(|k| start + (k * len / n) as i32).collect()
}

// ---- the drawing of one layout ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// the primitives
    Draw,
    /// the link slots
    Links,
    /// the cost alone (nothing kept, no text measured)
    Count,
}

/// An embedded paper's rulings drawn here in whole cells (fill), rather than as a page in the region.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Native {
    Ruled { margin: bool },
    Grid,
    Dots,
    Cross,
    Seyes,
}

struct Lay<'a> {
    doc: &'a LytDoc,
    vars: &'a LytVars,
    g: LytGeom,
    /// each box's kids (indices into g.boxes) in logical order: a split's in its kids' order (mirror ignored), a
    /// repeat's in cell order
    kids: Vec<Vec<usize>>,
    dpi: f32,
    ws: u8,
    t2: i32,
    t3: i32,
    t5: i32,
    mode: Mode,
    /// the page's background and its knockouts (#527), drawn first
    back: Vec<LytPrim>,
    /// what `put` adds goes to `back` (the background pass)
    in_back: bool,
    papers: Vec<LytPrim>,
    prims: Vec<LytPrim>,
    links: Vec<LytLink>,
    cost: LytCost,
}

// A box's kids in the order lyt_solve made them: level by level, each box's kids one run after the run of the box
// before it (DESIGN 2.4: parents before kids). A split's run is its kids' boxes, a repeat's its cells 1, 2, 3...;
// past LYT_CELLS_MAX the solver keeps no more, and a run ends short.
fn kids_of(doc: &LytDoc, g: &LytGeom) -> Vec<Vec<usize>> {
    let n = g.boxes.len();
    let mut out = vec![Vec::new(); n];
    let mut next = 1usize;
    for i in 0..n {
        let b = g.boxes[i];
        let Some(node) = doc.node(b.node) else { continue };
        if !node.is_container() {
            continue;
        }
        if node.is_repeat() {
            let Some(&t) = node.kids.first() else { continue };
            let mut cell = 1u16;
            while next < n && g.boxes[next].node == t && g.boxes[next].depth == b.depth + 1 && g.boxes[next].cell == cell {
                out[i].push(next);
                next += 1;
                cell += 1;
            }
        } else {
            while next < n && out[i].len() < node.kids.len() {
                let k = g.boxes[next];
                if k.depth != b.depth + 1 || !node.kids.contains(&k.node) || out[i].iter().any(|&j| g.boxes[j].node == k.node) {
                    break;
                }
                out[i].push(next);
                next += 1;
            }
            let at = |j: usize| node.kids.iter().position(|&k| k == g.boxes[j].node);
            lyt_sort_by(&mut out[i], |&a, &b| at(a) < at(b));
        }
    }
    out
}

impl<'a> Lay<'a> {
    fn new(doc: &'a LytDoc, vars: &'a LytVars, w: i32, h: i32, dpi: f32) -> Self {
        let g = lyt_solve(doc, vars, w, h, dpi);
        let kids = kids_of(doc, &g);
        let t = |p: f32| crate::paper::thick(p, dpi);
        Lay {
            doc,
            vars,
            g,
            kids,
            dpi,
            ws: if doc.head("weekstart") == Some("6") { CAL_SUNDAY } else { CAL_MONDAY },
            t2: t(2.0),
            t3: t(3.0),
            t5: t(5.0),
            mode: Mode::Count,
            back: Vec::new(),
            in_back: false,
            papers: Vec::new(),
            prims: Vec::new(),
            links: Vec::new(),
            cost: LytCost::default(),
        }
    }
    fn px(&self, hmm: i64) -> i32 {
        lyt_mm_px(hmm, self.dpi)
    }

    // ---- what a block puts out ----

    fn put(&mut self, p: LytPrim) {
        match self.mode {
            Mode::Draw => {
                if self.in_back {
                    self.back.push(p);
                } else if matches!(p, LytPrim::Paper { .. }) {
                    self.papers.push(p);
                } else {
                    self.prims.push(p);
                }
            }
            Mode::Count => {
                let c = &mut self.cost;
                match &p {
                    LytPrim::Line { .. } | LytPrim::Fill { .. } => c.segments = c.segments.saturating_add(1),
                    LytPrim::Frame { .. } => c.segments = c.segments.saturating_add(4),
                    LytPrim::Circle { .. } => c.dots = c.dots.saturating_add(1),
                    LytPrim::Text { text, .. } => c.glyphs = c.glyphs.saturating_add(text.chars().count() as u32),
                    LytPrim::Paper { r, kind } | LytPrim::Back { r, kind } => {
                        let k = paper_cost(*kind, r.w, r.h, self.dpi);
                        c.segments = c.segments.saturating_add(k.segments);
                        c.dots = c.dots.saturating_add(k.dots);
                        c.glyphs = c.glyphs.saturating_add(k.glyphs);
                    }
                }
            }
            Mode::Links => {}
        }
    }
    fn drawing(&self) -> bool {
        self.mode != Mode::Links
    }
    fn link(&mut self, r: Rect, target: String) {
        if self.mode == Mode::Links && !rect_is_empty(r) && lyt_target_ok(&target) {
            self.links.push(LytLink { rect: r, target });
        }
    }
    /// A horizontal rule `t` px thick centred on y, over x0..x1, kept inside `within`.
    fn hrule(&mut self, x0: i32, x1: i32, y: i32, t: i32, gray: u8, dash: i32, within: Rect) {
        let (x0, x1) = (x0.max(within.x), x1.min(within.x + within.w));
        if x1 <= x0 || within.h < t || t <= 0 {
            return;
        }
        let top = (y - t / 2).clamp(within.y, within.y + within.h - t);
        self.put(LytPrim::Line { x0, y0: top, x1, y1: top, w: t, gray, dash });
    }
    /// A vertical rule `t` px thick centred on x, over y0..y1, kept inside `within`.
    fn vrule(&mut self, x: i32, y0: i32, y1: i32, t: i32, gray: u8, dash: i32, within: Rect) {
        let (y0, y1) = (y0.max(within.y), y1.min(within.y + within.h));
        if y1 <= y0 || within.w < t || t <= 0 {
            return;
        }
        let left = (x - t / 2).clamp(within.x, within.x + within.w - t);
        self.put(LytPrim::Line { x0: left, y0, x1: left, y1, w: t, gray, dash });
    }
    /// One line of text in `area`, its capitals `cap` hundredths of a mm (shrunk to `min`), aligned 0 left, 1 centre,
    /// 2 right. Returns its span (x, width): (area.x, 0) when it prints nothing. Counted, not measured, in Count.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, area: Rect, s: &str, face: FontFace, cap: i64, min: i64, gray: u8, align: u8) -> (i32, i32) {
        if s.is_empty() || rect_is_empty(area) {
            return (area.x, 0);
        }
        match self.mode {
            Mode::Links => return (area.x, 0),
            Mode::Count => {
                self.cost.glyphs = self.cost.glyphs.saturating_add(s.chars().count() as u32);
                return (area.x, 0);
            }
            Mode::Draw => {}
        }
        let (cap, t, tw) = fit_text(face, s, self.px(cap), self.px(min), area.w, area.h);
        if t.is_empty() {
            return (area.x, 0);
        }
        let x = match align {
            1 => area.x + (area.w - tw) / 2,
            2 => area.x + area.w - tw,
            _ => area.x,
        };
        let r = Rect { x, y: area.y, w: area.x + area.w - x, h: area.h };
        self.put(LytPrim::Text { r, face, cap_px: cap, gray, text: t });
        (x, tw)
    }

    // ---- the boxes ----

    fn draw_all(&mut self) {
        self.background();
        for i in 0..self.g.boxes.len() {
            self.draw_box(i);
        }
    }

    // ---- the page's background (#527): a pattern over the solved page, then white around every region that hides it ----

    fn background(&mut self) {
        let Some(bk) = lyt_back(self.doc) else { return };
        let a = self.g.page;
        if self.mode == Mode::Links || rect_is_empty(a) || self.g.boxes.is_empty() {
            return;
        }
        self.in_back = true;
        // The knockouts: every leaf that is not a Background region (a word this build lacks too: it draws white),
        // every container with a frame or a caption, a Background region's caption strip; each kept `clear` around.
        let doc = self.doc;
        let clear = self.px(bk.clear as i64);
        let mut knock = Vec::new();
        for i in 0..self.g.boxes.len() {
            let b = self.g.boxes[i];
            let Some(n) = doc.node(b.node) else { continue };
            if rect_is_empty(b.rect) {
                continue;
            }
            let framed = lyt_param(doc, n.id, "frame") != "none";
            let captioned = !lyt_param(doc, n.id, "caption").is_empty();
            let r = if n.is_container() {
                if !framed && !captioned {
                    continue;
                }
                b.rect
            } else if lyt_block_of(n).is_some_and(|d| d.word == "blank") {
                if !captioned {
                    continue;
                }
                Rect { x: b.rect.x, y: b.rect.y, w: b.rect.w, h: (b.content.y - b.rect.y).max(0) }
            } else {
                b.rect
            };
            let k = rect_intersect(rect_inflate(r, clear), a);
            if !rect_is_empty(k) {
                knock.push(k);
            }
        }
        match bk.pattern {
            LytPattern::Paper(kind) => {
                let native = match kind {
                    PAPER_NARROW_NM | PAPER_MEDIUM_NM | PAPER_WIDE_NM => Some(Native::Ruled { margin: false }),
                    PAPER_GRID => Some(Native::Grid),
                    PAPER_DOTS => Some(Native::Dots),
                    PAPER_RETICLE => Some(Native::Cross),
                    PAPER_SEYES => Some(Native::Seyes),
                    _ => None,
                };
                match native {
                    // a spacing of its own, or a weight other than normal: whole cells over the page
                    Some(nk) if bk.pitch > 0 || bk.weight != 1 => self.ruling(a, kind, nk, bk.pitch as i64, bk.weight, false),
                    // else the paper exactly as on a page of its own (isometric, hexagon and the staves always)
                    _ => self.put(LytPrim::Back { r: a, kind }),
                }
            }
            LytPattern::Motif(m) => self.motif(a, m, bk.pitch, bk.weight, &knock),
        }
        for k in knock {
            self.put(LytPrim::Fill { r: k, gray: G_WHITE });
        }
        self.in_back = false;
    }

    // A motif over a in whole cells at `pitch` hundredths of a mm (0: its own, 10 mm; Stonework 8 mm), the rest split
    // to both sides: quatrefoils (four rings through each cell's middle), stonework (courses and staggered joints) or
    // rosettes (a ring and a dot on a half-drop grid). Gray by weight: light 136, normal 119, strong 68. A quatrefoil or
    // rosette that would reach into one of `knock` (the regions kept white, with their space around) is left out
    // whole, never cut in half at the white's edge.
    fn motif(&mut self, a: Rect, m: LytMotif, pitch: u32, weight: u8, knock: &[Rect]) {
        let clear_of = |cx: i32, cy: i32, e: i32| {
            let r = Rect { x: cx - e, y: cy - e, w: 2 * e + 1, h: 2 * e + 1 };
            knock.iter().all(|&k| rect_is_empty(rect_intersect(k, r)))
        };
        let own = if m == LytMotif::Stonework { 800 } else { 1000 };
        let p = self.px(if pitch > 0 { pitch } else { own } as i64).max(8);
        let w = weight.min(2) as usize;
        let g = [G_FAINT, G_RULE, G_STRONG][w];
        let dark = [G_RULE, G_MARGIN, G_HEAD][w];
        let t = self.t2;
        let (nx, ny) = (a.w / p, a.h / p);
        if nx == 0 || ny == 0 {
            return;
        }
        let (x0, y0) = (a.x + (a.w - nx * p) / 2, a.y + (a.h - ny * p) / 2);
        let cells = Rect { x: x0, y: y0, w: nx * p, h: ny * p };
        match m {
            LytMotif::Quatrefoil => {
                let r = (p * 16 / 100).max(t + 1);
                for j in 0..ny {
                    for i in 0..nx {
                        let (cx, cy) = (x0 + i * p + p / 2, y0 + j * p + p / 2);
                        if !clear_of(cx, cy, 2 * r + t) {
                            continue;
                        }
                        for (dx, dy) in [(0, -r), (0, r), (-r, 0), (r, 0)] {
                            self.put(LytPrim::Circle { cx: cx + dx, cy: cy + dy, r, w: t, gray: g });
                        }
                    }
                }
            }
            LytMotif::Stonework => {
                for j in 1..ny {
                    self.hrule(x0, x0 + nx * p, y0 + j * p, t, g, 0, cells);
                }
                for j in 0..ny {
                    let mut k = 1 + (j % 2);
                    while k < nx {
                        self.vrule(x0 + k * p, y0 + j * p, y0 + (j + 1) * p, t, g, 0, cells);
                        k += 2;
                    }
                }
            }
            LytMotif::Rosette => {
                let r = (p * 22 / 100).max(t + 1);
                let dot = self.px(40).max(2);
                for i in 0..nx {
                    let drop = if i % 2 == 1 { p / 2 } else { 0 };
                    for j in 0..ny {
                        let (cx, cy) = (x0 + i * p + p / 2, y0 + j * p + p / 2 + drop);
                        if cy + p / 2 > y0 + ny * p {
                            break;
                        }
                        if !clear_of(cx, cy, r + t) {
                            continue;
                        }
                        self.put(LytPrim::Circle { cx, cy, r, w: t, gray: g });
                        self.put(LytPrim::Circle { cx, cy, r: dot, w: dot, gray: dark });
                    }
                }
            }
        }
    }

    fn draw_box(&mut self, i: usize) {
        let b = self.g.boxes[i];
        let doc = self.doc;
        let Some(n) = doc.node(b.node) else { return };
        if rect_is_empty(b.rect) {
            return;
        }
        let bv = lyt_box_vars(doc, self.vars, &b);
        // its frame and caption (every node's)
        let style = lyt_param(doc, n.id, "frame");
        self.frame(b.rect, style);
        let fw = lyt_frame_inset(style, self.dpi);
        let caption = lyt_param(doc, n.id, "caption");
        if !caption.is_empty() {
            let inset = fw + self.px(dec(lyt_param(doc, n.id, "pad")));
            let top = b.rect.y + inset;
            let lead = self.px(100);
            let strip = Rect { x: b.rect.x + inset + lead, y: top, w: b.rect.w - 2 * inset - 2 * lead, h: b.content.y - top };
            // (trimmed: an undated page's "{date} {week}" prints nothing, not a lone space)
            let t = lyt_expand(doc, &bv, caption);
            self.text(strip, t.trim(), FontFace::FixedBold, CAP_S, CAP_S, G_LABEL, 0);
        }
        if n.is_container() {
            if lyt_param(doc, n.id, "lines") == "1" {
                if n.is_repeat() {
                    self.cell_lines(i);
                } else {
                    self.separators(i);
                }
            }
            return;
        }
        let Some(def) = lyt_block_of(n) else { return };
        self.block(&b, n, def, &bv);
    }

    // A region's frame in its style (lyt_frame_inset keeps its content clear of it): thin and heavy outlines, double
    // (two black outlines 1.2 mm apart), dashed (1.5 mm dashes), corners (black arms of 6 mm, a quarter of a short
    // side at most) and ornate (the corners with a ring of 1.5 mm inside each).
    fn frame(&mut self, r: Rect, style: &str) {
        let (t2, t3) = (self.t2, self.t3);
        match style {
            "thin" => self.put(LytPrim::Frame { r, w: t2, gray: G_RULE }),
            "heavy" => self.put(LytPrim::Frame { r, w: self.t5, gray: G_INK }),
            "double" => {
                self.put(LytPrim::Frame { r, w: t2, gray: G_INK });
                let g = t2 + self.px(120);
                if r.w > 2 * (g + t2) && r.h > 2 * (g + t2) {
                    self.put(LytPrim::Frame { r: Rect { x: r.x + g, y: r.y + g, w: r.w - 2 * g, h: r.h - 2 * g }, w: t2, gray: G_INK });
                }
            }
            "dashed" => {
                if r.w < 2 * t2 || r.h < 2 * t2 {
                    return;
                }
                let dash = self.px(150).max(t2);
                let (x1, y1) = (r.x + r.w, r.y + r.h);
                self.put(LytPrim::Line { x0: r.x, y0: r.y, x1, y1: r.y, w: t2, gray: G_RULE, dash });
                self.put(LytPrim::Line { x0: r.x, y0: y1 - t2, x1, y1: y1 - t2, w: t2, gray: G_RULE, dash });
                self.put(LytPrim::Line { x0: r.x, y0: r.y, x1: r.x, y1, w: t2, gray: G_RULE, dash });
                self.put(LytPrim::Line { x0: x1 - t2, y0: r.y, x1: x1 - t2, y1, w: t2, gray: G_RULE, dash });
            }
            "corners" | "ornate" => {
                let (ah, av) = (self.px(600).min(r.w / 4), self.px(600).min(r.h / 4));
                if ah < t3 || av < t3 {
                    return;
                }
                let (x1, y1) = (r.x + r.w, r.y + r.h);
                for (top, left) in [(true, true), (true, false), (false, true), (false, false)] {
                    let hy = if top { r.y } else { y1 - t3 };
                    let (hx0, hx1) = if left { (r.x, r.x + ah) } else { (x1 - ah, x1) };
                    self.put(LytPrim::Line { x0: hx0, y0: hy, x1: hx1, y1: hy, w: t3, gray: G_INK, dash: 0 });
                    let vx = if left { r.x } else { x1 - t3 };
                    let (vy0, vy1) = if top { (r.y, r.y + av) } else { (y1 - av, y1) };
                    self.put(LytPrim::Line { x0: vx, y0: vy0, x1: vx, y1: vy1, w: t3, gray: G_INK, dash: 0 });
                }
                if style == "ornate" {
                    let (rad, d) = (self.px(150).max(t2 + 1), t3 + self.px(160));
                    if r.w > 2 * (d + rad) && r.h > 2 * (d + rad) {
                        for (cx, cy) in [(r.x + d, r.y + d), (x1 - d, r.y + d), (r.x + d, y1 - d), (x1 - d, y1 - d)] {
                            self.put(LytPrim::Circle { cx, cy, r: rad, w: t2, gray: G_INK });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // One block in its box: its drawing in Draw and Count, its link slots in Links (from the same geometry).
    fn block(&mut self, b: &LytBox, n: &LytNode, def: &'static LytBlockDef, bv: &LytVars) {
        if rect_is_empty(b.content) {
            return;
        }
        match def.word {
            "paper" => self.paper(b, n, def),
            "heading" => self.heading(b, n, def, bv),
            "checklist" => self.checklist(b, n, def),
            "schedule" => self.schedule(b, n, def),
            "month" => self.month(b, n, def),
            "tracker" => self.tracker(b, n, def),
            "tabs" => self.tabs(b, n, def),
            "index" => self.index(b, n, def),
            // blank, and a block this drawing has no arm for yet: white
            _ => {}
        }
    }

    // Lines between a split's kids (lines=1), where they meet, across its content.
    fn separators(&mut self, i: usize) {
        let b = self.g.boxes[i];
        let Some(axis) = self.doc.node(b.node).and_then(|n| n.axis()) else { return };
        let mut rs: Vec<Rect> = self.kids[i].iter().map(|&k| self.g.boxes[k].rect).filter(|r| !rect_is_empty(*r)).collect();
        let c = b.content;
        if axis == LytAxis::Down {
            lyt_sort_by(&mut rs, |a, b| a.y < b.y);
            for p in rs.windows(2) {
                let y = (p[0].y + p[0].h + p[1].y) / 2;
                self.hrule(c.x, c.x + c.w, y, self.t2, G_RULE, 0, c);
            }
        } else {
            lyt_sort_by(&mut rs, |a, b| a.x < b.x);
            for p in rs.windows(2) {
                let x = (p[0].x + p[0].w + p[1].x) / 2;
                self.vrule(x, c.y, c.y + c.h, self.t2, G_RULE, 0, c);
            }
        }
    }

    // Lines between a repeat's cells (lines=1): between its columns down to the last row with a cell on the right,
    // between its rows across to the last cell of the row below.
    fn cell_lines(&mut self, i: usize) {
        let b = self.g.boxes[i];
        let cells: Vec<Rect> = self.kids[i].iter().map(|&k| self.g.boxes[k].rect).collect();
        let cnt = cells.len();
        if cnt < 2 {
            return;
        }
        let cols = (dec(lyt_param(self.doc, b.node, "cols")).max(1) as usize).min(cnt);
        let rows = cnt.div_ceil(cols);
        let c = b.content;
        for col in 0..cols - 1 {
            let (a, r) = (cells[col], cells[col + 1]);
            let x = (a.x + a.w + r.x) / 2;
            let last = (0..cnt).rev().find(|k| k % cols == col + 1).unwrap_or(col + 1);
            self.vrule(x, cells[0].y, cells[last].y + cells[last].h, self.t2, G_RULE, 0, c);
        }
        for row in 0..rows - 1 {
            let (a, r) = (cells[row * cols], cells[(row + 1) * cols]);
            let y = (a.y + a.h + r.y) / 2;
            let last = ((row + 2) * cols).min(cnt) - 1;
            self.hrule(r.x, cells[last].x + cells[last].w, y, self.t2, G_RULE, 0, c);
        }
    }

    // ---- paper: any of the papers in the region ----

    fn paper(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        if self.mode == Mode::Links {
            return;
        }
        let c = b.content;
        let kind = paper_kind_of(n, def);
        let fill = bp(n, def, "fit") != "page";
        let pitch = bpi(n, def, "pitch").max(0);
        let strong = bp(n, def, "weight") == "strong";
        let weight = if strong { 2 } else { 1 };
        let margin = bpon(n, def, "margin");
        let native = match kind {
            PAPER_NARROW | PAPER_MEDIUM | PAPER_WIDE => Some(Native::Ruled { margin: true }),
            PAPER_NARROW_NM | PAPER_MEDIUM_NM | PAPER_WIDE_NM => Some(Native::Ruled { margin: false }),
            PAPER_GRID => Some(Native::Grid),
            PAPER_DOTS => Some(Native::Dots),
            PAPER_RETICLE => Some(Native::Cross),
            PAPER_SEYES => Some(Native::Seyes),
            _ => None,
        };
        match native {
            // Fill, a spacing of its own or strong lines: the rulings drawn here in whole cells.
            Some(nk) if fill || pitch > 0 || strong => self.ruling(c, kind, nk, pitch as i64, weight, margin),
            _ => {
                if kind != PAPER_BLANK && paper_is_known(kind) {
                    self.put(LytPrim::Paper { r: c, kind });
                }
            }
        }
    }

    // A paper's rulings over c in whole cells at its own spacing (or `pitch` hundredths of a mm), the rest split to
    // both sides: rules under each line's cell, a grid's lines (every fifth darker), dots or crosses in the cells'
    // middles, Seyes's lines every 2 mm (every fourth strong) and its 8 mm columns. `weight` 0 light (a background's:
    // one palette step lighter than normal, never lighter than 136), 1 normal, 2 strong.
    fn ruling(&mut self, c: Rect, kind: PaperKind, nk: Native, pitch: i64, weight: u8, margin: bool) {
        let (strong, light) = (weight >= 2, weight == 0);
        let own = match kind {
            PAPER_NARROW | PAPER_NARROW_NM => 550,
            PAPER_MEDIUM | PAPER_MEDIUM_NM => 710,
            PAPER_WIDE | PAPER_WIDE_NM => 900,
            PAPER_SEYES => 800,
            _ => 500,
        };
        let p = self.px(if pitch > 0 { pitch } else { own }).max(2);
        let (t2, t3) = (self.t2, self.t3);
        // a margin line 25 mm in (a fifth of a narrow region), on a cell's edge where there are cells
        let want = (c.w / 5).min(self.px(2500));
        let margin_x = |x0: i32, step: i32| {
            if step > 0 {
                x0 + ((want - (x0 - c.x)) as f32 / step as f32).round().max(1.0) as i32 * step
            } else {
                c.x + want
            }
        };
        match nk {
            Native::Ruled { margin: own_margin } => {
                // Rules from the region's top at the pitch (its top edge, a divider, a caption or the page's top band,
                // is the first line's top). A last rule within half a pitch of the bottom edge is left out: the edge
                // (often a divider or a frame) is that line, and a rule beside it would draw a double line with a
                // sliver too thin to write in.
                let (t, g) = if strong {
                    (t3, G_STRONG)
                } else if light {
                    (t2, G_FAINT)
                } else {
                    (t2, G_RULE)
                };
                let mut y = c.y + p;
                while c.y + c.h - y >= p / 2 {
                    self.hrule(c.x, c.x + c.w, y, t, g, 0, c);
                    y += p;
                }
                // its margin: its own double line on a page-wide region, or one line asked for
                if margin || (own_margin && c.w >= self.px(8000)) {
                    let x = margin_x(c.x, 0);
                    self.vrule(x, c.y, c.y + c.h, t2, G_MARGIN, 0, c);
                    if own_margin {
                        let gap = crate::paper::thick(7.0, self.dpi);
                        self.vrule(x + gap, c.y, c.y + c.h, t2, G_MARGIN, 0, c);
                    }
                }
            }
            Native::Grid => {
                let (nx, ny) = (c.w / p, c.h / p);
                if nx == 0 || ny == 0 {
                    return;
                }
                let (x0, y0) = (c.x + (c.w - nx * p) / 2, c.y + (c.h - ny * p) / 2);
                let (thin, fifth) = if strong {
                    (G_LABEL, G_HEAD)
                } else if light {
                    (G_FAINT, G_RULE)
                } else {
                    (G_FAINT, G_LABEL)
                };
                for five in [false, true] {
                    let (t, g) = if five { (t3, fifth) } else { (t2, thin) };
                    for i in 0..=nx {
                        if (i % 5 == 0) == five {
                            self.vrule(x0 + i * p, y0, y0 + ny * p, t, g, 0, c);
                        }
                    }
                    for j in 0..=ny {
                        if (j % 5 == 0) == five {
                            self.hrule(x0, x0 + nx * p, y0 + j * p, t, g, 0, c);
                        }
                    }
                }
                if margin {
                    self.vrule(margin_x(x0, p), y0, y0 + ny * p, t2, G_MARGIN, 0, c);
                }
            }
            Native::Dots | Native::Cross => {
                let (nx, ny) = (c.w / p, c.h / p);
                let (x0, y0) = (c.x + (c.w - nx * p) / 2, c.y + (c.h - ny * p) / 2);
                for j in 0..ny {
                    for i in 0..nx {
                        let (cx, cy) = (x0 + i * p + p / 2, y0 + j * p + p / 2);
                        if nk == Native::Dots {
                            // the Dot grid's dots: 2.4 px across at 300 dpi
                            let r = (2.4 * self.dpi / 300.0).round().max(1.0) as i32 + strong as i32;
                            let g = if strong {
                                G_INK
                            } else if light {
                                G_LABEL
                            } else {
                                G_HEAD
                            };
                            self.put(LytPrim::Circle { cx, cy, r, w: r, gray: g });
                        } else {
                            // the Cross grid's crosses: arms of 0.9 mm
                            let (t, g) = if strong {
                                (t3, G_HEAD)
                            } else if light {
                                (t2, G_FAINT)
                            } else {
                                (t2, G_LABEL)
                            };
                            let arm = self.px(90).max(t);
                            self.put(LytPrim::Line { x0: cx - arm, y0: cy - t / 2, x1: cx + arm, y1: cy - t / 2, w: t, gray: g, dash: 0 });
                            self.put(LytPrim::Line { x0: cx - t / 2, y0: cy - arm, x1: cx - t / 2, y1: cy + arm, w: t, gray: g, dash: 0 });
                        }
                    }
                }
                if margin && nx > 0 && ny > 0 {
                    self.vrule(margin_x(x0, p), y0, y0 + ny * p, t2, G_MARGIN, 0, c);
                }
            }
            Native::Seyes => {
                // whole 8 mm squares of four 2 mm lines each
                let step = (p / 4).max(1);
                let sq = step * 4;
                let (nx, ny) = (c.w / sq, c.h / sq);
                if nx == 0 || ny == 0 {
                    return;
                }
                let (x0, y0) = (c.x + (c.w - nx * sq) / 2, c.y + (c.h - ny * sq) / 2);
                let (cols, lines) = if light { (G_FAINT, G_RULE) } else { (G_RULE, G_STRONG) };
                for k in 0..=ny * 4 {
                    if k % 4 != 0 {
                        self.hrule(x0, x0 + nx * sq, y0 + k * step, t2, G_FAINT, 0, c);
                    }
                }
                for i in 0..=nx {
                    self.vrule(x0 + i * sq, y0, y0 + ny * sq, t2, cols, 0, c);
                }
                for k in 0..=ny {
                    self.hrule(x0, x0 + nx * sq, y0 + k * sq, t3, lines, 0, c);
                }
                if margin {
                    self.vrule(margin_x(x0, sq), y0, y0 + ny * sq, t3, G_MARGIN, 0, c);
                }
            }
        }
    }

    // ---- heading: a date or a title, a line to write on, arrows to the day, week or month beside ----

    fn heading(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef, bv: &LytVars) {
        let c = b.content;
        let cap = match bp(n, def, "size") {
            "s" => CAP_S,
            "l" => CAP_L,
            _ => CAP_M,
        };
        let date = b.date;
        let mut area = c;
        // the arrows: '<' and '>' in 8 mm cells at the ends, to the page's unit before and after (a dated page's: an
        // undated one has none to go to); the heading's own area between them links to its date's week, month or year
        // (slots in reading order: '<', the heading, '>')
        let cell = self.px(800);
        let arrows = bpon(n, def, "arrows") && c.w >= 3 * cell && date.is_some();
        let l = Rect { x: c.x, y: c.y, w: cell, h: c.h };
        let r = Rect { x: c.x + c.w - cell, y: c.y, w: cell, h: c.h };
        if arrows {
            area = Rect { x: c.x + cell, y: c.y, w: c.w - 2 * cell, h: c.h };
            self.text(l, "<", FontFace::FixedBold, cap, CAP_S, G_HEAD, 1);
            self.text(r, ">", FontFace::FixedBold, cap, CAP_S, G_HEAD, 1);
        }
        if let (Some(d), Mode::Links) = (date, self.mode) {
            let (prev, next) = match self.vars.get("unit").unwrap_or("day") {
                "week" => (t_week(civil_add_days(d, -7), self.ws), t_week(civil_add_days(d, 7), self.ws)),
                "month" => {
                    let (py, pm) = civil_add_months(d.y, d.m, -1);
                    let (ny, nm) = civil_add_months(d.y, d.m, 1);
                    (t_month(py, pm), t_month(ny, nm))
                }
                "year" => (t_year((d.y - 1).max(CAL_YEAR_MIN)), t_year((d.y + 1).min(CAL_YEAR_MAX))),
                _ => (t_day(civil_add_days(d, -1)), t_day(civil_add_days(d, 1))),
            };
            if arrows {
                self.link(l, prev);
            }
            match bp(n, def, "link") {
                "week" => self.link(area, t_week(d, self.ws)),
                "month" => self.link(area, t_month(d.y, d.m)),
                "year" => self.link(area, t_year(d.y)),
                _ => {}
            }
            if arrows {
                self.link(r, next);
            }
        }
        if !self.drawing() {
            return;
        }
        // (trimmed: an undated page's "{date} {week}" prints nothing, not a lone space)
        let text = lyt_expand(self.doc, bv, bp(n, def, "text")).trim().to_string();
        let align = match bp(n, def, "align") {
            "center" => 1,
            "right" => 2,
            _ => 0,
        };
        let pad = self.px(100);
        let inner = Rect { x: area.x + pad, y: area.y, w: (area.w - 2 * pad).max(0), h: area.h };
        let (tx, tw) = self.text(inner, &text, FontFace::FixedBold, cap, CAP_S, G_HEAD, align);
        let rule = bpon(n, def, "rule");
        let rule_t = if rule { self.t3 } else { 0 };
        // a line to write on (asked for, or what an undated date heading prints), on the capitals' baseline
        if bpon(n, def, "line") || tw == 0 {
            let capx = self.px(cap).min(inner.h);
            let base = inner.y + (inner.h + capx) / 2 + self.px(60);
            let below = Rect { x: inner.x, y: inner.y, w: inner.w, h: (inner.h - rule_t).max(0) };
            let gap = self.px(200);
            let spans: Vec<(i32, i32)> = if tw == 0 {
                vec![(inner.x, inner.x + inner.w)]
            } else {
                match align {
                    1 => vec![(inner.x, tx - gap), (tx + tw + gap, inner.x + inner.w)],
                    2 => vec![(inner.x, tx - gap)],
                    _ => vec![(tx + tw + gap, inner.x + inner.w)],
                }
            };
            for (x0, x1) in spans {
                if x1 - x0 >= self.px(300) {
                    self.hrule(x0, x1, base, self.t2, G_RULE, 0, below);
                }
            }
        }
        if rule {
            self.hrule(c.x, c.x + c.w, c.y + c.h - self.t3, self.t3, G_STRONG, 0, c);
        }
    }

    // ---- checklist: rows to tick, in one or two columns ----

    fn checklist(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        if !self.drawing() {
            return;
        }
        let c = b.content;
        let cols = bpi(n, def, "cols").clamp(1, 2) as usize;
        let gap = if cols == 2 { self.px(400) } else { 0 };
        let widths = tile(c.w - gap * (cols as i32 - 1), cols);
        let ys = check_rows(c.y, c.h, self.px(bpi(n, def, "pitch")), bpi(n, def, "rows") as i32, self.px(500));
        let nrows = ys.len() as i32 - 1;
        let num = bpon(n, def, "num");
        let boxk = bp(n, def, "box");
        let numw = if num { (mono_w(self.px(CAP_S), 2) + self.px(150)).max(self.px(450)) } else { 0 };
        let side = self.px(380);
        let mut x = c.x;
        for (col, &w) in widths.iter().enumerate() {
            let cr = Rect { x, y: c.y, w, h: c.h };
            for k in 0..nrows {
                let (top, pitch) = (ys[k as usize], ys[k as usize + 1] - ys[k as usize]);
                let row = Rect { x: cr.x, y: top, w: cr.w, h: pitch };
                // the rule under the row
                self.hrule(row.x, row.x + row.w, row.y + pitch - self.t2 + self.t2 / 2, self.t2, G_RULE, 0, row);
                let mut at = row.x + self.px(100);
                let free = Rect { x: row.x, y: row.y, w: row.w, h: pitch - self.t2 };
                if num {
                    let label = (col as i32 * nrows + k + 1).to_string();
                    let r = Rect { x: at, y: free.y, w: numw - self.px(150), h: free.h };
                    self.text(r, &label, FontFace::Fixed, CAP_S, CAP_S, G_LABEL, 2);
                    at += numw;
                }
                if boxk != "none" && at + side <= row.x + row.w {
                    let by = free.y + (free.h - side) / 2;
                    if boxk == "round" {
                        self.put(LytPrim::Circle { cx: at + side / 2, cy: by + side / 2, r: side / 2, w: self.t2, gray: G_STRONG });
                    } else {
                        self.put(LytPrim::Frame { r: Rect { x: at, y: by, w: side, h: side }, w: self.t2, gray: G_STRONG });
                    }
                }
            }
            x += w + gap;
        }
    }

    // ---- schedule: the hours of a day ----

    fn schedule(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        if !self.drawing() {
            return;
        }
        let c = b.content;
        let from = bpi(n, def, "from").clamp(0, 23) as i32;
        let mut to = bpi(n, def, "to").clamp(1, 24) as i32;
        if to <= from {
            to = (from + 1).min(24);
        }
        let hours = to - from;
        // Rows never under 5 mm: 15 minutes falls back to 30, 30 to 60; still under 5 mm an hour, every other hour
        // is labelled.
        let min = self.px(500);
        let mut step = bpi(n, def, "step") as i32;
        while step < 60 && c.h / (hours * 60 / step) < min {
            step *= 2;
        }
        let rows = hours * 60 / step;
        let sub = 60 / step;
        let pitch = c.h / rows;
        if pitch <= 0 {
            return;
        }
        // (the rows tile the region: its first and last hour lines on its edges)
        let ys = edges(c.y, c.h, rows);
        let every_other = step == 60 && pitch < min;
        let right = (bp(n, def, "labels") == "right") != (self.doc.head("mirror") == Some("1"));
        // its labels' column: 9 mm, a third of a narrow region, and always its widest label's width if half the
        // region allows ("12p", "23")
        let pad = self.px(50);
        let twelve = bp(n, def, "clock") == "12";
        let widest = mono_w(self.px(CAP_S), if twelve { 3 } else { 2 }) + 2 * pad;
        let lw = self.px(900).min(c.w / 3).max(widest.min(c.w / 2));
        let labels = if right { Rect { x: c.x + c.w - lw, y: c.y, w: lw, h: c.h } } else { Rect { x: c.x, y: c.y, w: lw, h: c.h } };
        let write = if right { Rect { x: c.x, y: c.y, w: c.w - lw, h: c.h } } else { Rect { x: c.x + lw, y: c.y, w: c.w - lw, h: c.h } };
        for h in 0..=hours {
            let y = ys[(h * sub) as usize];
            self.hrule(c.x, c.x + c.w, y, self.t2, G_RULE, 0, c);
            if h == hours {
                break;
            }
            for s in 1..sub {
                self.hrule(write.x, write.x + write.w, ys[(h * sub + s) as usize], self.t2, G_FAINT, self.t2, c);
            }
            if every_other && h % 2 == 1 {
                continue;
            }
            let hr = from + h;
            let label = if twelve {
                let h12 = if hr % 12 == 0 { 12 } else { hr % 12 };
                format!("{h12}{}", if hr % 24 < 12 { "a" } else { "p" })
            } else {
                hr.to_string()
            };
            // its label at the top of its hour, at most 7 mm down (every other hour: in its own row, clear of the next
            // hour's line)
            let end = ys[((h + 1) * sub) as usize];
            let r = Rect { x: labels.x + pad, y: y + self.t2, w: labels.w - 2 * pad, h: (end - y).min(self.px(700)) - self.t2 };
            self.text(r, &label, FontFace::Fixed, CAP_S, CAP_S, G_LABEL, if right { 0 } else { 2 });
        }
        // the labels' column apart from the hours
        let x = if right { write.x + write.w } else { write.x };
        self.vrule(x, c.y, c.y + c.h, self.t2, G_RULE, 0, c);
    }

    // ---- month: a month's calendar ----

    // The month block's parts: its month, title strip, weekday header, grid of rows x 7 columns, week numbers.
    fn month_plan(&self, b: &LytBox, n: &LytNode, def: &LytBlockDef) -> MonthPlan {
        let c = b.content;
        let ym = b.date.map(|d| civil_add_months(d.y, d.m, bpi(n, def, "offset").clamp(-1, 1) as i32));
        let first = ym.map(|(y, m)| CivilDate { y, m, d: 1 });
        let start = first.map(|f| civil_week_start(f, self.ws));
        let rows = match (ym, start) {
            (Some((y, m)), Some(s)) => {
                let last = CivilDate { y, m, d: civil_days_in_month(y, m) };
                ((civil_days(last) - civil_days(s)) / 7 + 1) as i32
            }
            _ => 6,
        };
        let title_h = if bpon(n, def, "title") { self.px(700).min(c.h / 5) } else { 0 };
        let head_h = self.px(500).min(c.h / 8);
        let wn_w = if bpon(n, def, "weeknum") { self.px(600).min(c.w / 8) } else { 0 };
        // (the weeks and the days tile the region below the title and the weekdays, beside the week numbers)
        let gy = c.y + title_h + head_h;
        let xs = edges(c.x + wn_w, c.w - wn_w, 7);
        let ys = edges(gy, c.y + c.h - gy, rows);
        MonthPlan { ym, start, rows, title: Rect { x: c.x, y: c.y, w: c.w, h: title_h }, wn: Rect { x: c.x, y: gy, w: wn_w, h: c.y + c.h - gy }, xs, ys, head_h }
    }

    fn month(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        let mp = self.month_plan(b, n, def);
        let link = bpon(n, def, "link");
        let cell = |row: i32, col: i32| {
            let (x, y) = (mp.xs[col as usize], mp.ys[row as usize]);
            Rect { x, y, w: mp.xs[col as usize + 1] - x, h: mp.ys[row as usize + 1] - y }
        };
        let grid = Rect { x: mp.xs[0], y: mp.ys[0], w: mp.xs[7] - mp.xs[0], h: mp.ys[mp.rows as usize] - mp.ys[0] };
        // the title: the month's name and year (a line to write it on when undated)
        if mp.title.h > 0 {
            match mp.ym {
                Some((y, m)) => {
                    if link {
                        self.link(mp.title, t_month(y, m));
                    }
                    let name = format!("{} {y}", month_name(self.doc, "{month}", m));
                    self.text(mp.title, &name, FontFace::FixedBold, CAP_M, CAP_S, G_HEAD, 1);
                }
                None => {
                    let t = mp.title;
                    let base = t.y + (t.h + self.px(CAP_M).min(t.h)) / 2;
                    let w = t.w / 2;
                    self.hrule(t.x + (t.w - w) / 2, t.x + (t.w + w) / 2, base, self.t2, G_RULE, 0, t);
                }
            }
        }
        if grid.w < 7 || grid.h < mp.rows {
            return;
        }
        // the weekdays over the columns, from the week's first day
        if self.drawing() {
            for col in 0..7 {
                let wd = ((self.ws as i32 + col) % 7) as u8;
                let x = mp.xs[col as usize];
                let r = Rect { x, y: grid.y - mp.head_h, w: mp.xs[col as usize + 1] - x, h: mp.head_h };
                let name = weekday_name(self.doc, "{w1}", wd);
                self.text(r, &name, FontFace::Fixed, CAP_S, CAP_S, G_LABEL, 1);
            }
        }
        // the grid
        for &y in &mp.ys {
            self.hrule(grid.x, grid.x + grid.w, y, self.t2, G_RULE, 0, grid);
        }
        for &x in &mp.xs {
            self.vrule(x, grid.y, grid.y + grid.h, self.t2, G_RULE, 0, grid);
        }
        let (Some((y, m)), Some(start)) = (mp.ym, mp.start) else { return };
        // the days' numbers, top left in their cells (the weekend's bold); each day's cell links to its page
        let inset = self.px(80);
        for d in 1..=civil_days_in_month(y, m) {
            let day = CivilDate { y, m, d };
            let at = (civil_days(day) - civil_days(start)) as i32;
            let r = cell(at / 7, at % 7);
            if link {
                self.link(r, t_day(day));
            }
            let weekend = civil_weekday(day) >= 5;
            let line = (self.px(CAP_S) * TERM_LINE as i32 / TERM_CAP as i32).min(r.h - 2 * inset);
            let tr = Rect { x: r.x + self.t2 + inset, y: r.y + self.t2 + inset / 2, w: r.w - 2 * (self.t2 + inset), h: line };
            let (face, gray) = if weekend { (FontFace::FixedBold, G_HEAD) } else { (FontFace::Fixed, G_LABEL) };
            self.text(tr, &d.to_string(), face, CAP_S, CAP_S, gray, 0);
        }
        // the week numbers beside the rows; each links to its week's page
        if mp.wn.w > 0 {
            for row in 0..mp.rows {
                let wk = civil_add_days(start, 7 * row as i64);
                let (top, bottom) = (mp.ys[row as usize], mp.ys[row as usize + 1]);
                let r = Rect { x: mp.wn.x, y: top, w: mp.wn.w, h: bottom - top };
                if link {
                    self.link(r, t_week(wk, self.ws));
                }
                let num = civil_week_number(wk, self.ws).to_string();
                self.text(r, &num, FontFace::Fixed, CAP_S, CAP_S, G_LABEL, 1);
            }
        }
    }

    // ---- tracker: habits by day ----

    fn tracker(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        if !self.drawing() {
            return;
        }
        let c = b.content;
        let date = b.date;
        let kind = bp(n, def, "cols");
        let cols = match kind {
            "week" => 7,
            "count" => bpi(n, def, "count").clamp(1, 31) as i32,
            _ => date.map_or(31, |d| civil_days_in_month(d.y, d.m) as i32),
        };
        let nw = self.px(bpi(n, def, "names")).min(c.w / 2);
        let head_h = self.px(500).min(c.h / 6);
        // its rows (fewer when they would be under 5 mm) and columns tile the region below the heads, beside the names
        let gy = c.y + head_h;
        let want = bpi(n, def, "rows").clamp(1, 40) as i32;
        let (rows, _, _) = rows_in(c.y + c.h - gy, (c.y + c.h - gy) / want, want, self.px(500));
        if rows <= 0 || c.w - nw < cols {
            return;
        }
        let xs = edges(c.x + nw, c.w - nw, cols);
        let ys = edges(gy, c.y + c.h - gy, rows);
        let grid = Rect { x: xs[0], y: gy, w: xs[cols as usize] - xs[0], h: ys[rows as usize] - gy };
        let cell = |row: i32, col: i32| {
            let (x, y) = (xs[col as usize], ys[row as usize]);
            Rect { x, y, w: xs[col as usize + 1] - x, h: ys[row as usize + 1] - y }
        };
        // the columns' heads: the days' numbers (the weekend's bold), the weekdays, or 1 to the count
        for col in 0..cols {
            let x = xs[col as usize];
            let r = Rect { x, y: c.y, w: xs[col as usize + 1] - x, h: head_h };
            let (label, weekend) = match kind {
                "week" => {
                    let wd = ((self.ws as i32 + col) % 7) as u8;
                    (weekday_name(self.doc, "{w1}", wd), wd >= 5)
                }
                "count" => ((col + 1).to_string(), false),
                _ => {
                    let we = date.is_some_and(|d| civil_weekday(CivilDate { y: d.y, m: d.m, d: col as u8 + 1 }) >= 5);
                    ((col + 1).to_string(), we)
                }
            };
            let (face, gray) = if weekend { (FontFace::FixedBold, G_HEAD) } else { (FontFace::Fixed, G_LABEL) };
            self.text(r, &label, face, CAP_S, CAP_S, gray, 1);
        }
        // the habits' names: a line under each row
        let names = Rect { x: c.x, y: gy, w: grid.x - c.x, h: grid.h };
        for &y in &ys[1..] {
            self.hrule(names.x, names.x + names.w - self.px(100), y, self.t2, G_RULE, 0, names);
        }
        if bp(n, def, "mark") == "circle" {
            for row in 0..rows {
                for col in 0..cols {
                    let r = cell(row, col);
                    let rad = ((r.w.min(r.h) / 2) - self.px(80)).max(self.t2);
                    self.put(LytPrim::Circle { cx: r.x + r.w / 2, cy: r.y + r.h / 2, r: rad, w: self.t2, gray: G_FAINT });
                }
            }
            return;
        }
        for &y in &ys {
            self.hrule(grid.x, grid.x + grid.w, y, self.t2, G_FAINT, 0, grid);
        }
        // every week's first day (dated days), else every 7th column, set off strong
        let ws = self.ws;
        let week = |col: i32| match (kind, date) {
            ("days", Some(d)) => col > 0 && col < cols && civil_weekday(CivilDate { y: d.y, m: d.m, d: col as u8 + 1 }) == ws,
            _ => col > 0 && col < cols && col % 7 == 0,
        };
        for pass in [false, true] {
            for col in 0..=cols {
                if week(col) == pass {
                    let g = if pass { G_STRONG } else { G_FAINT };
                    self.vrule(xs[col as usize], grid.y, grid.y + grid.h, self.t2, g, 0, grid);
                }
            }
        }
    }

    // ---- tabs: a planner's months (or the date's year, month and week) along the region ----

    fn tabs_plan(&self, b: &LytBox, n: &LytNode, def: &LytBlockDef) -> Vec<Tab> {
        let c = b.content;
        if rect_is_empty(c) {
            return Vec::new();
        }
        let doc = self.doc;
        let vars = self.vars;
        let date = b.date;
        let unit = vars.get("unit").unwrap_or("");
        let mut tabs: Vec<Tab> = Vec::new();
        let tab = |label: String, short: String, target: Option<String>, active: bool, extra: bool| Tab { r: RECT_EMPTY, label, short, target, active, extra };
        if bp(n, def, "items") == "path" {
            match date {
                Some(d) => {
                    let ws = civil_week_start(d, self.ws);
                    let wv = {
                        let mut v = LytVars::default();
                        v.set("date", &civil_text(d));
                        v
                    };
                    tabs.push(tab(d.y.to_string(), format!("{:02}", d.y % 100), Some(t_year(d.y)), unit == "year", false));
                    tabs.push(tab(month_name(doc, "{month}", d.m), month_name(doc, "{mon}", d.m), Some(t_month(d.y, d.m)), unit == "month", false));
                    tabs.push(tab(lyt_format(doc, &wv, "fmt.week"), civil_week_number(ws, self.ws).to_string(), Some(t_week(d, self.ws)), unit == "week", false));
                }
                None => {
                    for _ in 0..3 {
                        tabs.push(tab(String::new(), String::new(), None, false, false));
                    }
                }
            }
        } else {
            let span = vars.get("start").and_then(civil_parse_month);
            let months = vars.get("months").and_then(|m| m.parse::<i32>().ok()).filter(|m| (1..=12).contains(m)).unwrap_or(12);
            let (year, m0) = match (span, date) {
                (Some((y, m)), _) => (Some(y), m),
                (None, Some(d)) => (Some(d.y), 1),
                _ => (None, 1),
            };
            // (the Index and Year tabs' own words, index.text and year.text (#527), their tokens filled in from the
            // box's bindings: "{year}" prints the page's year)
            let bv = lyt_box_vars(doc, vars, b);
            let own = |key: &str| lyt_expand(doc, &bv, n.param(key).map(str::trim).unwrap_or("")).trim().to_string();
            if bpon(n, def, "index") {
                let mut name = own("index.text");
                if name.is_empty() {
                    name = lyt_tab_word(doc, 0, "index");
                }
                let short = name.chars().take(1).collect();
                tabs.push(tab(name, short, Some("index".to_string()), unit == "index", true));
            }
            if bpon(n, def, "year") {
                let word = own("year.text");
                let (label, short, target) = match year {
                    Some(y) if word.is_empty() => (y.to_string(), format!("{:02}", y % 100), Some(t_year(y))),
                    Some(y) => {
                        let s = word.chars().take(2).collect();
                        (word, s, Some(t_year(y)))
                    }
                    None => {
                        let w = if word.is_empty() { lyt_tab_word(doc, 0, "year") } else { word };
                        let s = w.chars().take(1).collect();
                        (w, s, None)
                    }
                };
                tabs.push(tab(label, short, target, unit == "year", true));
            }
            let dated_unit = !matches!(unit, "index" | "year" | "notes");
            for k in 0..months {
                let (y, m) = civil_add_months(year.unwrap_or(2000), m0, k);
                let active = dated_unit && year.is_some() && date.is_some_and(|d| d.y == y && d.m == m);
                tabs.push(tab(month_name(doc, "{mon}", m), m.to_string(), year.map(|_| t_month(y, m)), active, false));
            }
        }
        // Tabs of 8 mm at least: shorter, the short labels; under 7 mm, the index and year tabs go first.
        let vertical = c.h > c.w;
        let len = if vertical { c.h } else { c.w };
        if !tabs.is_empty() && len / (tabs.len() as i32) < self.px(700) && tabs.iter().any(|t| t.extra) {
            tabs.retain(|t| !t.extra);
        }
        if tabs.is_empty() {
            return tabs;
        }
        let short = len / (tabs.len() as i32) < self.px(800);
        let mut at = if vertical { c.y } else { c.x };
        let lens = tile(len, tabs.len());
        for (t, l) in tabs.iter_mut().zip(lens) {
            t.r = if vertical { Rect { x: c.x, y: at, w: c.w, h: l } } else { Rect { x: at, y: c.y, w: l, h: c.h } };
            at += l;
            if short {
                t.label = std::mem::take(&mut t.short);
            }
        }
        tabs
    }

    fn tabs(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        let tabs = self.tabs_plan(b, n, def);
        if self.mode == Mode::Links {
            for t in &tabs {
                if let Some(tg) = &t.target {
                    self.link(t.r, tg.clone());
                }
            }
            return;
        }
        let vertical = b.content.h > b.content.w;
        let pad = self.t2 + self.px(60);
        // the others first, each its frame (sharing its line with the one before), then the page's own, black
        for pass in [false, true] {
            for (i, t) in tabs.iter().enumerate() {
                if t.active != pass {
                    continue;
                }
                let inner = Rect { x: t.r.x + pad, y: t.r.y + pad, w: t.r.w - 2 * pad, h: t.r.h - 2 * pad };
                // (a label that does not fit at the smallest size: the short one)
                let label = if self.mode == Mode::Draw && !t.short.is_empty() && measure(FontFace::Fixed, self.px(CAP_S), &t.label) > inner.w {
                    t.short.as_str()
                } else {
                    t.label.as_str()
                };
                if pass {
                    self.put(LytPrim::Fill { r: t.r, gray: G_INK });
                    self.text(inner, label, FontFace::FixedBold, CAP_S, CAP_S, G_WHITE, 1);
                    continue;
                }
                let mut r = t.r;
                if i > 0 {
                    if vertical {
                        r.y -= self.t2;
                        r.h += self.t2;
                    } else {
                        r.x -= self.t2;
                        r.w += self.t2;
                    }
                }
                self.put(LytPrim::Frame { r, w: self.t2, gray: G_RULE });
                self.text(inner, label, FontFace::Fixed, CAP_S, CAP_S, G_LABEL, 1);
            }
        }
    }

    // ---- index: a planner's pages by name ----

    fn index(&mut self, b: &LytBox, n: &LytNode, def: &LytBlockDef) {
        let c = b.content;
        let rows = bpi(n, def, "rows").clamp(0, 60) as i32;
        let (count, pitch, off) = rows_in(c.h, self.px(800), rows, self.px(500));
        let pages = bpon(n, def, "pages");
        let pad = self.px(100);
        for k in 0..count {
            let row = Rect { x: c.x, y: c.y + off + k * pitch, w: c.w, h: pitch };
            let inner = Rect { x: row.x + pad, y: row.y, w: (row.w - 2 * pad).max(0), h: row.h };
            let base = row.y + (row.h + self.px(CAP_M).min(row.h)) / 2;
            let bound = self.vars.get(&format!("idx.{}", k + 1)).map(|v| {
                let mut it = v.splitn(3, '|');
                (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""))
            });
            let Some((label, target, page)) = bound else {
                // a line to write an entry on
                self.hrule(inner.x, inner.x + inner.w, base, self.t2, G_RULE, 0, row);
                continue;
            };
            self.link(row, target.to_string());
            if !self.drawing() {
                continue;
            }
            let numw = if pages && !page.is_empty() { self.px(1200).min(inner.w / 3) } else { 0 };
            let (lx, lw) = self.text(Rect { w: inner.w - numw, ..inner }, label, FontFace::Fixed, CAP_M, CAP_S, G_HEAD, 0);
            let mut end = inner.x + inner.w;
            if numw > 0 {
                let (px, _) = self.text(Rect { x: inner.x + inner.w - numw, w: numw, ..inner }, page, FontFace::Fixed, CAP_M, CAP_S, G_LABEL, 2);
                end = px;
            }
            // dot leaders from the name to its page (none with no number printed)
            let (x0, x1) = (lx + lw + self.px(150), end - self.px(150));
            if numw > 0 && x1 - x0 > 2 * self.t2 {
                self.hrule(x0, x1, base, self.t2, G_FAINT, self.t2, row);
            }
        }
    }

    // ---- the link slots, in reading order ----

    // Depth first from the root, a split's kids in order and a repeat's cells in order (as lyt_leaves reads them):
    // each block's slots as it draws them. A repeat that links its cells (link=1, each day, week or month) gives each
    // dated cell its page, unless the cell's own blocks link (theirs are the more precise).
    fn links_all(&mut self) {
        if !self.g.boxes.is_empty() {
            self.links_under(0);
        }
    }
    // The slots of box i's subtree, in reading order (a linked repeat's cells one by one: at most LYT_DEPTH_MAX deep).
    fn links_under(&mut self, i: usize) {
        let mut st = vec![i];
        while let Some(j) = st.pop() {
            let b = self.g.boxes[j];
            let doc = self.doc;
            let Some(n) = doc.node(b.node) else { continue };
            if rect_is_empty(b.rect) {
                continue;
            }
            if n.is_repeat() && lyt_param(doc, n.id, "link") == "1" && lyt_param(doc, n.id, "each") != "none" {
                let each = lyt_param(doc, n.id, "each");
                for k in self.kids[j].clone() {
                    let before = self.links.len();
                    self.links_under(k);
                    let cb = self.g.boxes[k];
                    if let (true, Some(d)) = (self.links.len() == before, cb.date) {
                        let t = match each {
                            "week" => t_week(d, self.ws),
                            "month" => t_month(d.y, d.m),
                            _ => t_day(d),
                        };
                        self.link(cb.rect, t);
                    }
                }
                continue;
            }
            if n.is_container() {
                st.extend(self.kids[j].iter().rev());
                continue;
            }
            if let Some(def) = lyt_block_of(n) {
                let bv = lyt_box_vars(doc, self.vars, &b);
                self.block(&b, n, def, &bv);
            }
        }
    }
}

struct MonthPlan {
    ym: Option<(i32, u8)>,
    start: Option<CivilDate>,
    rows: i32,
    title: Rect,
    /// the week numbers' column, beside the grid's rows
    wn: Rect,
    /// the grid's 8 column edges and rows + 1 row edges
    xs: Vec<i32>,
    ys: Vec<i32>,
    head_h: i32,
}

struct Tab {
    r: Rect,
    label: String,
    short: String,
    target: Option<String>,
    active: bool,
    /// the index or year tab (dropped first when tabs run short)
    extra: bool,
}

// A paper block's paper: its `kind` when it is a fixed paper or a custom music layout, else the default. (layout.rs
// reads a value of more than 9 digits as no number, which every custom music layout is, 0x40000000 and up: read here
// as the type means it, until lyt_param_valid takes them.)
fn paper_kind_of(n: &LytNode, def: &LytBlockDef) -> PaperKind {
    let ok = |k: PaperKind| k.0 < PAPER_COUNT as u32 || (paper_is_custom(k) && paper_is_known(k));
    let raw = n.param("kind").filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) && (v.len() == 1 || !v.starts_with('0')));
    match raw.and_then(|v| v.parse::<u32>().ok()).map(PaperKind) {
        Some(k) if ok(k) => k,
        _ => PaperKind(bp(n, def, "kind").parse::<u32>().unwrap_or(PAPER_DOTS.0)),
    }
}

fn dec(s: &str) -> i64 {
    s.parse::<i64>().unwrap_or(0)
}

// What drawing a paper as a page in a w x h region costs at most: its lines, dots and labels.
fn paper_cost(k: PaperKind, w: i32, h: i32, dpi: f32) -> LytCost {
    let mm = |v: f32| (v * dpi / 25.4).max(1.0);
    let (wf, hf) = (w.max(0) as f32, h.max(0) as f32);
    let n = |len: f32, pitch: f32| (len / mm(pitch)) as u32 + 2;
    let seg = |segments: u32| LytCost { segments, dots: 0, glyphs: 0 };
    match k {
        PAPER_NARROW | PAPER_MEDIUM | PAPER_WIDE | PAPER_NARROW_NM | PAPER_MEDIUM_NM | PAPER_WIDE_NM => seg(n(hf, 5.5) + 3),
        PAPER_CORNELL => LytCost { segments: n(hf, 7.1) + 6, dots: 0, glyphs: 20 },
        PAPER_GRID => seg(n(wf, 5.0) + n(hf, 5.0)),
        PAPER_RETICLE => seg(2 * n(wf, 5.0) * n(hf, 5.0)),
        PAPER_SEYES => seg(n(hf, 2.0) + n(wf, 8.0) + 2),
        PAPER_DOTS => LytCost { segments: 0, dots: n(wf, 5.0) * n(hf, 5.0), glyphs: 0 },
        PAPER_ISO => seg(n(wf, 4.33) + 2 * n(hf + wf * 0.58, 5.0)),
        PAPER_HEX => seg(3 * n(wf, 6.0) * n(hf, 6.93)),
        PAPER_BLANK => LytCost::default(),
        // the staves and tabs: at most 12 systems of 6 parts of 6 lines, their bars, braces and labels
        _ => LytCost { segments: 600, dots: 0, glyphs: 220 },
    }
}

// ---- the list, its cache and its cost ----

/// A layout's drawing for one page size: its primitives (the page's background and its knockouts first, then the
/// embedded papers, so each region's paper is under everything drawn over it), or None when refused (newer, or past
/// LYT_COST_MAX).
type Drawn = Option<Vec<LytPrim>>;

fn over(c: LytCost) -> bool {
    c.segments > LYT_COST_MAX.segments || c.dots > LYT_COST_MAX.dots || c.glyphs > LYT_COST_MAX.glyphs
}

fn build(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Drawn {
    if lyt_newer(doc) {
        return None;
    }
    let mut lay = Lay::new(doc, vars, w, h, dpi);
    lay.mode = Mode::Count;
    lay.draw_all();
    if over(lay.cost) {
        return None;
    }
    lay.mode = Mode::Draw;
    lay.draw_all();
    let mut out = std::mem::take(&mut lay.back);
    out.append(&mut lay.papers);
    out.append(&mut lay.prims);
    Some(out)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ListKey {
    doc: u64,
    vars: u64,
    w: i32,
    h: i32,
    dpi: u32,
}
/// (kind, w, h, dpi bits) of a paper drawn as a page of a region's size
type ScratchKey = (u32, i32, i32, u32);
const LISTS_KEPT: usize = 4;
const SCRATCH_KEPT: usize = 2;

thread_local! {
    // The last layouts drawn (most recent last): an erase stroke draws the page's paper again many times a second.
    static LISTS: RefCell<Vec<(ListKey, Rc<Drawn>)>> = const { RefCell::new(Vec::new()) };
    // The dots, isometric and hexagon papers drawn as pages of a region's size (most recent last).
    static SCRATCH: RefCell<Vec<(ScratchKey, Rc<Canvas>)>> = const { RefCell::new(Vec::new()) };
}

fn fnv64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

fn drawn(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Rc<Drawn> {
    let key = ListKey { doc: lyt_key(doc), vars: fnv64(lyt_vars_write(vars).as_bytes()), w, h, dpi: dpi.to_bits() };
    let hit = LISTS.with(|l| {
        let mut l = l.borrow_mut();
        let i = l.iter().position(|(k, _)| *k == key)?;
        let e = l.remove(i);
        let d = e.1.clone();
        l.push(e);
        Some(d)
    });
    if let Some(d) = hit {
        return d;
    }
    let d = Rc::new(build(doc, vars, w, h, dpi));
    LISTS.with(|l| {
        let mut l = l.borrow_mut();
        if l.len() >= LISTS_KEPT {
            l.remove(0);
        }
        l.push((key, d.clone()));
    });
    d
}

// ---- pixels ----

/// The rect a primitive's pixels are in (a circle's anti-aliased edge and a text's glyphs included).
#[doc(hidden)]
pub fn lyt_prim_rect(p: &LytPrim) -> Rect {
    match *p {
        LytPrim::Line { x0, y0, x1, y1, w, .. } => {
            if y0 == y1 {
                Rect { x: x0.min(x1), y: y0, w: (x1 - x0).abs(), h: w }
            } else {
                Rect { x: x0, y: y0.min(y1), w, h: (y1 - y0).abs() }
            }
        }
        LytPrim::Frame { r, .. } | LytPrim::Fill { r, .. } | LytPrim::Text { r, .. } | LytPrim::Paper { r, .. } | LytPrim::Back { r, .. } => r,
        LytPrim::Circle { cx, cy, r, .. } => Rect { x: cx - r - 1, y: cy - r - 1, w: 2 * r + 2, h: 2 * r + 2 },
    }
}

fn blend(p: &mut u8, gray: u8, a: f32) {
    if a <= 0.0 {
        return;
    }
    if a >= 1.0 {
        *p = gray;
        return;
    }
    *p = (fmla((gray as i32 - *p as i32) as f32, a, *p as f32) + 0.5) as u8;
}

fn raster_line(c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, w: i32, gray: u8, dash: i32) {
    let r = lyt_prim_rect(&LytPrim::Line { x0, y0, x1, y1, w, gray, dash: 0 });
    if dash <= 0 {
        canvas_fill(c, r, gray);
        return;
    }
    let horizontal = y0 == y1;
    let (start, end) = if horizontal { (r.x, r.x + r.w) } else { (r.y, r.y + r.h) };
    let (lo, hi) = if horizontal { (c.clip.x, c.clip.x + c.clip.w) } else { (c.clip.y, c.clip.y + c.clip.h) };
    // (from the first dash that can reach the clip: the dashes are counted from the line's start, whatever it)
    let period = 2 * dash;
    let mut at = start + ((lo - start).max(0) / period) * period;
    while at < end.min(hi) {
        let len = dash.min(end - at);
        let d = if horizontal { Rect { x: at, y: r.y, w: len, h: r.h } } else { Rect { x: r.x, y: at, w: r.w, h: len } };
        canvas_fill(c, d, gray);
        at += period;
    }
}

fn raster_circle(c: &mut Canvas, cx: i32, cy: i32, r: i32, w: i32, gray: u8) {
    let b = rect_intersect(Rect { x: cx - r - 1, y: cy - r - 1, w: 2 * r + 2, h: 2 * r + 2 }, c.clip);
    let (ro, ri) = (r as f32, (r - w).max(0) as f32);
    for y in b.y..b.y + b.h {
        let dy = y as f32 + 0.5 - cy as f32;
        for x in b.x..b.x + b.w {
            let dx = x as f32 + 0.5 - cx as f32;
            let d = fmla(dx, dx, dy * dy).sqrt();
            let sd = if ri > 0.0 { (d - ro).max(ri - d) } else { d - ro };
            let a = (0.5 - sd).clamp(0.0, 1.0);
            if a > 0.0 {
                blend(&mut c.px[(y * c.stride + x) as usize], gray, a);
            }
        }
    }
}

// A paper as a page in r (DESIGN 2.3, `fit=page`): the papers of rulings through a view at zoom 1 (each line on the
// page's whole pixels, as paper_render draws it on a page of r's size), the others drawn once on a canvas of r's
// size and copied.
fn raster_paper(c: &mut Canvas, kind: PaperKind, r: Rect, dpi: f32) {
    let clip = rect_intersect(c.clip, r);
    if rect_is_empty(clip) {
        return;
    }
    let view = PaperView { zoom: 1.0, ox: -r.x as f32, oy: -r.y as f32, foot: r };
    if paper_render_view(c, kind, r.w, r.h, dpi, view, clip) {
        return;
    }
    let key = (kind.0, r.w, r.h, dpi.to_bits());
    let found = SCRATCH.with(|s| {
        let mut s = s.borrow_mut();
        let i = s.iter().position(|(k, _)| *k == key)?;
        let e = s.remove(i);
        let cv = e.1.clone();
        s.push(e);
        Some(cv)
    });
    let page = match found {
        Some(p) => p,
        None => {
            // (drawn outside the cache's borrow: paper_render reads the pens, work_pump)
            let mut p = Canvas::default();
            if canvas_init(&mut p, r.w, r.h) != 0 {
                return;
            }
            paper_render(&mut p, kind, Rect { x: 0, y: 0, w: r.w, h: r.h }, dpi);
            let p = Rc::new(p);
            SCRATCH.with(|s| {
                let mut s = s.borrow_mut();
                if s.len() >= SCRATCH_KEPT {
                    s.remove(0);
                }
                s.push((key, p.clone()));
            });
            p
        }
    };
    let saved = c.clip;
    c.clip = clip;
    canvas_blit(c, &page, Rect { x: 0, y: 0, w: r.w, h: r.h }, r.x, r.y);
    c.clip = saved;
}

// The page's background paper over r, as a w x h page's own paper (the canvas's origin is the page's): the papers of
// rulings through a view at zoom 1 over the whole page, the others (dots, isometric, hexagon) by paper_render
// straight into the canvas when it is the page's size (as page_paper_render draws a page of them), else through a
// page-sized scratch canvas (raster_paper's, cached). The phase is the page's either way.
fn raster_back(c: &mut Canvas, kind: PaperKind, r: Rect, w: i32, h: i32, dpi: f32) {
    let clip = rect_intersect(c.clip, r);
    if rect_is_empty(clip) {
        return;
    }
    let page = Rect { x: 0, y: 0, w, h };
    let view = PaperView { zoom: 1.0, ox: 0.0, oy: 0.0, foot: page };
    if paper_render_view(c, kind, w, h, dpi, view, clip) {
        return;
    }
    if c.w == w && c.h == h {
        paper_render(c, kind, clip, dpi);
    } else {
        // (a canvas of another size: the page's paper drawn on its own and copied over r)
        let saved = c.clip;
        c.clip = clip;
        raster_paper(c, kind, page, dpi);
        c.clip = saved;
    }
}

// The list over c's clip, in its order.
fn raster(c: &mut Canvas, list: &[LytPrim], w: i32, h: i32, dpi: f32) {
    let clip = c.clip;
    for p in list {
        let pr = lyt_prim_rect(p);
        if !rect_overlaps(pr, clip) {
            continue;
        }
        match p {
            &LytPrim::Line { x0, y0, x1, y1, w, gray, dash } => raster_line(c, x0, y0, x1, y1, w, gray, dash),
            &LytPrim::Frame { r, w, gray } => canvas_rect_outline(c, r, w, gray),
            &LytPrim::Fill { r, gray } => canvas_fill(c, r, gray),
            &LytPrim::Circle { cx, cy, r, w, gray } => raster_circle(c, cx, cy, r, w, gray),
            LytPrim::Text { r, face, cap_px, gray, text } => {
                let (r, cap) = (*r, *cap_px);
                c.clip = rect_intersect(r, clip);
                font_draw(c, *face, font_px(cap), r.x, r.y + (r.h + cap) / 2, text, *gray);
                c.clip = clip;
            }
            &LytPrim::Paper { r, kind } => raster_paper(c, kind, r, dpi),
            &LytPrim::Back { r, kind } => raster_back(c, kind, r, w, h, dpi),
        }
    }
}

// White over region, within the canvas's clip.
fn white(c: &mut Canvas, region: Rect) {
    let saved = c.clip;
    canvas_set_clip(c, rect_intersect(region, saved));
    if !rect_is_empty(c.clip) {
        let clip = c.clip;
        canvas_fill(c, clip, 255);
    }
    c.clip = saved;
}

/// doc for a w x h page over region: pure in (doc, vars, w, h, dpi, pixel); false (white) when refused
pub fn lyt_render(c: &mut Canvas, doc: &LytDoc, vars: &LytVars, w: i32, h: i32, region: Rect, dpi: f32) -> bool {
    let d = drawn(doc, vars, w, h, dpi);
    let saved = c.clip;
    canvas_set_clip(c, rect_intersect(region, saved));
    if !rect_is_empty(c.clip) {
        let clip = c.clip;
        canvas_fill(c, clip, 255);
        if let Some(list) = &*d {
            raster(c, list, w, h, dpi);
        }
    }
    c.clip = saved;
    d.is_some()
}

/// page_paper_render's branch
pub fn lyt_page_paper_render(c: &mut Canvas, p: &Page, region: Rect, dpi: f32) {
    match lyt_of_page(p) {
        Some((doc, vars)) => {
            lyt_render(c, &doc, &vars, p.w, p.h, region, dpi);
        }
        None => white(c, region),
    }
}

/// doc on a page_w x page_h page drawn whole into out (already sized, same aspect) at out's scale
pub fn lyt_preview(doc: &LytDoc, vars: &LytVars, page_w: i32, page_h: i32, dpi: f32, out: &mut Canvas) -> bool {
    // the page's millimetres at out's size: a miniature drawn at its own density (lines at least 1 px), not a page
    // shrunk
    let scale = if page_w > 0 { out.w as f32 / page_w as f32 } else { 1.0 };
    let whole = Rect { x: 0, y: 0, w: out.w, h: out.h };
    // (what the page refuses, its preview refuses too: white, as the page will be)
    if lyt_newer(doc) || over(lyt_cost(doc, vars, page_w, page_h, dpi)) {
        white(out, whole);
        return false;
    }
    lyt_render(out, doc, vars, out.w, out.h, whole, dpi * scale)
}

pub fn lyt_links(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Vec<LytLink> {
    if lyt_newer(doc) {
        return Vec::new();
    }
    let mut lay = Lay::new(doc, vars, w, h, dpi);
    lay.mode = Mode::Count;
    lay.draw_all();
    if over(lay.cost) {
        return Vec::new();
    }
    lay.mode = Mode::Links;
    lay.links_all();
    // (each slot inside the page, none over another: a block's own slots never overlap, and a linked cell gives way
    // to its blocks' slots; this keeps it so whatever a future block does)
    let page = Rect { x: 0, y: 0, w: w.max(0), h: h.max(0) };
    let mut out: Vec<LytLink> = Vec::with_capacity(lay.links.len());
    for mut l in lay.links {
        l.rect = rect_intersect(l.rect, page);
        if !rect_is_empty(l.rect) && !out.iter().any(|o| rect_overlaps(o.rect, l.rect)) {
            out.push(l);
        }
    }
    out
}

/// Every tab of every Tabs block on a w x h page, in reading order (as lyt_links reads the blocks), each inside the page:
/// what the editor offers as link slots on a page outside a planner (#527). Empty when the layout is refused.
pub fn lyt_slots(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Vec<LytSlot> {
    if lyt_newer(doc) {
        return Vec::new();
    }
    let mut lay = Lay::new(doc, vars, w, h, dpi);
    lay.mode = Mode::Count;
    lay.draw_all();
    if over(lay.cost) {
        return Vec::new();
    }
    lay.mode = Mode::Links;
    let page = Rect { x: 0, y: 0, w: w.max(0), h: h.max(0) };
    let mut out: Vec<LytSlot> = Vec::new();
    for b in lyt_leaves(doc).into_iter().flat_map(|id| lay.g.boxes.iter().filter(move |b| b.node == id)) {
        let Some(n) = doc.node(b.node) else { continue };
        let Some(def) = lyt_block_of(n).filter(|d| d.word == "tabs") else { continue };
        for t in lay.tabs_plan(b, n, def) {
            let rect = rect_intersect(t.r, page);
            if !rect_is_empty(rect) && !out.iter().any(|o| rect_overlaps(o.rect, rect)) {
                out.push(LytSlot { rect, target: t.target.unwrap_or_default(), label: t.label });
            }
        }
    }
    out
}

/// Where typed text goes in a region of a layout (issue #405): its rectangle, and the rules its lines lie on (None: the
/// region has none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LytTextPlace {
    pub rect: Rect,
    pub rules: Option<TextRules>,
}

impl Lay<'_> {
    /// What block box i prints: its own primitives, as they are drawn.
    fn block_prims(&mut self, i: usize) -> Vec<LytPrim> {
        let b = self.g.boxes[i];
        let Some(n) = self.doc.node(b.node) else { return Vec::new() };
        let Some(def) = lyt_block_of(n) else { return Vec::new() };
        let bv = lyt_box_vars(self.doc, self.vars, &b);
        self.mode = Mode::Draw;
        self.block(&b, n, def, &bv);
        self.prims.append(&mut self.papers);
        std::mem::take(&mut self.prims)
    }

    /// Where text goes in block box i, read off what the block prints, so text and lines agree whatever the block does:
    /// 1.5 mm inside the region; on a ruled paper right of its margin, on a checklist right of the boxes of the column
    /// `x` is in, on a schedule right of the hours, in a heading along the line to write on.
    fn text_place(&mut self, i: usize, x: i32) -> LytTextPlace {
        let c = self.g.boxes[i].content;
        let word = self.doc.node(self.g.boxes[i].node).map_or("", |n| n.word.as_str()).to_string();
        let prims = self.block_prims(i);
        let room = self.px(150).min(c.w / 8).max(0);
        // (the level lines, each its left end, right end and top row, and whether it is one of the strong ones)
        let level: Vec<(i32, i32, i32, bool, bool)> = prims
            .iter()
            .filter_map(|p| match *p {
                LytPrim::Line { x0, y0, x1, y1, w, dash, .. } if y0 == y1 && x1 > x0 => Some((x0, x1, y0, w >= self.t3, dash == 0)),
                _ => None,
            })
            .collect();
        let upright = |most: i32| {
            let at = |p: &LytPrim| match *p {
                LytPrim::Line { x0, y0, x1, y1, w, .. } if x0 == x1 && y1 > y0 && x0 < most => Some(x0 + w),
                _ => None,
            };
            prims.iter().filter_map(at).max()
        };
        let mut left = c.x;
        let mut right = c.x + c.w;
        let mut rules: Option<TextRules> = None;
        let of = |mut ys: Vec<i32>, own: f32| {
            ys.sort_unstable();
            ys.dedup();
            let n = ys.len();
            let pitch = if n > 1 { (ys[n - 1] - ys[0]) as f32 / (n - 1) as f32 } else { own };
            (n > 0).then_some(TextRules { ys, pitch: pitch.max(1.0) })
        };
        match word.as_str() {
            "paper" => {
                if let Some(LytPrim::Paper { r, kind }) = prims.iter().find(|p| matches!(p, LytPrim::Paper { .. })) {
                    // (a paper drawn as a page in the region)
                    left += paper_text_margin(*kind, r.w, self.dpi).min(c.w / 2);
                    rules = paper_text_rules(*kind, r.h, self.dpi).map(|mut t| {
                        t.ys.iter_mut().for_each(|y| *y += r.y);
                        t
                    });
                } else {
                    let n = self.doc.node(self.g.boxes[i].node);
                    let kind = n.and_then(|n| lyt_block_of(n).map(|d| paper_kind_of(n, d))).unwrap_or(PAPER_BLANK);
                    let seyes = kind == PAPER_SEYES;
                    if seyes || paper_text_rules(kind, c.h, self.dpi).is_some() {
                        let ys = level.iter().filter(|l| !seyes || l.3).map(|l| l.2).collect();
                        rules = of(ys, self.px(710) as f32);
                        // (its margin's lines; Seyes's columns are none)
                        if let Some(m) = upright(c.x + c.w * 2 / 5).filter(|_| !seyes) {
                            left = m;
                        }
                    }
                }
            }
            "checklist" => {
                let mut cols: Vec<(i32, i32)> = level.iter().map(|l| (l.0, l.1)).collect();
                cols.sort_unstable();
                cols.dedup();
                if let Some(&(a, b)) = cols.iter().rev().find(|k| k.0 <= x).or(cols.first()) {
                    (left, right) = (a, b);
                    // (past what stands before the rows' text: the boxes, else the numbers)
                    let before = |p: &LytPrim| match *p {
                        LytPrim::Frame { r, .. } if r.x >= a && r.x < b => Some(r.x + r.w),
                        LytPrim::Circle { cx, r, .. } if cx >= a && cx < b => Some(cx + r),
                        LytPrim::Text { r, .. } if r.x >= a && r.x < b => Some(r.x + r.w),
                        _ => None,
                    };
                    left = prims.iter().filter_map(before).max().unwrap_or(left);
                    rules = of(level.iter().filter(|l| l.0 == a).map(|l| l.2).collect(), self.px(700) as f32);
                }
            }
            "schedule" => {
                // (the hours' column is ruled off from the rest: on its right, or on its left with the hours there)
                if let Some(m) = upright(i32::MAX) {
                    if m < c.x + c.w / 2 {
                        left = m;
                    } else {
                        right = m;
                    }
                }
                // (a row's text lies on the line under it: the first line is the region's top)
                rules = of(level.iter().map(|l| l.2).filter(|&y| y > c.y + self.t3).collect(), self.px(700) as f32);
            }
            "heading" => {
                if let Some(l) = level.iter().filter(|l| !l.3).max_by_key(|l| l.1 - l.0) {
                    (left, right) = (l.0, l.1);
                    let r = Rect { x: left, y: c.y, w: right - left, h: (l.2 - c.y + self.px(100)).min(c.h) };
                    return LytTextPlace { rect: r, rules: of(vec![l.2], (l.2 - c.y) as f32) };
                }
            }
            _ => {}
        }
        let mut rect = Rect { x: left + room, y: c.y, w: right - left - 2 * room, h: c.h };
        if rules.is_none() {
            rect = Rect { y: c.y + room.min(c.h / 8), h: c.h - 2 * room.min(c.h / 8), ..rect };
        }
        LytTextPlace { rect: Rect { w: rect.w.max(1), h: rect.h.max(1), ..rect }, rules }
    }

    /// The first block box of (node, cell): what a box of text bound to that region fills.
    fn bound(&self, node: u16, cell: u16) -> Option<usize> {
        self.g.boxes.iter().position(|b| b.node == node && b.cell == cell).filter(|&i| self.doc.node(self.g.boxes[i].node).is_some_and(|n| !n.is_container()))
    }
}

/// Where the text of a box bound to region (node, cell) goes on a w x h page. None: the layout has no such region now
/// (or is not drawn at all).
pub fn lyt_text_place(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32, node: u16, cell: u16) -> Option<LytTextPlace> {
    if lyt_newer(doc) {
        return None;
    }
    let mut lay = Lay::new(doc, vars, w, h, dpi);
    let i = lay.bound(node, cell)?;
    let x = lay.g.boxes[i].content.x;
    Some(lay.text_place(i, x))
}

/// The region under (x, y) for text: its place, and the (node, cell) a box is bound to it by, or (0, 0) where that names
/// no region of its own (a checklist's second column, a repeat inside a repeat). None between the regions.
pub fn lyt_text_at(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32, x: i32, y: i32) -> Option<(u16, u16, LytTextPlace)> {
    if lyt_newer(doc) {
        return None;
    }
    let mut lay = Lay::new(doc, vars, w, h, dpi);
    let leaf = |b: &LytBox| doc.node(b.node).is_some_and(|n| !n.is_container());
    let i = lay.g.boxes.iter().rposition(|b| leaf(b) && rect_contains(b.rect, x, y))?;
    let b = lay.g.boxes[i];
    let place = lay.text_place(i, x);
    let own = lay.bound(b.node, b.cell) == Some(i) && lay.text_place(i, b.content.x) == place;
    Some(if own { (b.node, b.cell, place) } else { (0, 0, place) })
}

pub fn lyt_cost(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> LytCost {
    let mut lay = Lay::new(doc, vars, w, h, dpi);
    lay.mode = Mode::Count;
    lay.draw_all();
    lay.cost
}

/// lyt_render's primitive list for a whole w x h page (empty when lyt_render would refuse)
#[doc(hidden)]
pub fn lyt_draw_list(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Vec<LytPrim> {
    match &*drawn(doc, vars, w, h, dpi) {
        Some(list) => list.clone(),
        None => Vec::new(),
    }
}

// ---- the fingerprint's samples ----

/// The page every sample is drawn on for the fingerprint, at 300 dpi.
pub const LYT_SAMPLE_W: i32 = 600;
pub const LYT_SAMPLE_H: i32 = 800;

// The samples: (layout, bindings). Between them every block word, every choice of every block and of the regions,
// splits and repeats, dated and undated pages, a mirrored layout with a Sunday week, cramped regions, a word this
// build lacks drawn as its `else` and one with none. "{music}" is a custom music paper's value. No names are baked:
// a sample prints the English every layout falls back to, the same whatever the language in use.
const SAMPLES: [(&str, &str); 18] = [
    // a day: a dated heading with arrows and a rule, a schedule, a numbered checklist, ruled lines with a margin
    (
        "grimoire-layout 1\nroot=1\ntop=600\nside=200\nbottom=200\nn.1=down\nn.1.kids=2,3,4\nn.1.lines=1\nn.1.sizes=1000,*3,*1\n\
n.2=heading\nn.2.text={date}\nn.2.size=l\nn.2.rule=1\nn.2.arrows=1\nn.2.link=week\n\
n.3=across\nn.3.kids=5,6\nn.3.gap=100\nn.5=schedule\nn.5.from=8\nn.5.to=12\nn.5.step=30\nn.5.clock=24\n\
n.6=checklist\nn.6.rows=3\nn.6.num=1\nn.6.box=square\nn.6.pitch=600\n\
n.4=paper\nn.4.kind=5\nn.4.margin=1\nn.4.caption=Notes\n",
        "date=2027-01-04\nunit=day\n",
    ),
    // a week, Sunday first and mirrored: linked day cells with lines between them, a planner's month tabs
    (
        "grimoire-layout 1\nroot=1\ntop=300\nside=200\nbottom=200\nmirror=1\nweekstart=6\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*1,1200\n\
n.2=repeat\nn.2.each=day\nn.2.from=week\nn.2.link=1\nn.2.lines=1\nn.2.kids=4\n\
n.4=heading\nn.4.text={wd} {d}\nn.4.size=s\nn.4.align=center\nn.4.frame=thin\n\
n.3=tabs\nn.3.items=months\nn.3.index=0\n",
        "date=2027-03-10\nunit=week\nstart=2027-01\nmonths=12\n",
    ),
    // months: this one with its title and week numbers, linked; the one before and after, apart
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=800,*3,*2\n\
n.2=heading\nn.2.text={month} {year}\nn.2.arrows=1\nn.2.size=s\n\
n.3=month\nn.3.title=1\nn.3.weeknum=1\nn.3.offset=0\nn.3.link=1\n\
n.4=across\nn.4.kids=5,6\nn.4.lines=1\nn.5=month\nn.5.offset=-1\nn.5.weeknum=0\nn.5.link=0\nn.6=month\nn.6.offset=1\nn.6.title=0\n",
        "date=2026-02-15\nunit=month\n",
    ),
    // undated: a heading's write-in line on the right, path tabs, an index with two bound rows, a tracker of circles
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=down\nn.1.kids=2,3,4,5\nn.1.sizes=800,900,*2,*2\n\
n.2=heading\nn.2.text=Plans\nn.2.line=1\nn.2.size=m\nn.2.align=right\n\
n.3=tabs\nn.3.items=path\nn.4=index\nn.4.rows=0\nn.4.pages=1\n\
n.5=tracker\nn.5.rows=4\nn.5.cols=week\nn.5.mark=circle\nn.5.names=1500\n",
        "idx.1=Year|year:2027|2\nidx.2=January|month:2027-01|3\nidx.3=Bad|nowhere|4\n",
    ),
    // a month's tracker and two checklists (round boxes in two columns; numbers with no box)
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*2,*1\nn.1.frame=thin\n\
n.2=tracker\nn.2.rows=5\nn.2.cols=days\nn.2.mark=square\nn.2.names=1500\n\
n.3=down\nn.3.kids=4,5\nn.3.lines=1\nn.3.frame=heavy\nn.4=checklist\nn.4.box=round\nn.4.cols=2\nn.4.pitch=500\n\
n.5=checklist\nn.5.box=none\nn.5.num=1\n",
        "date=2027-02-01\n",
    ),
    // schedules: every 15 minutes on the 12-hour clock, hours on the right; hourly; a whole day cramped (every
    // other hour); a numbered tracker
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=down\nn.1.kids=2,6\nn.1.sizes=*4,*1\nn.1.frame=thin\n\
n.2=across\nn.2.kids=3,4,5\nn.2.lines=1\nn.2.frame=heavy\n\
n.3=schedule\nn.3.from=6\nn.3.to=9\nn.3.step=15\nn.3.clock=12\nn.3.labels=right\n\
n.4=schedule\nn.4.from=9\nn.4.to=17\nn.4.step=60\nn.5=schedule\nn.5.from=0\nn.5.to=24\nn.5.step=30\n\
n.6=tracker\nn.6.rows=2\nn.6.cols=count\nn.6.count=10\nn.6.names=1500\n",
        "",
    ),
    // papers filling their regions: the ruled ones, graph, dots, crosses, Seyes, a spacing of their own, strong
    // lines, a margin; Cornell as a page
    (
        "grimoire-layout 1\nroot=1\ntop=100\nside=100\nbottom=100\nn.1=down\nn.1.kids=2,3,4,5\nn.1.lines=1\nn.1.gap=100\n\
n.2=across\nn.2.kids=6,7,8\nn.6=paper\nn.6.kind=0\nn.7=paper\nn.7.kind=1\nn.8=paper\nn.8.kind=2\n\
n.3=across\nn.3.kids=9,10,11\nn.9=paper\nn.9.kind=11\nn.10=paper\nn.10.kind=10\nn.11=paper\nn.11.kind=17\n\
n.4=across\nn.4.kids=12,13,14\nn.12=paper\nn.12.kind=20\nn.13=paper\nn.13.kind=5\nn.13.pitch=400\nn.13.weight=strong\n\
n.14=paper\nn.14.kind=11\nn.14.weight=strong\nn.14.margin=1\n\
n.5=across\nn.5.kids=15,16,17\nn.15=paper\nn.15.kind=10\nn.15.pitch=300\nn.15.weight=strong\n\
n.16=paper\nn.16.kind=17\nn.16.weight=strong\nn.16.margin=1\nn.17=paper\nn.17.kind=12\nn.17.fit=page\n",
        "",
    ),
    // papers as pages: the staves, grand staff and tab, isometric and hexagons, a bass tab, a custom music layout,
    // dots and narrow rule as pages; the rest Blank
    (
        "grimoire-layout 1\nroot=1\ntop=100\nside=100\nbottom=100\nn.1=down\nn.1.kids=2,3,4\nn.1.lines=1\n\
n.2=across\nn.2.kids=5,6,7\nn.5=paper\nn.5.kind=3\nn.6=paper\nn.6.kind=8\nn.7=paper\nn.7.kind=9\n\
n.3=across\nn.3.kids=8,9,10\nn.8=paper\nn.8.kind=18\nn.9=paper\nn.9.kind=19\nn.10=paper\nn.10.kind=13\nn.10.fit=page\n\
n.4=across\nn.4.kids=11,12,13,14\nn.11=paper\nn.11.kind={music}\nn.12=paper\nn.12.kind=10\nn.12.fit=page\n\
n.13=paper\nn.13.kind=0\nn.13.fit=page\nn.14=paper\nn.14.kind=4\n",
        "",
    ),
    // repeats: a year's months linked by their headings, five numbered cells in heavy frames, the month's weeks
    // linked, three days counted from the page's with captions
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=down\nn.1.kids=2,3,4,5\nn.1.sizes=*3,800,*2,*1\nn.1.lines=1\n\
n.2=repeat\nn.2.each=month\nn.2.from=year\nn.2.cols=4\nn.2.lines=1\nn.2.gap=100\nn.2.kids=6\n\
n.6=heading\nn.6.text={mon}\nn.6.size=s\nn.6.link=month\n\
n.3=repeat\nn.3.count=5\nn.3.each=none\nn.3.cols=5\nn.3.kids=7\nn.7=heading\nn.7.text={i}\nn.7.align=center\nn.7.frame=heavy\n\
n.4=repeat\nn.4.each=week\nn.4.from=month\nn.4.link=1\nn.4.frame=thin\nn.4.kids=8\nn.8=heading\nn.8.text={fmt.week}\nn.8.size=s\nn.8.link=year\n\
n.5=repeat\nn.5.each=day\nn.5.from=none\nn.5.count=3\nn.5.cols=3\nn.5.link=1\nn.5.frame=heavy\nn.5.pad=100\nn.5.kids=9\nn.9=blank\nn.9.caption={wd} {d}\n",
        "date=2027-05-20\nstart=2027-05\n",
    ),
    // words this build lacks: one drawn as its `else` paper, one as its `else` heading, one with none (its frame
    // and caption still drawn); fixed sizes that do not fit, cramped
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=down\nn.1.kids=2,3\nn.1.sizes=*1,*1\n\
n.2=across\nn.2.kids=4,5,6\nn.2.lines=1\nn.4=sticker\nn.4.else=paper\nn.4.kind=11\n\
n.5=spiral\nn.5.else=nothing,heading\nn.5.text=Hi\nn.6=widget\nn.6.frame=thin\nn.6.caption=Newer\n\
n.3=across\nn.3.kids=7,8,9\nn.3.sizes=3000,3000,3000\nn.7=month\nn.8=schedule\nn.9=checklist\nn.9.pad=200\n",
        "date=2027-07-01\n",
    ),
    // the default margins: an undated date heading (a line to write it on), an index of write-in rows without
    // page numbers, blank
    (
        "grimoire-layout 1\nroot=1\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=1000,*2,*1\nn.2=heading\nn.3=index\nn.3.rows=4\nn.3.pages=0\nn.4=blank\nn.4.caption=Blank\n",
        "",
    ),
    // a planner's week: arrows, the heading linked to its month, linked day cells, tabs of three months with the
    // index tab and no year tab
    (
        "grimoire-layout 1\nroot=1\ntop=200\nside=200\nbottom=200\nn.1=across\nn.1.kids=2,3\nn.1.sizes=*1,1000\n\
n.2=down\nn.2.kids=4,5\nn.2.sizes=1000,*1\nn.4=heading\nn.4.text={fmt.weekname}\nn.4.arrows=1\nn.4.link=month\nn.4.size=s\n\
n.5=repeat\nn.5.each=day\nn.5.from=week\nn.5.link=1\nn.5.kids=6\nn.6=across\nn.6.kids=7,8\nn.6.sizes=1200,*1\n\
n.7=heading\nn.7.text={wd} {d}\nn.7.size=s\nn.8=paper\nn.8.kind=5\n\
n.3=tabs\nn.3.items=months\nn.3.index=1\nn.3.year=0\n",
        "date=2027-02-08\nunit=week\nstart=2027-01\nmonths=3\n",
    ),
    // a page's background (#527): dots, light, behind a centered page whose center (and a split and a repeat in it) has
    // a double frame
    (
        "grimoire-layout 1\nback=10\nback.weight=light\nroot=1\ntop=300\nside=0\nbottom=0\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=*1,*8,*1\n\
n.2=blank\nn.4=blank\nn.3=across\nn.3.kids=5,6,7\nn.3.sizes=*1,*8,*1\nn.5=blank\nn.7=blank\n\
n.6=down\nn.6.role=center\nn.6.frame=double\nn.6.kids=8,9,10\nn.6.sizes=900,*2,*1\nn.6.pad=100\nn.8=heading\nn.8.text={date}\n\
n.9=across\nn.9.kids=11,12\nn.9.frame=double\nn.11=checklist\nn.12=blank\n\
n.10=repeat\nn.10.count=3\nn.10.cols=3\nn.10.frame=double\nn.10.kids=13\nn.13=blank\n",
        "date=2027-04-12\n",
    ),
    // stonework, strong, in a Background column and a gap beside dashed frames: a split down, one across, a repeat
    (
        "grimoire-layout 1\nback=stonework\nback.weight=strong\nroot=1\ntop=300\nside=200\nbottom=200\n\
n.1=across\nn.1.kids=8,9\nn.1.sizes=*1,*3\nn.1.gap=500\nn.8=blank\n\
n.9=down\nn.9.kids=2,3,4\nn.9.sizes=900,*2,*1\nn.9.gap=300\nn.9.frame=dashed\nn.2=heading\nn.2.text=Stone\nn.2.align=center\n\
n.3=across\nn.3.kids=5,6\nn.3.frame=dashed\nn.3.gap=200\nn.5=checklist\nn.5.rows=4\nn.6=blank\n\
n.4=repeat\nn.4.count=4\nn.4.cols=4\nn.4.gap=200\nn.4.frame=dashed\nn.4.kids=7\nn.7=blank\nn.7.frame=thin\n",
        "",
    ),
    // quatrefoils around corners and ornate frames: a centered page whose margins are split and repeated, and its
    // center's split and repeat
    (
        "grimoire-layout 1\nback=quatrefoil\nback.pitch=600\nroot=1\ntop=300\nside=0\nbottom=0\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=*1,*4,*1\n\
n.2=across\nn.2.kids=20,21\nn.2.frame=ornate\nn.20=blank\nn.21=blank\nn.21.caption=Top\n\
n.4=repeat\nn.4.count=3\nn.4.cols=3\nn.4.frame=ornate\nn.4.kids=22\nn.22=blank\n\
n.3=across\nn.3.kids=5,6,7\nn.3.sizes=*1,*4,*1\nn.5=down\nn.5.kids=23,24\nn.5.frame=corners\nn.23=blank\nn.24=blank\nn.7=blank\n\
n.6=across\nn.6.role=center\nn.6.frame=corners\nn.6.kids=8,9\nn.6.pad=100\n\
n.8=down\nn.8.kids=10,11\nn.8.sizes=800,*1\nn.8.frame=ornate\nn.10=heading\nn.10.text=Folio\nn.11=paper\nn.11.kind=5\n\
n.9=repeat\nn.9.count=2\nn.9.frame=corners\nn.9.kids=12\nn.12=blank\nn.12.caption=Part {i}\n",
        "",
    ),
    // isometric, as a page of its own, around a centered dot grid in a thin frame; a captioned Background margin
    (
        "grimoire-layout 1\nback=18\nback.clear=400\nroot=1\ntop=300\nside=0\nbottom=0\nn.1=down\nn.1.kids=2,3,4\nn.1.sizes=1500,*1,600\n\
n.2=blank\nn.2.caption=Margin\nn.4=blank\nn.3=across\nn.3.kids=5,6,7\nn.3.sizes=600,*1,600\nn.5=blank\nn.7=blank\n\
n.6=paper\nn.6.kind=10\nn.6.role=center\nn.6.frame=thin\n",
        "",
    ),
    // graph paper at 3 mm behind regions apart: a heavy-framed checklist, a Background region, a month, renamed tabs
    (
        "grimoire-layout 1\nback=11\nback.pitch=300\nroot=1\ntop=300\nside=200\nbottom=200\n\
n.1=across\nn.1.kids=2,3\nn.1.sizes=*1,900\nn.1.gap=200\nn.2=down\nn.2.kids=4,5,6\nn.2.gap=300\n\
n.4=checklist\nn.4.frame=heavy\nn.4.rows=3\nn.5=blank\nn.6=month\nn.6.weeknum=0\n\
n.3=tabs\nn.3.index.text=Contents\nn.3.year.text=Y {year}\n",
        "date=2027-09-01\n",
    ),
    // rosettes, normal, showing through a plain split's gap between cards (a Background region framed over it)
    (
        "grimoire-layout 1\nback=rosette\nroot=1\ntop=300\nside=300\nbottom=300\n\
n.1=down\nn.1.kids=2,3\nn.1.gap=900\nn.2=heading\nn.2.text=Cards\nn.3=across\nn.3.kids=4,5\nn.3.gap=900\n\
n.4=paper\nn.4.kind=6\nn.5=blank\nn.5.frame=heavy\n",
        "",
    ),
];
pub fn lyt_every_drawing() -> Vec<(LytDoc, LytVars)> {
    let music = MusicLayout { systems: 2, n: 3, part: [PART_LYRICS, PART_TREBLE, PART_TAB6, PART_NONE, PART_NONE, PART_NONE] };
    let music = music_encode(&music).0.to_string();
    SAMPLES
        .iter()
        .filter_map(|(text, vars)| {
            let text = text.replace("{music}", &music);
            Some((lyt_parse(text.as_bytes()).ok()?, lyt_vars_parse(vars.as_bytes())?))
        })
        .collect()
}

/// lyt_fingerprint over the given samples (the tests change one): each drawn whole on a LYT_SAMPLE_W x
/// LYT_SAMPLE_H page at 300 dpi and hashed after fp.
#[doc(hidden)]
pub fn lyt_fingerprint_with(fp: u64, samples: &[(LytDoc, LytVars)]) -> u64 {
    if fp == 0 {
        return 0;
    }
    let mut c = Canvas::default();
    if canvas_init(&mut c, LYT_SAMPLE_W, LYT_SAMPLE_H) != 0 {
        return 0;
    }
    let whole = Rect { x: 0, y: 0, w: LYT_SAMPLE_W, h: LYT_SAMPLE_H };
    let mut h = fp;
    for (i, (doc, vars)) in samples.iter().enumerate() {
        // (a few milliseconds that read no pens: work_pump_off)
        let drawn = work_pump_off(|| lyt_render(&mut c, doc, vars, LYT_SAMPLE_W, LYT_SAMPLE_H, whole, 300.0));
        h = (h ^ (i as u64) << 1 ^ drawn as u64).wrapping_mul(0x100_0000_01b3);
        for w in c.px.chunks_exact(8) {
            h = (h ^ u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]])).wrapping_mul(0x100_0000_01b3);
            h ^= h >> 32;
        }
    }
    h.max(1)
}

/// mixes every lyt_every_drawing sample's pixels into fp; 0 when fp is 0, never 0 otherwise (0 maps to 1)
pub fn lyt_fingerprint(fp: u64) -> u64 {
    if fp == 0 {
        return 0;
    }
    lyt_fingerprint_with(fp, &lyt_every_drawing())
}
