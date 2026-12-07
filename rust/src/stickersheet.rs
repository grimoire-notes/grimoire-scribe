//! stickersheet.rs: the Stickers sheet (issue #403), from the tool picker's Stickers: the sticker library
//! (stickers.rs) as tiles, newest first, a page of them at a time, in the editor's Paper sheet's place and grid. A tap
//! on a tile closes the sheet and places that sticker on the open page (select.rs sel_place_sticker): in the middle of
//! the view, selected, one undo step.
//!
//! The previews are drawn here, in the editor's process, one tile a tick while the sheet is open (stickersheet_tick):
//! the sticker read and drawn as a page of its box's size with plain page_render, which reads the pens as it goes
//! (work_pump), so a dense sticker never stalls the pen; then fitted to its tile, never made larger than it is. They
//! are kept while their page of tiles is on screen and freed with it, as the Templates sheet keeps its previews. A
//! sticker that does not read (gone since the sheet opened, damaged, or a later version's) keeps its tile, crossed
//! out; a tap on it says why. The tiles drawn since the last show go to the panel together, at most every SHOW_MS or
//! when the page's last one is drawn, rather than a refresh a tile.
//!
//! Renaming and deleting stickers are Files' (grimoire/stickers is one of Grimoire's folders for the user's files,
//! fsview.rs): the sheet reads the folder each time it opens. Names are the owner's: never logged.

use crate::prelude::*;

/// The tiles drawn since the last show go to the panel at most this often (ms), and at once when the page's last
/// preview is drawn.
const SHOW_MS: u32 = 300;
/// A sticker larger than this (page px, its box's width times its height) has no preview: its tile shows the sign
/// for a picture, and a tap still places it. A selection of a whole Colorsoft page is 5.3 million.
const PREVIEW_MAX_PX: i64 = 16 << 20;

/// The hits it registers as it draws: a tile (arg: its index in the list), the page buttons, Cancel.
pub const SK_HIT_TILE: i32 = 1;
pub const SK_HIT_PREV: i32 = 2;
pub const SK_HIT_NEXT: i32 = 3;
pub const SK_HIT_CANCEL: i32 = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SkResult {
    #[default]
    None,
    /// another page of tiles, drawn: refresh the rect given
    Changed,
    /// a tile tapped: the host reads stickersheet_picked, closes the sheet and places the sticker
    Picked,
    /// Cancel, or a tap outside the sheet: closed
    Cancel,
}

/// A tile's preview.
#[derive(Clone, Debug, Default)]
enum Preview {
    /// not drawn yet
    #[default]
    Waiting,
    Ready(Canvas),
    /// it reads, but is too large to draw (PREVIEW_MAX_PX): placed all the same
    TooLarge,
    /// it does not read: crossed out; a tap says why
    Failed(StickerErr),
}

#[derive(Clone, Debug, Default)]
pub struct StickerSheet {
    pub open: bool,
    /// on screen, as last drawn
    pub rect: Rect,
    pub hits: HitList,
    pub press: Press,
    /// the button or tile pressed, shown pressed until the lift (app_press_feedback)
    pub pressed: Option<Rect>,
    /// the library as the sheet opened (stickers_list), and each one's preview
    pub list: Vec<StickerEntry>,
    previews: Vec<Preview>,
    /// as last laid out: the page of tiles shown (from 0), how many pages, tiles a page, and a tile's size
    pub page: i32,
    pub pages: i32,
    pub per: i32,
    tile: (i32, i32),
    /// after SkResult::Picked: the one tapped (an index into list)
    pub picked: i32,
    /// screen rect of the tiles drawn since the last show, and when the last show was (now_ms)
    fresh: Rect,
    shown_at: u32,
}

/// Opens it on the library as it is now, on its first page.
pub fn stickersheet_open(s: &mut StickerSheet) {
    let list = stickers_list();
    let previews = vec![Preview::Waiting; list.len()];
    *s = StickerSheet { open: true, list, previews, picked: -1, pages: 1, ..Default::default() };
    qlog!("stickers: the sheet opened on %d stickers", s.list.len() as i32);
}

/// Closes it and lets go of its list and previews (also when it is closed already).
pub fn stickersheet_close(s: &mut StickerSheet) {
    *s = StickerSheet { picked: -1, ..Default::default() };
}

/// After SkResult::Picked, until stickersheet_close: the sticker tapped.
pub fn stickersheet_picked(s: &StickerSheet) -> Option<&StickerEntry> {
    usize::try_from(s.picked).ok().and_then(|k| s.list.get(k))
}

/// After SkResult::Picked: why the sticker tapped will not read, when its tile already found it so (None: read it).
pub fn stickersheet_picked_err(s: &StickerSheet) -> Option<StickerErr> {
    match usize::try_from(s.picked).ok().and_then(|k| s.previews.get(k)) {
        Some(Preview::Failed(e)) => Some(*e),
        _ => None,
    }
}

// The sticker in file `file` drawn as a picture no larger than tw x th (never scaled up): its page, its box's size,
// drawn whole by page_render (which reads the pens as it goes), then fitted.
fn render_preview(file: &str, tw: i32, th: i32, dpi: f32) -> Preview {
    let g = match sticker_read(file) {
        Ok(g) => g,
        Err(e) => return Preview::Failed(e),
    };
    if g.w <= 0 || g.h <= 0 || g.w as i64 * g.h as i64 > PREVIEW_MAX_PX || tw <= 0 || th <= 0 {
        return Preview::TooLarge;
    }
    let mut p = page_new(g.w, g.h, PAPER_BLANK);
    p.strokes = g.strokes;
    let mut full = Canvas::default();
    if canvas_init(&mut full, p.w, p.h) != 0 {
        return Preview::TooLarge;
    }
    page_render(&mut full, &p, Rect { x: 0, y: 0, w: p.w, h: p.h }, dpi);
    let sc = (tw as f32 / p.w as f32).min(th as f32 / p.h as f32).min(1.0);
    if sc >= 1.0 {
        return Preview::Ready(full);
    }
    let (pw, ph) = (((p.w as f32 * sc) as i32).max(1), ((p.h as f32 * sc) as i32).max(1));
    let mut small = Canvas::default();
    if canvas_init(&mut small, pw, ph) != 0 {
        return Preview::TooLarge;
    }
    // (thin ink kept dark, as the paper previews keep their lines)
    canvas_downsample_keep_lines(&mut small, &full, 0.6);
    Preview::Ready(small)
}

// A tile's name under it, on one line no wider than the tile: centred, or cut short as names are (the fit check does
// not hear of a name, which is the owner's).
fn tile_name(c: &mut Canvas, tr: Rect, name: &str) {
    let px = ui_small_size() * 0.9;
    let lr = Rect { x: tr.x, y: tr.y + tr.h + ui_px(16.0), w: tr.w, h: ui_px(64.0) };
    let w = font_measure(FontFace::Regular, px, name);
    if w < lr.w {
        font_draw_left_name(c, FontFace::Regular, px, Rect { x: lr.x + (lr.w - w) / 2, w: w + 1, ..lr }, name, 0);
    } else {
        font_draw_left_name(c, FontFace::Regular, px, lr, name, 0);
    }
}

// A sign in gray in the middle of a tile: an hourglass while its preview is drawn, the sign for no for one that does
// not read, a picture for one too large to draw.
fn tile_sign(c: &mut Canvas, tr: Rect, icon: IconKind) {
    let s = tr.w / 4;
    ui_icon(c, icon, Rect { x: tr.x + (tr.w - s) / 2, y: tr.y + (tr.h - s) / 2, w: s, h: s }, 170);
}

// The tile of list entry k in rect tr, and its hit.
fn draw_tile(s: &mut StickerSheet, c: &mut Canvas, k: usize, tr: Rect) {
    canvas_fill(c, tr, 255);
    match &s.previews[k] {
        Preview::Ready(pv) => {
            let (x, y) = (tr.x + (tr.w - pv.w) / 2, tr.y + (tr.h - pv.h) / 2);
            canvas_blit(c, pv, Rect { x: 0, y: 0, w: pv.w, h: pv.h }, x, y);
        }
        Preview::Waiting => tile_sign(c, tr, IconKind::Hourglass),
        Preview::TooLarge => tile_sign(c, tr, IconKind::Image),
        Preview::Failed(_) => tile_sign(c, tr, IconKind::Ban),
    }
    ui_frame(c, tr, ui_px(12.0), 0, false, ui_px(3.0));
    tile_name(c, tr, &s.list[k].name);
    hits_add(&mut s.hits, Rect { x: tr.x, y: tr.y, w: tr.w, h: tr.h + ui_px(90.0) }, SK_HIT_TILE, k as i32);
}

// The grid's cell k (from the page's first) inside the sheet's inside `in_`.
fn cell(in_: Rect, g: &PaperGrid, gap: i32, k: i32) -> Rect {
    let gridw = g.cols * g.tw + (g.cols - 1) * gap;
    Rect { x: in_.x + (in_.w - gridw) / 2 + (k % g.cols) * (g.tw + gap), y: in_.y + (k / g.cols) * g.cell_h, w: g.tw, h: g.th }
}

// The empty library: what makes a sticker.
fn draw_empty(c: &mut Canvas, r: Rect) {
    let pad = ui_px(40.0);
    let w = Rect { x: r.x + pad, y: r.y + ui_px(40.0), w: r.w - 2 * pad, h: ui_px(100.0) };
    // TRANSLATORS: the heading of the Stickers sheet when the library has no sticker (1560 px at 64 px in bold,
    // sideways 2180).
    font_draw_centered(c, FontFace::Bold, ui_title_size(), w, tr("No stickers yet"), 0);
    // TRANSLATORS: under it, how to make one, centred (up to 4 lines of 1560 px at 44 px, sideways 2180): Select and
    // Save sticker as the tool picker and Select mode's bar name them; All files as Files' Show chip names it.
    let text = tr("Select ink with Select in the tool picker, then tap Save sticker under the selection. To rename or delete stickers, open grimoire/stickers in Files and show All files.");
    let line = ui_px(62.0);
    let n = clampi(font_wrap_lines(FontFace::Regular, ui_text_size(), text, w.w, None), 1, 4);
    font_draw_wrapped(c, FontFace::Regular, ui_text_size(), Rect { x: w.x, y: w.y + ui_px(150.0), w: w.w, h: n * line }, text, 4, line, true, 0);
}

/// Draws it into a.screen; its rect.
pub fn stickersheet_draw(s: &mut StickerSheet, a: &mut App) -> Rect {
    hits_clear(&mut s.hits);
    s.pressed = None;
    let mut g = PaperGrid::default();
    s.rect = paper_sheet_rect(a, &mut g);
    let c = &mut a.screen;
    // TRANSLATORS: the title of the Stickers sheet (saved selections to place on a page), which the tool picker's
    // Stickers opens (1560 px at 64 px).
    let in_ = ui_sheet(c, s.rect, tr("Stickers"));
    let gap = paper_label_gap(g.cols, g.tw, in_.w);
    s.per = (g.cols * g.rows).max(1);
    s.pages = ((s.list.len() as i32 + s.per - 1) / s.per).max(1);
    s.page = clampi(s.page, 0, s.pages - 1);
    s.tile = (g.tw, g.th);
    let (bw, bh) = (ui_px(380.0), ui_px(140.0));
    let by = in_.y + in_.h - bh;
    let cancel = Rect { x: in_.x + in_.w - bw, y: by, w: bw, h: bh };
    ui_button(c, cancel, IconKind::None, tr("Cancel"), ButtonStyle::Plain);
    hits_add(&mut s.hits, cancel, SK_HIT_CANCEL, 0);
    // Only the previews of the tiles on screen stay in memory.
    let first = s.page * s.per;
    for k in 0..s.previews.len() as i32 {
        if (k < first || k >= first + s.per) && matches!(s.previews[k as usize], Preview::Ready(_)) {
            s.previews[k as usize] = Preview::Waiting;
        }
    }
    if s.list.is_empty() {
        draw_empty(c, Rect { x: in_.x, y: in_.y, w: in_.w, h: by - in_.y });
        return s.rect;
    }
    let mut k = 0;
    while k < s.per && ((first + k) as usize) < s.list.len() {
        draw_tile(s, c, (first + k) as usize, cell(in_, &g, gap, k));
        k += 1;
    }
    if s.pages > 1 {
        // (the page buttons and the page line from the left, Cancel at the right: the line takes what is left beside
        // Cancel where the row has not its 440 px)
        let pw = ui_px(220.0);
        let lw = ui_px(440.0).min(in_.w - bw - ui_px(30.0) - 2 * pw);
        let pr = Rect { x: in_.x, y: by, w: pw, h: bh };
        let lr = Rect { x: pr.x + pw, y: by, w: lw, h: bh };
        let nr = Rect { x: lr.x + lw, y: by, w: pw, h: bh };
        ui_button(c, pr, IconKind::Prev, "", if s.page > 0 { ButtonStyle::Plain } else { ButtonStyle::Disabled });
        ui_button(c, nr, IconKind::Next, "", if s.page < s.pages - 1 { ButtonStyle::Plain } else { ButtonStyle::Disabled });
        if s.page > 0 {
            hits_add(&mut s.hits, pr, SK_HIT_PREV, 0);
        }
        if s.page < s.pages - 1 {
            hits_add(&mut s.hits, nr, SK_HIT_NEXT, 0);
        }
        let mut pl = String::new();
        csnprintf!(&mut pl, 96, tr("Page %d of %d"), s.page + 1, s.pages);
        font_draw_centered(c, FontFace::Bold, ui_text_size(), lr, &pl, 0);
    }
    s.rect
}

/// Pointer phase 0 down / 1 move / 2 up. Picked (a tile tapped), Cancel (its Cancel, or a tap outside it): the host
/// recomposes *dirty; after Picked it reads stickersheet_picked, then calls stickersheet_close. Changed: another page
/// of tiles, drawn; refresh *dirty.
pub fn stickersheet_pointer(s: &mut StickerSheet, a: &mut App, phase: i32, x: f32, y: f32, t: u32, dirty: &mut Rect) -> SkResult {
    *dirty = RECT_EMPTY;
    if !s.open {
        return SkResult::None;
    }
    if phase == 0 {
        press_begin(&mut s.press, x, y, t);
        if let Some(&h) = hits_find(&s.hits, x, y).filter(|_| rect_contains(s.rect, x as i32, y as i32)) {
            app_press_feedback(a, h.r);
            s.pressed = Some(h.r);
        }
        return SkResult::None;
    }
    press_move(&mut s.press, x, y);
    if phase != 2 {
        return SkResult::None;
    }
    s.press.down = false;
    *dirty = app_press_release(a, &mut s.pressed);
    if !rect_contains(s.rect, s.press.x0 as i32, s.press.y0 as i32) {
        *dirty = s.rect; // a tap outside the sheet cancels
        s.open = false;
        return SkResult::Cancel;
    }
    let Some(&h) = hits_find(&s.hits, s.press.x0, s.press.y0) else { return SkResult::None };
    if !press_is_tap(&s.press, h.r) {
        return SkResult::None;
    }
    match h.id {
        SK_HIT_CANCEL => {
            *dirty = s.rect;
            s.open = false;
            SkResult::Cancel
        }
        SK_HIT_TILE if h.arg >= 0 && (h.arg as usize) < s.list.len() => {
            s.picked = h.arg;
            s.open = false; // (the list stays for stickersheet_picked until stickersheet_close)
            *dirty = s.rect;
            SkResult::Picked
        }
        SK_HIT_PREV | SK_HIT_NEXT => {
            s.page = clampi(s.page + if h.id == SK_HIT_NEXT { 1 } else { -1 }, 0, s.pages - 1);
            s.fresh = RECT_EMPTY;
            stickersheet_draw(s, a);
            *dirty = s.rect;
            SkResult::Changed
        }
        _ => SkResult::None,
    }
}

/// From the host's tick while it is open (and no contact is on it): the next preview of the page shown drawn, one a
/// tick, into its tile on a.screen. True with *dirty when the tiles drawn since the last show are to go to the panel:
/// SHOW_MS after the last show, or the page's last preview drawn.
pub fn stickersheet_tick(s: &mut StickerSheet, a: &mut App, now: u32, dirty: &mut Rect) -> bool {
    *dirty = RECT_EMPTY;
    if !s.open || s.press.down || s.rect.w <= 0 {
        return false;
    }
    let first = (s.page * s.per) as usize;
    let last = (first + s.per as usize).min(s.list.len());
    if let Some(k) = (first..last).find(|&k| matches!(s.previews[k], Preview::Waiting)) {
        // (inside the tile's frame with room round it: a sticker's ink reaches its box's edges)
        let pad = ui_px(24.0);
        let (tw, th) = (s.tile.0 - 2 * pad, s.tile.1 - 2 * pad);
        let t0 = now_ms();
        s.previews[k] = render_preview(&s.list[k].file, tw, th, a.dpi);
        if let Preview::Failed(e) = s.previews[k] {
            qlog!("stickers: a sticker on the sheet does not read (%s)", sticker_err_name(e));
        }
        let ms = now_ms().wrapping_sub(t0);
        if ms >= 200 {
            qlog!("stickers: a preview took %u ms", ms);
        }
        // the sheet drawn again (its tile now with the preview), the tile's place kept for the next show
        stickersheet_draw(s, a);
        let tile = s.hits.h.iter().find(|h| h.id == SK_HIT_TILE && h.arg == k as i32).map_or(s.rect, |h| h.r);
        s.fresh = rect_union(s.fresh, tile);
    }
    let done = !(first..last).any(|k| matches!(s.previews[k], Preview::Waiting));
    if rect_is_empty(s.fresh) || (!done && now.wrapping_sub(s.shown_at) < SHOW_MS) {
        return false;
    }
    *dirty = std::mem::take(&mut s.fresh);
    s.shown_at = now;
    true
}

/// The headless runner's "stickers.*" keys for the sheet (key without the prefix; docs/SIM.md): sheet (1 while it is
/// open, else 0), names (its tiles' names in order, joined by |), ready (how many of the page shown have their
/// previews: drawn, too large or crossed out), failed (how many tiles are crossed out), page and pages (from 1).
/// Empty values while it is closed, but sheet's. None for a key it does not know.
pub fn stickersheet_probe(s: &StickerSheet, key: &str) -> Option<String> {
    if key == "sheet" {
        return Some((s.open as i32).to_string());
    }
    if !s.open {
        return matches!(key, "names" | "ready" | "failed" | "page" | "pages").then(String::new);
    }
    let first = (s.page * s.per.max(1)) as usize;
    let last = (first + s.per.max(1) as usize).min(s.list.len());
    Some(match key {
        "names" => s.list.iter().map(|e| e.name.as_str()).collect::<Vec<_>>().join("|"),
        "ready" => (first..last).filter(|&k| !matches!(s.previews[k], Preview::Waiting)).count().to_string(),
        "failed" => s.previews.iter().filter(|p| matches!(p, Preview::Failed(_))).count().to_string(),
        "page" => (s.page + 1).to_string(),
        "pages" => s.pages.to_string(),
        _ => return None,
    })
}

/// Where the runner's `stickers.NAME` taps (docs/SIM.md): tile.N (the list's N-th tile, from 0, while its page is
/// shown), prev, next, cancel; None for another name, or with the sheet closed.
pub fn stickersheet_point(s: &StickerSheet, name: &str) -> Option<(f32, f32)> {
    if !s.open {
        return None;
    }
    let (id, arg) = match name {
        "prev" => (SK_HIT_PREV, 0),
        "next" => (SK_HIT_NEXT, 0),
        "cancel" => (SK_HIT_CANCEL, 0),
        _ => (SK_HIT_TILE, name.strip_prefix("tile.")?.parse::<i32>().ok()?),
    };
    let h = s.hits.h.iter().find(|h| h.id == id && h.arg == arg)?;
    Some(((h.r.x + h.r.w / 2) as f32, (h.r.y + h.r.h / 2) as f32))
}
