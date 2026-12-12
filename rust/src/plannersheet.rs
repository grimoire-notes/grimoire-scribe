//! plannersheet.rs: the New planner sheet (#493): the span (start month, months, the week's first day), the page
//! kinds and the layout of each, a summary of pages and links, then Create planner. Hosted by the Library (New
//! notebook's Custom layout sheet, and the Home's + menu).

use crate::prelude::*;

const B_CANCEL: i32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PsResult {
    #[default]
    None,
    Redraw,
    Cancel,
    Created(String),
}

#[derive(Default)]
pub struct PlannerSheet {
    pub open: bool,
    pub rect: Rect,
    // MERGE-ME(lane D): the stub's own fields, replaced by layout-d-planner
    hits: HitList,
    press: Press,
}

// The card: from under the status bar to the bottom, 24 px in from the screen's edges.
fn card(a: &App) -> Rect {
    let m = ui_px(24.0);
    let top = crate::globalui::gui_sheet_top();
    Rect { x: m, y: top, w: (a.w - 2 * m).max(0), h: (a.h - top - m).max(0) }
}

#[allow(unused_variables)]
pub fn plannersheet_open(s: &mut PlannerSheet, a: &mut App, page_w: i32, page_h: i32, landscape: bool, folder: &str) {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    *s = PlannerSheet { open: true, ..Default::default() };
    s.rect = card(a);
}

pub fn plannersheet_close(s: &mut PlannerSheet) {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    s.open = false;
}

pub fn plannersheet_draw(s: &mut PlannerSheet, a: &mut App) -> Rect {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    hits_clear(&mut s.hits);
    s.rect = card(a);
    let c = &mut a.screen;
    // TRANSLATORS: the title of the sheet that makes a dated planner (a notebook of year, month, week and day pages
    // whose tabs are links); also the Home's + menu row that opens it.
    let inner = ui_sheet(c, s.rect, tr("New planner"));
    let bh = ui_px(140.0);
    let bw = ui_px(380.0).max(ui_button_need_w(bh, IconKind::None, tr("Cancel"), ButtonStyle::Plain)).min(inner.w);
    let cancel = Rect { x: inner.x, y: inner.y + inner.h - bh, w: bw, h: bh };
    ui_button(c, cancel, IconKind::None, tr("Cancel"), ButtonStyle::Plain);
    hits_add(&mut s.hits, cancel, B_CANCEL, 0);
    s.rect
}

#[allow(unused_variables)]
pub fn plannersheet_pointer(s: &mut PlannerSheet, a: &mut App, phase: i32, ev: &InEvent, dirty: &mut Rect) -> PsResult {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    *dirty = RECT_EMPTY;
    if !s.open {
        return PsResult::None;
    }
    match phase {
        0 => {
            press_begin(&mut s.press, ev.x, ev.y, ev.t_ms);
            return PsResult::None;
        }
        1 => {
            press_move(&mut s.press, ev.x, ev.y);
            return PsResult::None;
        }
        2 => press_move(&mut s.press, ev.x, ev.y),
        _ => return PsResult::None,
    }
    let Some(&h) = hits_find(&s.hits, s.press.x0, s.press.y0) else { return PsResult::None };
    if h.id != B_CANCEL || !press_is_tap(&s.press, h.r) {
        return PsResult::None;
    }
    s.open = false;
    *dirty = s.rect;
    PsResult::Cancel
}

#[allow(unused_variables)]
pub fn plannersheet_back(s: &mut PlannerSheet, a: &mut App, dirty: &mut Rect) -> PsResult {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    PsResult::None
}

#[allow(unused_variables)]
pub fn plannersheet_tick(s: &mut PlannerSheet, a: &mut App, now: u32, dirty: &mut Rect) -> bool {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    false
}

/// "planner.*" control names
pub fn plannersheet_point(s: &PlannerSheet, name: &str) -> Option<(f32, f32)> {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    if !s.open || name != "planner.cancel" {
        return None;
    }
    s.hits.h.iter().find(|h| h.id == B_CANCEL).map(|h| ((h.r.x + h.r.w / 2) as f32, (h.r.y + h.r.h / 2) as f32))
}

/// probe keys: summary ("2027-01 12 mon index,year,month,week,day,notes 433 8501"), making, error
#[allow(unused_variables)]
pub fn plannersheet_probe(s: &PlannerSheet, key: &str) -> Option<String> {
    // MERGE-ME(lane D): stub, replaced by layout-d-planner
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globalui::{gui_status_h, gui_status_style};
    use crate::status::STATUS_SIZES;

    // The stub sheet fits a 1404 x 1872 screen both ways (and the Scribe's) at every status bar size, in both themes
    // and every language, Cancel on its card and at least 72 px each way: the host's wiring (lane E) is tested on it.
    #[test]
    fn the_stub_planner_sheet_fits_every_screen() {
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
                        let mut s = PlannerSheet::default();
                        plannersheet_open(&mut s, &mut a, w, h, false, "");
                        let r = plannersheet_draw(&mut s, &mut a);
                        assert!(r.x >= 0 && r.x + r.w <= w && r.y >= gui_status_h() && r.y + r.h <= h, "{at}: the card {r:?}");
                        let q = s.hits.h[0].r;
                        assert!(q.w >= ui_px(72.0) && q.h >= ui_px(72.0) && rect_contains_rect(r, q), "{at}: {q:?}");
                        assert!(plannersheet_point(&s, "planner.cancel").is_some());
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
