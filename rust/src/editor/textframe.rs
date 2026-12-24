//! A box of typed text moved, sized, copied and taken away (issue #405). With the Text tool a box that is not typed in
//! shows its frame when it is held, and the one typed in when its outline is tapped: a handle at the right edge for the
//! width, one at the foot for the height (which then stays, until two taps on the handle give it back to the text),
//! Duplicate and Delete, and a drag from anywhere else in it moves it. Only the frame follows the contact; the text comes
//! after it at the lift. On ruled paper a box goes from line to line, and in a Custom layout it leaves its region or takes
//! another (pagetextdraw.rs page_text_moved). All of it, from the frame's coming to its going, is one undo step.

use super::*;
use crate::pagetextdraw::{page_text_copy_of, page_text_moved, page_text_tall, page_text_wide};

/// Two taps this close give the box's height back to its text.
const TWICE_MS: u32 = 600;

/// What a contact on the frame does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Grab {
    #[default]
    None,
    Move,
    Width,
    Height,
    Copy,
    Delete,
}

pub(super) struct Frame {
    id: u32,
    grab: Grab,
    /// where the frame is drawn, page px: the box's place, or where the contact has taken it
    shown: Rect,
    /// the last tap on the foot's handle
    tapped: u32,
    /// the contact that opened it is still down: lifted where it is, it leaves the frame up
    opening: bool,
}

/// The frame's parts, screen px.
struct Parts {
    frame: Rect,
    side: Rect,
    foot: Rect,
    copy: Rect,
    delete: Rect,
}

fn frame_ref(s: &EditorState) -> Option<&Frame> {
    s.tt.frame.as_ref()
}

fn frame_mut(a: &mut App) -> Option<&mut Frame> {
    ed(a).tt.frame.as_mut()
}

fn frame_box(a: &App) -> Option<TextBox> {
    let s = ed_ref(a);
    page_text_get(s.open_page()?, frame_ref(s)?.id).cloned()
}

fn parts(s: &EditorState, screen: Rect) -> Option<Parts> {
    let f = frame_ref(s)?;
    let frame = rect_inflate(box_screen(s, f.shown), ui_px(10.0));
    let k = ui_px(38.0);
    let knob = |x: i32, y: i32| Rect { x: x - k / 2, y: y - k / 2, w: k, h: k };
    let (g, h) = (ui_px(14.0), ui_px(120.0));
    let need = |icon: IconKind, label: &str| ui_button_need_w(h, icon, label, ButtonStyle::Plain);
    let w = need(IconKind::Copy, tr("Duplicate")).max(need(IconKind::Trash, tr("Delete"))).max(ui_px(150.0)) + ui_px(24.0);
    let (right, foot) = (frame.x + frame.w, frame.y + frame.h);
    // (over it, else under it, else in it)
    let y = if frame.y - g - h >= screen.y {
        frame.y - g - h
    } else if foot + k + h <= screen.y + screen.h {
        foot + k
    } else {
        screen.y + g
    };
    let x = (right - 2 * w - g).clamp(screen.x + g, (screen.x + screen.w - 2 * w - 2 * g).max(screen.x + g));
    let copy = Rect { x, y, w, h };
    Some(Parts { frame, side: knob(right, frame.y + frame.h / 2), foot: knob(frame.x + frame.w / 2, foot), copy, delete: Rect { x: x + w + g, ..copy } })
}

fn parts_of(a: &App) -> Option<Parts> {
    let top = dock_top_y(a); // (a finger over it is the clock's)
    parts(ed_ref(a), Rect { x: 0, y: top, w: a.w, h: a.h - top })
}

/// All that the frame draws, screen px.
fn reach(p: &Parts) -> Rect {
    rect_inflate([p.frame, p.side, p.foot, p.copy, p.delete].into_iter().fold(RECT_EMPTY, rect_union), 2)
}

fn refresh(a: &mut App, was: Rect, mode: RefreshMode) {
    let now = parts_of(a).map_or(RECT_EMPTY, |p| reach(&p));
    let r = rect_intersect(rect_union(was, now), Rect { x: 0, y: 0, w: a.w, h: a.h });
    if !rect_is_empty(r) {
        compose(a, r);
        app_invalidate(a, r, mode);
    }
}

// ---- it comes and goes ----

/// The frame of box `id`: the box typed in is typed in no more, in the same visit. Whether it came.
pub(super) fn frame_open(a: &mut App, id: u32) -> bool {
    let typed = typing_box(a).is_some_and(|(b, _)| b.id == id);
    let v = if typed {
        text_gone(a);
        let Some(mut v) = ed(a).text_visit.take() else { return false };
        v.quiet = false;
        text_editing(a, &mut v, None);
        v
    } else {
        text_leave(a);
        if refuse_readonly(a) {
            return false;
        }
        settle_now(a);
        let Some(v) = text_begin(a) else { return false };
        Box::new(v)
    };
    let shown = ed_ref(a).open_page().and_then(|p| page_text_get(p, id)).map(|b| b.rect());
    let s = ed(a);
    s.text_visit = Some(v);
    let Some(shown) = shown else {
        text_leave(a); // (nothing was typed in it)
        return false;
    };
    s.tt.frame = Some(Frame { id, grab: Grab::None, shown, tapped: 0, opening: false });
    text_panel(s); // (a box as wide as the page has its handle where the toolbar is)
    compose_all(a, RefreshMode::Ui);
    true
}

/// The frame goes (its visit ends: text_leave), and the toolbar is back. Whether there was one; the screen is the caller's
/// to draw.
pub(super) fn frame_gone(s: &mut EditorState) -> bool {
    if s.tt.frame.take().is_none() {
        return false;
    }
    s.panel = std::mem::replace(&mut s.tt.panel, RECT_EMPTY);
    true
}

// ---- drawn ----

pub(super) fn frame_draw(a: &mut App, r: Rect) {
    let Some(p) = parts_of(a).filter(|p| rect_overlaps(reach(p), r)) else { return };
    let grab = frame_ref(ed_ref(a)).map_or(Grab::None, |f| f.grab);
    let c = &mut a.screen;
    let clip = c.clip;
    canvas_set_clip(c, rect_intersect(clip, r));
    canvas_rect_outline(c, p.frame, ui_px(4.0).max(2), 0);
    for k in [p.side, p.foot] {
        canvas_fill(c, k, 255);
        canvas_fill(c, rect_inflate(k, -ui_px(5.0).max(1)), 0);
    }
    // (away while the frame is dragged)
    if !matches!(grab, Grab::Move | Grab::Width | Grab::Height) {
        // TRANSLATORS: the two buttons on the frame of a box of typed text (about 190 px each at 34 px, under a picture): a
        // copy of the box is put beside it.
        for (q, icon, label, on) in [(p.copy, IconKind::Copy, tr("Duplicate"), Grab::Copy), (p.delete, IconKind::Trash, tr("Delete"), Grab::Delete)] {
            ui_button(c, q, icon, label, if grab == on { ButtonStyle::Selected } else { ButtonStyle::Plain });
        }
    }
    c.clip = clip;
}

// ---- its contacts ----

/// What a contact at (x, y) of the screen takes hold of: Grab::None off the frame.
fn grab_at(a: &App, x: i32, y: i32) -> Grab {
    let Some(p) = parts_of(a) else { return Grab::None };
    let finger = mm_to_px(8.0, a.dpi) as i32;
    let near = |k: Rect| rect_inflate(k, ((finger - k.w) / 2).max(0));
    if rect_contains(p.copy, x, y) {
        Grab::Copy
    } else if rect_contains(p.delete, x, y) {
        Grab::Delete
    } else if rect_contains(near(p.side), x, y) {
        Grab::Width
    } else if rect_contains(near(p.foot), x, y) {
        Grab::Height
    } else if rect_contains(p.frame, x, y) {
        Grab::Move
    } else {
        Grab::None
    }
}

pub(super) fn frame_at(a: &App, x: f32, y: f32) -> bool {
    grab_at(a, x as i32, y as i32) != Grab::None
}

/// The contact that opened the frame, still held, moves the box.
pub(super) fn frame_held(a: &mut App) {
    if let Some(f) = frame_mut(a) {
        f.grab = Grab::Move;
        f.opening = true;
    }
}

/// A contact on the frame (ph 0 down, 1 move, 2 its lift); TextTool.press has where it began.
pub(super) fn frame_pointer(a: &mut App, ph: i32, ev: &InEvent) {
    if ph == 0 {
        let grab = grab_at(a, ev.x as i32, ev.y as i32);
        let Some(f) = frame_mut(a) else { return };
        f.grab = grab;
        let r = match grab {
            Grab::Copy => parts_of(a).map(|p| p.copy),
            Grab::Delete => parts_of(a).map(|p| p.delete),
            _ => None,
        };
        if let Some(r) = r {
            press_show(a, r);
        }
        return;
    }
    let Some(b) = frame_box(a) else { return };
    let p = ed_ref(a).tt.press;
    let Some(f) = frame_ref(ed_ref(a)) else { return };
    let (grab, tapped, opening) = (f.grab, f.tapped, f.opening);
    let gone = touch_cancelled(ev);
    if ph == 1 {
        if p.moved && !display_fast_busy() {
            let now = taken(a, &b, grab, &p).rect();
            frame_to(a, now, RefreshMode::Fast);
        }
        return;
    }
    let was = parts_of(a).map_or(RECT_EMPTY, |p| reach(&p));
    if let Some(f) = frame_mut(a) {
        f.grab = Grab::None;
        f.tapped = 0;
        f.opening = false;
    }
    match grab {
        _ if gone => {}
        Grab::Copy | Grab::Delete => {
            let r = parts_of(a).map_or(RECT_EMPTY, |p| if grab == Grab::Copy { p.copy } else { p.delete });
            if press_is_tap(&p, r) {
                if grab == Grab::Copy { frame_copy(a, &b) } else { frame_delete(a) }
                return;
            }
        }
        Grab::Move if !p.moved && !opening => {
            // (a tap in it: the caret there)
            text_tap(a, p.x0, p.y0);
            return;
        }
        Grab::Height if !p.moved => {
            let now = now_ms();
            if tapped != 0 && now.wrapping_sub(tapped) <= TWICE_MS && b.fixed_h() {
                let mut free = b.clone();
                free.flags &= !crate::pagetext::TEXT_FIXED_H;
                change(a, free);
            } else if let Some(f) = frame_mut(a) {
                f.tapped = now.max(1);
            }
        }
        _ if p.moved => {
            let now = taken(a, &b, grab, &p);
            if now != b {
                change(a, now);
            }
        }
        _ => {}
    }
    // (where the box is now, wherever the frame was taken)
    let at = frame_box(a).map_or(RECT_EMPTY, |b| b.rect());
    if let Some(f) = frame_mut(a) {
        f.shown = at;
    }
    refresh(a, was, RefreshMode::Ui);
}

/// The box as the contact p has taken it.
fn taken(a: &App, b: &TextBox, grab: Grab, p: &Press) -> TextBox {
    let s = ed_ref(a);
    let Some(page) = s.open_page() else { return b.clone() };
    let (dx, dy) = (((p.x - p.x0) / s.zoom).round() as i32, ((p.y - p.y0) / s.zoom).round() as i32);
    let r = b.rect();
    match grab {
        Grab::Move => {
            let on = |x: f32, y: f32| {
                let (mut px, mut py) = (0.0, 0.0);
                to_page(s, x, y, &mut px, &mut py);
                (px as i32, py as i32)
            };
            page_text_moved(page, b, (r.x + dx, r.y + dy), on(p.x0, p.y0), on(p.x, p.y), a.dpi)
        }
        Grab::Width => page_text_wide(page, b, r.w + dx, a.dpi),
        Grab::Height => page_text_tall(page, b, r.h + dy, a.dpi),
        _ => b.clone(),
    }
}

/// The frame drawn at `now` (page px) in place of where it was.
fn frame_to(a: &mut App, now: Rect, mode: RefreshMode) {
    let was = parts_of(a).map_or(RECT_EMPTY, |p| reach(&p));
    let Some(f) = frame_mut(a) else { return };
    if f.shown != now {
        f.shown = now;
        refresh(a, was, mode);
    }
}

/// The box on the page is `b` now, in the frame's visit.
fn change(a: &mut App, b: TextBox) -> bool {
    let Some(mut v) = ed(a).text_visit.take() else { return false };
    let done = text_put(a, &mut v, b);
    ed(a).text_visit = Some(v);
    match done {
        Ok(id) => {
            if let Some(f) = frame_mut(a) {
                f.id = id;
            }
            true
        }
        Err(why) => {
            refused(a, why);
            false
        }
    }
}

/// Duplicate: a copy beside it, which has the frame now.
fn frame_copy(a: &mut App, b: &TextBox) {
    let was = parts_of(a).map_or(RECT_EMPTY, |p| reach(&p));
    let Some(c) = ed_ref(a).open_page().map(|p| page_text_copy_of(p, b, a.dpi)) else { return };
    change(a, c);
    let at = frame_box(a).map_or(RECT_EMPTY, |b| b.rect());
    if let Some(f) = frame_mut(a) {
        f.shown = at;
    }
    refresh(a, was, RefreshMode::Ui);
}

/// Delete: the box goes, and the visit is over.
pub(super) fn frame_delete(a: &mut App) {
    let Some(id) = frame_ref(ed_ref(a)).map(|f| f.id) else { return };
    if let Some(mut v) = ed(a).text_visit.take() {
        text_take(a, &mut v, id);
        ed(a).text_visit = Some(v);
    }
    text_leave(a);
}

/// `editor.texttool.frame`: the box whose frame is up and where it is drawn, page px (empty for none).
pub(super) fn frame_probe(s: &EditorState) -> String {
    frame_ref(s).map_or(String::new(), |f| format!("{} {},{},{},{}", f.id, f.shown.x, f.shown.y, f.shown.w, f.shown.h))
}

/// Where the frame's `side`, `foot`, `copy`, `delete` and `body` (where a drag moves it) are.
pub(super) fn frame_point(a: &App, name: &str) -> Option<Rect> {
    let p = parts_of(a)?;
    Some(match name {
        "side" => p.side,
        "foot" => p.foot,
        "copy" => p.copy,
        "delete" => p.delete,
        "body" => Rect { x: p.frame.x + p.frame.w / 5, y: p.frame.y + p.frame.h / 3, w: 2, h: 2 },
        _ => return None,
    })
}
