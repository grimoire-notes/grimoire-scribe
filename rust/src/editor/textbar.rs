//! The bar of a box typed in (issue #405): at the top of the screen, a row of buttons, or two on a screen too narrow for
//! one a finger can hit. Each says what is true at the caret. What it makes is markdown (notemd.rs md_set_lines,
//! md_emphasis_word), as a text note's keys make it; the size, the face and the side the lines are set at are the box's
//! own.

use super::*;
use crate::font::{FONT_FAMILIES, font_page_draw, font_page_metrics, font_page_width, PageFace, PAGE_EM};
use crate::notemd::{md_emphasis_on, md_emphasis_word, md_lines_are, md_set_lines, LineKind};
use crate::pagetext::{TEXT_CENTER, TEXT_FACES, TEXT_LEFT, TEXT_RIGHT};
use crate::pagetextdraw::{text_family, TEXT_SIZES_HMM};
use crate::textkeys::apply_edits;
use crate::theme::Icons;

/// A button at least this wide, or the bar takes two rows.
const CELL_MIN_MM: f32 = 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TextBtn {
    Smaller,
    /// the size, in millimetres: no button
    Size,
    Larger,
    Heading,
    Bold,
    Italic,
    List,
    Task,
    Link,
    Face,
    Align,
    Keys,
    Done,
}
use TextBtn::*;

/// The bar in one row, and in two.
const ONE: [&[TextBtn]; 1] = [&[Smaller, Size, Larger, Heading, Bold, Italic, List, Task, Link, Face, Align, Keys, Done]];
const TWO: [&[TextBtn]; 2] = [&[Smaller, Size, Larger, Face, Align, Keys, Done], &[Heading, Bold, Italic, List, Task, Link]];

/// What a button shows: its label or the name of its picture, and whether it is on.
type Shown = (String, bool);

#[derive(Default)]
pub(super) struct TextBar {
    /// where it is, screen px; empty with no box typed in
    pub(super) rect: Rect,
    cells: Vec<(TextBtn, Rect)>,
    /// each button as it was last drawn
    shown: Vec<Shown>,
    pressed: Option<TextBtn>,
    /// the faces to choose from, open under their button: its rectangle and its rows
    faces: Option<(Rect, Vec<Rect>)>,
    face_pressed: Option<usize>,
}

/// How much wider than the others a button is, in tenths.
fn share(b: TextBtn) -> i32 {
    match b {
        Size => 15,
        Done => 16,
        _ => 10,
    }
}

/// Lays the bar out along the top of the screen, under the clock's bar (whose taps are its own), for the box typed in.
pub(super) fn bar_layout(a: &mut App) {
    let (aw, top, dpi) = (a.w, dock_top_y(a), a.dpi);
    let (edge, pad, g) = (ui_px(12.0), ui_px(12.0), ui_px(8.0));
    let row = |row: &[TextBtn]| (aw - 2 * edge - 2 * pad - (row.len() as i32 - 1) * g, row.iter().map(|&b| share(b)).sum::<i32>());
    let (room, shares) = row(ONE[0]);
    let rows: &[&[TextBtn]] = if room * 10 / shares >= mm_to_px(CELL_MIN_MM, dpi) as i32 { &ONE } else { &TWO };
    let h = btn_h();
    let bar = Rect { x: edge, y: top, w: aw - 2 * edge, h: rows.len() as i32 * (h + g) - g + 2 * pad };
    let mut cells = Vec::with_capacity(13);
    for (i, bs) in rows.iter().enumerate() {
        let (room, shares) = row(bs);
        let (y, mut at) = (bar.y + pad + i as i32 * (h + g), 0);
        for (k, &b) in bs.iter().enumerate() {
            let (x0, x1) = (room * at / shares, room * (at + share(b)) / shares);
            cells.push((b, Rect { x: bar.x + pad + k as i32 * g + x0, y, w: x1 - x0, h }));
            at += share(b);
        }
    }
    let s = ed(a);
    s.tt.bar = TextBar { rect: bar, cells, ..Default::default() };
}

/// What each button shows now.
fn bar_shown(a: &App) -> Vec<Shown> {
    let s = ed_ref(a);
    let Some((b, buf)) = typing_box(a) else { return Vec::new() };
    let text = buf.text();
    let kind = md_lines_are(text, buf.anchor(), buf.caret());
    let held = |mark: &str| md_emphasis_on(text, buf.anchor(), buf.caret(), mark);
    let yes = |name: &str, on: bool| (name.to_string(), on);
    s.tt.bar
        .cells
        .iter()
        .map(|&(btn, _)| match btn {
            Smaller => yes("smaller", false),
            Larger => yes("larger", false),
            Size => (quicksize_mm_label((b.size_mm(a.dpi) * 10.0).round() / 10.0), false),
            Heading => match kind {
                Some(LineKind::Heading(n)) => (format!("H{n}"), true),
                _ => yes("H", false),
            },
            Bold => yes("B", held("**")),
            Italic => yes("I", held("*")),
            List => yes("list", kind == Some(LineKind::Item)),
            Task => yes("task", kind == Some(LineKind::Task)),
            Link => yes("link", typing_link(a).is_some()),
            Face => (TEXT_FACES[(b.face as usize).min(TEXT_FACES.len() - 1)].to_string(), s.tt.bar.faces.is_some()),
            Align => yes(["left", "center", "right"][(b.align as usize).min(2)], false),
            Keys => yes("keys", s.tt.kb.open),
            Done => (tr("Done").to_string(), false),
        })
        .collect()
}

/// The buttons that show something else than they do on the screen are drawn again, in one fast refresh of their own
/// (joined with the text's it would take the page between them too).
pub(super) fn bar_update(a: &mut App) {
    if !ed_ref(a).tt.typing() {
        return;
    }
    let now = bar_shown(a);
    let was = std::mem::take(&mut ed(a).tt.bar.shown);
    let r = ed_ref(a).tt.bar.cells.iter().enumerate().filter(|&(i, _)| was.get(i) != now.get(i)).fold(RECT_EMPTY, |u, (_, &(_, r))| rect_union(u, r));
    if !rect_is_empty(r) {
        app_flush(a);
        compose(a, r);
        app_invalidate(a, r, RefreshMode::Fast);
        app_flush(a);
        bar_settle(a, r);
    }
    ed(a).tt.bar.shown = now;
}

// ---- its pictures ----

/// A button's picture in r, black; `on` turns it round after.
fn picture(c: &mut Canvas, b: TextBtn, name: &str, face: u16, r: Rect) {
    let family = match spec().icons {
        Icons::Glyph => text_family(0),
        Icons::Picture => text_family(crate::pagetext::TEXT_FACE_FIXED),
    };
    let side = r.w.min(r.h);
    let q = Rect { x: r.x + (r.w - side) / 2, y: r.y + (r.h - side) / 2, w: side, h: side };
    let mut letter = |f: PageFace, text: &str| {
        let em = crate::font::font_page_whole_em(f.family, side as f32 * 0.86);
        let w = font_page_width(f, text) as f64 * em as f64 / PAGE_EM as f64;
        let cap = (font_page_metrics(f.family).cap as f32 * em / PAGE_EM as f32) as i32;
        font_page_draw(c, f, em, r.x as f64 + (r.w as f64 - w) / 2.0, r.y + (r.h + cap) / 2, text, 0);
    };
    match b {
        Smaller => return ui_icon(c, IconKind::Minus, q, 0),
        Larger => return ui_icon(c, IconKind::Plus, q, 0),
        Link => return ui_icon(c, IconKind::Link, q, 0),
        Heading => return letter(PageFace { family, bold: true, slant: false }, name),
        Bold => return letter(PageFace { family, bold: true, slant: false }, "B"),
        Italic => return letter(PageFace { family, bold: false, slant: true }, "I"),
        Face => return letter(PageFace { family: text_family(face), bold: false, slant: false }, "Aa"),
        _ => {}
    }
    // (the rest are lines: a list, a task's box, the side the lines are set at)
    let at = |k: i32| side * k / 100;
    let t = at(8).max(2);
    let mut line = |x0: i32, x1: i32, y: i32| canvas_fill(c, Rect { x: q.x + at(x0), y: q.y + at(y) - t / 2, w: at(x1) - at(x0), h: t }, 0);
    match b {
        List => {
            for y in [22, 50, 78] {
                line(32, 96, y);
            }
            let d = at(14).max(3);
            for y in [22, 50, 78] {
                canvas_fill(c, Rect { x: q.x + at(4), y: q.y + at(y) - d / 2, w: d, h: d }, 0);
            }
        }
        Task => {
            canvas_rect_outline(c, Rect { x: q.x + at(12), y: q.y + at(12), w: at(76), h: at(76) }, t, 0);
            for (x0, y0, x1, y1) in [(30, 52, 44, 66), (44, 66, 71, 34)] {
                canvas_line_aa(c, (q.x + at(x0)) as f32, (q.y + at(y0)) as f32, (q.x + at(x1)) as f32, (q.y + at(y1)) as f32, t as f32, 0);
            }
        }
        // (the bundled font has no keyboard)
        Keys => {
            canvas_rect_outline(c, Rect { x: q.x + at(2), y: q.y + at(18), w: at(96), h: at(64) }, t, 0);
            let d = at(9).max(3);
            for y in [34, 50] {
                for x in [16, 33, 50, 67, 84] {
                    canvas_fill(c, Rect { x: q.x + at(x) - d / 2, y: q.y + at(y) - d / 2, w: d, h: d }, 0);
                }
            }
            canvas_fill(c, Rect { x: q.x + at(29), y: q.y + at(67) - d / 2, w: at(42), h: d }, 0);
        }
        Align => {
            for (k, y) in [16, 39, 62, 85].into_iter().enumerate() {
                let w = if k % 2 == 0 { 92 } else { 58 };
                let x = match name {
                    "center" => 50 - w / 2,
                    "right" => 96 - w,
                    _ => 4,
                };
                line(x, x + w, y);
            }
        }
        _ => {}
    }
}

fn bar_cell(c: &mut Canvas, b: TextBtn, r: Rect, shown: &Shown, face: u16, pressed: bool) {
    let on = shown.1 || pressed;
    let st = if on { ButtonStyle::Selected } else if b == Done { ButtonStyle::Primary } else { ButtonStyle::Plain };
    if b == Size {
        ui_text(c, FontFace::Caps, ui_text_size(), ui_small_size(), rect_inflate(r, -ui_px(2.0)), &shown.0, 1, true, 0);
        return;
    }
    if b == Done {
        ui_button(c, r, IconKind::None, &shown.0, st);
        return;
    }
    ui_button(c, r, IconKind::None, "", st);
    let room = ui_room(r);
    let q = rect_inflate(room, -(room.h / 5).max(ui_px(14.0)).min(room.w / 6));
    if on {
        // (drawn black on white, then the other way round)
        canvas_fill(c, q, 255);
    }
    picture(c, b, &shown.0, face, q);
    if on {
        let clip = c.clip;
        canvas_invert(c, rect_intersect(q, clip));
    }
}

/// The bar, and the faces open under it, where they meet r (compose).
pub(super) fn bar_draw(a: &mut App, r: Rect) {
    let shown = bar_shown(a);
    let Some(face) = typing_box(a).map(|(b, _)| b.face) else { return };
    let App { screen: c, ed, .. } = a;
    let bar = &mut ed.as_deref_mut().unwrap().tt.bar;
    let clip = c.clip;
    canvas_set_clip(c, rect_intersect(clip, r));
    if rect_overlaps(r, bar.rect) {
        ui_panel_bare(c, bar.rect, ui_px(24.0), ui_px(4.0));
        for (&(b, q), look) in bar.cells.iter().zip(&shown) {
            if rect_overlaps(q, r) {
                bar_cell(c, b, q, look, face, bar.pressed == Some(b));
            }
        }
        if rect_contains_rect(r, bar.rect) {
            bar.shown = shown;
        }
    }
    if let Some((at, rows)) = bar.faces.as_ref().filter(|(at, _)| rect_overlaps(*at, r)) {
        ui_panel_bare(c, *at, ui_px(24.0), ui_px(4.0));
        for (i, q) in rows.iter().enumerate() {
            let on = i == face as usize || bar.face_pressed == Some(i);
            ui_button(c, *q, IconKind::None, "", if on { ButtonStyle::Selected } else { ButtonStyle::Plain });
            let family = text_family(i as u16);
            let room = face_room(*q);
            let em = face_em(family, room);
            // (white on black: its own box alone, clear of the row's corners)
            let ink = Rect { x: room.x + ui_px(8.0), y: room.y + room.h / 8, w: face_w(family, room) + ui_px(4.0), h: room.h * 4 / 5 };
            if on {
                canvas_fill(c, ink, 255);
            }
            let cap = (font_page_metrics(family).cap as f32 * em / PAGE_EM as f32) as i32;
            font_page_draw(c, PageFace { family, ..Default::default() }, em, (room.x + ui_px(10.0)) as f64, room.y + (room.h + cap) / 2, FONT_FAMILIES[family].name, 0);
            if on {
                let clip = c.clip;
                canvas_invert(c, rect_intersect(ink, clip));
            }
        }
    }
    c.clip = clip;
}

// ---- its contacts ----

/// Whether (x, y) is the bar's: on it, or anywhere while the faces are open under it (a tap beside them closes them).
pub(super) fn bar_at(s: &EditorState, x: i32, y: i32) -> bool {
    s.tt.typing() && (rect_contains(s.tt.bar.rect, x, y) || s.tt.bar.faces.is_some())
}

fn cell_at(bar: &TextBar, x: i32, y: i32) -> Option<(TextBtn, Rect)> {
    bar.cells.iter().find(|(_, r)| rect_contains(*r, x, y)).copied().filter(|&(b, _)| b != Size)
}

/// A contact that began on the bar or on the faces: pressed as it comes down, done at its lift if it was a tap.
pub(super) fn bar_pointer(a: &mut App, ph: i32, ev: &InEvent) {
    let (x, y) = (ev.x as i32, ev.y as i32);
    let bar = &mut ed(a).tt.bar;
    if ph == 0 {
        let row = bar.faces.as_ref().and_then(|(_, rows)| rows.iter().position(|r| rect_contains(*r, x, y)));
        bar.face_pressed = row;
        bar.pressed = if row.is_none() { cell_at(bar, x, y).map(|(b, _)| b) } else { None };
        let r = match row {
            Some(i) => bar.faces.as_ref().map_or(RECT_EMPTY, |(_, rows)| rows[i]),
            None => cell_at(bar, x, y).map_or(RECT_EMPTY, |(_, r)| r),
        };
        press_show(a, r);
        return;
    }
    if ph != 2 {
        return;
    }
    let (row, btn) = (bar.face_pressed.take(), bar.pressed.take());
    let r = match (row, btn) {
        (Some(i), _) => bar.faces.as_ref().map_or(RECT_EMPTY, |(_, rows)| rows[i]),
        (_, Some(b)) => bar.cells.iter().find(|&&(q, _)| q == b).map_or(RECT_EMPTY, |&(_, r)| r),
        _ => RECT_EMPTY,
    };
    let p = ed_ref(a).tt.press;
    let tap = !touch_cancelled(ev) && press_is_tap(&p, r);
    let open = ed_ref(a).tt.bar.faces.is_some();
    if !rect_is_empty(r) {
        compose(a, r);
        app_invalidate(a, r, RefreshMode::Fast);
        bar_settle(a, r);
    }
    match (row, btn) {
        (Some(i), _) if tap => {
            faces_close(a);
            typing_style(a, |b| b.face = i as u16);
            style_chosen(a, |s, b, _| s.text_face = b.face as i32);
        }
        (_, Some(Face)) if tap && open => {
            faces_close(a);
        }
        (_, Some(b)) if tap => {
            faces_close(a);
            bar_act(a, b);
        }
        // (beside the faces: they close, and nothing else is done)
        (None, None) if open => {
            faces_close(a);
        }
        _ => {}
    }
    bar_update(a);
}

/// A pressed button, shown now.
pub(super) fn press_show(a: &mut App, r: Rect) {
    if rect_is_empty(r) {
        return;
    }
    compose(a, r);
    live_push(&a.screen, r);
    display_present(&a.screen, r, RefreshMode::Fast);
}

/// Where a face's name is in its row of the list, and how large.
fn face_room(q: Rect) -> Rect {
    rect_inflate(ui_room(q), -ui_px(14.0))
}

fn face_em(family: usize, room: Rect) -> f32 {
    crate::font::font_page_whole_em(family, room.h as f32 * 0.62)
}

fn face_w(family: usize, room: Rect) -> i32 {
    let w = font_page_width(PageFace { family, ..Default::default() }, FONT_FAMILIES[family].name);
    (w as f32 * face_em(family, room) / PAGE_EM as f32).ceil() as i32
}

fn faces_open(a: &mut App) {
    let (aw, ah) = (a.w, a.h);
    let bar = &mut ed(a).tt.bar;
    let Some(&(_, cell)) = bar.cells.iter().find(|&&(b, _)| b == Face) else { return };
    let (pad, g) = (ui_px(12.0), ui_px(8.0));
    let n = TEXT_FACES.len() as i32;
    let top = bar.rect.y + bar.rect.h + g;
    let h = btn_h().min((ah - top - 2 * pad - g) / n - g);
    // (as wide as the longest name)
    let room = face_room(Rect { x: 0, y: 0, w: aw, h });
    let name = (0..n).map(|i| face_w(text_family(i as u16), room)).max().unwrap_or(0);
    let w = (name + ui_px(20.0) + aw - room.w + 2 * pad).clamp(ui_px(400.0), aw - 2 * pad);
    let at = Rect { x: (cell.x + cell.w / 2 - w / 2).clamp(pad, aw - pad - w), y: top, w, h: n * (h + g) - g + 2 * pad };
    let rows = (0..n).map(|i| Rect { x: at.x + pad, y: at.y + pad + i * (h + g), w: w - 2 * pad, h }).collect();
    bar.faces = Some((at, rows));
    compose(a, at);
    app_invalidate(a, at, RefreshMode::Ui);
}

/// The faces put away. Whether they were open.
pub(super) fn faces_close(a: &mut App) -> bool {
    let Some((at, _)) = ed(a).tt.bar.faces.take() else { return false };
    compose(a, at);
    app_invalidate(a, at, RefreshMode::Ui);
    true
}

/// What a button does.
pub(super) fn bar_act(a: &mut App, b: TextBtn) {
    let Some(kind) = typing_box(a).map(|(_, buf)| md_lines_are(buf.text(), buf.anchor(), buf.caret())) else { return };
    let to = |on: LineKind| if kind == Some(on) { LineKind::Plain } else { on };
    let dpi = a.dpi;
    let btn = b;
    match b {
        Smaller => typing_style(a, |b| b.set_size_hmm(TEXT_SIZES_HMM.iter().rev().copied().find(|&s| s < b.size_hmm(dpi) - 5).unwrap_or(TEXT_SIZES_HMM[0]), dpi)),
        Larger => typing_style(a, |b| b.set_size_hmm(TEXT_SIZES_HMM.iter().copied().find(|&s| s > b.size_hmm(dpi) + 5).unwrap_or(TEXT_SIZES_HMM[TEXT_SIZES_HMM.len() - 1]), dpi)),
        Size => {}
        Heading => typing_lines(a, match kind {
            Some(LineKind::Heading(n @ 1..=2)) => LineKind::Heading(n + 1),
            Some(LineKind::Heading(_)) => LineKind::Plain,
            _ => LineKind::Heading(1),
        }),
        Bold => typing_edits(a, |text, anchor, caret| md_emphasis_word(text, anchor, caret, "**")),
        Italic => typing_edits(a, |text, anchor, caret| md_emphasis_word(text, anchor, caret, "*")),
        List => typing_lines(a, to(LineKind::Item)),
        Task => typing_lines(a, to(LineKind::Task)),
        Link => typing_link_button(a),
        Face => faces_open(a),
        Align => typing_style(a, |b| {
            b.align = match b.align {
                TEXT_LEFT => TEXT_CENTER,
                TEXT_CENTER => TEXT_RIGHT,
                _ => TEXT_LEFT,
            }
        }),
        Keys => {
            let up = !ed_ref(a).tt.kb.open;
            keys_asked(a, up);
        }
        Done => {
            text_leave(a);
        }
    }
    match btn {
        Smaller | Larger => style_chosen(a, |s, b, dpi| s.text_size = b.size_hmm(dpi)),
        Align => style_chosen(a, |s, b, _| s.text_align = b.align as i32),
        _ => {}
    }
}

/// The lines at the caret or in the selection made `kind`.
pub(super) fn typing_lines(a: &mut App, kind: LineKind) {
    typing_edits(a, |text, anchor, caret| md_set_lines(text, anchor, caret, kind));
}

/// What a button makes of the text, one step of the text's own undo.
pub(super) fn typing_edits(a: &mut App, f: impl Fn(&str, usize, usize) -> Option<crate::notemd::Edits>) {
    typing_do(a, |buf| {
        let e = f(buf.text(), buf.anchor(), buf.caret());
        apply_edits(buf, e)
    });
}

/// `editor.texttool.bar.KEY`: rect, rows, faces (1: open), or a button's name for what it shows (`heading`, `bold`:
/// the label or picture, `*` before it when it is on).
pub(super) fn bar_probe(a: &App, key: &str) -> Option<String> {
    let bar = &ed_ref(a).tt.bar;
    let r = bar.rect;
    match key {
        "rect" => return Some(format!("{},{},{},{}", r.x, r.y, r.w, r.h)),
        "rows" => return Some(bar.cells.iter().map(|(_, r)| r.y).collect::<std::collections::BTreeSet<_>>().len().to_string()),
        "narrowest" => return bar.cells.iter().map(|(_, r)| r.w).min().map(|w| w.to_string()),
        "faces" => return Some((bar.faces.is_some() as i32).to_string()),
        _ => {}
    }
    let i = bar.cells.iter().position(|&(b, _)| bar_name(b) == key)?;
    let (label, on) = bar_shown(a).into_iter().nth(i)?;
    Some(if on { format!("*{label}") } else { label })
}

/// Where button NAME of the bar is, or `face.N`, a row of the faces.
pub(super) fn bar_point(s: &EditorState, name: &str) -> Option<Rect> {
    if let Some(i) = name.strip_prefix("face.") {
        return s.tt.bar.faces.as_ref()?.1.get(i.parse::<usize>().ok()?).copied();
    }
    s.tt.bar.cells.iter().find(|&&(b, _)| bar_name(b) == name).map(|&(_, r)| r)
}

fn bar_name(b: TextBtn) -> String {
    format!("{b:?}").to_lowercase()
}
