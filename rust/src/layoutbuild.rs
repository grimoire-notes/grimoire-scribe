//! layoutbuild.rs: the Custom layout sheet (#493), the builder: a page composed from regions, split with the pen,
//! resized and merged with a finger, each region given a block from the registry and its settings. A sheet hosted by
//! the editor (this page's paper) and New notebook (a new notebook's), nearly full screen.

use crate::prelude::*;

const B_CANCEL: i32 = 1;
const B_DONE: i32 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LytBuildResult {
    #[default]
    None,
    /// the host shows `dirty` with RefreshMode::Ui
    Redraw,
    /// the host shows `dirty` with RefreshMode::Fast (drags)
    Fast,
    Cancel,
    Done,
    /// New notebook only: open the planner sheet
    Planner,
}

#[derive(Default)]
pub struct LayoutBuild {
    pub open: bool,
    pub rect: Rect,
    pub page_w: i32,
    pub page_h: i32,
    /// hosted by New notebook (Planner... shown, Use layout picks for a new notebook)
    pub new_notebook: bool,
    // MERGE-ME(lane C): the stub's own fields, replaced by layout-c-builder
    hits: HitList,
    press: Press,
    doc: Option<LytDoc>,
    done: bool,
}

// The card: from under the status bar to the bottom, 24 px in from the screen's edges.
fn card(a: &App) -> Rect {
    let m = ui_px(24.0);
    let top = crate::globalui::gui_sheet_top();
    Rect { x: m, y: top, w: (a.w - 2 * m).max(0), h: (a.h - top - m).max(0) }
}

/// others: how many other pages of the notebook use the layout `start` came from (0 in New notebook): Use layout then
/// asks "This page" or "All %d pages with this layout"
#[allow(unused_variables)]
pub fn layoutbuild_open(b: &mut LayoutBuild, a: &mut App, start: Option<LytDoc>, page_w: i32, page_h: i32, new_notebook: bool, others: i32) {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    *b = LayoutBuild { open: true, page_w, page_h, new_notebook, ..Default::default() };
    b.doc = start.or_else(|| lyt_preset("daily"));
    b.rect = card(a);
}

pub fn layoutbuild_close(b: &mut LayoutBuild) {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    b.open = false;
}

pub fn layoutbuild_draw(b: &mut LayoutBuild, a: &mut App) -> Rect {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    hits_clear(&mut b.hits);
    b.rect = card(a);
    let c = &mut a.screen;
    // TRANSLATORS: the title of the sheet that composes a page from regions (each a paper, a heading, a checklist,
    // a calendar...), opened from the Custom layout tile of the paper pickers.
    let inner = ui_sheet(c, b.rect, tr("Custom layout"));
    let bh = ui_px(140.0);
    let bw = ui_px(380.0).max(ui_button_need_w(bh, IconKind::None, tr("Cancel"), ButtonStyle::Plain)).max(ui_button_need_w(
        bh,
        IconKind::Check,
        tr("Use layout"),
        ButtonStyle::Primary,
    ));
    let bw = bw.min((inner.w - ui_px(30.0)) / 2);
    let y = inner.y + inner.h - bh;
    let cancel = Rect { x: inner.x, y, w: bw, h: bh };
    let done = Rect { x: inner.x + inner.w - bw, y, w: bw, h: bh };
    ui_button(c, cancel, IconKind::None, tr("Cancel"), ButtonStyle::Plain);
    ui_button(c, done, IconKind::Check, tr("Use layout"), ButtonStyle::Primary);
    hits_add(&mut b.hits, cancel, B_CANCEL, 0);
    hits_add(&mut b.hits, done, B_DONE, 0);
    b.rect
}

/// phase: app_pointer_phase (0 down, 1 move, 2 up); pen or finger from ev.type_
#[allow(unused_variables)]
pub fn layoutbuild_pointer(b: &mut LayoutBuild, a: &mut App, phase: i32, ev: &InEvent, dirty: &mut Rect) -> LytBuildResult {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    *dirty = RECT_EMPTY;
    if !b.open {
        return LytBuildResult::None;
    }
    match phase {
        0 => {
            press_begin(&mut b.press, ev.x, ev.y, ev.t_ms);
            return LytBuildResult::None;
        }
        1 => {
            press_move(&mut b.press, ev.x, ev.y);
            return LytBuildResult::None;
        }
        2 => press_move(&mut b.press, ev.x, ev.y),
        _ => return LytBuildResult::None,
    }
    let Some(&h) = hits_find(&b.hits, b.press.x0, b.press.y0) else { return LytBuildResult::None };
    if !press_is_tap(&b.press, h.r) {
        return LytBuildResult::None;
    }
    match h.id {
        B_CANCEL => {
            b.open = false;
            *dirty = b.rect;
            LytBuildResult::Cancel
        }
        B_DONE => {
            b.open = false;
            b.done = true;
            *dirty = b.rect;
            LytBuildResult::Done
        }
        _ => LytBuildResult::None,
    }
}

#[allow(unused_variables)]
pub fn layoutbuild_back(b: &mut LayoutBuild, a: &mut App, dirty: &mut Rect) -> LytBuildResult {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    LytBuildResult::None
}

#[allow(unused_variables)]
pub fn layoutbuild_tick(b: &mut LayoutBuild, a: &mut App, now: u32, dirty: &mut Rect) -> bool {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    false
}

/// after Done: the layout, and the bindings when Date this page was chosen
pub fn layoutbuild_result(b: &LayoutBuild) -> Option<(LytDoc, Option<LytVars>)> {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    if !b.done {
        return None;
    }
    b.doc.clone().map(|d| (d, None))
}

/// after Done in the editor: the owner chose "All pages with this layout"
#[allow(unused_variables)]
pub fn layoutbuild_apply_all(b: &LayoutBuild) -> bool {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    false
}

/// the sheet's own keyboard while it is open (host: hardware keys, typing rollover)
#[allow(unused_variables)]
pub fn layoutbuild_keyboard(b: &mut LayoutBuild) -> Option<&mut Keyboard> {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    None
}

#[allow(unused_variables)]
pub fn layoutbuild_keyboard_area(b: &LayoutBuild) -> Option<Rect> {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    None
}

/// "layout.*" control names for scenarios and editor.at./library.ui_at
pub fn layoutbuild_point(b: &LayoutBuild, name: &str) -> Option<(f32, f32)> {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    if !b.open {
        return None;
    }
    let id = match name {
        "layout.cancel" => B_CANCEL,
        "layout.done" => B_DONE,
        _ => return None,
    };
    b.hits.h.iter().find(|h| h.id == id).map(|h| ((h.r.x + h.r.w / 2) as f32, (h.r.y + h.r.h / 2) as f32))
}

/// probe keys: recipe, sel, tab, name, dirty, cramped, keyboard, asking, undo, redo
pub fn layoutbuild_probe(b: &LayoutBuild, key: &str) -> Option<String> {
    // MERGE-ME(lane C): stub, replaced by layout-c-builder
    match key {
        "recipe" => b.doc.as_ref().map(lyt_recipe),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globalui::{gui_status_h, gui_status_style};
    use crate::status::STATUS_SIZES;

    // The stub sheet fits a 1404 x 1872 screen both ways (and the Scribe's) at every status bar size, in both themes
    // and every language: its card under the status bar and above the bottom edge, Cancel and Use layout on it,
    // apart and at least 72 px each way, so the host's wiring (lane E) is tested on a sheet that fits.
    #[test]
    fn the_stub_sheet_fits_every_screen() {
        assert_eq!(font_init(), 0);
        ui_init(300.0);
        for lang in ["en", "es", "ja", "pl"] {
            i18n_set(lang);
            for theme in [UiTheme::Gothic, UiTheme::Classic] {
                ui_set_theme(theme);
                for size in 0..STATUS_SIZES {
                    gui_status_style(size, false);
                    for (w, h) in [(1404, 1872), (1872, 1404), (1860, 2480), (2480, 1860)] {
                        let at = format!("{lang} {theme:?} bar {size} {w}x{h}");
                        let mut a = App { w, h, dpi: 300.0, ..Default::default() };
                        assert_eq!(canvas_init(&mut a.screen, w, h), 0);
                        let mut b = LayoutBuild::default();
                        layoutbuild_open(&mut b, &mut a, None, w, h, false, 0);
                        let r = layoutbuild_draw(&mut b, &mut a);
                        assert!(r.x >= 0 && r.x + r.w <= w && r.y >= gui_status_h() && r.y + r.h <= h, "{at}: the card {r:?}");
                        assert_eq!(b.hits.h.len(), 2, "{at}");
                        let (x, y) = (b.hits.h[0].r, b.hits.h[1].r);
                        for q in [x, y] {
                            assert!(q.w >= ui_px(72.0) && q.h >= ui_px(72.0) && rect_contains_rect(r, q), "{at}: {q:?}");
                        }
                        assert!(x.x + x.w <= y.x, "{at}: {x:?} {y:?}");
                        assert!(layoutbuild_point(&b, "layout.done").is_some() && layoutbuild_point(&b, "layout.cancel").is_some());
                        canvas_free(&mut a.screen);
                    }
                }
            }
        }
        i18n_set("en");
        ui_set_theme(UiTheme::Gothic);
        gui_status_style(1, false);
    }
}
