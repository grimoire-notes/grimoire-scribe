//! Saved pens (2.4, issue #397): the pen in use (its tool, tip, pen feel and white ink) saved under a name, picked
//! again from the tool picker, renamed, deleted, and pinned to the toolbar like a tool. The data and its
//! settings.ini lines are store.rs's (SavedPen, settings_saved_*); this lays out and draws the picker's Saved pens
//! row and the panel's button for a pinned one, for the editor that hosts them.
//!
//! A pick writes the saved pen into its tool's own pen feel (settings_saved_pick), as a quick size writes a width:
//! there is no second, active preset beside the tool's own settings, so Pen feel, the quick sizes card, a page's
//! strokes and an older version all see one pen feel per tool, and the saved pen shows as the pen in use exactly
//! while that tool's settings still match it (settings_saved_in_use).
//!
//! Layout (logical px at 300 dpi, scaled with ui_px), under the picker's ink row, 16 px below it and as wide as its
//! grid: a header row 78 px tall (the title row's buttons' height) with "Saved pens" at the left and Save pen at the
//! right, or, while a saved pen is held, its Rename, Delete and Done side by side; then, 16 px under it, the saved
//! pens four to a row, 110 px tall and 16 px apart, each its tool's icon and its name.

use crate::prelude::*;

/// The saved pens' columns in the picker: four, so that SAVED_PENS_MAX take three rows.
pub const SP_COLS: i32 = 4;

fn u(v: f32) -> i32 {
    ui_px(v)
}

/// The header row's height (the picker's title buttons').
pub fn savedpens_header_h() -> i32 {
    u(78.0)
}
fn gap() -> i32 {
    u(16.0)
}
fn cell_h() -> i32 {
    u(110.0)
}

/// The height the Saved pens section adds under the ink row for `n` saved pens: its gap, its header, and the rows
/// of pens with the gaps between (none without a pen).
pub fn savedpens_height(n: usize) -> i32 {
    let rows = (n as i32 + SP_COLS - 1) / SP_COLS;
    let mut h = gap() + savedpens_header_h();
    if rows > 0 {
        h += gap() + rows * cell_h() + (rows - 1) * gap();
    }
    h
}

/// Where the section's parts are, for a section whose top-left (its header's) is (x, y), `w` wide, with `n` pens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpLayout {
    pub header: Rect,
    /// the header's three buttons while a pen is held: Rename, Delete, Done
    pub actions: [Rect; 3],
    pub cells: Vec<Rect>,
}

pub fn savedpens_layout(x: i32, y: i32, w: i32, n: usize) -> SpLayout {
    let hh = savedpens_header_h();
    let header = Rect { x, y, w, h: hh };
    let aw = (w - 2 * gap()) / 3;
    let mut actions = [RECT_EMPTY; 3];
    for (i, r) in actions.iter_mut().enumerate() {
        *r = Rect { x: x + i as i32 * (aw + gap()), y, w: aw, h: hh };
    }
    let cw = (w - (SP_COLS - 1) * gap()) / SP_COLS;
    let cells = (0..n as i32)
        .map(|i| Rect {
            x: x + (i % SP_COLS) * (cw + gap()),
            y: y + hh + gap() + (i / SP_COLS) * (cell_h() + gap()),
            w: cw,
            h: cell_h(),
        })
        .collect();
    SpLayout { header, actions, cells }
}

/// The name a saved pen shows: its own (as the screens show a notebook's, ui_name_label), or its tool's for one
/// saved without a name (a file written by hand).
pub fn savedpens_label(p: &SavedPen) -> String {
    if p.name.is_empty() {
        return tool_label(p.tool).to_string();
    }
    let mut buf = String::new();
    ui_name_label(p.name.as_str(), &mut buf, SAVED_PEN_NAME_LEN * 2).to_string()
}

/// The name Save pen offers for a new saved pen of tool `t`: the tool's name and the first number from 1 that no
/// saved pen is named with ("Pencil 1", then "Pencil 2"), whole within SAVED_PEN_NAME_LEN.
pub fn savedpens_default_name(s: &Settings, t: ToolKind) -> String {
    let n = settings_saved_count(s);
    let base = tool_label(t);
    let mut i = 1;
    loop {
        let name = format!("{base} {i}");
        if !s.saved[..n].iter().any(|p| p.name.as_str() == name) {
            return name;
        }
        i += 1;
    }
}

/// A button of the picker's title row's look, at r: its icon at the left and its label in capitals beside it.
pub fn savedpens_draw_button(c: &mut Canvas, r: Rect, icon: IconKind, label: &str, st: ButtonStyle) {
    ui_button(c, r, IconKind::None, "", st);
    let fg = if st == ButtonStyle::Selected {
        255
    } else if st == ButtonStyle::Disabled {
        170
    } else {
        0
    };
    let hs = ui_small_size();
    let hi = r.h - u(24.0);
    let lx = u(14.0) + hi + u(10.0);
    ui_icon(c, icon, Rect { x: r.x + u(14.0), y: r.y + (r.h - hi) / 2, w: hi, h: hi }, fg);
    ui_text(c, FontFace::Caps, hs, hs, Rect { x: r.x + lx, y: r.y, w: r.w - lx - u(16.0), h: r.h }, label, 1, true, fg);
}

/// The width such a button needs for `label`, within [min_w, max_w] (the picker's Pin and Select are measured so).
pub fn savedpens_button_w(label: &str, min_w: i32, max_w: i32) -> i32 {
    let hi = savedpens_header_h() - u(24.0);
    clampi(u(14.0) + hi + u(10.0) + font_measure(FontFace::Caps, ui_small_size(), label) + u(16.0), min_w, max_w)
}

/// Its tool's icon at r, drawn hollow for a pen of white ink (as the panel draws the pen in use that draws white).
fn pen_icon(c: &mut Canvas, p: &SavedPen, r: Rect, fg: u8, bg: u8) {
    if p.white {
        ui_icon_hollow(c, ui_tool_icon(p.tool.0), r, fg, bg);
    } else {
        ui_icon(c, ui_tool_icon(p.tool.0), r, fg);
    }
}

fn colors(st: ButtonStyle) -> (u8, u8) {
    match st {
        ButtonStyle::Selected => (255, 0),
        ButtonStyle::Disabled => (170, 255),
        _ => (0, 255),
    }
}

/// A saved pen's cell in the picker, at r: its tool's icon at the left, its name beside it on up to two lines
/// (cut with an ellipsis where it is longer, as names are). Selected: the pen in use (in Pin mode, a pinned one);
/// Primary (the thick edge): the one held, whose Rename and Delete show.
pub fn savedpens_draw_cell(c: &mut Canvas, r: Rect, p: &SavedPen, st: ButtonStyle) {
    ui_button(c, r, IconKind::None, "", st);
    let (fg, bg) = colors(st);
    let side = r.h - u(28.0);
    let ir = Rect { x: r.x + u(14.0), y: r.y + u(14.0), w: side, h: side };
    pen_icon(c, p, ir, fg, bg);
    let nx = ir.x + ir.w + u(10.0);
    let nr = Rect { x: nx, y: r.y + u(10.0), w: r.x + r.w - u(14.0) - nx, h: r.h - u(20.0) };
    let px = ui_small_size();
    ui_text_name(c, FontFace::Regular, px, px * 0.8, nr, &savedpens_label(p), 2, fg);
}

/// A pinned saved pen's button on the panel, at r: its tool's icon over its name, on one line under it, so that two
/// saved pens of one tool can be told apart. The name is centered where it fits (shrunk to 0.6 of its size first),
/// else cut with an ellipsis as names are. Selected while it is the pen in use.
pub fn savedpens_draw_pin(c: &mut Canvas, r: Rect, p: &SavedPen, st: ButtonStyle) {
    ui_button(c, r, IconKind::None, "", st);
    let (fg, bg) = colors(st);
    let inner = rect_inflate(r, -u(12.0));
    let lh = (inner.h as f32 * 0.34) as i32;
    let side = inner.h - lh;
    pen_icon(c, p, Rect { x: inner.x + (inner.w - side) / 2, y: inner.y, w: side, h: side }, fg, bg);
    let nr = Rect { x: inner.x, y: inner.y + side, w: inner.w, h: lh };
    let label = savedpens_label(p);
    let px = (lh as f32).min(ui_small_size());
    let fit = font_fit_px(FontFace::Regular, px, px * 0.6, &label, nr.w);
    if fit > 0.0 {
        font_draw_centered(c, FontFace::Regular, fit, nr, &label, fg);
    } else {
        ui_text_name(c, FontFace::Regular, px * 0.6, px * 0.6, nr, &label, 1, fg);
    }
}

/// The section's texts, looked up where drawn.
pub fn savedpens_title() -> &'static str {
    // TRANSLATORS: the heading of the tool picker's row of saved pens (named pens of the user's own, each a tool
    // with its pen feel), at the left of the Save pen button: about 520 px at 34 px in capitals, shrinking to fit.
    c_("panel", "Saved pens")
}
pub fn savedpens_save_label() -> &'static str {
    // TRANSLATORS: the tool picker's button that saves the pen in use (its tool, pen feel and ink) under a name, to
    // pick again later; beside a plus. 116 px at 34 px, the button widens for a longer word (to half the picker).
    c_("panel", "Save pen")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pen(name: &str, t: ToolKind) -> SavedPen {
        let mut p = SavedPen { id: 1, tool: t, ..Default::default() };
        p.name.set(name);
        p
    }

    #[test]
    fn heights_grow_by_rows_of_four() {
        ui_init(300.0);
        // The header alone without a pen; one row for 1 to 4 pens; three rows for the twelve kept.
        assert_eq!(savedpens_height(0), 16 + 78);
        assert_eq!(savedpens_height(1), 16 + 78 + 16 + 110);
        assert_eq!(savedpens_height(4), savedpens_height(1));
        assert_eq!(savedpens_height(5), 16 + 78 + 16 + 2 * 110 + 16);
        assert_eq!(savedpens_height(SAVED_PENS_MAX), 16 + 78 + 16 + 3 * 110 + 2 * 16);
    }

    #[test]
    fn cells_fill_rows_left_to_right() {
        ui_init(300.0);
        let l = savedpens_layout(100, 1000, 1056, 6);
        assert_eq!(l.cells.len(), 6);
        assert_eq!(l.cells[0], Rect { x: 100, y: 1000 + 78 + 16, w: 252, h: 110 });
        assert_eq!(l.cells[3].x, 100 + 3 * (252 + 16));
        assert_eq!(l.cells[4], Rect { x: 100, y: 1000 + 78 + 16 + 110 + 16, w: 252, h: 110 });
        // Rename, Delete and Done share the header's width.
        assert_eq!(l.actions[0].x, 100);
        assert_eq!((l.actions[1].x, l.actions[2].x, l.actions[2].w), (100 + 341 + 16, 100 + 2 * (341 + 16), 341));
        assert!(l.actions.iter().all(|r| r.y == 1000 && r.h == 78));
    }

    #[test]
    fn default_names_take_the_next_number() {
        let mut s = Settings::default();
        assert_eq!(savedpens_default_name(&s, TOOL_PENCIL), "Pencil 1");
        s.saved[0] = pen("Pencil 1", TOOL_PENCIL);
        s.saved[1] = pen("Pencil 3", TOOL_PENCIL);
        s.nsaved = 2;
        assert_eq!(savedpens_default_name(&s, TOOL_PENCIL), "Pencil 2");
        s.saved[2] = pen("Pencil 2", TOOL_PENCIL);
        s.nsaved = 3;
        assert_eq!(savedpens_default_name(&s, TOOL_PENCIL), "Pencil 4");
        assert_eq!(savedpens_default_name(&s, TOOL_MARKER), "Marker 1");
    }

    #[test]
    fn a_pen_without_a_name_shows_its_tool() {
        assert_eq!(savedpens_label(&pen("", TOOL_MARKER)), "Marker");
        assert_eq!(savedpens_label(&pen("2H sketch", TOOL_PENCIL)), "2H sketch");
    }
}
