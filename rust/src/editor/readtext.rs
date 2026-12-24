//! "Turn into text" on the lasso's bar, while it lasts (issue #405): the ink asked for is read in the background
//! (hwrselect.rs) and the page is used meanwhile. A reading that takes more than a moment says so in a strip along the
//! bottom, whose Cancel ends it, as Esc does; so does leaving the page. What was read is put on the page between two
//! strokes, never under one (select.rs sel_put_text), and only ink that is still there goes.

use super::*;
use crate::hwrselect::{ink_answer, ink_ask_stop};

/// A reading shorter than this says nothing.
const SAY_AFTER_MS: u32 = 700;

/// What was asked for.
pub(super) struct Reading {
    /// the page, and its strokes as they were then, by identity, with how many points each had
    pub(super) pid: u32,
    pub(super) ids: Vec<(StrokeId, usize)>,
    /// the selection it was asked for: it becomes the text while it is still that one
    pub(super) sel: Vec<StrokeId>,
    pub(super) at: u32,
}

#[derive(Default)]
pub(super) struct ReadText {
    pub(super) asked: Option<Reading>,
    /// the strip is up
    shown: bool,
    /// the job has ended (well: true), its answer to be put on the page
    ended: Option<bool>,
    cancel_down: bool,
    press: Press,
}

fn strip_up(s: &EditorState) -> bool {
    s.rt.asked.is_some() && s.rt.shown && s.open && !sheet_open(s) && s.lm.state == LmState::Off
}

/// The reading ends with nothing done to the page.
pub(super) fn readtext_stop(a: &mut App) {
    if ed_ref(a).rt.asked.is_none() {
        return;
    }
    ink_ask_stop();
    readtext_over(a);
    qlog!("lasso: a reading was stopped");
}

/// The strip goes, and the bar's button can be tapped again.
fn readtext_over(a: &mut App) {
    let strip = strip_up(ed_ref(a)).then(|| strip_rect(a));
    ed(a).rt = ReadText::default();
    if let Some(r) = strip {
        compose(a, r);
        app_invalidate(a, r, RefreshMode::Ui);
    }
    sel_bar_again(a);
}

/// Without a word: the notebook closes.
pub(super) fn readtext_drop(s: &mut EditorState) {
    if s.rt.asked.is_some() {
        ink_ask_stop();
        s.rt = ReadText::default();
    }
}

/// The background job has ended.
pub fn editor_ink_read(a: &mut App, ok: bool) {
    let waits = a.ed.as_deref().is_some_and(|s| s.open && s.rt.asked.is_some());
    if waits {
        ed(a).rt.ended = Some(ok);
    } else {
        ink_ask_stop();
    }
}

pub(super) fn readtext_tick(a: &mut App, now: u32) {
    let s = ed_ref(a);
    let Some(r) = s.rt.asked.as_ref() else { return };
    if !s.open || r.pid != s.open_pid() {
        readtext_stop(a);
        return;
    }
    // (put on the page between two contacts, and not into a text that is being typed)
    if let Some(ok) = s.rt.ended.filter(|_| s.owner == Owner::None && !s.pinching && !s.tt.typing() && s.sel.state != SelState::Lasso) {
        let r = ed(a).rt.asked.take().unwrap();
        // (still shown for its place, then gone)
        let strip = ed_ref(a).rt.shown.then(|| strip_rect(a));
        ed(a).rt = ReadText::default();
        let lines = if ok { ink_answer() } else { None };
        if let Some(q) = strip {
            compose(a, q);
            app_invalidate(a, q, RefreshMode::Ui);
        }
        match lines {
            None => {
                sel_bar_again(a);
                // TRANSLATORS: a toast (about 1700 px at 44 px in bold): Turn into text could not read the
                // selected handwriting (an error, nothing on the page changed).
                app_toast(a, tr("Couldn't read the handwriting."), 3000);
            }
            Some(l) => sel_put_text(a, &r, &l),
        }
        return;
    }
    let s = ed_ref(a);
    if !s.rt.shown && now.wrapping_sub(s.rt.asked.as_ref().map_or(now, |r| r.at)) >= SAY_AFTER_MS && s.owner == Owner::None && !s.pinching {
        ed(a).rt.shown = true;
        if strip_up(ed_ref(a)) {
            let r = strip_rect(a);
            compose(a, r);
            app_invalidate(a, r, RefreshMode::Ui);
        }
    }
}

pub(super) fn readtext_draw(a: &mut App, r: Rect) {
    if !strip_up(ed_ref(a)) {
        return;
    }
    let strip = strip_rect(a);
    a.toast_floor = strip.y;
    if !rect_overlaps(r, strip) {
        return;
    }
    let pressed = ed_ref(a).rt.cancel_down;
    let clip = a.screen.clip;
    canvas_set_clip(&mut a.screen, r);
    let c = &mut a.screen;
    ui_panel(c, strip, ui_px(24.0), ui_px(6.0));
    let cancel = strip_cancel(strip);
    let tx = strip.x + ui_px(32.0);
    let text = Rect { x: tx, y: strip.y, w: cancel.x - ui_px(32.0) - tx, h: strip.h };
    // TRANSLATORS: the strip along the bottom while Turn into text reads the selected handwriting (about 1400 px at
    // 44 px in bold), with a Cancel button at its right; the page can be written on meanwhile.
    ui_text(c, FontFace::Bold, ui_text_size(), ui_small_size(), text, tr("Reading the handwriting..."), 2, false, 0);
    ui_button(c, cancel, IconKind::None, tr("Cancel"), if pressed { ButtonStyle::Selected } else { ButtonStyle::Plain });
    a.screen.clip = clip;
}

pub(super) fn readtext_takes(a: &App, ev: &InEvent) -> bool {
    strip_up(ed_ref(a)) && rect_contains(strip_rect(a), ev.x as i32, ev.y as i32)
}

pub(super) fn readtext_pointer(a: &mut App, ph: i32, ev: &InEvent) {
    let cancel = strip_cancel(strip_rect(a));
    if ph == 0 {
        press_begin(&mut ed(a).rt.press, ev.x, ev.y, ev.t_ms);
        if rect_contains(cancel, ev.x as i32, ev.y as i32) {
            ed(a).rt.cancel_down = true;
            app_press_feedback(a, cancel);
        }
        return;
    }
    press_move(&mut ed(a).rt.press, ev.x, ev.y);
    if ph != 2 {
        return;
    }
    let s = ed(a);
    s.owner = Owner::None;
    if !std::mem::take(&mut s.rt.cancel_down) {
        return;
    }
    if !touch_cancelled(ev) && press_is_tap(&s.rt.press, cancel) {
        readtext_stop(a);
    } else {
        compose(a, cancel);
        app_invalidate(a, cancel, RefreshMode::Fast);
    }
}

/// Esc: the reading ends, when its strip is up.
pub(super) fn readtext_back(a: &mut App) -> bool {
    let up = strip_up(ed_ref(a));
    if up {
        readtext_stop(a);
    }
    up
}

/// The strip's Cancel, for a tap.
pub(super) fn readtext_point(a: &App) -> Option<(f32, f32)> {
    let r = strip_cancel(strip_rect(a));
    strip_up(ed_ref(a)).then_some(((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32))
}

/// The tests' key `reading`: 0, 1 while handwriting is read for Turn into text, 2 with its strip up.
pub(super) fn readtext_state(s: &EditorState) -> i32 {
    s.rt.asked.is_some() as i32 + strip_up(s) as i32
}
