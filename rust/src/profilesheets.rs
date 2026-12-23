//! profilesheets.rs: the sheets of the profile page (issue #662; docs/DESIGN.md, The profile page), each over the page and
//! about one thing on it: You (the masthead), Layout, Add, and what Featured, Shelf and Ledger show. profile.rs opens them,
//! hands them its contacts and shows what they changed.
//!
//! - Nothing on a sheet waits for its Done: a change is kept as it is made and the page behind it is drawn with it. Done, Back
//!   and a tap beside the sheet are the same.
//! - They are the app's own sheets, rows, ticks and buttons, in the look in use here, never in the page's.

use crate::globalui::*;
use crate::inkbox::InkFor;
use crate::prelude::*;
use crate::profile::{no_room, open_ink, open_pages, open_pixels, open_stickers, open_typing, Over, ProfileState, Typed};
use crate::profileedit::*;
use crate::profilefile::*;
use crate::profilelayout::*;
use crate::profileview::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sheet {
    You,
    Layout,
    Add,
    Featured,
    Shelf,
    Ledger,
}
/// A notebook of the shelf's list. One with no id stands for none here: its title came with the profile from elsewhere.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Book {
    pub id: String,
    pub title: String,
    pub folder: String,
}

const S_DONE: i32 = 100;
/// Layout: a layout (arg: which of LAYOUTS), a paper (of PAPERS), Start over and its question's answers
const S_LAYOUT: i32 = 101;
const S_PAPER: i32 = 102;
const S_START: i32 = 103;
const S_KEEP: i32 = 104;
const S_OVER: i32 = 105;
/// Add: a block's button (arg: which of `profile_blocks`)
const S_ADD: i32 = 106;
/// You: Pixels or Draw (0, 1), the cells each way, the editor or the box for the picture, taking it off, and the three lines
const S_KIND: i32 = 107;
const S_CELLS: i32 = 108;
const S_MAKE: i32 = 109;
const S_PICTURE_OFF: i32 = 110;
const S_NAME: i32 = 111;
const S_HAND: i32 = 112;
const S_LINE: i32 = 113;
/// Featured: a work's title, its two buttons (arg: which work), one more, and where it comes from (0 Stickers, 1 a page)
const S_TITLE: i32 = 114;
const S_CHANGE: i32 = 115;
const S_WORK_OFF: i32 = 116;
const S_WORK_ADD: i32 = 117;
const S_FROM: i32 = 118;
/// Shelf: a notebook (arg: which of the list), its pages
const S_BOOK: i32 = 119;
const S_PREV: i32 = 120;
const S_NEXT: i32 = 121;
/// Ledger: a line (arg: which of LEDGER_LINES)
const S_FACT: i32 = 122;

/// The cells each way a new picture can have.
const CELLS: [i32; 3] = [16, 32, 64];

pub(crate) fn open(s: &mut ProfileState, sheet: Sheet) {
    match sheet {
        Sheet::You => {
            s.draws = matches!(s.parts.picture, Some(Art::Ink(_)));
            let now = s.parts.picture.as_ref().and_then(|p| if let Art::Pixels(g) = p { Some(g) } else { None });
            s.cells = pixel_picture_side(now).unwrap_or(32);
        }
        Sheet::Shelf => s.read_library(),
        Sheet::Layout | Sheet::Add | Sheet::Featured | Sheet::Ledger => {}
    }
    s.sheet = Some(sheet);
}

// ---- drawing ----

/// Between two parts of a sheet, and a part's caption.
fn gap() -> i32 {
    ui_px(30.0)
}
fn caption_h() -> i32 {
    ui_px(56.0)
}
fn done_h() -> i32 {
    ui_px(120.0)
}
/// A sheet whose inside is h px high over its Done, drawn: what is inside it, over Done, and the row of that.
fn sheet_box(c: &mut Canvas, hits: &mut HitList, card: &mut Rect, title: &str, h: i32) -> (Rect, Rect) {
    let some = Rect::new(0, 0, 1000, 1000);
    let edges = some.h - ui_sheet_inner(some, true).h;
    *card = crate::library::sheet_rect(c.w, c.h, h + gap() + done_h() + edges);
    gui_sheet_ground(c, c.w, c.h, *card);
    let inside = ui_sheet(c, *card, title);
    let foot = Rect::new(inside.x, inside.y + inside.h - done_h(), inside.w, done_h());
    let w = ui_px(340.0);
    button(c, hits, Rect::new(foot.x + foot.w - w, foot.y, w, foot.h), tr("Done"), ButtonStyle::Plain, S_DONE, 0);
    (Rect { h: inside.h - done_h() - gap(), ..inside }, foot)
}
fn button(c: &mut Canvas, hits: &mut HitList, r: Rect, label: &str, st: ButtonStyle, id: i32, arg: i32) {
    ui_button(c, r, IconKind::None, label, st);
    if st != ButtonStyle::Disabled {
        hits_add(hits, r, id, arg);
    }
}
fn caption(c: &mut Canvas, x: i32, y: i32, w: i32, text: &str) {
    font_draw_left(c, FontFace::Bold, ui_small_size(), Rect::new(x, y, w, ui_px(44.0)), text, 0);
}
/// What was typed, in a well: a tap opens the keyboard on it. Empty, it says what goes in it.
fn field(c: &mut Canvas, hits: &mut HitList, r: Rect, text: &str, hint: &str, id: i32, arg: i32) {
    ui_well(c, r, gui_ends(spec().field_ends, r.h), spec().field_outline, ui_px(3.0));
    let room = rect_inflate(ui_well_room(r), 0);
    let room = Rect::new(room.x + ui_px(28.0), room.y, room.w - ui_px(56.0), room.h);
    if text.is_empty() {
        ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), room, hint, 1, false, ui_gray(GUI_GRAY_MUTED));
    } else {
        font_draw_left_name(c, FontFace::Regular, ui_text_size(), room, text, 0);
    }
    hits_add(hits, r, id, arg);
}
/// A line of a list that is ticked or not.
fn tick_row(c: &mut Canvas, r: Rect, label: &str, beside: &str, on: bool, name: bool) {
    ui_row_box(c, r, ButtonStyle::Plain);
    let room = ui_room(r);
    let side = ui_px(64.0);
    let b = Rect::new(room.x + ui_row_pad(), room.y + (room.h - side) / 2, side, side);
    ui_tick_box(c, b, ui_px(10.0), on, ui_px(4.0));
    if on {
        ui_icon(c, IconKind::Check, rect_inflate(b, -ui_px(8.0)), 255);
    }
    let x = b.x + side + ui_row_gap();
    let right = room.x + room.w - ui_row_pad();
    let w = if beside.is_empty() { 0 } else { font_measure(FontFace::Regular, ui_small_size(), beside).min((right - x) / 3) };
    let text = Rect::new(x, room.y, right - x - if w > 0 { w + ui_row_gap() } else { 0 }, room.h);
    if name {
        ui_text_name(c, FontFace::Regular, ui_text_size(), ui_small_size(), text, label, 1, 0);
        font_draw_left_name(c, FontFace::Regular, ui_small_size(), Rect::new(right - w, room.y, w + 1, room.h), beside, ui_gray(GUI_GRAY_MUTED));
    } else {
        ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), text, label, 2, false, 0);
    }
}

pub(crate) fn draw(s: &mut ProfileState, c: &mut Canvas) {
    let (mut hits, mut card) = (HitList::default(), RECT_EMPTY);
    match s.sheet {
        Some(Sheet::You) => draw_you(s, c, &mut hits, &mut card),
        Some(Sheet::Layout) => draw_layout(s, c, &mut hits, &mut card),
        Some(Sheet::Add) => draw_add(s, c, &mut hits, &mut card),
        Some(Sheet::Featured) => draw_featured(s, c, &mut hits, &mut card),
        Some(Sheet::Shelf) => draw_shelf(s, c, &mut hits, &mut card),
        Some(Sheet::Ledger) => draw_ledger(s, c, &mut hits, &mut card),
        None => {}
    }
    (s.hits, s.card) = (hits, card);
}

/// You: the picture, the name, the line by hand and the typed one, as the masthead has them.
fn draw_you(s: &ProfileState, c: &mut Canvas, hits: &mut HitList, card: &mut Rect) {
    let (cap, field_h, box_h, plate) = (caption_h(), gui_field_h(), ui_px(136.0), ui_px(384.0));
    let lines_h = 3 * cap + 2 * field_h + box_h + 2 * gap();
    // (on a screen held sideways the picture at the left, the lines at its right)
    let wide = c.w > c.h;
    let h = if wide { (cap + plate).max(lines_h) } else { cap + plate + gap() + lines_h };
    // TRANSLATORS: the title of the sheet with its owner's part of the profile page: a picture, a name, a line by hand, a typed
    // line.
    let (inside, _) = sheet_box(c, hits, card, tr("You"), h);
    let across = if wide { plate + gap() + ui_px(310.0) } else { inside.w };

    // the picture as it is on the page, and beside it what makes one
    // TRANSLATORS: over the picture on the sheet You.
    caption(c, inside.x, inside.y, across, tr("Picture"));
    let at = Rect::new(inside.x, inside.y + cap, plate, plate);
    canvas_fill(c, at, 255);
    match &s.parts.picture {
        Some(art) => {
            art_shown(c, rect_inflate(at, -ui_px(4.0)), art);
            ui_picture_frame(c, at, 0, 0, ui_px(3.0));
        }
        None => ui_dash_rect(c, at, ui_px(3.0), ui_px(12.0), ui_px(9.0), 0),
    }
    hits_add(hits, at, S_MAKE, 0);
    let (x, w) = (at.x + plate + gap(), (across - plate - gap()).min(ui_px(700.0)));
    let (row_h, between) = (ui_px(84.0), ui_px(16.0));
    let row = |i: i32| Rect::new(x, at.y + i * (row_h + between), w, row_h);
    let kinds = [
        // TRANSLATORS: how the picture on the profile page is made, two halves of one switch on the sheet You: of pixels, in the
        // pixel editor (155 px at 34 to 44 px sideways, 330 upright).
        tr("Pixels"),
        // TRANSLATORS: the other half of that switch, as wide: the picture is drawn with the pen.
        tr("Draw"),
    ];
    let make = if s.draws {
        // TRANSLATORS: a button on the sheet You (310 px at 34 to 44 px sideways, 700 upright): the box to draw the picture in opens.
        tr("Draw it")
    } else {
        // TRANSLATORS: a button on the sheet You (310 px at 34 to 44 px sideways, 700 upright): the pixel editor opens with the picture.
        tr("Open the editor")
    };
    // (the switch's words as large as the button's under it)
    let size = ui_button_text_px(row(2), make, ButtonStyle::Plain).clamp(ui_small_size(), ui_text_size());
    for (i, r) in crate::library::settings_strip(c, row(0), 2, s.draws as i32).into_iter().enumerate() {
        ui_text(c, FontFace::Bold, size, ui_small_size(), rect_inflate(ui_room(r), -ui_px(8.0)), kinds[i], 1, true, if (i == 1) == s.draws { 255 } else { 0 });
        hits_add(hits, r, S_KIND, i as i32);
    }
    if !s.draws {
        let cw = (w - 2 * between) / 3;
        for (i, n) in CELLS.into_iter().enumerate() {
            let r = Rect { x: x + i as i32 * (cw + between), w: cw, ..row(1) };
            gui_chip(c, r, &n.to_string(), s.cells == n);
            hits_add(hits, r, S_CELLS, n);
        }
    }
    button(c, hits, row(if s.draws { 1 } else { 2 }), make, ButtonStyle::Plain, S_MAKE, 0);
    if s.parts.picture.is_some() {
        // TRANSLATORS: a button under that one, as wide: the profile page has no picture any more.
        button(c, hits, row(3), tr("Take it off"), ButtonStyle::Plain, S_PICTURE_OFF, 0);
    }

    let (x, w, mut y) = if wide { (inside.x + across + 2 * gap(), inside.w - across - 2 * gap(), inside.y) } else { (inside.x, inside.w, at.y + plate + gap()) };
    // TRANSLATORS: over the field with the owner's name on the sheet You.
    caption(c, x, y, w, c_("you", "Name"));
    y += cap;
    // TRANSLATORS: in the empty field for the name on the sheet You (700 px at 44 px), in gray.
    field(c, hits, Rect::new(x, y, w, field_h), &s.profile.name, c_("profile", "Your name"), S_NAME, 0);
    y += field_h + gap();
    // TRANSLATORS: over the line of handwriting under the name on the profile page, on the sheet You: a motto, a signature.
    caption(c, x, y, w, c_("profile", "A line by hand"));
    y += cap;
    let strip = Rect::new(x, y, (ui_px(HAND_W as f32) + 2 * ui_px(28.0)).min(w - ui_px(220.0)), box_h);
    ui_box(c, strip, ui_px(spec().button_corner), 0, ui_px(3.0));
    let room = Rect::new(strip.x + ui_px(28.0), strip.y + ui_px(14.0), strip.w - ui_px(56.0), box_h - ui_px(28.0));
    if let Some(g) = &s.parts.line {
        ink_shown(c, room, g, true);
    }
    // (as far over the foot as the ink's own is, at the size it has here)
    let k = (room.w as f32 / HAND_W as f32).min(room.h as f32 / HAND_H as f32).min(1.0);
    ui_hline(c, room.x, room.x + room.w, room.y + room.h - ((HAND_H - HAND_RULE) as f32 * k) as i32, ui_px(2.0), 0);
    hits_add(hits, strip, S_HAND, 0);
    let write = if s.parts.line.is_some() {
        // TRANSLATORS: the button beside the line by hand on the sheet You: a box to write it in opens, with what is there. 220 px at
        // 34 to 44 px sideways, 400 upright, one line or two.
        tr("Write again")
    } else {
        // TRANSLATORS: the same button while there is no line by hand yet.
        tr("Write it")
    };
    let bx = strip.x + strip.w + gap();
    button(c, hits, Rect::new(bx, y, (x + w - bx).min(ui_px(400.0)), box_h), write, ButtonStyle::Plain, S_HAND, 0);
    y += box_h + gap();
    // TRANSLATORS: over the field with the typed line under the name on the profile page, on the sheet You, and the keyboard's
    // title while it is typed.
    caption(c, x, y, w, tr("A typed line"));
    y += cap;
    let count = cformat!(tr("%d of %d"), s.profile.line.chars().count() as i32, PROFILE_LINE_MAX as i32);
    let cw = font_measure(FontFace::Regular, ui_small_size(), &cformat!(tr("%d of %d"), PROFILE_LINE_MAX as i32, PROFILE_LINE_MAX as i32)) + ui_px(24.0);
    // TRANSLATORS: in the empty field for the typed line on the sheet You (600 px at 34 to 44 px), in gray.
    field(c, hits, Rect::new(x, y, w - cw, field_h), &s.profile.line, tr("A few words, if you like"), S_LINE, 0);
    font_draw_left(c, FontFace::Regular, ui_small_size(), Rect::new(x + w - cw + ui_px(24.0), y, cw, field_h), &count, 0);
}

/// Layout: the three layouts as this page would be in each, the four papers, and the way back to the first page.
fn draw_layout(s: &ProfileState, c: &mut Canvas, hits: &mut HitList, card: &mut Rect) {
    let wide = c.w > c.h;
    let (cap, label, note) = (caption_h(), ui_px(96.0), ui_px(116.0));
    let inner = |c: &Canvas| ui_sheet_inner(crate::library::sheet_rect(c.w, c.h, ui_px(1000.0)), true).w;
    let all = inner(c);
    // (sideways the papers stand beside the layouts)
    let between = if wide { ui_px(36.0) } else { ((all - 4 * ui_px(250.0)) / 3).min(ui_px(110.0)) };
    let tw = if wide { ((all - 6 * between - 2 * gap()) / 7).min(ui_px(230.0)) } else { ui_px(250.0) };
    let th = tw * PAGE_H / PAGE_W;
    let edge = ui_px(10.0);
    let part = cap + edge + th + label;
    let (inside, foot) = sheet_box(c, hits, card, tr("Layout"), if wide { part + note } else { 2 * part + note + gap() });
    let tile = |x: i32, y: i32, i: i32| Rect::new(x + edge + i * (tw + between), y + cap + edge, tw, th);
    let framed = |c: &mut Canvas, hits: &mut HitList, r: Rect, name: &str, on: bool, id: i32, i: usize| {
        ui_picture_frame(c, rect_inflate(r, if on { edge } else { 0 }), ui_px(12.0), 0, if on { ui_px(9.0) } else { ui_px(3.0) });
        paper_tile_label(c, r, edge, between, name, on);
        hits_add(hits, Rect { h: th + label, ..r }, id, i as i32);
    };

    // TRANSLATORS: over the three small pictures of layouts on the profile page's sheet Layout.
    caption(c, inside.x, inside.y, inside.w, tr("Blocks"));
    let (now, view) = (page_layout(&s.profile.layout).id, s.view());
    for (i, l) in LAYOUTS.iter().enumerate() {
        let r = tile(inside.x, inside.y, i as i32);
        let mut p = s.profile.clone();
        set_layout(&mut p, l.id);
        let v = View { profile: &p, ..view };
        layout_picture(c, r, &profile_places(&v));
        let name = match l.id {
            // TRANSLATORS: a layout of the profile page, under a small picture of it (250 px at 31 px, one line or two).
            "two" => tr("Two columns"),
            // TRANSLATORS: a layout of the profile page, as wide: its blocks side by side in rows, as cards on a board.
            "board" => c_("layout", "Board"),
            // TRANSLATORS: a layout of the profile page, as wide: its blocks one under another.
            _ => c_("layout", "Column"),
        };
        framed(c, hits, r, name, l.id == now, S_LAYOUT, i);
        if let Some(text) = no_room(&profile_left_off(&v)) {
            let w = tw + between - ui_px(16.0);
            // (under the name, which has one line or two)
            let (px, line) = (ui_small_size() * 0.9, ui_px(37.0));
            let under = if font_measure(FontFace::Regular, px, name) > tw { label } else { ui_px(76.0) };
            let h = font_wrap_lines(FontFace::Regular, px, &text, w, None).clamp(1, 3) * line;
            font_draw_wrapped(c, FontFace::Regular, px, Rect::new(r.x + (tw - w) / 2, r.y + th + under, w, h), &text, 3, line, true, 0);
        }
    }
    let (x, y) = if wide { (inside.x + 3 * (tw + between) + 2 * gap(), inside.y) } else { (inside.x, inside.y + part + note + gap()) };
    caption(c, x, y, inside.x + inside.w - x, tr("Paper"));
    for (i, id) in PAPERS.into_iter().enumerate() {
        let r = tile(x, y, i as i32);
        paper_picture(c, r, id);
        let name = match id {
            "blank" => paper_label(PAPER_BLANK),
            "dots" => paper_label(PAPER_DOTS),
            // TRANSLATORS: a paper of the profile page: lines across it, under its small picture (250 px at 31 px).
            "ruled" => c_("paper", "Ruled"),
            _ => paper_label(PAPER_GRID),
        };
        framed(c, hits, r, name, id == paper_now(&s.profile), S_PAPER, i);
    }
    // TRANSLATORS: a button at the foot of the profile page's sheet Layout, and the answer that does it (about 480 px at 44 px):
    // the page is laid out again as it first was. What was written, drawn and chosen stays.
    let st = tr("Start over");
    let w = ui_px(340.0).max(ui_button_need_w(foot.h, IconKind::None, st, ButtonStyle::Plain)).min(foot.w - ui_px(340.0) - gap());
    button(c, hits, Rect { w, ..foot }, st, ButtonStyle::Plain, S_START, 0);
}
/// A page this small: its masthead as a plate and two lines, its blocks as boxes with a heading.
fn layout_picture(c: &mut Canvas, r: Rect, places: &[(&str, Rect)]) {
    canvas_fill(c, r, 255);
    // (clear of the corners its frame cuts)
    let r = rect_inflate(r, -ui_px(8.0));
    let on = |q: Rect| {
        let (x, y) = (r.x + q.x * r.w / PAGE_W, r.y + q.y * r.h / PAGE_H);
        Rect::new(x, y, r.x + (q.x + q.w) * r.w / PAGE_W - x, r.y + (q.y + q.h) * r.h / PAGE_H - y)
    };
    let (thin, thick) = (ui_px(3.0), ui_px(6.0));
    for (word, q) in places {
        if *word == MASTHEAD {
            // (the picture over the name in a column, beside it over the whole page)
            let stacked = q.w < PAGE_W / 2;
            let side = if stacked { PICTURE_SIDE } else { q.h };
            canvas_fill(c, on(Rect::new(q.x, q.y, side, side)), 0);
            let (x, y) = if stacked { (q.x, q.y + side + 90) } else { (q.x + side + 60, q.y + 60) };
            for (i, w) in [520, 380].into_iter().enumerate() {
                let line = on(Rect::new(x, y + i as i32 * 100, w, 10));
                ui_hline(c, line.x, line.x + line.w, line.y, thick, 0);
            }
        } else {
            let b = on(*q);
            ui_frame(c, b, 0, 0, false, thin);
            canvas_fill(c, Rect::new(b.x + 2 * thick, b.y + 2 * thick, b.w / 3, thick), 0);
        }
    }
}
/// A piece of a paper, its lines this near to be seen at the size.
fn paper_picture(c: &mut Canvas, r: Rect, id: &str) {
    canvas_fill(c, r, 255);
    let (n, line) = (7, ui_px(2.0));
    let step = r.w / n;
    let gray = ui_gray(110);
    for k in 1..=r.h / step {
        let y = r.y + k * step;
        if y > r.y + r.h - step / 2 {
            break;
        }
        match id {
            "ruled" | "graph" => ui_hline(c, r.x, r.x + r.w, y, line, gray),
            "dots" => (1..n).for_each(|i| ui_dot(c, (r.x + i * step) as f32, y as f32, ui_px(5.0) as f32 / 2.0, gray)),
            _ => {}
        }
    }
    if id == "graph" {
        (1..n).for_each(|i| ui_vline(c, r.x + i * step, r.y, r.y + r.h, line, gray));
    }
}

/// Add: every block there is, and whether it is on the page.
fn draw_add(s: &ProfileState, c: &mut Canvas, hits: &mut HitList, card: &mut Rect) {
    let n = profile_blocks().count() as i32;
    let (row_h, space) = (ui_px(136.0), ui_row_space());
    // TRANSLATORS: the title of the sheet with the blocks the profile page can have, each with a button that puts it there.
    let (inside, _) = sheet_box(c, hits, card, tr("Add to the page"), n * (row_h + space) - space);
    // (sideways on a small screen they are lower)
    let row_h = row_h.min((inside.h + space) / n - space);
    let on = blocks_now(&s.profile);
    let view = s.view();
    for (i, (word, _)) in profile_blocks().enumerate() {
        let r = Rect::new(inside.x, inside.y + i as i32 * (row_h + space), inside.w, row_h);
        ui_row_box(c, r, ButtonStyle::Plain);
        let room = ui_room(r);
        let picture = Rect::new(room.x + ui_row_pad(), room.y + (room.h - ui_px(84.0)) / 2, ui_px(120.0), ui_px(84.0));
        block_picture(c, picture, word);
        let name = match word {
            // TRANSLATORS: the blocks of the profile page, on the sheet that puts them there (about 700 px at 44 px). The page's
            // own headings are shorter: Ledger, Stamps, Featured, Shelf, A note.
            "ledger" => c_("profile", "Ledger"),
            "stamps" => c_("profile", "Stamps"),
            "featured" => tr("Featured artwork"),
            "shelf" => tr("Notebook shelf"),
            _ => tr("A note in ink"),
        };
        let bw = ui_px(300.0);
        let bx = room.x + room.w - ui_px(24.0) - bw;
        let x = picture.x + picture.w + ui_px(40.0);
        ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), Rect::new(x, room.y, bx - gap() - x, room.h), name, 2, false, 0);
        let at = Rect::new(bx, room.y + (room.h - ui_px(92.0)) / 2, bw, ui_px(92.0));
        let there = on.iter().any(|b| b.word == word);
        let left_off = s.drawn.left_off.iter().any(|w| w == word);
        if !there && block_has_room(&view, word) {
            button(c, hits, at, tr("Add"), ButtonStyle::Plain, S_ADD, i as i32);
        } else {
            // TRANSLATORS: at the end of a block's row on the same sheet, in place of its button Add (300 px at 34 px, one line or
            // two): it is on the page; or the layout has no room for it.
            let text = if there && !left_off { tr("On the page") } else { tr("No room") };
            ui_text(c, FontFace::Regular, ui_small_size(), ui_small_size(), at, text, 2, true, 0);
        }
    }
}
/// What a block is like, at a glance.
fn block_picture(c: &mut Canvas, r: Rect, word: &str) {
    let t = ui_px(3.0);
    let across = |i: i32, n: i32| r.x + i * r.w / n;
    match word {
        "ledger" => (0..3).for_each(|i| {
            let y = r.y + ui_px(14.0) + i * ui_px(28.0);
            ui_hline(c, r.x, r.x + r.w / 3, y, 2 * t, 0);
            (0..5).for_each(|k| ui_dot(c, (r.x + r.w / 3 + ui_px(12.0) + k * ui_px(8.0)) as f32, (y + t) as f32, t as f32 / 2.0, 0));
            ui_hline(c, r.x + r.w * 3 / 4, r.x + r.w, y, 2 * t, 0);
        }),
        "stamps" => (0..2).for_each(|i| ui_ring(c, (across(1 + 2 * i, 4)) as f32, (r.y + r.h / 2) as f32, ui_px(26.0) as f32, ui_px(5.0) as f32)),
        "featured" => (0..2).for_each(|i| {
            let b = Rect::new(across(i, 2) + ui_px(2.0), r.y + ui_px(12.0), r.w / 2 - ui_px(8.0), r.h - ui_px(24.0));
            ui_frame(c, b, 0, 0, false, t);
            let (x, y, w) = (b.x as f32, (b.y + b.h * 3 / 4) as f32, b.w as f32);
            let hill = (b.h / 3) as f32;
            ui_poly(c, &[(x + 0.15 * w, y), (x + 0.45 * w, y - hill), (x + 0.85 * w, y)], t as f32, 0);
        }),
        "shelf" => {
            for (i, h) in [64, 76, 58, 70].into_iter().enumerate() {
                let h = ui_px(h as f32);
                let b = Rect::new(across(i as i32, 4) + ui_px(2.0), r.y + r.h - h, r.w / 4 - ui_px(6.0), h);
                ui_frame(c, b, 0, 0, false, t);
                ui_vline(c, b.x + ui_px(7.0), b.y, b.y + b.h, t, 0);
            }
        }
        _ => {
            // (a line of writing, loop after loop, and the one it stands on)
            let (n, loops, h) = (96, 5.0, ui_px(19.0) as f32);
            let (w, y) = (r.w as f32 - 1.3 * h, (r.y + r.h - ui_px(24.0)) as f32 - h);
            let line: Vec<(f32, f32)> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let turn = t * loops * std::f32::consts::TAU;
                    (r.x as f32 + 0.3 * h + t * w + h * (0.75 * turn.sin() + 0.35 * (1.0 - turn.cos()) / 2.0), y + h * turn.cos())
                })
                .collect();
            ui_poly(c, &line, ui_px(4.0) as f32, 0);
            ui_hline(c, r.x, r.x + r.w, r.y + r.h - ui_px(16.0), ui_px(2.0), 0);
        }
    }
}

/// Featured: the works there are, each small, with its title, and one more while there is a place for it.
fn draw_featured(s: &ProfileState, c: &mut Canvas, hits: &mut HitList, card: &mut Rect) {
    let works: Vec<usize> = (0..PROFILE_WORKS).filter(|i| s.parts.works[*i].is_some()).collect();
    let (row_h, space, more_h) = (ui_px(212.0), gap(), ui_px(116.0));
    let more = works.len() < PROFILE_WORKS;
    let n = works.len() as i32;
    let h = n * (row_h + space) - if more { 0 } else { space } + if more { more_h } else { 0 };
    let (inside, _) = sheet_box(c, hits, card, tr("Featured artwork"), h);
    let mut y = inside.y;
    for i in works {
        let small = Rect::new(inside.x, y, row_h * 4 / 3, row_h);
        canvas_fill(c, small, 255);
        if let Some(art) = &s.parts.works[i] {
            art_shown(c, rect_inflate(small, -ui_px(12.0)), art);
        }
        ui_picture_frame(c, small, 0, 0, ui_px(3.0));
        let (x, half) = (small.x + small.w + gap(), ui_px(100.0));
        let w = inside.x + inside.w - x;
        // TRANSLATORS: in the empty field for the title under a work on the profile page (about 900 px at 44 px), in gray.
        field(c, hits, Rect::new(x, y, w, half), &s.profile.works[i], tr("No title"), S_TITLE, i as i32);
        let bw = ((w - gui_gap()) / 2).min(ui_px(380.0));
        let by = y + row_h - half;
        // TRANSLATORS: the two buttons of a work on the profile page's sheet Featured artwork (about 380 px at 44 px): another
        // one in its place; none.
        button(c, hits, Rect::new(x, by, bw, half), tr("Change"), ButtonStyle::Plain, S_CHANGE, i as i32);
        button(c, hits, Rect::new(x + bw + gui_gap(), by, bw, half), tr("Take off"), ButtonStyle::Plain, S_WORK_OFF, i as i32);
        y += row_h + space;
    }
    if more {
        // TRANSLATORS: the button under the works on the profile page's sheet Featured artwork: one more (about 700 px at 44 px).
        let label = tr("Add a work");
        let w = ui_px(480.0).max(ui_button_need_w(more_h, IconKind::None, label, ButtonStyle::Plain)).min(inside.w);
        button(c, hits, Rect::new(inside.x, y, w, more_h), label, ButtonStyle::Plain, S_WORK_ADD, 0);
    }
}

/// Shelf: the library's notebooks, the last one written in first, with the ones on the shelf ticked.
fn draw_shelf(s: &mut ProfileState, c: &mut Canvas, hits: &mut HitList, card: &mut Rect) {
    let n = s.library.len();
    let row = gui_row_h() + ui_row_space();
    let h = (n.max(1) as i32 * row - ui_row_space()).min(crate::library::sheet_room(c.h));
    let (inside, _) = sheet_box(c, hits, card, tr("Notebook shelf"), h);
    if n == 0 {
        // TRANSLATORS: in place of the list of notebooks where there is none yet, and on the home (about 1100 px at 44 px).
        return ui_row(c, Rect { h: gui_row_h(), ..inside }, &Row::new(IconKind::Notebook, tr("No notebooks yet")).note());
    }
    let p = ui_row_page(inside, n, s.list_page, gui_row_h(), gui_row_min_h());
    s.list_page = p.page;
    for (i, r) in p.rows.iter().enumerate() {
        let b = &s.library[p.first + i];
        tick_row(c, *r, &b.title, store_folder_leaf(&b.folder), s.shelf.iter().any(|t| same(t, b)), true);
        hits_add(hits, *r, S_BOOK, (p.first + i) as i32);
    }
    ui_row_pager(c, &p);
    if p.page > 0 {
        hits_add(hits, p.prev, S_PREV, 0);
    }
    if p.page + 1 < p.pages {
        hits_add(hits, p.next, S_NEXT, 0);
    }
}
fn same(a: &Book, b: &Book) -> bool {
    if a.id.is_empty() { b.id.is_empty() && a.title == b.title } else { a.id == b.id }
}

/// Ledger: its lines, ticked.
fn draw_ledger(s: &ProfileState, c: &mut Canvas, hits: &mut HitList, card: &mut Rect) {
    let n = LEDGER_LINES.len();
    let (inside, _) = sheet_box(c, hits, card, c_("profile", "Ledger"), n as i32 * (gui_row_h() + ui_row_space()) - ui_row_space());
    let p = ui_row_page(inside, n, 0, gui_row_h(), gui_row_min_h());
    for (i, r) in p.rows.iter().enumerate() {
        tick_row(c, *r, ledger_label(LEDGER_LINES[i]), "", !s.profile.hide.iter().any(|h| h == LEDGER_LINES[i]), false);
        hits_add(hits, *r, S_FACT, i as i32);
    }
}

/// Whether to start over, on the sheet Layout.
pub(crate) fn draw_question(s: &mut ProfileState, c: &mut Canvas) {
    let sheet = s.card;
    let w = ui_px(1100.0).min(sheet.w - ui_px(80.0));
    let h = ui_px(420.0);
    s.pop = Rect::new(sheet.x + (sheet.w - w) / 2, sheet.y + (sheet.h - h) / 2, w, h);
    let inside = ui_sheet(c, s.pop, "");
    // TRANSLATORS: asked before the profile page is laid out again as it first was (two lines of 980 px at 44 px in bold); under
    // it "Keep it" and "Start over".
    let text = tr("Put the page back as it started?");
    let (bw, bh, line) = ((inside.w - gap()) / 2, ui_px(130.0), ui_px(62.0));
    let room = Rect { h: inside.h - bh - ui_px(20.0), ..inside };
    let lines = clampi(font_wrap_lines(FontFace::Bold, ui_text_size(), text, room.w, None), 1, 2);
    font_draw_wrapped(c, FontFace::Bold, ui_text_size(), Rect { y: room.y + (room.h - lines * line) / 2, h: lines * line, ..room }, text, 2, line, true, 0);
    hits_clear(&mut s.hits);
    let y = inside.y + inside.h - bh;
    // TRANSLATORS: the answer to "Put the page back as it started?" that changes nothing (about 480 px at 44 px).
    button(c, &mut s.hits, Rect::new(inside.x, y, bw, bh), c_("profile", "Keep it"), ButtonStyle::Plain, S_KEEP, 0);
    button(c, &mut s.hits, Rect::new(inside.x + inside.w - bw, y, bw, bh), tr("Start over"), ButtonStyle::Primary, S_OVER, 0);
}

/// Where work i comes from, at the button that asked for it.
pub(crate) fn draw_from(s: &mut ProfileState, c: &mut Canvas, i: usize) {
    let there = s.parts.works[i].is_some();
    let at = s.hits.h.iter().find(|h| if there { h.id == S_CHANGE && h.arg == i as i32 } else { h.id == S_WORK_ADD }).map_or(s.card, |h| h.r);
    let item = |icon, label| GuiPopupItem { icon, label, selected: false, disabled: false };
    let screen = Rect::new(0, 0, c.w, c.h);
    let rows = gui_popup_even(c, screen, at, "", &[item(IconKind::Image, tr("Stickers")), item(IconKind::Notebook, tr("A notebook page"))]);
    hits_clear(&mut s.hits);
    s.pop = rect_inflate(rows.iter().fold(RECT_EMPTY, |all, r| rect_union(all, *r)), ui_px(20.0));
    for (k, r) in rows.into_iter().enumerate() {
        hits_add(&mut s.hits, r, S_FROM, k as i32);
    }
}

// ---- what a tap does ----

pub(crate) fn act(s: &mut ProfileState, a: &mut App, h: Hit) {
    let i = h.arg.max(0) as usize;
    match h.id {
        S_DONE => s.sheet = None,
        S_LAYOUT => _ = s.change(a, &[], |p| set_layout(p, LAYOUTS[i].id)),
        S_PAPER => _ = s.change(a, &[], |p| set_paper(p, PAPERS[i])),
        S_START => {
            s.over = Over::Ask;
            app_ask(a);
        }
        S_KEEP => s.over = Over::None,
        S_OVER => {
            s.over = Over::None;
            start(s, a);
        }
        S_ADD => {
            if let Some((word, _)) = profile_blocks().nth(i) {
                s.change(a, &[], |p| block_add(p, word));
            }
        }
        S_KIND => s.draws = h.arg == 1,
        S_CELLS => s.cells = h.arg,
        S_MAKE if s.draws => open_ink(s, a, InkFor::Picture),
        S_MAKE => open_pixels(s),
        S_PICTURE_OFF => _ = s.change(a, &[(Part::Picture, None)], |_| {}),
        S_NAME => open_typing(s, a, Typed::Name),
        S_HAND => open_ink(s, a, InkFor::Line),
        S_LINE => open_typing(s, a, Typed::Line),
        S_TITLE => open_typing(s, a, Typed::Title(i)),
        S_CHANGE => s.over = Over::From(i),
        S_WORK_ADD => s.over = work_free(&s.parts).map_or(Over::None, Over::From),
        S_WORK_OFF => _ = s.change(a, &[(Part::Work(i), None)], |p| p.works[i].clear()),
        S_FROM => {
            if let Over::From(work) = s.over {
                s.over = Over::None;
                if h.arg == 0 { open_stickers(s, Some(work)) } else { open_pages(s, work) }
            }
        }
        S_BOOK => tick_book(s, a, i),
        S_PREV => s.list_page -= 1,
        S_NEXT => s.list_page += 1,
        S_FACT => {
            let id = LEDGER_LINES[i];
            let on = !s.profile.hide.iter().any(|h| h == id);
            let mut last = false;
            s.change(a, &[], |p| last = !ledger_show(p, id, !on));
            if last {
                // TRANSLATORS: a toast: the last line of the profile page's Ledger cannot be left out too.
                app_toast(a, tr("At least one line stays."), 2500);
            }
        }
        _ => {}
    }
}

/// A notebook on the shelf after the ones there, or off it.
fn tick_book(s: &mut ProfileState, a: &mut App, i: usize) {
    let Some(b) = s.library.get(i).cloned() else { return };
    let mut on = s.shelf.clone();
    match on.iter().position(|t| same(t, &b)) {
        Some(at) => _ = on.remove(at),
        // TRANSLATORS: a toast: the shelf on the profile page holds four notebooks and another one was tapped.
        None if on.len() >= PROFILE_COVERS => return app_toast(a, tr("Four at most."), 2500),
        None => on.push(b),
    }
    if s.set_shelf(a, &on) {
        s.shelf = on;
    }
}

/// The page laid out as it first was.
fn start(s: &mut ProfileState, a: &mut App) {
    let mut c = Canvas::default();
    if canvas_init(&mut c, PAGE_W, PAGE_H) != 0 {
        return;
    }
    let (mut first, view) = (s.profile.clone(), s.view());
    start_over(&mut first, &s.parts, |p| profile_draw(&mut c, &View { profile: p, ..view }));
    s.change(a, &[], |p| *p = first);
}

/// The scripts' name for a control of a sheet (docs/SIM.md).
pub(crate) fn name_of(h: &Hit) -> String {
    let i = h.arg.max(0) as usize;
    match h.id {
        S_DONE => "sheet.done".into(),
        S_LAYOUT => format!("layout.{}", LAYOUTS[i].id),
        S_PAPER => format!("paper.{}", PAPERS[i]),
        S_START => "startover".into(),
        S_KEEP => "question.keep".into(),
        S_OVER => "question.start".into(),
        S_ADD => format!("add.{}", profile_blocks().nth(i).map_or("", |b| b.0)),
        S_KIND => if h.arg == 1 { "you.draw" } else { "you.pixels" }.into(),
        S_CELLS => format!("you.cells.{}", h.arg),
        S_MAKE => "you.make".into(),
        S_PICTURE_OFF => "you.off".into(),
        S_NAME => "you.name".into(),
        S_HAND => "you.hand".into(),
        S_LINE => "you.line".into(),
        S_TITLE => format!("work.{}.title", i + 1),
        S_CHANGE => format!("work.{}.change", i + 1),
        S_WORK_OFF => format!("work.{}.off", i + 1),
        S_WORK_ADD => "work.add".into(),
        S_FROM => if h.arg == 0 { "from.stickers" } else { "from.page" }.into(),
        S_BOOK => format!("book.{}", i + 1),
        S_PREV => "book.prev".into(),
        S_NEXT => "book.next".into(),
        S_FACT => format!("ledger.{}", LEDGER_LINES[i]),
        _ => String::new(),
    }
}
