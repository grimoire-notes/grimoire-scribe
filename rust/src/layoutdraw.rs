//! layoutdraw.rs: Custom layouts drawn (#493): every block in its region, crisp at the page's own density and pure
//! in (layout, bindings, page size, dpi, pixel) like paper_render; the link slots a planner page declares; the
//! drawing's cost, bounded before it is drawn; previews; and the samples the renderer's fingerprint hashes.

use crate::prelude::*;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytLink {
    pub rect: Rect,
    pub target: String,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LytCost {
    pub segments: u32,
    pub dots: u32,
    pub glyphs: u32,
}
pub const LYT_COST_MAX: LytCost = LytCost { segments: 20_000, dots: 120_000, glyphs: 4_000 };

// White over region, within the canvas's clip (the stubs' drawing).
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
#[allow(unused_variables)]
pub fn lyt_render(c: &mut Canvas, doc: &LytDoc, vars: &LytVars, w: i32, h: i32, region: Rect, dpi: f32) -> bool {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    white(c, region);
    true
}

/// page_paper_render's branch
#[allow(unused_variables)]
pub fn lyt_page_paper_render(c: &mut Canvas, p: &Page, region: Rect, dpi: f32) {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    white(c, region);
}

/// doc on a page_w x page_h page drawn whole into out (already sized, same aspect) at out's scale
#[allow(unused_variables)]
pub fn lyt_preview(doc: &LytDoc, vars: &LytVars, page_w: i32, page_h: i32, dpi: f32, out: &mut Canvas) -> bool {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    let r = Rect::new(0, 0, out.w, out.h);
    white(out, r);
    true
}

#[allow(unused_variables)]
pub fn lyt_links(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Vec<LytLink> {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    vec![]
}

#[allow(unused_variables)]
pub fn lyt_cost(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> LytCost {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    LytCost::default()
}

pub fn lyt_every_drawing() -> Vec<(LytDoc, LytVars)> {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    vec![]
}

/// mixes every lyt_every_drawing sample's pixels into fp; 0 when fp is 0, never 0 otherwise (0 maps to 1)
pub fn lyt_fingerprint(fp: u64) -> u64 {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    fp
}

/// one thing lyt_render draws, in page px (what the e-ink tests read: grays, widths, fills); lyt_render rasterizes
/// exactly this list, clipped to its region
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LytPrim {
    /// axis-aligned rule, w px thick; dash: 0 solid, else on/off run length in px
    Line { x0: i32, y0: i32, x1: i32, y1: i32, w: i32, gray: u8, dash: i32 },
    /// outline, w px inside r
    Frame { r: Rect, w: i32, gray: u8 },
    /// solid fill: only gray 0 is allowed (1.6)
    Fill { r: Rect, gray: u8 },
    /// anti-aliased circle outline (round checkboxes, tracker circles)
    Circle { cx: i32, cy: i32, r: i32, w: i32, gray: u8 },
    /// one line of text in its box (anti-aliased glyphs)
    Text { r: Rect, face: FontFace, cap_px: i32, gray: u8, text: String },
    /// an embedded paper drawn as itself in r
    Paper { r: Rect, kind: PaperKind },
}

/// lyt_render's primitive list for a whole w x h page (empty when lyt_render would refuse)
#[doc(hidden)]
#[allow(unused_variables)]
pub fn lyt_draw_list(doc: &LytDoc, vars: &LytVars, w: i32, h: i32, dpi: f32) -> Vec<LytPrim> {
    // MERGE-ME(lane B): stub, replaced by layout-b-draw
    vec![]
}
