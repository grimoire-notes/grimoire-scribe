//! What was found, on the page (issue #405): the words a row of the Find sheet goes to are framed where they stand, and a
//! small bar has the one before, the next, and which of how many this is. Typed words are framed themselves, a line of
//! handwriting whole (what it says is read a line at a time). The bar is over the page, not in its way: the pen writes and the
//! page turns as ever while it is up. Its X, Esc, and whatever else works on the page with a bar or frames of its own
//! (Select, a link being made, text being typed, Find itself) put it away.

use super::*;
use crate::hwrindex::ink_text_page;
use crate::textfind::{typed_marks, words_fold, Found, TypedReader};

/// How long the pages not read yet are read on for at a tick.
const READ_TICK_MS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FbBtn {
    Prev,
    Next,
    Close,
}

#[derive(Default)]
pub(super) struct FindBar {
    open: bool,
    /// what is searched for, folded as typed words are and as handwriting is
    q: String,
    ink_q: String,
    typed: TypedReader,
    ink: Vec<(u32, usize)>,
    /// the one shown: its page, and which of the page's it is
    at: (u32, usize),
    /// the places on the open page, page px: of which page and text they are, and each one's rectangles
    marks: Option<((u32, u64), Vec<Vec<Rect>>)>,
    /// at the top of the screen, for a place low on it
    top: bool,
    pressed: Option<FbBtn>,
    press: Press,
}

/// Whether the bar is up and nothing is in front of it.
pub(super) fn findbar_shown(s: &EditorState) -> bool {
    s.open && s.fb.open && !s.peek.active && !sheet_open(s) && !findbar_yields(s)
}

/// Whether something else has the page now, which the bar makes room for.
fn findbar_yields(s: &EditorState) -> bool {
    s.lm.state != LmState::Off || s.sel.state != SelState::Off || s.tt.typing()
}

/// The places on the open page, found again when its text is another.
fn marks_update(a: &mut App) {
    let dpi = a.dpi;
    let s = ed(a);
    let Some(p) = s.open_page() else { return };
    let key = (s.open_pid(), p.text.as_ref().map_or(0, |t| t.key()));
    if s.fb.marks.as_ref().is_some_and(|m| m.0 == key) {
        return;
    }
    let mut m = typed_marks(p, &s.fb.q, dpi);
    if s.fb.ink.iter().any(|i| i.0 == key.0) {
        for l in ink_text_page(&s.nb, key.0) {
            if crate::hwrindex::fold(&l.text).contains(&s.fb.ink_q) {
                m.push(vec![Rect { x: l.bbox[0], y: l.bbox[1], w: l.bbox[2] - l.bbox[0], h: l.bbox[3] - l.bbox[1] }]);
            }
        }
        // (typed and written together, as they stand on the page)
        m.sort_by_key(|r| r.first().map_or(i32::MAX, |r| r.y));
    }
    s.fb.marks = Some((key, m));
}

fn marks(s: &EditorState) -> &[Vec<Rect>] {
    s.fb.marks.as_ref().filter(|m| m.0 .0 == s.open_pid()).map_or(&[], |m| &m.1)
}

/// The pages that have it, in the notebook's order: each one's place, its number, how many. The open page's are counted
/// on it.
fn found_on(s: &EditorState) -> Vec<(i32, u32, usize)> {
    let typed = s.fb.typed.counts(&s.fb.q);
    let of = |v: &[(i32, u32, usize)], pid: u32| v.iter().find(|p| p.1 == pid).map_or(0, |p| p.2);
    let here = s.open_pid();
    let mut out = Vec::new();
    for (i, &pid) in s.nb.page_ids.iter().enumerate() {
        let n = if pid == here && s.fb.marks.is_some() { marks(s).len() } else { of(&typed, pid) + s.fb.ink.iter().find(|p| p.0 == pid).map_or(0, |p| p.1) };
        if n > 0 {
            out.push((i as i32, pid, n));
        }
    }
    out
}

/// Which of how many the one shown is, from 1 (0: it is gone from the page).
fn found_at(s: &EditorState) -> (usize, usize) {
    let (mut n, mut at) = (0, 0);
    for (_, pid, k) in found_on(s) {
        if pid == s.fb.at.0 {
            at = n + s.fb.at.1.min(k - 1) + 1;
        }
        n += k;
    }
    (at, n)
}

// ---- where it is ----

fn bar_rect(a: &App) -> Rect {
    let (h, w) = (ui_px(130.0), ui_px(780.0).min(a.w - ui_px(40.0)));
    let s = ed_ref(a);
    let y = if s.fb.top { dock_top_y(a) } else { dock_bottom_y(a) - h };
    let r = Rect { x: (a.w - w) / 2, y, w, h };
    // (beside the toolbar where that has room, as the strip of a link being made is)
    let p = s.panel;
    if rect_is_empty(p) || !rect_overlaps(r, p) {
        return r;
    }
    let gap = ui_px(20.0);
    let (left, right) = (p.x - gap - w, p.x + p.w + gap);
    if left >= gap {
        Rect { x: left, ..r }
    } else if right + w + gap <= a.w {
        Rect { x: right, ..r }
    } else {
        r
    }
}

/// The bar's buttons, and what is left between them.
fn cells(bar: Rect) -> ([(FbBtn, Rect); 3], Rect) {
    let (m, g) = (ui_px(15.0), ui_px(12.0));
    let (w, h) = (ui_px(140.0), bar.h - 2 * m);
    let at = |x: i32| Rect { x, y: bar.y + m, w, h };
    let (prev, close) = (at(bar.x + m), at(bar.x + bar.w - m - w));
    let next = at(close.x - g - w);
    let text = Rect { x: prev.x + w + g, y: bar.y + m, w: next.x - g - (prev.x + w + g), h };
    ([(FbBtn::Prev, prev), (FbBtn::Next, next), (FbBtn::Close, close)], text)
}

/// The frame round a place, screen px: what it paints.
fn frame_of(s: &EditorState, r: Rect) -> Rect {
    rect_inflate(box_screen(s, r), ui_px(14.0))
}

/// What the frames of the open page's places paint.
fn frames_bounds(s: &EditorState) -> Rect {
    marks(s).iter().flatten().fold(RECT_EMPTY, |u, &r| rect_union(u, frame_of(s, r)))
}

/// The one shown brought onto the screen where the view has it off it, and the bar out of its way. Whether the view
/// moved.
fn show_place(a: &mut App) -> bool {
    marks_update(a);
    let s = ed_ref(a);
    let r = marks(s).get(s.fb.at.1).and_then(|m| m.first()).copied();
    let Some(r) = r.filter(|_| s.fb.at.0 == s.open_pid()) else { return false };
    let f = frame_of(s, r);
    let (top, was) = (status_reserved(a), (s.zoom, s.ox, s.oy));
    let shift = |lo: i32, hi: i32, from: i32, to: i32| if lo < from || hi > to { (lo + hi) / 2 - (from + to) / 2 } else { 0 };
    let (dx, dy) = (shift(f.x, f.x + f.w, 0, a.w), shift(f.y, f.y + f.h, top, a.h));
    if (dx, dy) != (0, 0) {
        let s = ed(a);
        s.ox += dx as f32 / s.zoom;
        s.oy += dy as f32 / s.zoom;
        view_clamp(a);
    }
    let moved = view_moved(ed_ref(a), was);
    ed(a).fb.top = false;
    let f = frame_of(ed_ref(a), r);
    let low = rect_overlaps(f, bar_rect(a));
    ed(a).fb.top = low;
    moved
}

// ---- opening, going on, closing ----

/// The bar for what the Find sheet found, on page `index`: the page opens at its first place.
pub(super) fn findbar_go(a: &mut App, f: Found, index: i32) {
    findbar_set(a, f, index);
    let same = ed_ref(a).index == index && !ed_ref(a).pv.open;
    if !same && !go_to_page_pushing(a, index) {
        ed(a).fb = FindBar::default();
        return;
    }
    if show_place(a) || same {
        compose_all(a, RefreshMode::Ui);
    } else {
        findbar_draw_now(a);
    }
}

fn findbar_set(a: &mut App, f: Found, index: i32) {
    let s = ed(a);
    let pid = s.nb.page_ids.get(index.max(0) as usize).copied().unwrap_or(0);
    s.fb = FindBar { open: true, q: words_fold(&f.text), ink_q: crate::hwrindex::fold(&f.text), typed: f.typed, ink: f.ink, at: (pid, 0), ..Default::default() };
}

/// The bar over the page and its frames, where they are now.
fn findbar_draw_now(a: &mut App) {
    if !findbar_shown(ed_ref(a)) {
        return;
    }
    for r in [frames_bounds(ed_ref(a)), bar_rect(a)] {
        if !rect_is_empty(r) {
            compose(a, r);
            app_invalidate(a, r, RefreshMode::Ui);
        }
    }
}

/// The next place, or the one before (`dir` -1): on this page, then on the next that has any, round the notebook.
fn findbar_step(a: &mut App, dir: i32) {
    marks_update(a);
    let s = ed_ref(a);
    let (here, n) = (s.open_pid(), marks(s).len() as i32);
    // (the page was turned by hand since: its own places come first)
    let k = if s.fb.at.0 == here { s.fb.at.1.min(n.max(1) as usize - 1) as i32 + dir } else if dir > 0 { 0 } else { n - 1 };
    if (0..n).contains(&k) {
        let was = frames_bounds(s);
        let bar = bar_rect(a);
        ed(a).fb.at = (here, k as usize);
        if show_place(a) {
            compose_all(a, RefreshMode::Ui);
            return;
        }
        for r in [was, rect_union(bar, bar_rect(a))] {
            compose(a, r);
            app_invalidate(a, r, RefreshMode::Ui);
        }
        return;
    }
    // (every page that has any, not only those read so far)
    while !ed_ref(a).fb.typed.done() {
        ed(a).fb.typed.step(1000);
    }
    let s = ed_ref(a);
    let (list, index) = (found_on(s), s.index);
    let to = if dir > 0 { list.iter().find(|p| p.0 > index).or(list.first()) } else { list.iter().rev().find(|p| p.0 < index).or(list.last()) };
    let Some(&(to, pid, k)) = to else {
        findbar_close(a);
        return;
    };
    let nth = if dir > 0 { 0 } else { k - 1 };
    ed(a).fb.at = (pid, nth);
    if to == index {
        // (the one page that has any: round it)
        if show_place(a) {
            compose_all(a, RefreshMode::Ui);
        } else {
            findbar_draw_now(a);
        }
        return;
    }
    // (the back list has the page the search was asked on, not every page looked at)
    if go_to_page(a, to) {
        if show_place(a) {
            compose_all(a, RefreshMode::Ui);
        } else {
            findbar_draw_now(a);
        }
    }
}

/// The bar and its frames go, and the page is drawn where they were.
pub(super) fn findbar_close(a: &mut App) {
    if !ed_ref(a).fb.open {
        return;
    }
    let shown = ed_ref(a).open && !sheet_open(ed_ref(a));
    let rs = [frames_bounds(ed_ref(a)), bar_rect(a)];
    ed(a).fb = FindBar::default();
    if shown {
        for r in rs {
            if !rect_is_empty(r) {
                compose(a, r);
                app_invalidate(a, r, RefreshMode::Ui);
            }
        }
    }
}

/// Without a word: the notebook closes, or Find opens again.
pub(super) fn findbar_drop(s: &mut EditorState) {
    s.fb = FindBar::default();
}

/// From the editor's tick: it makes room for what has the page now, and the pages not read yet are read on.
pub(super) fn findbar_tick(a: &mut App) {
    let s = ed_ref(a);
    if !s.fb.open || !s.open {
        return;
    }
    if findbar_yields(s) {
        findbar_close(a);
        return;
    }
    if !s.fb.typed.done() && ed(a).fb.typed.step(READ_TICK_MS) && findbar_shown(ed_ref(a)) {
        let r = cells(bar_rect(a)).1;
        compose(a, r);
        app_invalidate(a, r, RefreshMode::Ui);
    }
}

// ---- drawn ----

/// The frames round what was found on the open page, over it: the one shown in black, the others lighter.
pub(super) fn findbar_draw_frames(a: &mut App, r: Rect) {
    if !findbar_shown(ed_ref(a)) {
        return;
    }
    marks_update(a);
    let s = ed_ref(a);
    let now = (s.fb.at.0 == s.open_pid()).then_some(s.fb.at.1);
    let frames: Vec<(Rect, bool)> = marks(s).iter().enumerate().flat_map(|(i, m)| m.iter().map(move |&q| (q, now == Some(i)))).map(|(q, on)| (box_screen(s, q), on)).collect();
    let clip = a.screen.clip;
    let c = rect_intersect(r, lasso_clip(a));
    canvas_set_clip(&mut a.screen, c);
    // (no white beside the lines: they may stand between two letters of a word, which stay whole)
    let round = |b: Rect, by: i32| Rect { x: b.x - by, y: b.y - by - ui_px(2.0), w: b.w + 2 * by, h: b.h + 2 * (by + ui_px(2.0)) };
    // (the one shown last, over a neighbour's)
    for (b, _) in frames.iter().filter(|f| !f.1) {
        canvas_dither_rect(&mut a.screen, round(*b, ui_px(4.0)), ui_px(3.0).max(2), 0);
    }
    for (b, _) in frames.iter().filter(|f| f.1) {
        canvas_rect_outline(&mut a.screen, round(*b, ui_px(7.0)), ui_px(5.0), 0);
    }
    a.screen.clip = clip;
}

/// The bar, over everything of the page's.
pub(super) fn findbar_draw(a: &mut App, r: Rect) {
    if !findbar_shown(ed_ref(a)) {
        return;
    }
    let bar = bar_rect(a);
    a.toast_floor = if ed_ref(a).fb.top { a.toast_floor } else { bar.y };
    if !rect_overlaps(r, bar) {
        return;
    }
    let (at, n) = found_at(ed_ref(a));
    let pressed = ed_ref(a).fb.pressed;
    let (btns, text) = cells(bar);
    let clip = a.screen.clip;
    canvas_set_clip(&mut a.screen, r);
    let c = &mut a.screen;
    ui_panel(c, bar, ui_px(24.0), ui_px(6.0));
    for (b, q) in btns {
        let icon = match b {
            FbBtn::Prev => IconKind::Prev,
            FbBtn::Next => IconKind::Next,
            FbBtn::Close => IconKind::Close,
        };
        ui_button(c, q, icon, "", if pressed == Some(b) { ButtonStyle::Selected } else { ButtonStyle::Plain });
    }
    // TRANSLATORS: the small bar over a page after Find went to words on it, between its arrows (about 280 px at 44 px in
    // bold): the first %d is which of the places found is shown, the second how many there are in the notebook.
    let line = cformat!(tr("%d of %d"), at as i32, n as i32);
    ui_text(c, FontFace::Bold, ui_text_size(), ui_small_size(), text, &line, 1, true, 0);
    a.screen.clip = clip;
}

// ---- its contacts and keys ----

pub(super) fn findbar_takes(a: &App, ev: &InEvent) -> bool {
    findbar_shown(ed_ref(a)) && rect_contains(bar_rect(a), ev.x as i32, ev.y as i32)
}

fn act(a: &mut App, b: FbBtn) {
    match b {
        FbBtn::Prev => findbar_step(a, -1),
        FbBtn::Next => findbar_step(a, 1),
        FbBtn::Close => findbar_close(a),
    }
}

pub(super) fn findbar_pointer(a: &mut App, ph: i32, ev: &InEvent) {
    let btns = cells(bar_rect(a)).0;
    if ph == 0 {
        let s = ed(a);
        press_begin(&mut s.fb.press, ev.x, ev.y, ev.t_ms);
        s.fb.pressed = btns.iter().find(|b| rect_contains(b.1, ev.x as i32, ev.y as i32)).map(|b| b.0);
        if let Some((_, r)) = btns.iter().find(|b| s.fb.pressed == Some(b.0)) {
            app_press_feedback(a, *r);
        }
        return;
    }
    press_move(&mut ed(a).fb.press, ev.x, ev.y);
    if ph != 2 {
        return;
    }
    let s = ed(a);
    s.owner = Owner::None;
    let Some(b) = s.fb.pressed.take() else { return };
    let r = btns.iter().find(|q| q.0 == b).map_or(RECT_EMPTY, |q| q.1);
    let tap = !touch_cancelled(ev) && press_is_tap(&s.fb.press, r);
    if !tap || b != FbBtn::Close {
        compose(a, r);
        app_invalidate(a, r, RefreshMode::Fast);
    }
    if tap {
        act(a, b);
    }
}

/// A paired keyboard's keys while the bar is up: Enter and F3 the next, with Shift the one before. (Esc is Back's:
/// editor_back.)
pub(super) fn findbar_key(a: &mut App, ev: &InEvent) -> bool {
    if !findbar_shown(ed_ref(a)) || !matches!(ev.value, 28 | 96 | 61) {
        return false;
    }
    match ev.key_mods {
        0 => act(a, FbBtn::Next),
        m if m == KEYMOD_SHIFT as u32 => act(a, FbBtn::Prev),
        _ => return false,
    }
    true
}

/// A notebook the Library's search found by words on its pages, not by its name: it opens at the first of them, framed.
pub fn editor_open_found(a: &mut App, nb: &NotebookInfo, text: &str) {
    let id = nb.id.as_str();
    let Some((f, pid)) = crate::textfind::found_in(nb, text) else {
        editor_open_notebook(a, id);
        return;
    };
    editor_open_notebook_at(a, id, pid, false);
    let s = ed_ref(a);
    if a.scr != ScreenId::Editor || !s.open || s.nb.id.as_str() != id || s.open_pid() != pid {
        return;
    }
    let index = s.index;
    findbar_set(a, f, index);
    if show_place(a) {
        compose_all(a, RefreshMode::Ui);
    } else {
        findbar_draw_now(a);
    }
}

/// The tests' keys: "" is what the bar says ("2 of 7", 0 with no bar), `prev`, `next`, `close` and `bar` for a tap, `marks`
/// how many are framed on the open page, `mark` the box of the one shown, screen px, and `words` what is searched for.
pub(super) fn findbar_probe(a: &mut App, key: &str) -> Option<String> {
    if findbar_shown(ed_ref(a)) {
        marks_update(a);
    }
    let s = ed_ref(a);
    let shown = findbar_shown(s);
    let rect = |r: Rect| format!("{} {} {} {}", r.x, r.y, r.w, r.h);
    Some(match key {
        "" if !shown => "0".into(),
        "" => {
            let (at, n) = found_at(s);
            format!("{at} of {n}")
        }
        "words" => s.fb.q.clone(),
        "marks" => if shown { marks(s).len().to_string() } else { "0".into() },
        "mark" => match marks(s).get(s.fb.at.1).filter(|_| shown && s.fb.at.0 == s.open_pid()) {
            Some(m) => m.iter().map(|&r| rect(box_screen(s, r))).collect::<Vec<_>>().join(", "),
            None => "none".into(),
        },
        _ => return None,
    })
}

/// A point of the bar's for a tap: its `prev`, `next` or `close`.
pub(super) fn findbar_point(a: &App, name: &str) -> Option<(f32, f32)> {
    if !findbar_shown(ed_ref(a)) {
        return None;
    }
    let b = match name {
        "prev" => FbBtn::Prev,
        "next" => FbBtn::Next,
        "close" => FbBtn::Close,
        _ => return None,
    };
    let r = cells(bar_rect(a)).0.iter().find(|c| c.0 == b)?.1;
    Some(((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32))
}
