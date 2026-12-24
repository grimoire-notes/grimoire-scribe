//! profile.rs: the Profile screen (issue #659; docs/DESIGN.md, The profile page), opened by the first row of Settings and, once
//! there is a name or a picture, by the owner's picture in the home's header: the page as profileview.rs draws it, in its
//! owner's look, under the header of the look in use here; and Arrange (issue #662), where its owner makes it theirs.
//!
//! - The page is drawn once, on a canvas of its own (1760 by 2016 px at 300 dpi), and shown from it: 1:1 under the header
//!   where the screen has the room, whole and smaller where it does not. A place on the screen is a place on the page
//!   through the same scale (`Shown`).
//! - Opening it starts the count of the ink (inkledger.rs), which nothing else does, and shows the numbers of the last one
//!   meanwhile. The ledger is read when the page opens and once more when the count has ended, never as it draws; then
//!   the page is drawn again, and what of it changed is refreshed.
//! - The marks earned, the month of the first notebook and the last numbers are kept in the profile. A mark is never
//!   taken back, whatever becomes of the pages it was earned with.
//! - Arrange is the same screen: the page stands where it stood, and the header and the buttons are others. What is on the
//!   page for it (each block's grip and x, the outlines) is drawn on the screen over the page, in the look in use here.
//!   Everything is kept as it is made (profileedit.rs); its sheets are profilesheets.rs's.
//! - Whatever a contact changes, the screen is drawn again whole and what is different on it refreshed, once (`redraw`).
//!   Only a drag shows more while it lasts: an outline, in fast refreshes of its own lines, cleaned at the lift.

use crate::globalui::*;
use crate::inkbox::*;
use crate::prelude::*;
use crate::profilecard::{card_of, CardDrawn};
use crate::profileedit::*;
use crate::profilefile::*;
use crate::profilelayout::*;
use crate::profilesheets::{self as sheets, Book, Sheet};
use crate::profileview::*;
use crate::theme::{KitButton, Strokes};

const H_BACK: i32 = 1;
/// The X at the top right: back to the screen Settings was opened over, closing all of Settings.
const H_CLOSE: i32 = 2;
/// The button under the page, and what the header and the row have while it is arranged.
const H_ARRANGE: i32 = 3;
const H_UNDO: i32 = 4;
const H_DONE: i32 = 5;
const H_LAYOUT: i32 = 6;
const H_ADD: i32 = 7;
const H_STICKERS: i32 = 8;
/// The row while a block is picked up, and while a sticker is.
const H_CANCEL: i32 = 9;
const H_SMALLER: i32 = 10;
const H_LARGER: i32 = 11;
const H_TAKE_OFF: i32 = 12;
/// Under the page beside Arrange: the page folded, My card
const H_CARD: i32 = 13;
/// On the page: a block, its grip and its x (arg: which of `PageDrawn::blocks`), a sticker (its number), a line that asks for
/// something (which of `PageDrawn::asks`), and all of the page while it is to be said where something goes.
const H_BLOCK: i32 = 20;
const H_GRIP: i32 = 21;
const H_OFF: i32 = 22;
const H_STICKER: i32 = 23;
const H_ASK: i32 = 24;
const H_PLACE: i32 = 25;

/// A mark of a block has this much for a finger, whatever the page is shown at; it is drawn a sixth of it.
const MARK_TARGET: f32 = 118.0;
/// The grip's middle left of the block, in px of the page; and the white between what a picked block shows and the dashes round
/// it, over and under.
const MARK_OUT: i32 = 32;
const PICKED_OUT: i32 = 28;
/// A drag shows its newest place at most this often (ms), and when the panel is done with the last (display_fast_busy).
const SHOW_MS: u32 = 120;

/// Where on the screen the page is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    pub r: Rect,
}
/// The most there is over the page: it stands as near its header where a screen has room to spare as it does with the buttons at
/// its foot.
const OVER: f32 = 26.0;
impl Shown {
    /// The page in the room there is: its own size, or the largest that goes in whole; in the middle from side to side. A
    /// size at which the page's units of four pixels are whole pixels here is taken where it is hardly smaller: each line is
    /// then as thick as the next.
    fn fit(room: Rect) -> Shown {
        let k = (room.w as f32 / PAGE_W as f32).min(room.h as f32 / PAGE_H as f32).clamp(0.0, 1.0);
        let whole = (k * 4.0).floor() / 4.0;
        let k = if whole >= 0.95 * k { whole } else { k };
        let (w, h) = if k >= 1.0 { (PAGE_W, PAGE_H) } else { ((PAGE_W as f32 * k) as i32, (PAGE_H as f32 * k) as i32) };
        Shown { r: Rect::new(room.x + (room.w - w) / 2, room.y + ((room.h - h) / 2).min(ui_px(OVER)), w, h) }
    }
    /// The page's own place for one on the screen; None off the page.
    fn page(&self, x: f32, y: f32) -> Option<(i32, i32)> {
        if self.r.w <= 0 || self.r.h <= 0 || !rect_contains(self.r, x as i32, y as i32) {
            return None;
        }
        Some((((x - self.r.x as f32) * PAGE_W as f32 / self.r.w as f32) as i32, ((y - self.r.y as f32) * PAGE_H as f32 / self.r.h as f32) as i32))
    }
    /// The part of the screen a part of the page is in.
    pub(crate) fn screen(&self, r: Rect) -> Rect {
        let (kx, ky) = (self.r.w as f32 / PAGE_W as f32, self.r.h as f32 / PAGE_H as f32);
        let (x, y) = ((r.x as f32 * kx).floor() as i32, (r.y as f32 * ky).floor() as i32);
        let (x1, y1) = (((r.x + r.w) as f32 * kx).ceil() as i32, ((r.y + r.h) as f32 * ky).ceil() as i32);
        rect_intersect(Rect::new(self.r.x + x, self.r.y + y, x1 - x, y1 - y), self.r)
    }
    /// How large the page is shown, of 1.
    fn k(&self) -> f32 {
        self.r.w as f32 / PAGE_W as f32
    }
    /// The middles of a block's grip and of its x, on the middle of its heading's capitals (`caps` px high): in the page's margin
    /// beside them, and so that the x ends where the heading's line does.
    fn marks(&self, r: Rect, caps: i32) -> [(i32, i32); 2] {
        let x = |px: i32| self.r.x + px * self.r.w / PAGE_W;
        let y = self.r.y + (r.y + HEAD_BASE - caps / 2) * self.r.h / PAGE_H;
        [(x(r.x - MARK_OUT), y), (x(r.x + r.w) - off_side(self.k()) / 2, y)]
    }
}
/// The marks are as much smaller as the page is, but no smaller than the eye finds them.
fn mark_k(k: f32) -> f32 {
    k.max(0.73)
}
/// The side of the cells that an x is set of in a theme drawn in whole units, and the side of an x: eleven of them.
fn off_cell() -> i32 {
    ui_px(2.0).max(1)
}
fn off_side(k: f32) -> i32 {
    let side = 22.0 * mark_k(k);
    match spec().strokes {
        Strokes::Smooth => side.round() as i32,
        Strokes::Whole => {
            let u = off_cell();
            (((side / u as f32 - 1.0) / 2.0).round() as i32 * 2 + 1) * u
        }
    }
}

/// Where the page is on a screen, and the row of buttons it has: under it, or on a screen held sideways beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Places {
    /// where the header ends
    pub head: i32,
    pub page: Shown,
    pub foot: Rect,
    pub beside: bool,
}
impl Places {
    /// On a screen aw by ah whose header ends at `head`.
    fn of(aw: i32, ah: i32, head: i32) -> Places {
        let pad = gui_margin();
        let room = |foot: i32| Rect::new(pad, head, aw - 2 * pad, ah - head - foot);
        if aw > ah {
            let page = Shown::fit(room(ui_px(56.0)));
            let x = page.r.x + page.r.w + ui_px(44.0);
            let w = (aw - pad - x).min(ui_px(560.0));
            if w >= ui_px(260.0) {
                return Places { head, page, foot: Rect::new(x, page.r.y, w, page.r.h), beside: true };
            }
        }
        let row = |h: i32, under: i32| Rect::new(pad, ah - under - h, aw - 2 * pad, h);
        let page = Shown::fit(room(ui_px(186.0)));
        // (where it has to be smaller it gets what a lower row leaves it)
        let (h, under) = (gui_button_h(), ui_px(24.0));
        let low = Shown::fit(room(h + under + ui_px(18.0)));
        if page.r.w < PAGE_W && low.r.w > page.r.w {
            return Places { head, page: low, foot: row(h, under), beside: false };
        }
        Places { head, page, foot: row(ui_px(120.0), ui_px(46.0)), beside: false }
    }
    /// Where a sheet over it begins at the highest: on the page's own edge, or not far under the header.
    pub(crate) fn top(&self) -> i32 {
        self.page.r.y.min(self.head + ui_px(10.0))
    }
    /// The places of n buttons, side by side or, beside the page, one under another down to its foot.
    fn buttons(&self, n: i32) -> Vec<Rect> {
        let (f, gap, h) = (self.foot, gui_gap(), ui_px(120.0));
        if self.beside {
            return (0..n).map(|i| Rect::new(f.x, f.y + f.h - (n - i) * (h + gap) + gap, f.w, h)).collect();
        }
        // (the last one ends where the page does)
        let w = (f.w - (n - 1) * gap) / n;
        (0..n).map(|i| Rect::new(f.x + i * (w + gap), f.y, if i == n - 1 { f.w - i * (w + gap) } else { w }, f.h)).collect()
    }
}

/// The squares a finger has for marks with these middles: two that would share a strip have half of it each.
fn mark_targets(at: &[(i32, i32)]) -> Vec<Rect> {
    let side = ui_px(MARK_TARGET);
    let mut r: Vec<Rect> = at.iter().map(|(x, y)| Rect::new(x - side / 2, y - side / 2, side, side)).collect();
    for i in 0..at.len() {
        for j in 0..at.len() {
            let ((x, y), (ox, oy)) = (at[i], at[j]);
            if i == j || !rect_overlaps(Rect::new(x - side / 2, y - side / 2, side, side), Rect::new(ox - side / 2, oy - side / 2, side, side)) {
                continue;
            }
            let part = if (ox - x).abs() >= (oy - y).abs() {
                let mid = (x + ox) / 2;
                if ox > x { Rect::new(mid - side, y - side, side, 2 * side) } else { Rect::new(mid, y - side, side, 2 * side) }
            } else {
                let mid = (y + oy) / 2;
                if oy > y { Rect::new(x - side, mid - side, 2 * side, side) } else { Rect::new(x - side, mid, 2 * side, side) }
            };
            r[i] = rect_intersect(r[i], part);
        }
    }
    r
}

/// What is picked while the page is arranged: a block to be put somewhere else, or a sticker, by its number.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Sel {
    Block(String),
    Sticker(usize),
}

/// What is over the page and its sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Over {
    #[default]
    None,
    /// ink in a box
    Ink(InkFor),
    /// the pixel editor, the picture in it
    Pixels,
    /// the Stickers sheet, one to be chosen for the page or for a work
    Stickers(Option<usize>),
    /// a notebook and a page of it, for a work
    Pages(usize),
    Kb(Typed),
    /// whether to start over
    Ask,
    /// where a work comes from
    From(usize),
}
/// What is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Typed {
    Name,
    Line,
    Title(usize),
}

/// A block or a sticker on its way with the contact that has it: an outline alone.
struct Drag {
    what: Sel,
    /// the outline where it lay, and where the contact came down on it
    from: Rect,
    down: (f32, f32),
    /// where the outline is to be, where it is shown, and everything it was drawn on
    to: Rect,
    shown: Option<Rect>,
    trail: Rect,
    shown_at: u32,
    /// the screen without it
    base: Canvas,
}

/// The screen's state.
#[derive(Default)]
pub struct ProfileState {
    ret: ScreenId,
    pub(crate) hits: HitList,
    press: Press,
    pressed: Option<Hit>,
    /// whose the contact is that is followed, the pen's (true) or a finger's, down to its lift: another beside it does nothing
    owner: Option<bool>,
    /// it does nothing either, down to its lift
    swallow: bool,
    /// it came down on the keyboard
    on_kb: bool,
    hand: PenHand,
    pub(crate) profile: Profile,
    pub(crate) parts: ProfileParts,
    local: ProfileLocal,
    covers: [String; PROFILE_COVERS],
    /// the library's notebooks as the page opened: how many, and the month the oldest was made
    books: (u64, Option<Month>),
    /// a count of the ink is under way; its end is looked for in the tick
    pub(crate) counting: bool,
    /// the page as it was drawn last, the same as small as it is shown where that is smaller, and where it is on the screen
    page: Canvas,
    small: Canvas,
    pub(crate) drawn: PageDrawn,
    pub(crate) at: Places,
    /// it is being arranged, the steps back, and what is picked
    arranging: bool,
    steps: ProfileSteps,
    sel: Option<Sel>,
    drag: Option<Drag>,
    /// the sheet over the page, its card, and what is over both
    pub(crate) sheet: Option<Sheet>,
    pub(crate) card: Rect,
    /// the calling card, as its sheet drew it last
    pub(crate) card_drawn: CardDrawn,
    pub(crate) over: Over,
    /// the question or the choice over it, where it stands
    pub(crate) pop: Rect,
    /// You's: the picture is drawn, not made of pixels; and the cells each way of a new one of those
    pub(crate) draws: bool,
    pub(crate) cells: i32,
    /// the shelf's list: every notebook there is and what stands for none here, the ones on the shelf in their order, and which
    /// of its pages shows
    pub(crate) library: Vec<Book>,
    pub(crate) shelf: Vec<Book>,
    pub(crate) list_page: i32,
    ink: InkBox,
    /// the changes in the box that were weighed (inkbox_edits), and whether there was little room left
    ink_weighed: (u32, bool),
    pixels: PixelEd,
    stickers: StickerSheet,
    picker: NotebookPicker,
    kb: Keyboard,
}

/// The state out of the App for as long as f has both.
fn with_state<R>(a: &mut App, f: impl FnOnce(&mut ProfileState, &mut App) -> R) -> R {
    let mut s = a.profile.take().unwrap_or_default();
    let r = f(&mut s, a);
    a.profile = Some(s);
    r
}

pub fn profile_init(a: &mut App) {
    a.profile = Some(Box::default());
}
pub fn profile_free(a: &mut App) {
    a.profile = None;
}

/// Opens the page over the screen in front; Back goes there again.
pub fn profile_open(a: &mut App) {
    let scr = a.scr;
    a.profile.get_or_insert_with(Box::default).ret = scr;
    app_switch(a, ScreenId::Profile);
}

pub fn profile_enter(a: &mut App) {
    let again = a.relayout;
    with_state(a, |s, a| {
        if !again {
            let mut books = Vec::new();
            store_list(&mut books);
            (s.profile, s.local) = (profile_load(), profile_local_load());
            s.covers = profile_covers(&s.profile, &s.local, &books);
            s.parts = profile_parts();
            s.books = (books.len() as u64, oldest(books.iter().map(|b| b.created), wall_time()));
            inkledger_refresh();
            s.counting = bg_pending(BgKind::InkLedger, "");
            take_count(s);
        }
        draw_all(s, a);
    });
}

pub fn profile_leave(a: &mut App) {
    profile_suspend(a);
    if !a.relayout {
        with_state(a, |s, _| {
            pixel_close(&mut s.pixels);
            // (3.5 MB of page and all its ink: read again as it opens again)
            *s = ProfileState { ret: s.ret, ..ProfileState::default() };
        });
        ink_pictures_forget();
        // (as the home leaves it: a screen that wants another says so as it comes)
        input_touch_context(TgView { gestures_on: a.settings.gestures, ..TgView::default() });
    }
}
/// What the touch layer is to know of the screen: a finger that comes down on the keyboard while another is on it is the next
/// letter.
fn touch_context(s: &ProfileState, a: &App) {
    let keys = if matches!(s.over, Over::Kb(_)) { keyboard_modal_rect(Rect::new(0, 0, a.w, a.h)) } else { RECT_EMPTY };
    input_touch_context(TgView { gestures_on: a.settings.gestures, keyboard_open: !rect_is_empty(keys), keys, ..TgView::default() });
}

/// Before the device sleeps or turns, and before the screen goes: a stroke under way is drawn to its end, what is half made in
/// the box or in the pixel editor written, and a contact on anything else let go of.
pub fn profile_suspend(a: &mut App) {
    with_state(a, |s, a| {
        inkbox_finish(&mut s.ink, a);
        if let (Over::Ink(what), 1..) = (s.over, inkbox_edits(&s.ink)) {
            profile_draft_save(ink_part(what), inkbox_ink(&s.ink).as_ref());
        }
        if s.over == Over::Pixels {
            pixel_finish(&mut s.pixels, a);
        }
        let_go(s, a);
        s.owner = None;
        s.swallow = false;
    });
}
/// Whether something is under a hand that a turn or a sleep would take from it.
pub fn profile_busy(a: &App) -> bool {
    a.scr == ScreenId::Profile && a.profile.as_deref().is_some_and(|s| s.drag.is_some() || inkbox_busy(&s.ink) || pixel_busy(&s.pixels))
}
/// The contact under way does nothing from here on.
fn let_go(s: &mut ProfileState, a: &mut App) {
    s.pressed = None;
    s.press.down = false;
    s.swallow = s.owner.is_some();
    if let Some(d) = s.drag.take() {
        d.end(a);
    }
}

/// The keyboard's place while something is typed (app.rs app_keyboard_area).
pub fn profile_keyboard_area(a: &App) -> Option<Rect> {
    a.profile.as_deref().filter(|s| matches!(s.over, Over::Kb(_)) && s.kb.open).map(|s| s.kb.area)
}

/// A month a clock gave, or none from a clock that was wrong: before Grimoire was, or before `from`, the oldest notebook's.
fn dated(m: Month, from: Option<Month>) -> Option<Month> {
    Some(m).filter(|m| m.y >= 2022 && from.is_none_or(|f| *m >= f))
}

/// The month the oldest of these notebooks was made, by the clock of the day; a time still to come was a clock that was wrong.
fn oldest(created: impl Iterator<Item = i64>, now: i64) -> Option<Month> {
    let month = |t: i64| {
        let tm = local_tm(t);
        dated(Month { y: tm.tm_year + 1900, m: tm.tm_mon as u8 + 1 }, None)
    };
    created.filter(|t| (0..=now + 86_400).contains(t)).filter_map(month).min()
}

const FIRST_NOTEBOOK: &str = "first-notebook";

/// What a mark is earned with.
struct Count<'a> {
    books: u64,
    /// None: the ink was not counted to its end yet
    ink: Option<&'a InkTotals>,
}
/// Whether mark `id` is earned. (The marks themselves are profileview.rs's MARKS; one with no rule here is never earned.)
fn earned(id: &str, c: &Count) -> bool {
    let kind = |k: InkKind| c.ink.map_or(0, |t| INK_KINDS.iter().zip(t.pages).filter(|(x, _)| **x == k).map(|(_, n)| n as u64).sum());
    let pages = c.ink.map_or(0, ink_pages);
    match id {
        FIRST_NOTEBOOK => c.books > 0,
        "pages-100" => pages >= 100,
        "pages-1000" => pages >= 1000,
        // (a page of small shading reads as writing and one of large letters as a drawing: one page may be taken for one)
        "drawings" => kind(InkKind::Drawing) >= 5,
        "pixel-art" => kind(InkKind::PixelArt) > 0,
        "marked-up" => kind(InkKind::MarkedUp) > 0,
        "typed-note" => kind(InkKind::Typed) > 0,
        "kilometer" => c.ink.is_some_and(|t| t.mm >= 1_000_000),
        // (every pen the picker has now; the Shader is the Highlighter's other tip)
        "every-pen" => c.ink.is_some_and(|t| TOOL_ORDER[..TOOL_PENS].iter().all(|p| (0..TOOL_COUNT).any(|k| t.pens[k] > 0 && picker_tool(ToolKind(k as i32)) == *p))),
        _ => false,
    }
}
/// The pages with ink on them: a typed note is none.
fn ink_pages(t: &InkTotals) -> u64 {
    INK_KINDS.iter().zip(t.pages).filter(|(k, _)| **k != InkKind::Typed).map(|(_, n)| n as u64).sum()
}

/// Puts what was counted into the profile: the month of the first notebook, which only ever moves back, the numbers, and the
/// marks earned since, with the month it is `today`. A mark that was already earned when the ink was first counted has no
/// month, and neither has one earned while the clock is wrong: nobody knows it. True when anything is new.
fn count_in(p: &mut Profile, books: (u64, Option<Month>), ink: Option<&InkTotals>, today: Month) -> bool {
    let was = p.clone();
    p.since = p.since.into_iter().chain(books.1).min();
    let (since, first, today) = (p.since, p.numbers.is_none(), dated(today, p.since));
    for m in &MARKS {
        if p.stamps.iter().all(|s| s.id != m.id) && earned(m.id, &Count { books: books.0, ink }) {
            // (the first notebook's month is known, whenever it was noticed)
            let month = if m.id == FIRST_NOTEBOOK { since } else { today };
            p.stamps.push(Earned::new(m.id, month.filter(|_| !first)));
        }
    }
    // (an older notebook has come, from a backup: the page says one thing, not two)
    if let Some(s) = p.stamps.iter_mut().find(|s| s.id == FIRST_NOTEBOOK && since.is_some() && s.month > since) {
        s.month = since;
    }
    if let Some(t) = ink {
        p.numbers = Some(Numbers { strokes: t.strokes, pages: ink_pages(t), notebooks: books.0, pen: t.favourite().map(|t| t.0), kinds: t.pages });
    }
    if let Some(n) = p.numbers.as_mut() {
        n.notebooks = books.0;
    }
    *p != was
}

/// The ledger read once, and what it says put into the profile and kept, but for a file that is not to be written over
/// unasked. True when the page has something new to show.
fn take_count(s: &mut ProfileState) -> bool {
    // (what a count under way has so far is no number to show)
    let ink = inkledger_totals().filter(|t| !t.partial);
    let d = calendar_today();
    if count_in(&mut s.profile, s.books, ink.as_ref(), Month { y: d.y, m: d.m }) {
        if profile_own(&s.profile) {
            if let Err(e) = profile_save(&mut s.profile) {
                qlog!("profile: not kept (%s)", if e == ProfileErr::TooLarge { "too large" } else { "a write failed" });
            }
        }
        return true;
    }
    false
}

/// Draws the page on its canvas.
fn compose(s: &mut ProfileState) {
    let t0 = now_ms();
    let mut c = Canvas::default();
    if canvas_init(&mut c, PAGE_W, PAGE_H) != 0 {
        qlog!("profile: no memory for the page");
        return;
    }
    s.drawn = profile_draw(&mut c, &s.view());
    s.page = c;
    s.small = Canvas::default();
    // (what is picked may be gone: a step back, a block with no room)
    let there = match &s.sel {
        Some(Sel::Block(w)) => s.drawn.blocks.iter().any(|b| b.0 == *w),
        Some(Sel::Sticker(n)) => s.drawn.stickers.iter().any(|t| t.0 == *n),
        None => true,
    };
    if !there {
        s.sel = None;
    }
    qlog!("profile: the page drawn in %u ms (%d blocks, %d left off)", now_ms().wrapping_sub(t0), s.drawn.blocks.len() as i32, s.drawn.left_off.len() as i32);
}
/// The box of what differs between two canvases of one size.
fn changed(a: &Canvas, b: &Canvas) -> Rect {
    let mut r = RECT_EMPTY;
    for (y, (p, q)) in a.px.chunks(a.stride as usize).zip(b.px.chunks(b.stride as usize)).enumerate().filter(|(_, (p, q))| p != q) {
        let (x0, x1) = (p.iter().zip(q).position(|(p, q)| p != q).unwrap_or(0), p.iter().zip(q).rposition(|(p, q)| p != q).unwrap_or(0));
        r = rect_union(r, Rect::new(x0 as i32, y as i32, (x1 - x0) as i32 + 1, 1));
    }
    r
}

impl ProfileState {
    pub(crate) fn view(&self) -> View<'_> {
        View { profile: &self.profile, parts: &self.parts, covers: &self.covers, counting: self.counting, books: Some(self.books.0), visitor: false, shown_w: self.at.page.r.w }
    }
    /// A change of the page, kept as it is made (profileedit.rs), and the page drawn with it. False: it could not be kept, which
    /// a toast has said, and nothing changed.
    pub(crate) fn change(&mut self, a: &mut App, parts: &[(Part, Option<&Art>)], f: impl FnOnce(&mut Profile)) -> bool {
        match self.steps.change(&mut self.profile, parts, f) {
            Ok(new) => {
                if new {
                    let lost = self.drawn.lost.clone();
                    if !parts.is_empty() {
                        self.parts = profile_parts();
                    }
                    compose(self);
                    say_lost(self, a, &lost);
                }
                true
            }
            Err(e) => {
                not_kept(a, e);
                false
            }
        }
    }
    /// The notebooks on the shelf, in their order: which each is for this device in a file of its own, its title in the profile.
    /// (The titles first: with those alone written, each notebook this device knows still stands on the shelf once.)
    pub(crate) fn set_shelf(&mut self, a: &mut App, books: &[Book]) -> bool {
        let of = |f: fn(&Book) -> &String| std::array::from_fn(|i| books.get(i).map(f).cloned().unwrap_or_default());
        let mut local = ProfileLocal { covers: of(|b| &b.id), ..self.local.clone() };
        let titles: [String; PROFILE_COVERS] = of(|b| &b.title);
        let was = (std::mem::replace(&mut self.covers, titles.clone()), self.profile.covers.clone());
        if !self.change(a, &[], |p| p.covers = titles) {
            self.covers = was.0;
            return false;
        }
        if let Err(e) = profile_local_save(&mut local) {
            self.covers = was.0;
            self.change(a, &[], |p| p.covers = was.1);
            not_kept(a, e);
            return false;
        }
        self.local = local;
        true
    }
    /// The library as it is now, for the shelf's list: the ones on the shelf, which are the ones looked for, and then the rest,
    /// the last written in first. A notebook on the shelf that is gone meanwhile is off it.
    pub(crate) fn read_library(&mut self) {
        let mut books = Vec::new();
        store_list(&mut books);
        self.covers = profile_covers(&self.profile, &self.local, &books);
        self.shelf = (0..PROFILE_COVERS).filter(|i| !self.covers[*i].is_empty()).map(|i| Book { id: self.local.covers[i].clone(), title: self.covers[i].clone(), folder: String::new() }).collect();
        let mut rest: Vec<Book> = books.iter().map(|b| Book { id: b.id.as_str().to_string(), title: profile_text(b.name.as_str(), PROFILE_TITLE_MAX), folder: b.folder.as_str().to_string() }).collect();
        self.library.clear();
        for on in &mut self.shelf {
            if let Some(at) = rest.iter().position(|b| b.id == on.id) {
                *on = rest.remove(at);
            }
            self.library.push(on.clone());
        }
        self.library.extend(rest);
        self.list_page = 0;
    }
}

/// Why a change was not kept, in a toast.
pub(crate) fn not_kept(a: &mut App, e: ProfileErr) {
    let text = match e {
        // TRANSLATORS: a toast where someone wants to change their profile page and its file was written by a newer version of
        // Grimoire: the page is shown and stays as it is. Up to two lines of about 1700 px at 44 px in bold.
        ProfileErr::Newer => tr("A newer version of Grimoire made this page, so it can't be changed here."),
        ProfileErr::TooLarge => too_heavy(),
        ProfileErr::Write => tr("Couldn't save page. Is the storage full?"),
    };
    app_toast(a, text, 4000);
}
fn too_much_ink() -> &'static str {
    // TRANSLATORS: a toast: Use it was tapped under an area one draws in for the profile page, and there is more ink in it than the
    // page has room for. Up to two lines of about 1700 px at 44 px in bold.
    tr("There is more ink here than the page has room for. Erase a little of it.")
}
fn too_heavy() -> &'static str {
    // TRANSLATORS: a toast: a drawing chosen for the profile page has more ink than the page may have. Up to two lines of about
    // 1700 px at 44 px in bold.
    tr("This drawing is too heavy for the page. Choose a smaller part of it.")
}
/// Why something cannot be on the page, in a toast.
fn no_art(a: &mut App, no: ArtNo) {
    let text = match no {
        // TRANSLATORS: a toast: the notebook page tapped, to be shown on the profile page, has nothing drawn or typed on it.
        ArtNo::Empty => tr("There is no ink on this page.").to_string(),
        ArtNo::NotRead => sticker_err_text(StickerErr::NotRead),
        ArtNo::File | ArtNo::Work | ArtNo::PageWork | ArtNo::PageFile => too_heavy().to_string(),
    };
    app_toast(a, &text, 4000);
}
/// "No room for A note.", or nothing where every block has room.
pub(crate) fn no_room(words: &[String]) -> Option<String> {
    let names: Vec<&str> = profile_blocks().filter(|(w, _)| words.iter().any(|o| o == w)).map(|(_, name)| name).collect();
    // TRANSLATORS: under a layout of the profile page that has not the room for all its blocks, and in a toast: %s is a block's
    // heading ("A note"), or several with commas between. Three lines of 340 px at 31 px.
    (!names.is_empty()).then(|| cformat!(tr("No room for %s."), &names.join(", ")))
}

// ---- drawing ----

fn draw_all(s: &mut ProfileState, a: &mut App) {
    touch_context(s, a);
    hits_clear(&mut s.hits);
    a.toast_floor = 0;
    match s.over {
        Over::Pixels => {
            pixel_draw(&mut s.pixels, a);
            return;
        }
        Over::Pages(_) => return s.picker.draw(a),
        _ => {}
    }
    draw_screen(s, a);
    // (the box stands on the page alone, whatever opened it)
    let foot = toast_floor(s, a);
    if s.sheet.is_some() && !matches!(s.over, Over::Ink(_)) {
        hits_clear(&mut s.hits);
        sheets::draw(s, &mut a.screen);
    }
    match s.over {
        Over::Ink(_) => {
            hits_clear(&mut s.hits);
            // (as wide as the page, or sideways as the screen; and under the header)
            let (top, pad) = (s.at.top(), gui_margin());
            let (x, w) = if s.at.beside { (pad, a.w - 2 * pad) } else { (s.at.page.r.x, s.at.page.r.w) };
            inkbox_room(&mut s.ink, Rect::new(x, top, w, a.h - top - ui_px(40.0)));
            inkbox_draw(&mut s.ink, a);
            a.toast_floor = inkbox_toast_floor(&s.ink, a);
            return;
        }
        Over::Stickers(_) => {
            hits_clear(&mut s.hits);
            stickersheet_draw(&mut s.stickers, a);
        }
        Over::Kb(_) => {
            hits_clear(&mut s.hits);
            let screen = Rect::new(0, 0, a.w, a.h);
            s.kb.area = keyboard_modal_rect(screen);
            keyboard_draw(&mut s.kb, &mut a.screen, screen);
            a.toast_floor = s.kb.area.y;
        }
        Over::Ask => sheets::draw_question(s, &mut a.screen),
        Over::From(i) => sheets::draw_from(s, &mut a.screen, i),
        Over::None | Over::Pixels | Over::Pages(_) => {}
    }
    // (over a low sheet a toast is clear of the buttons under the page too, which are to be seen)
    if a.toast_floor == 0 {
        let own = toast_floor(s, a);
        let seen = s.sheet.is_some() && s.card.y + s.card.h <= s.at.foot.y;
        a.toast_floor = if own == 0 && seen { foot } else { own };
    }
}
/// The sheet goes, and what a toast said on it with it. (What is chosen for the card is chosen over the card.)
pub(crate) fn close_sheet(s: &mut ProfileState, a: &mut App) {
    s.sheet = if s.sheet == Some(Sheet::Choose) { Some(Sheet::Card) } else { None };
    app_toast_dismiss(a);
}

/// The highest a toast may reach to cover no button; 0 where it covers none. (It may stand on the page, whose blocks and
/// stickers are no buttons.)
fn toast_floor(s: &ProfileState, a: &App) -> i32 {
    let mut hits = HitList::default();
    hits.h.extend(s.hits.h.iter().filter(|h| !(H_BLOCK..=H_PLACE).contains(&h.id)));
    crate::library::toast_clear_of(a, &hits)
}

/// All of it drawn again, and what is different on the screen refreshed.
fn redraw(s: &mut ProfileState, a: &mut App) {
    let was = a.screen.clone();
    draw_all(s, a);
    let r = changed(&was, &a.screen);
    app_invalidate(a, r, RefreshMode::Ui);
}

/// The header, the page, what is on it for its owner, and the buttons.
fn draw_screen(s: &mut ProfileState, a: &mut App) {
    let (aw, ah) = (a.w, a.h);
    let c = &mut a.screen;
    // (the buttons stand lower than a page's margin, and the panel goes down past them)
    gui_ground_on(c, gui_page_panel_over(aw, ah - 3 * ui_unit()), Rect::new(0, 0, aw, ah));
    let foot = if s.arranging { arrange_header(s, c, aw) } else { page_header(s, c, aw) };
    let was = s.at.page.r.w;
    s.at = Places::of(aw, ah, foot);
    // (drawn as the page opens, and once more where a turn has made it another size: its lines are drawn for the one it has)
    if s.page.px.is_empty() || was != s.at.page.r.w {
        compose(s);
    }
    draw_page(c, s);
    if s.arranging {
        arrange_page(s, c);
    } else {
        for (i, (_, r)) in s.drawn.asks.iter().enumerate() {
            hits_add(&mut s.hits, s.at.page.screen(*r), H_ASK, i as i32);
        }
    }
    draw_buttons(s, c);
}

fn page_header(s: &mut ProfileState, c: &mut Canvas, aw: i32) -> i32 {
    // TRANSLATORS: the title of the profile page's screen (Settings > Profile): one page about its owner, which they set up:
    // a picture, a name, what their ink adds up to, marks earned, notebooks chosen.
    let (head, actions) = gui_header(c, aw, tr("Profile"), true, &[(IconKind::Close, H_CLOSE)]);
    // (the controls draw compact; for a finger each is a centimeter)
    let touch = |r: Rect| rect_inflate(r, (ui_px(120.0) - r.w).max(0) / 2);
    hits_add(&mut s.hits, touch(head.back), H_BACK, 0);
    hits_add(&mut s.hits, touch(actions[0].0), H_CLOSE, 0);
    head.foot
}

fn arrange_header(s: &mut ProfileState, c: &mut Canvas, aw: i32) -> i32 {
    let (h, gap) = (gui_top_button_h(), ui_px(12.0));
    let w = ui_px(220.0).max(ui_button_need_w(h, IconKind::None, tr("Done"), ButtonStyle::Plain));
    // TRANSLATORS: the profile page's button, and the screen's title once it was tapped: its owner chooses what is on the page and
    // where. As a button about 500 px at 44 px in bold; as a title as long as "Profile".
    let (head, _) = gui_header_beside(c, aw, tr("Arrange"), false, &[], w + gap + h);
    let y = head.title.y + (head.title.h - h) / 2;
    let done = Rect::new(aw - gui_margin() - w, y, w, h);
    let undo = Rect::new(done.x - gap - h, y, h, h);
    let st = if s.steps.can_undo() { ButtonStyle::Plain } else { ButtonStyle::Disabled };
    gui_icon_button(c, undo, IconKind::Undo, st);
    if st == ButtonStyle::Plain {
        hits_add(&mut s.hits, Rect::new(undo.x - gap, undo.y - gap, h + gap + gap / 2, h + 2 * gap), H_UNDO, 0);
    }
    let text = match s.sel {
        // TRANSLATORS: in the header of the profile page while it is arranged, small, after the title "Arrange" (about 900 px at
        // 34 px; it is left out where it does not fit): each part of the page opens at a tap.
        None => tr("Tap what you want to change."),
        // TRANSLATORS: in the same place while a sticker on the page is picked.
        Some(Sel::Sticker(_)) => tr("Drag it, or tap where it goes."),
        Some(Sel::Block(_)) => "",
    };
    // (on the title's own line)
    let (px, small) = (gui_page_title_px(), ui_small_size());
    let x = head.title.x + font_measure(FontFace::Title, px, tr("Arrange")) + ui_px(44.0);
    if x + font_measure(FontFace::Regular, small, text) <= undo.x - ui_px(30.0) {
        let (asc, desc) = (font_ascent(FontFace::Title, px), font_descent(FontFace::Title, px));
        font_draw(c, FontFace::Regular, small, x, head.title.y + (head.title.h - asc - desc) / 2 + asc, text, 0);
    }
    gui_button(c, done, IconKind::None, tr("Done"), ButtonStyle::Plain);
    hits_add(&mut s.hits, Rect::new(done.x - gap / 2, done.y - gap, w + gap / 2 + gap, h + 2 * gap), H_DONE, 0);
    head.foot
}

/// The page shown where it is.
fn draw_page(c: &mut Canvas, s: &mut ProfileState) {
    let r = s.at.page.r;
    if s.page.px.is_empty() || rect_is_empty(r) {
        return;
    }
    if (r.w, r.h) == (PAGE_W, PAGE_H) {
        canvas_blit(c, &s.page, Rect::new(0, 0, PAGE_W, PAGE_H), r.x, r.y);
        return;
    }
    if (s.small.w, s.small.h) != (r.w, r.h) {
        if canvas_init(&mut s.small, r.w, r.h) != 0 {
            return;
        }
        canvas_downsample_keep_lines(&mut s.small, &s.page, 0.6);
    }
    canvas_blit(c, &s.small, Rect::new(0, 0, r.w, r.h), r.x, r.y);
}

/// What the page has on it to be arranged: a grip and an x for each block, or the outline round what is picked.
fn arrange_page(s: &mut ProfileState, c: &mut Canvas) {
    let ProfileState { hits, drawn, page, at, sel, .. } = s;
    let (blocks, k) = (&drawn.blocks, at.page.k());
    match sel {
        None => {
            for (i, (_, r)) in blocks.iter().enumerate() {
                hits_add(hits, at.page.screen(*r), H_BLOCK, i as i32);
            }
            let moved: Vec<(i32, Rect)> = blocks.iter().enumerate().filter(|(_, b)| b.0 != MASTHEAD).map(|(i, b)| (i as i32, b.1)).collect();
            let middles: Vec<(i32, i32)> = moved.iter().flat_map(|(_, r)| at.page.marks(*r, drawn.caps)).collect();
            let targets = mark_targets(&middles);
            let of = |k: usize| (if k % 2 == 0 { H_GRIP } else { H_OFF }, moved[k / 2].0);
            for (i, (x, y)) in middles.iter().enumerate() {
                if i % 2 == 0 { grip_mark(c, *x, *y, k, false) } else { off_mark(c, *x, *y, k) }
                hits_add(hits, targets[i], of(i).0, of(i).1);
            }
            for (n, r) in &drawn.stickers {
                let r = at.page.screen(*r);
                hits_add(hits, r, H_STICKER, *n as i32);
                // (a mark a sticker lies on keeps its own middle)
                for (k, (x, y)) in middles.iter().enumerate() {
                    let half = ui_px(MARK_TARGET / 4.0);
                    let middle = rect_intersect(Rect::new(x - half, y - half, 2 * half, 2 * half), r);
                    if !rect_is_empty(middle) {
                        hits_add(hits, middle, of(k).0, of(k).1);
                    }
                }
            }
        }
        Some(Sel::Block(word)) => {
            hits_add(hits, at.page.r, H_PLACE, 0);
            if let Some((r, (_, block))) = picked_box(&at.page, drawn, page, word).zip(blocks.iter().find(|b| b.0 == *word)) {
                outline(c, r);
                let [(x, y), _] = at.page.marks(*block, drawn.caps);
                grip_mark(c, x, y, k, true);
            }
        }
        Some(Sel::Sticker(n)) => {
            hits_add(hits, at.page.r, H_PLACE, 0);
            for (o, r) in &drawn.stickers {
                hits_add(hits, at.page.screen(*r), H_STICKER, *o as i32);
                if o == n {
                    outline(c, at.page.screen(*r));
                }
            }
        }
    }
}

/// What the dashes round a picked block enclose, on the screen: as far out at both sides as its grip's middle is, and as much
/// over its heading's capitals as under the last thing it shows, however many rows are free under that.
fn picked_box(at: &Shown, page: &PageDrawn, canvas: &Canvas, word: &str) -> Option<Rect> {
    let r = page.blocks.iter().find(|b| b.0 == word)?.1;
    let foot = page.words.iter().chain(&page.pictures).filter(|o| rect_contains(r, o.x.max(r.x), o.y)).map(|o| o.y + o.h).max()?;
    // (a word's place may be larger than its letters: up to the last of the ink)
    let inked = |y: i32| (r.x..r.x + r.w).any(|x| canvas.px.get((y * canvas.stride + x) as usize).is_some_and(|v| *v < 128));
    let foot = (r.y..foot).rev().find(|y| inked(*y)).map_or(foot, |y| y + 1);
    let top = r.y + HEAD_BASE - page.caps - PICKED_OUT;
    Some(at.screen(Rect::new(r.x - MARK_OUT, top, r.w + 2 * MARK_OUT, foot + PICKED_OUT - top)))
}
/// A block's grip, six dots, on a page shown k times its size; while the block is picked up white ones on black, clear of the
/// heading.
fn grip_mark(c: &mut Canvas, x: i32, y: i32, k: f32, picked: bool) {
    let m = mark_k(k);
    let half = if picked { (22.0 * k).min(MARK_OUT as f32 * k - 8.0) } else { 13.0 * m }.round() as i32;
    let r = Rect::new(x - half, y - half, 2 * half, 2 * half);
    if picked { ui_frame(c, r, (8.0 * k) as i32, 0, true, 0) } else { canvas_fill(c, r, 255) }
    let (step, dot) = ((8.0 * m).round() as i32, (5.0 * m).round());
    for (i, j) in [(-1, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (1, 1)] {
        ui_dot(c, x as f32 + (i * step) as f32 / 2.0, (y + j * step) as f32, dot / 2.0, if picked { 255 } else { 0 });
    }
}
/// The x that takes a block off.
fn off_mark(c: &mut Canvas, x: i32, y: i32, k: f32) {
    let side = off_side(k);
    let at = Rect::new(x - side / 2, y - side / 2, side, side);
    canvas_fill(c, Rect::new(at.x - 4, at.y, side + 8, side), 255);
    match spec().strokes {
        Strokes::Smooth => {
            let t = (4.0 * mark_k(k)).round();
            let (x0, y0) = (at.x as f32 + t / 2.0, at.y as f32 + t / 2.0);
            let (x1, y1) = (x0 + side as f32 - t, y0 + side as f32 - t);
            ui_poly(c, &[(x0, y0), (x1, y1)], t, 0);
            ui_poly(c, &[(x0, y1), (x1, y0)], t, 0);
        }
        // (cell by cell, two of them thick, and so the same from every side)
        Strokes::Whole => {
            let u = off_cell();
            let n = side / u;
            for i in 0..n - 1 {
                for x in [i, n - 2 - i] {
                    canvas_fill(c, Rect::new(at.x + x * u, at.y + i * u, 2 * u, 2 * u), 0);
                }
            }
        }
    }
}
/// The dashes round what is picked, and round where it is dragged to: white beside them, to be seen over anything.
fn outline(c: &mut Canvas, r: Rect) {
    ui_dash_rect(c, r, ui_px(4.0), ui_px(24.0), ui_px(16.0), ui_px(4.0));
}
/// The four sides of an outline round r, with the white beside them: all of the screen it is on.
fn outline_sides(r: Rect) -> [Rect; 4] {
    let (o, t) = (ui_px(4.0), ui_stroke(ui_px(4.0)) + 2 * ui_px(4.0));
    let r = rect_inflate(r, o);
    [Rect::new(r.x, r.y, r.w, t), Rect::new(r.x, r.y + r.h - t, r.w, t), Rect::new(r.x, r.y, t, r.h), Rect::new(r.x + r.w - t, r.y, t, r.h)]
}

/// The row of buttons, for the state the screen is in.
fn draw_buttons(s: &mut ProfileState, c: &mut Canvas) {
    let ProfileState { hits, profile, parts, at, sel, arranging, .. } = s;
    let mut row = |c: &mut Canvas, places: &[Rect], buttons: &[(i32, &str, ButtonStyle)]| {
        for (r, (id, label, st)) in places.iter().zip(buttons) {
            gui_button(c, *r, IconKind::None, label, *st);
            if *st != ButtonStyle::Disabled {
                hits_add(hits, *r, *id, 0);
            }
        }
    };
    let plain = |id: i32, label: &'static str| (id, label, ButtonStyle::Plain);
    if !*arranging {
        // (two as wide as three would be, in the middle)
        let two = if at.beside {
            at.buttons(2)
        } else {
            let of = at.buttons(3);
            let by = (of[1].x - of[0].x) / 2;
            of[..2].iter().map(|r| Rect { x: r.x + by, ..*r }).collect()
        };
        row(c, &two, &[plain(H_ARRANGE, tr("Arrange"))]);
        card_button(c, two[1]);
        hits_add(hits, two[1], H_CARD, 0);
        return;
    }
    match sel {
        None => {
            // TRANSLATORS: the three buttons under the profile page while it is arranged, side by side, each with about 500 px at
            // 44 px in bold, on a small screen 340: how the page is laid out and its paper; what else there is to put on it; the
            // app's stickers.
            row(c, &at.buttons(3), &[plain(H_LAYOUT, tr("Layout")), plain(H_ADD, tr("Add")), plain(H_STICKERS, tr("Stickers"))]);
        }
        Some(Sel::Block(_)) => {
            let places = at.buttons(3);
            let (cancel, gap) = (places[2], gui_gap());
            let text = if at.beside {
                Rect::new(cancel.x, cancel.y - gap - ui_px(180.0), cancel.w, ui_px(180.0))
            } else {
                Rect::new(at.foot.x, at.foot.y, cancel.x - gap - at.foot.x, at.foot.h)
            };
            // TRANSLATORS: under the profile page while one of its blocks is picked up to be put somewhere else: the next tap on
            // the page says where. One line of about 1100 px at 44 px, or three of 340.
            ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), text, tr("Tap where it goes."), 3, false, 0);
            row(c, &[cancel], &[plain(H_CANCEL, tr("Cancel"))]);
        }
        Some(Sel::Sticker(n)) => {
            let scale = profile.stickers.iter().find(|t| t.n == *n).map(|t| t.scale);
            let ink = parts.stickers.get(*n - 1).and_then(|g| g.as_ref());
            let to = |larger: bool| ink.zip(scale).and_then(|(g, scale)| sticker_next_scale(g, scale, larger));
            let st = |larger: bool| if to(larger).is_some() { ButtonStyle::Plain } else { ButtonStyle::Disabled };
            let buttons = [
                // TRANSLATORS: under the profile page while one of its stickers is picked, four buttons side by side, each with
                // about 380 px at 44 px in bold, on a small screen 260: the sticker's size, and taking it off the page.
                (H_SMALLER, tr("Smaller"), st(false)),
                (H_LARGER, tr("Larger"), st(true)),
                plain(H_TAKE_OFF, tr("Take off")),
                plain(H_CANCEL, tr("Done")),
            ];
            row(c, &at.buttons(4), &buttons);
        }
    }
}

/// The button that shows the page's card: its picture and its word, in the middle together. (No icon of the fonts is a card.)
fn card_button(c: &mut Canvas, r: Rect) {
    // TRANSLATORS: a button under the profile page beside Arrange, with a small picture of a card before it (about 250 px at 44 px
    // in bold, on a small screen 150): the page folded to the size of a card, a calling card.
    let label = c_("profile", "Card");
    gui_button(c, r, IconKind::None, "", ButtonStyle::Plain);
    let room = rect_inflate(ui_room(r), -ui_px(22.0));
    let (icon, gap) = (ui_px(64.0), ui_px(20.0));
    let face = if spec().kit_button == KitButton::Framed { FontFace::Caps } else { FontFace::Bold };
    let px = font_fit_px(face, ui_text_size(), ui_small_size(), label, room.w - icon - gap);
    let px = if px > 0.0 { px } else { ui_small_size() };
    let w = font_measure(face, px, label).min(room.w - icon - gap);
    let x = room.x + (room.w - icon - gap - w) / 2;
    ui_card_icon(c, Rect::new(x, r.y + (r.h - icon) / 2, icon, icon));
    font_draw_left(c, face, px, Rect::new(x + icon + gap, ui_room(r).y, w, ui_room(r).h), label, 0);
}

// ---- arranging ----

/// Out of the page's own state into this one, or back; a second tap at one place is none on what has come there.
fn arrange(s: &mut ProfileState, a: &mut App, on: bool) {
    if on && !profile_writable(&s.profile) {
        return not_kept(a, ProfileErr::Newer);
    }
    s.arranging = on;
    s.sel = None;
    app_ask(a);
}

fn undo(s: &mut ProfileState, a: &mut App) {
    let (off, lost) = (s.drawn.left_off.clone(), s.drawn.lost.clone());
    match s.steps.undo(&mut s.profile, &s.parts) {
        Ok(Some(parts)) => {
            if !parts.is_empty() {
                s.parts = profile_parts();
            }
            compose(s);
            say_lost(s, a, &lost);
            say_left_off(s, a, &off);
        }
        Ok(None) => {}
        // TRANSLATORS: a toast: Undo would bring back a drawing that was taken off the profile page, and there is no room for it
        // beside what is there now.
        Err(ProfileErr::TooLarge) => app_toast(a, tr("There is no room for it any more."), 3000),
        Err(e) => not_kept(a, e),
    }
}
/// The same for a sticker.
fn say_lost(s: &ProfileState, a: &mut App, before: &[usize]) {
    if s.drawn.lost.iter().any(|n| !before.contains(n)) {
        no_place(a);
    }
}
fn no_place(a: &mut App) {
    // TRANSLATORS: a toast: a sticker was chosen for the profile page and there is no place on it free of words, or one that was
    // there has none any more.
    app_toast(a, tr("No room for a sticker."), 3000);
}
/// A block that has no room since a change is named: it is not on the page, and nothing else says so.
fn say_left_off(s: &ProfileState, a: &mut App, before: &[String]) {
    let new: Vec<String> = s.drawn.left_off.iter().filter(|w| !before.contains(w)).cloned().collect();
    if let Some(text) = no_room(&new) {
        app_toast(a, &text, 3000);
    }
}

/// The masthead or a block, tapped: the sheet with what it holds.
fn open_block(s: &mut ProfileState, a: &mut App, word: &str) {
    if !profile_writable(&s.profile) {
        return not_kept(a, ProfileErr::Newer);
    }
    match word {
        MASTHEAD => sheets::open(s, Sheet::You),
        "ledger" => sheets::open(s, Sheet::Ledger),
        "featured" => sheets::open(s, Sheet::Featured),
        "shelf" => sheets::open(s, Sheet::Shelf),
        "note" => open_ink(s, a, InkFor::Note),
        // TRANSLATORS: a toast on the profile page, where Stamps is tapped to be changed: the marks are earned, not chosen.
        "stamps" => app_toast(a, tr("Stamps come by themselves."), 3000),
        _ => {}
    }
}

/// The block that a block put down at a place of the screen takes the place of: the one there, or, on the paper between and
/// under them, the nearest. None on the masthead, off the page, and where it is itself the one.
fn block_at(s: &ProfileState, word: &str, x: f32, y: f32) -> Option<String> {
    let (x, y) = s.at.page.page(x, y)?;
    let far = |r: &Rect| {
        let (dx, dy) = ((r.x - x).max(x - (r.x + r.w)).max(0), (r.y - y).max(y - (r.y + r.h)).max(0));
        dx * dx + dy * dy
    };
    let near = s.drawn.blocks.iter().min_by_key(|(w, r)| if w == MASTHEAD && far(r) > 0 { i32::MAX } else { far(r) })?;
    (near.0 != MASTHEAD && near.0 != word).then(|| near.0.clone())
}
fn put_block(s: &mut ProfileState, a: &mut App, word: &str, x: f32, y: f32) {
    s.sel = None;
    if let Some(to) = block_at(s, word, x, y) {
        let off = s.drawn.left_off.clone();
        if s.change(a, &[], |p| block_move(p, word, &to)) {
            say_left_off(s, a, &off);
        }
    }
}

/// Sticker n with its middle at (x, y) of the page, at a size, if it may lie there. Not on words: it stays where it is.
fn put_sticker(s: &mut ProfileState, a: &mut App, n: usize, scale: i32, (x, y): (i32, i32)) {
    let Some(size) = s.parts.stickers[n - 1].as_ref().map(|g| sticker_size(g, scale)) else { return };
    match sticker_may_lie(&s.drawn, n, size, x, y) {
        // TRANSLATORS: a toast: a sticker put on words of the profile page went back to where it was.
        Err(StickerNo::Words) => app_toast(a, tr("Not over words."), 2500),
        // TRANSLATORS: the same where it was put on another sticker.
        Err(StickerNo::Sticker) => app_toast(a, tr("Not over another sticker."), 2500),
        Ok(()) => {
            let page = s.drawn.clone();
            s.change(a, &[], |p| {
                if let Some(t) = p.stickers.iter_mut().find(|t| t.n == n) {
                    t.scale = scale;
                    sticker_put(t, &page, x, y);
                }
            });
        }
    }
}
/// The sticker's middle on the page, and its size.
fn sticker_now(s: &ProfileState, n: usize) -> Option<((i32, i32), i32)> {
    let (_, r) = s.drawn.stickers.iter().find(|t| t.0 == n)?;
    Some(((r.x + r.w / 2, r.y + r.h / 2), s.profile.stickers.iter().find(|t| t.n == n)?.scale))
}
fn resize_sticker(s: &mut ProfileState, a: &mut App, larger: bool) {
    let Some(Sel::Sticker(n)) = s.sel else { return };
    let Some((middle, scale)) = sticker_now(s, n) else { return };
    if let Some(to) = s.parts.stickers[n - 1].as_ref().and_then(|g| sticker_next_scale(g, scale, larger)) {
        put_sticker(s, a, n, to, middle);
    }
}
/// A sticker of the library on the page, picked, to be put where it should go.
fn add_sticker(s: &mut ProfileState, a: &mut App, g: Group) {
    let Some(n) = sticker_free(&s.profile, &s.drawn) else { return };
    let g = ink_thinned(g);
    let art = Art::Ink(g.clone());
    if let Err(no) = art_fits(Part::Sticker(n - 1), &art, &s.parts) {
        return no_art(a, no);
    }
    if sticker_home(&s.drawn, sticker_size(&g, sticker_scales(&g)[2])).is_none() {
        return no_place(a);
    }
    let page = s.drawn.clone();
    if s.change(a, &[(Part::Sticker(n - 1), Some(&art))], |p| _ = sticker_add(p, &page, n, &g)) {
        s.sel = Some(Sel::Sticker(n));
    }
}

/// A work in its place, with its title.
fn put_work(s: &mut ProfileState, a: &mut App, i: usize, g: Group, title: &str) -> Result<(), ArtNo> {
    let art = Art::Ink(ink_thinned(g));
    art_fits(Part::Work(i), &art, &s.parts)?;
    s.change(a, &[(Part::Work(i), Some(&art))], |p| p.works[i] = profile_text(title, PROFILE_TITLE_MAX));
    Ok(())
}

// ---- what opens over the page and its sheets ----

fn ink_part(what: InkFor) -> Part {
    match what {
        InkFor::Line => Part::Line,
        InkFor::Note => Part::Note,
        InkFor::Picture => Part::Picture,
    }
}
/// A newer version drew what is to be changed, with a pen this one does not have: it stays as it is, and a toast says so.
fn newer(s: &ProfileState, a: &mut App, part: Part) -> bool {
    let is = part_unread(&s.parts, part) == Some(StickerErr::NewerPen);
    if is {
        // TRANSLATORS: a toast: a line, a note or a picture of the profile page was drawn in a newer version of Grimoire, with a
        // pen this one does not have, and is to be changed. Up to two lines of about 1700 px at 44 px in bold.
        app_toast(a, tr("A newer version of Grimoire drew this, so it can't be changed here."), 4000);
    }
    is
}
pub(crate) fn open_ink(s: &mut ProfileState, a: &mut App, what: InkFor) {
    if newer(s, a, ink_part(what)) {
        return;
    }
    let (target, ink) = match what {
        InkFor::Line => (InkTarget::line(), s.parts.line.as_ref()),
        InkFor::Note => {
            // (as wide as the note is on the page)
            let w = s.drawn.blocks.iter().find(|b| b.0 == "note").map_or(PAGE_W - 2 * PAGE_SIDE, |b| b.1.w);
            (InkTarget::note(w), s.parts.note.as_ref())
        }
        InkFor::Picture => (InkTarget::picture(), s.parts.picture.as_ref().and_then(|p| if let Art::Ink(g) = p { Some(g) } else { None })),
    };
    inkbox_open(&mut s.ink, &a.settings, target, ink, profile_draft(ink_part(what)).as_ref());
    s.ink_weighed = (0, false);
    s.over = Over::Ink(what);
}
/// Once there is little room left for the ink in the box it is said, before anything is refused: while the pen rests after a
/// change, and again only after there was more.
fn weigh_ink(s: &mut ProfileState, a: &mut App, part: Part) {
    let (edits, was) = (inkbox_edits(&s.ink), s.ink_weighed);
    if edits == was.0 || inkbox_busy(&s.ink) {
        return;
    }
    let (bytes, cost) = inkbox_weight(&s.ink);
    let low = |used: f64, room: f64| used > 0.8 * room;
    let low = low(bytes as f64, part_room(part) as f64) || low(cost, PROFILE_COST_MAX - parts_cost(&s.parts, part));
    s.ink_weighed = (edits, low);
    if low && !was.1 {
        // TRANSLATORS: a toast while one draws in an area for the profile page: not much more ink goes in it.
        app_toast(a, tr("There is little room left for more ink."), 3000);
    }
}
fn ink_said(s: &mut ProfileState, a: &mut App, what: InkFor, r: InkResult) {
    let part = ink_part(what);
    if r == InkResult::Use {
        let art = inkbox_ink(&s.ink).map(Art::Ink);
        // (what cannot be kept stays in the box)
        if art.as_ref().is_some_and(|art| art_fits(part, art, &s.parts).is_err()) {
            app_toast(a, too_much_ink(), 4000);
            return redraw(s, a);
        }
        if !s.change(a, &[(part, art.as_ref())], |_| {}) {
            return redraw(s, a);
        }
    }
    inkbox_close(&mut s.ink);
    profile_draft_save(part, None);
    s.over = Over::None;
    redraw(s, a);
}

/// The pixel editor on the picture of the cells chosen: the one there is, the one that was left, or a new one.
pub(crate) fn open_pixels(s: &mut ProfileState, a: &mut App) {
    if newer(s, a, Part::Picture) {
        return;
    }
    let now = s.parts.picture.as_ref().and_then(|p| if let Art::Pixels(g) = p { Some(g) } else { None });
    pixel_open_picture(&mut s.pixels, now, s.cells);
    pixel_pen_sync(&mut s.pixels, s.hand.near);
    s.over = Over::Pixels;
}
fn pixels_said(s: &mut ProfileState, a: &mut App, r: PxResult) {
    match r {
        PxResult::Use => {
            let art = Art::Pixels(s.pixels.grid.clone());
            if !s.change(a, &[(Part::Picture, Some(&art))], |_| {}) {
                return redraw(s, a);
            }
            pixel_draft_drop(&mut s.pixels);
            s.cells = s.pixels.grid.w;
        }
        PxResult::Close => {}
        _ => return,
    }
    pixel_close(&mut s.pixels);
    s.over = Over::None;
    redraw(s, a);
}

/// The Stickers sheet, one of them to be chosen: for the page, or for a work.
pub(crate) fn open_stickers(s: &mut ProfileState, work: Option<usize>) {
    stickersheet_open_to_pick(&mut s.stickers);
    s.over = Over::Stickers(work);
}
fn stickers_said(s: &mut ProfileState, a: &mut App, work: Option<usize>, r: SkResult, d: Rect) {
    match r {
        SkResult::None | SkResult::Changed => return app_invalidate(a, d, RefreshMode::Ui),
        SkResult::Redraw => return redraw(s, a),
        SkResult::Picked | SkResult::Cancel | SkResult::NewPixel => {}
    }
    let picked = stickersheet_picked(&s.stickers).filter(|_| r == SkResult::Picked).cloned();
    stickersheet_close(&mut s.stickers);
    s.over = Over::None;
    if let Some(e) = picked {
        match (work_of_sticker(&e.file, a.dpi), work) {
            (Ok(g), None) => add_sticker(s, a, g),
            (Ok(g), Some(i)) => {
                if let Err(no) = put_work(s, a, i, g, &sticker_name_shown(&e.name)) {
                    no_art(a, no);
                }
            }
            (Err(no), _) => no_art(a, no),
        }
    }
    redraw(s, a);
}

/// A notebook and then a page of it, whose ink is shown.
pub(crate) fn open_pages(s: &mut ProfileState, work: usize) {
    if s.picker.start_ink() {
        s.over = Over::Pages(work);
    }
}
fn pages_said(s: &mut ProfileState, a: &mut App, work: usize, r: NotebookPick) {
    match r {
        NotebookPick::None => return,
        NotebookPick::Page(id, at) => {
            let mut nb = NotebookInfo::default();
            let mut page = None;
            let read = store_load_info(&id, &mut nb) == 0 && store_read_page(&nb, at, &mut page) == 0;
            let ink = page.filter(|_| read).ok_or(ArtNo::NotRead).and_then(|p| work_of_page(&p, a.dpi));
            if let Err(no) = ink.and_then(|g| put_work(s, a, work, g, &work_title(nb.name.as_str(), at + 1))) {
                // (another page of the same notebook may do)
                s.picker.again();
                no_art(a, no);
                return redraw(s, a);
            }
        }
        _ => {}
    }
    s.picker = NotebookPicker::default();
    s.over = Over::None;
    redraw(s, a);
}

pub(crate) fn open_typing(s: &mut ProfileState, a: &App, what: Typed) {
    let (title, text, most) = match what {
        Typed::Name => (c_("you", "Name"), &s.profile.name, PROFILE_NAME_MAX),
        Typed::Line => (tr("A typed line"), &s.profile.line, PROFILE_LINE_MAX),
        // TRANSLATORS: the keyboard's title while the title under a work on the profile page is typed (about 500 px at 44 px).
        Typed::Title(i) => (c_("keyboard", "Title"), &s.profile.works[i], PROFILE_TITLE_MAX),
    };
    keyboard_open_limited(&mut s.kb, title, text, most);
    s.kb.area = keyboard_modal_rect(Rect::new(0, 0, a.w, a.h));
    s.on_kb = false;
    s.over = Over::Kb(what);
}
fn typed(s: &mut ProfileState, a: &mut App, what: Typed, r: KbResult) {
    match r {
        KbResult::Done => {
            let text = keyboard_limited_text(&s.kb);
            let kept = s.change(a, &[], |p| match what {
                Typed::Name => p.name = text,
                Typed::Line => p.line = text,
                Typed::Title(i) => p.works[i] = text,
            });
            if !kept {
                s.kb.open = true;
                return redraw(s, a);
            }
        }
        KbResult::Cancel => {}
        _ => return,
    }
    keyboard_close(&mut s.kb);
    s.over = Over::None;
    redraw(s, a);
}

// ---- a drag ----

impl Drag {
    /// Where the outline is to be for a contact there.
    fn follow(&mut self, x: f32, y: f32) {
        self.to = Rect { x: self.from.x + (x - self.down.0) as i32, y: self.from.y + (y - self.down.1) as i32, ..self.from };
    }
    /// The outline shown where it is to be: what is under its old sides put back and its new ones drawn, each side refreshed by
    /// itself, fast.
    fn show(&mut self, a: &mut App) {
        if self.shown == Some(self.to) {
            return;
        }
        let whole = Rect::new(0, 0, a.w, a.h);
        let sides = |r: Rect| outline_sides(r).map(|q| rect_intersect(q, whole));
        let mut parts = Vec::new();
        if let Some(r) = self.shown {
            for q in sides(r) {
                canvas_blit(&mut a.screen, &self.base, q, q.x, q.y);
                parts.push(q);
            }
        }
        outline(&mut a.screen, self.to);
        parts.extend(sides(self.to));
        fast(a, &parts);
        self.trail = parts.into_iter().fold(self.trail, rect_union);
        self.shown = Some(self.to);
        self.shown_at = now_ms();
    }
    fn show_if_due(&mut self, a: &mut App) {
        if now_ms().wrapping_sub(self.shown_at) >= SHOW_MS && !display_fast_busy() {
            self.show(a);
        }
    }
    /// The screen without it again, and the one clean of all it was drawn on.
    fn end(self, a: &mut App) {
        let whole = Rect::new(0, 0, a.w, a.h);
        if (self.base.w, self.base.h) == (a.screen.w, a.screen.h) {
            canvas_blit(&mut a.screen, &self.base, whole, 0, 0);
        }
        app_invalidate(a, self.trail, RefreshMode::Clean);
    }
}
/// Each of these refreshed by itself, fast: thin lines, and not the box of all of them.
fn fast(a: &mut App, parts: &[Rect]) {
    for r in parts {
        app_invalidate(a, *r, RefreshMode::Fast);
        app_flush(a);
    }
}

/// What a contact came down on can be dragged: a grip has its block, a sticker itself.
fn drag_begin(s: &mut ProfileState, a: &mut App, h: Hit) -> Option<Drag> {
    let (what, r) = match h.id {
        H_GRIP => {
            let word = &s.drawn.blocks.get(h.arg as usize)?.0;
            (Sel::Block(word.clone()), picked_box(&s.at.page, &s.drawn, &s.page, word)?)
        }
        H_STICKER => (Sel::Sticker(h.arg as usize), s.at.page.screen(s.drawn.stickers.iter().find(|t| t.0 == h.arg as usize)?.1)),
        _ => return None,
    };
    Some(Drag { what, from: r, down: (s.press.x0, s.press.y0), to: r, shown: None, trail: RECT_EMPTY, shown_at: 0, base: a.screen.clone() })
}
fn drag_end(s: &mut ProfileState, a: &mut App, d: Drag, x: f32, y: f32, dropped: bool) {
    let what = d.what.clone();
    let by = (x - d.down.0, y - d.down.1);
    d.end(a);
    match what {
        Sel::Block(word) if dropped => put_block(s, a, &word, x, y),
        Sel::Sticker(n) if dropped => {
            s.sel = Some(Sel::Sticker(n));
            let r = s.at.page.r;
            if let Some((middle, scale)) = sticker_now(s, n) {
                let on = |px: f32, whole: i32, of: i32| (px * whole as f32 / of.max(1) as f32).round() as i32;
                put_sticker(s, a, n, scale, (middle.0 + on(by.0, PAGE_W, r.w), middle.1 + on(by.1, PAGE_H, r.h)));
            }
        }
        _ => {}
    }
    redraw(s, a);
}

// ---- what a contact does ----

/// What the App is to do once the state is back in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Go {
    Stay,
    /// to the screen the page was opened over
    Back,
    /// the same, and all of Settings closed
    Close,
}
fn go(a: &mut App, go: Go) {
    if go == Go::Close {
        // The X closes all of Settings too: nothing reopens behind the page.
        crate::library::settings_skip_reopen(a);
    }
    if go != Go::Stay {
        let to = a.profile.as_deref().map_or(ScreenId::Library, |s| s.ret);
        app_switch(a, if to == ScreenId::Profile { ScreenId::Library } else { to });
    }
}

/// The look of what is pressed: a control's as everywhere, a small one round a mark; round a block, a sticker or a line that
/// asks for something a frame.
fn press_look(s: &ProfileState, a: &mut App, h: Hit) {
    match h.id {
        H_PLACE => {}
        H_GRIP | H_OFF => {
            if let Some((_, r)) = s.drawn.blocks.get(h.arg as usize) {
                let (x, y) = s.at.page.marks(*r, s.drawn.caps)[(h.id == H_OFF) as usize];
                app_press_feedback(a, Rect::new(x - ui_px(26.0), y - ui_px(26.0), ui_px(52.0), ui_px(52.0)));
            }
        }
        H_BLOCK | H_STICKER | H_ASK => {
            let r = rect_inflate(h.r, ui_px(12.0));
            ui_frame(&mut a.screen, r, ui_px(8.0), 0, false, ui_px(4.0));
            fast(a, &outline_sides(r));
        }
        _ => app_press_feedback(a, h.r),
    }
}

fn act(s: &mut ProfileState, a: &mut App, h: Hit, x: f32, y: f32) -> Go {
    let word = |s: &ProfileState| s.drawn.blocks.get(h.arg as usize).map_or(String::new(), |b| b.0.clone());
    match h.id {
        H_BACK => return Go::Back,
        H_CLOSE => return Go::Close,
        H_ARRANGE => arrange(s, a, true),
        H_DONE => arrange(s, a, false),
        H_UNDO => undo(s, a),
        H_LAYOUT => sheets::open(s, Sheet::Layout),
        H_ADD => sheets::open(s, Sheet::Add),
        H_CARD => sheets::open(s, Sheet::Card),
        // TRANSLATORS: a toast: the profile page has as many stickers as it can have.
        H_STICKERS if sticker_free(&s.profile, &s.drawn).is_none() => app_toast(a, tr("Eight at most."), 2500),
        H_STICKERS => open_stickers(s, None),
        H_CANCEL => s.sel = None,
        H_SMALLER | H_LARGER => resize_sticker(s, a, h.id == H_LARGER),
        H_TAKE_OFF => {
            if let Some(Sel::Sticker(n)) = s.sel {
                s.change(a, &[(Part::Sticker(n - 1), None)], |p| sticker_take_off(p, n));
            }
        }
        H_BLOCK => {
            let w = word(s);
            open_block(s, a, &w);
        }
        H_ASK => {
            let w = s.drawn.asks.get(h.arg as usize).map_or(String::new(), |q| q.0.clone());
            open_block(s, a, &w);
        }
        H_GRIP => s.sel = Some(Sel::Block(word(s))),
        H_OFF => {
            let w = word(s);
            s.change(a, &[], |p| block_take_off(p, &w));
        }
        H_STICKER => {
            let this = Some(Sel::Sticker(h.arg as usize));
            s.sel = if s.sel == this { None } else { this };
        }
        H_PLACE => match s.sel.clone() {
            Some(Sel::Block(w)) => put_block(s, a, &w, x, y),
            Some(Sel::Sticker(n)) => {
                if let (Some(to), Some((_, scale))) = (s.at.page.page(x, y), sticker_now(s, n)) {
                    put_sticker(s, a, n, scale, to);
                }
            }
            None => {}
        },
        _ => sheets::act(s, a, h),
    }
    Go::Stay
}

pub fn profile_event(a: &mut App, ev: &InEvent) {
    let to = with_state(a, |s, a| event(s, a, ev));
    go(a, to);
}

fn event(s: &mut ProfileState, a: &mut App, ev: &InEvent) -> Go {
    let pen = matches!(ev.type_, InType::PenDown | InType::PenMove | InType::PenUp);
    if pen || matches!(ev.type_, InType::PenHover | InType::PenLeave) {
        s.hand.hover(ev.type_ != InType::PenLeave, now_ms());
        if ev.type_ == InType::PenUp {
            s.hand.up = now_ms();
        }
    }
    // (the two that are written in have the pen and the hand beside it to themselves)
    match s.over {
        Over::Ink(what) => {
            let r = inkbox_event(&mut s.ink, a, ev);
            if r != InkResult::None {
                ink_said(s, a, what, r);
            }
            return Go::Stay;
        }
        Over::Pixels => {
            let r = pixel_event(&mut s.pixels, a, ev);
            pixels_said(s, a, r);
            return Go::Stay;
        }
        _ => {}
    }
    let ph = app_pointer_phase(ev);
    if ph < 0 {
        return Go::Stay;
    }
    if ph == 0 {
        if s.owner.is_some_and(|o| o != pen) {
            return Go::Stay;
        }
        let_go(s, a);
        s.owner = Some(pen);
        // (it came down on what stood there before this was shown)
        s.swallow = !app_asked_seen(a, ev);
    } else if s.owner != Some(pen) {
        return Go::Stay;
    }
    if ph == 2 {
        s.owner = None;
    }
    if s.swallow {
        s.swallow = ph != 2;
        return Go::Stay;
    }
    match s.over {
        Over::Stickers(work) => {
            let mut d = RECT_EMPTY;
            let r = stickersheet_pointer(&mut s.stickers, a, ph, ev, &mut d);
            stickers_said(s, a, work, r, d);
            return Go::Stay;
        }
        Over::Pages(work) => {
            let r = s.picker.pointer(a, ph, ev);
            pages_said(s, a, work, r);
            return Go::Stay;
        }
        Over::Kb(what) => {
            if ph == 0 {
                s.on_kb = a.kb_inject.is_some() || rect_contains(s.kb.area, ev.x as i32, ev.y as i32);
            }
            let r = if s.on_kb { app_keyboard_pointer(a, &mut s.kb, ph, ev) } else if ph == 2 && !touch_cancelled(ev) { KbResult::Cancel } else { KbResult::None };
            typed(s, a, what, r);
            return Go::Stay;
        }
        _ => {}
    }
    match ph {
        0 => {
            press_begin(&mut s.press, ev.x, ev.y, ev.t_ms);
            let Some(h) = hits_find(&s.hits, ev.x, ev.y).copied() else { return Go::Stay };
            // (the hand that writes rests on the page: it moves nothing there)
            if !pen && h.id >= H_BLOCK && h.id <= H_PLACE && (ev.value & TOUCH_F_BROAD != 0 || s.hand.holds(now_ms())) {
                s.swallow = true;
                return Go::Stay;
            }
            s.pressed = Some(h);
            press_look(s, a, h);
        }
        1 => {
            press_move(&mut s.press, ev.x, ev.y);
            if s.drag.is_none() && s.press.moved && s.arranging {
                if let Some(h) = s.pressed {
                    s.drag = drag_begin(s, a, h);
                }
            }
            if let Some(d) = &mut s.drag {
                d.follow(ev.x, ev.y);
                d.show_if_due(a);
            }
        }
        _ => return lifted(s, a, ev),
    }
    Go::Stay
}

fn lifted(s: &mut ProfileState, a: &mut App, ev: &InEvent) -> Go {
    let off = touch_cancelled(ev);
    let pressed = s.pressed.take();
    if let Some(d) = s.drag.take() {
        s.press.down = false;
        drag_end(s, a, d, ev.x, ev.y, !off);
        return Go::Stay;
    }
    press_move(&mut s.press, ev.x, ev.y);
    if !std::mem::take(&mut s.press.down) {
        return Go::Stay;
    }
    let Some(h) = pressed else {
        // (beside what is in front: that closes, and nothing else happens)
        let front = if s.over == Over::None { s.card } else { s.pop };
        let beside = !rect_contains(front, s.press.x0 as i32, s.press.y0 as i32) && !rect_contains(front, ev.x as i32, ev.y as i32);
        if !off && beside && (s.over != Over::None || s.sheet.is_some()) {
            if s.over == Over::None { close_sheet(s, a) } else { s.over = Over::None }
            redraw(s, a);
        }
        return Go::Stay;
    };
    let to = if !off && press_is_tap(&s.press, h.r) { act(s, a, h, ev.x, ev.y) } else { Go::Stay };
    if to == Go::Stay {
        redraw(s, a);
    }
    to
}

/// Back, by its key or a controller's, and Close menu: the front one of what is open goes, then what is picked, then Arrange,
/// and from the page itself the screen.
pub fn profile_back(a: &mut App) {
    let to = with_state(a, back);
    go(a, to);
}
fn back(s: &mut ProfileState, a: &mut App) -> Go {
    // (a stroke under way is not taken from the hand that draws it)
    if inkbox_busy(&s.ink) || pixel_busy(&s.pixels) {
        return Go::Stay;
    }
    let_go(s, a);
    match s.over {
        Over::Ink(what) => {
            ink_said(s, a, what, InkResult::Cancel);
            return Go::Stay;
        }
        Over::Pixels => {
            if !pixel_go_back(&mut s.pixels, a) {
                pixels_said(s, a, PxResult::Close);
            }
            return Go::Stay;
        }
        Over::Stickers(work) => {
            let mut d = RECT_EMPTY;
            let r = stickersheet_back(&mut s.stickers, a, &mut d);
            stickers_said(s, a, work, r, d);
            return Go::Stay;
        }
        Over::Pages(work) => {
            if !s.picker.back(a) {
                pages_said(s, a, work, NotebookPick::Cancel);
            }
            return Go::Stay;
        }
        Over::Kb(what) => {
            typed(s, a, what, KbResult::Cancel);
            return Go::Stay;
        }
        Over::Ask | Over::From(_) => s.over = Over::None,
        Over::None if s.sheet.is_some() => close_sheet(s, a),
        Over::None if s.sel.is_some() => s.sel = None,
        Over::None if s.arranging => arrange(s, a, false),
        Over::None => return Go::Back,
    }
    redraw(s, a);
    Go::Stay
}

pub fn profile_tick(a: &mut App, now: u32) {
    with_state(a, |s, a| tick(s, a, now));
}
fn tick(s: &mut ProfileState, a: &mut App, now: u32) {
    let idle = s.owner.is_none();
    match s.over {
        Over::Ink(what) => {
            inkbox_tick(&mut s.ink, a, now);
            weigh_ink(s, a, ink_part(what));
        }
        Over::Pixels => pixel_host_tick(&mut s.pixels, a, now),
        Over::Stickers(_) if idle => {
            let mut d = RECT_EMPTY;
            if stickersheet_tick(&mut s.stickers, a, now, &mut d) {
                app_invalidate(a, d, RefreshMode::Ui);
            }
        }
        Over::Pages(_) if idle => {
            let r = s.picker.repaint_pages(a);
            app_invalidate(a, r, RefreshMode::Ui);
        }
        Over::Kb(_) => _ = app_keyboard_tick(a, &mut s.kb, now),
        _ => {}
    }
    if let Some(d) = &mut s.drag {
        d.show_if_due(a);
    }
    // (a control held down keeps its look, and the page waits for the lift; so it does while something is written or chosen
    // over it)
    if !s.counting || !idle || s.over != Over::None || bg_pending(BgKind::InkLedger, "") {
        return;
    }
    // the count has ended: the ledger read once more
    let unknown = s.profile.numbers.is_none();
    s.counting = false;
    if take_count(s) || unknown {
        compose(s);
        redraw(s, a);
    }
}

// ---- for the scripts ----

/// What a control is called in the scripts: `profile.at.X.Y`, and `tap profile NAME` (docs/SIM.md).
fn name_of(s: &ProfileState, h: &Hit) -> String {
    let word = s.drawn.blocks.get(h.arg as usize).map_or("", |b| b.0.as_str());
    let plain = |t: &str| t.to_string();
    match h.id {
        H_BACK => plain("back"),
        H_CLOSE => plain("close"),
        H_ARRANGE => plain("arrange"),
        H_UNDO => plain("undo"),
        H_DONE => plain("done"),
        H_LAYOUT => plain("layout"),
        H_ADD => plain("add"),
        H_STICKERS => plain("stickers"),
        H_CANCEL => plain("cancel"),
        H_SMALLER => plain("smaller"),
        H_LARGER => plain("larger"),
        H_TAKE_OFF => plain("takeoff"),
        H_CARD => plain("card"),
        H_BLOCK => plain(word),
        H_GRIP => format!("grip.{word}"),
        H_OFF => format!("x.{word}"),
        H_STICKER => format!("sticker.{}", h.arg),
        H_ASK => s.drawn.asks.get(h.arg as usize).map_or(String::new(), |q| format!("ask.{}", q.0)),
        H_PLACE => plain("place"),
        _ => sheets::name_of(h),
    }
}

/// Where `tap profile NAME` taps: a control by its name (`name_of`), `page.X.Y`, a place of the page in its own px, and the
/// parts of what is open over it, `ink.NAME`, `pixel.NAME`, `stickers.NAME`, `pages.NAME`, `kb.KEY`. None for one not there now.
pub fn profile_point(a: &App, name: &str) -> Option<(f32, f32)> {
    let s = a.profile.as_deref().filter(|_| a.scr == ScreenId::Profile)?;
    let (kind, rest) = name.split_once('.').unwrap_or((name, ""));
    match (kind, s.over) {
        ("ink", Over::Ink(_)) => return inkbox_point(&s.ink, rest),
        ("pixel", Over::Pixels) => return pixel_point(&s.pixels, rest),
        ("stickers", Over::Stickers(_)) => return stickersheet_point(&s.stickers, rest),
        ("pages", Over::Pages(_)) => return s.picker.point(rest),
        ("kb", Over::Kb(_)) => return crate::editor::kb_key_point(&s.kb, rest),
        ("page", Over::None) => {
            let (x, y) = rest.split_once('.')?;
            let (x, y, r) = (x.parse::<f32>().ok()?, y.parse::<f32>().ok()?, s.at.page.r);
            return Some((r.x as f32 + x * r.w as f32 / PAGE_W as f32, r.y as f32 + y * r.h as f32 / PAGE_H as f32));
        }
        _ => {}
    }
    let h = s.hits.h.iter().find(|h| name_of(s, h) == name)?;
    Some((h.r.x as f32 + h.r.w as f32 / 2.0, h.r.y as f32 + h.r.h as f32 / 2.0))
}

/// "profile.*" (app_probe's contract, without the prefix; docs/SIM.md): "blocks", the blocks drawn, and "left_off", the ones
/// there was no room for, by their words; "ledger", its lines as they read, a | between; "stamps", the marks earned, each with
/// its month; "counting"; "rect", where the page is on the screen; "at.X.Y", the control or the block at a point of the screen.
/// "state", page or arrange; "picked", the block's word or sticker.N; "sheet" and "over", what is open; "undo", 1 where there is
/// a step back; "layout", "paper", "name", "line", "picture", "hand", "note", "works", "shelf", "stickers", what the page has;
/// "ticked", the shelf's list as it is ticked;
/// "card.facts" and "card.stamps", what is on the page's card, by their ids,
/// and "card.left_out", what of it had no room as My card drew it last; "ink.*", "pixel.*", "stickers.*", the parts' own; "text", the keyboard's.
pub fn profile_probe(a: &mut App, key: &str, out: &mut String, cap: usize) -> i32 {
    let Some(s) = a.profile.as_deref() else { return -1 };
    let art = |p: Option<&Art>| match p {
        None => "none".to_string(),
        Some(Art::Pixels(g)) => format!("pixels {}x{} {}", g.w, g.h, g.count()),
        Some(Art::Ink(g)) => format!("ink {}", g.strokes.len()),
    };
    let ink = |g: Option<&Group>| g.map_or("none".to_string(), |g| format!("ink {}", g.strokes.len()));
    let titled = |p: &[String]| p.iter().map(String::as_str).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("|");
    let text = match key {
        "blocks" => s.drawn.blocks.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(" "),
        "left_off" => s.drawn.left_off.join(" "),
        "ledger" => profile_ledger_text(&s.view()),
        "stamps" => s.profile.stamps.iter().map(|e| e.month.map_or(e.id.clone(), |m| format!("{} {:04}-{:02}", e.id, m.y, m.m))).collect::<Vec<_>>().join(", "),
        "counting" => (s.counting as i32).to_string(),
        "rect" => format!("{} {} {} {}", s.at.page.r.x, s.at.page.r.y, s.at.page.r.w, s.at.page.r.h),
        "state" => if s.arranging { "arrange" } else { "page" }.to_string(),
        "picked" => match &s.sel {
            None => "none".to_string(),
            Some(Sel::Block(w)) => w.clone(),
            Some(Sel::Sticker(n)) => format!("sticker.{n}"),
        },
        "sheet" => s.sheet.map_or("none".to_string(), |s| format!("{s:?}").to_lowercase()),
        "over" => match s.over {
            Over::None => "none",
            Over::Ink(_) => "ink",
            Over::Pixels => "pixels",
            Over::Stickers(_) => "stickers",
            Over::Pages(_) => "pages",
            Over::Kb(_) => "keyboard",
            Over::Ask => "question",
            Over::From(_) => "from",
        }
        .to_string(),
        "undo" => (s.steps.can_undo() as i32).to_string(),
        "layout" => page_layout(&s.profile.layout).id.to_string(),
        "paper" => paper_now(&s.profile).to_string(),
        "name" => s.profile.name.clone(),
        "line" => s.profile.line.clone(),
        "picture" => art(s.parts.picture.as_ref()),
        "hand" => ink(s.parts.line.as_ref()),
        "note" => ink(s.parts.note.as_ref()),
        "works" => (0..PROFILE_WORKS).filter(|i| s.parts.works[*i].is_some()).map(|i| s.profile.works[i].clone()).collect::<Vec<_>>().join("|"),
        "shelf" => titled(&s.covers),
        "ticked" => titled(&s.shelf.iter().map(|b| b.title.clone()).collect::<Vec<_>>()),
        "stickers" => s.drawn.stickers.iter().map(|(n, r)| format!("{n}: {} {} {} {}", r.x, r.y, r.w, r.h)).collect::<Vec<_>>().join(", "),
        "text" => if matches!(s.over, Over::Kb(_)) { s.kb.text.as_str().to_string() } else { String::new() },
        _ => {
            if let Some(k) = key.strip_prefix("ink.") {
                let Some(v) = inkbox_probe(&s.ink, k) else { return -1 };
                v
            } else if let Some(k) = key.strip_prefix("pixel.") {
                let Some(v) = pixel_probe(&s.pixels, k) else { return -1 };
                v
            } else if let Some(k) = key.strip_prefix("card.") {
                let v = card_of(&s.view());
                match k {
                    "left_out" => s.card_drawn.left_out.join(" "),
                    "facts" => v.facts.iter().map(|f| f.0).collect::<Vec<_>>().join(" "),
                    "stamps" => v.stamps.iter().map(|f| f.0).collect::<Vec<_>>().join(" "),
                    _ => return -1,
                }
            } else if let Some(k) = key.strip_prefix("stickers.") {
                let Some(v) = stickersheet_probe(&s.stickers, k) else { return -1 };
                v
            } else {
                let Some((x, y)) = key.strip_prefix("at.").and_then(|k| k.split_once('.')).and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))) else {
                    return -1;
                };
                match (hits_find(&s.hits, x, y).filter(|h| h.id != H_PLACE), s.at.page.page(x, y)) {
                    (Some(h), _) => name_of(s, h),
                    (None, Some((x, y))) if s.sheet.is_none() && s.over == Over::None => {
                        s.drawn.blocks.iter().find(|b| rect_contains(b.1, x, y)).map_or("page".into(), |b| b.0.clone())
                    }
                    _ => String::new(),
                }
            }
        }
    };
    csnprintf!(out, cap, "%s", &text);
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink(pages: [u32; 5]) -> InkTotals {
        let mut t = InkTotals { pages, strokes: 900, ..InkTotals::default() };
        t.pens[TOOL_FINELINER.0 as usize] = 900;
        t
    }
    fn at(y: i32, m: u8) -> Month {
        Month { y, m }
    }
    fn stamps(p: &Profile) -> Vec<(&str, Option<Month>)> {
        p.stamps.iter().map(|s| (s.id.as_str(), s.month)).collect()
    }

    // The first count finds what was long earned, and nobody knows since when. What is earned later has the month of the day,
    // and nothing earned is ever taken back.
    #[test]
    fn marks_are_earned_once_and_kept() {
        let mut p = Profile::default();
        let books = (3, Some(at(2025, 3)));
        // (still counting: the notebooks are known, the ink is not)
        assert!(count_in(&mut p, books, None, at(2026, 12)));
        assert_eq!((stamps(&p), p.since, p.numbers.is_none()), (vec![("first-notebook", None)], Some(at(2025, 3)), true));
        assert!(!count_in(&mut p, books, None, at(2027, 1)));
        assert!(count_in(&mut p, books, Some(&ink([120, 4, 0, 0, 2])), at(2027, 1)));
        assert_eq!(stamps(&p)[1..], [("pages-100", None), ("typed-note", None)]);
        // the next count: a fifth drawing, a first piece of pixels
        assert!(count_in(&mut p, books, Some(&ink([120, 5, 0, 1, 2])), at(2027, 2)));
        assert_eq!(stamps(&p)[3..], [("drawings", Some(at(2027, 2))), ("pixel-art", Some(at(2027, 2)))]);
        // everything deleted: the numbers go down, the marks and the month stay
        assert!(count_in(&mut p, (1, Some(at(2027, 5))), Some(&InkTotals::default()), at(2027, 6)));
        assert_eq!((p.stamps.len(), p.since, p.numbers.as_ref().map(|n| (n.pages, n.notebooks, n.pen))), (5, Some(at(2025, 3)), Some((0, 1, None))));
        assert!(count_in(&mut p, (1, Some(at(2024, 11))), None, at(2027, 6)) && p.since == Some(at(2024, 11)));
        // (it had no month, and an older notebook gives it none)
        assert_eq!(stamps(&p)[0], ("first-notebook", None));
    }

    // Someone who opened the page before they had a notebook: its month is the notebook's, not the one it was noticed in, and
    // the page's two lines about it never differ.
    #[test]
    fn the_first_notebook_has_the_month_the_page_says_since_when() {
        let mut p = Profile::default();
        count_in(&mut p, (0, None), Some(&InkTotals::default()), at(2026, 9));
        assert_eq!(stamps(&p), []);
        count_in(&mut p, (1, Some(at(2026, 10))), None, at(2026, 12));
        assert_eq!((stamps(&p), p.since), (vec![("first-notebook", Some(at(2026, 10)))], Some(at(2026, 10))));
        // an older one, put back from a backup; then all of them gone
        count_in(&mut p, (2, Some(at(2025, 3))), None, at(2026, 12));
        assert_eq!((stamps(&p), p.since), (vec![("first-notebook", Some(at(2025, 3)))], Some(at(2025, 3))));
        count_in(&mut p, (0, None), None, at(2027, 1));
        assert_eq!((stamps(&p), p.since), (vec![("first-notebook", Some(at(2025, 3)))], Some(at(2025, 3))));
    }

    // A clock that is wrong as a mark is earned, by years or by what is known here to be older, dates nothing.
    #[test]
    fn a_mark_has_no_month_of_a_clock_that_is_wrong() {
        for wrong in [at(1970, 2), at(2021, 12), at(2024, 1)] {
            let mut p = Profile::default();
            let books = (3, Some(at(2025, 3)));
            count_in(&mut p, books, Some(&ink([90, 0, 0, 0, 0])), at(2026, 1));
            count_in(&mut p, books, Some(&ink([120, 5, 0, 0, 0])), wrong);
            assert_eq!(stamps(&p)[1..], [("pages-100", None), ("drawings", None)], "{wrong:?}");
            count_in(&mut p, books, Some(&ink([120, 5, 0, 1, 0])), at(2026, 2));
            assert_eq!(stamps(&p)[3..], [("pixel-art", Some(at(2026, 2)))]);
        }
    }

    // The shelf is in two files, the titles written first: with the power gone between them, a notebook taken off is still on it,
    // and none is on it twice. What cannot be kept leaves both as they were.
    #[test]
    fn a_shelf_half_kept_has_no_notebook_twice() {
        crate::profilefile::tests::root("shelf-half");
        let book = |t: &str| Book { id: format!("nb-{t}"), title: t.into(), folder: String::new() };
        let all = ["Field notes", "Sketchbook", "Maps"].map(book);
        let nbs = all.each_ref().map(|b| {
            let mut nb = NotebookInfo::default();
            nb.id.set_cut(&b.id);
            nb.name.set_cut(&b.title);
            nb
        });
        let mut a = App { w: 1860, h: 2480, dpi: 300.0, ..App::default() };
        let mut s = ProfileState::default();
        assert!(s.set_shelf(&mut a, &all));
        let local = format!("{}/local.ini", profile_dir());
        let was = std::fs::read(&local).unwrap();
        let covers = || profile_covers(&profile_load(), &profile_local_load(), &nbs);
        assert_eq!(covers(), ["Field notes", "Sketchbook", "Maps", ""]);
        // (each of the two writes failing)
        for n in [1, 2] {
            crate::util::FAIL_WRITE_AT.with(|c| c.set(n));
            assert!(!s.set_shelf(&mut a, &[all[0].clone(), all[2].clone()]));
            crate::util::FAIL_WRITE_AT.with(|c| c.set(0));
            assert_eq!((covers(), &s.covers, &s.profile), (["Field notes", "Sketchbook", "Maps", ""].map(String::from), &covers(), &profile_load()), "{n}");
        }
        assert!(s.set_shelf(&mut a, &[all[0].clone(), all[2].clone()]));
        assert_eq!(covers(), ["Field notes", "Maps", "", ""]);
        std::fs::write(&local, was).unwrap();
        assert_eq!(covers(), ["Field notes", "Sketchbook", "Maps", ""]);
        // a newer version's page: not even the first of them is written
        std::fs::remove_file(&local).unwrap();
        std::fs::write(format!("{}/profile.ini", profile_dir()), "v=2\nname=Wren\n").unwrap();
        s.profile = profile_load();
        assert!(!s.set_shelf(&mut a, &all) && std::fs::metadata(&local).is_err());
    }

    // Looking at the page writes what was counted, but never over a file that does not read or that a newer version wrote.
    #[test]
    fn a_look_at_the_page_costs_no_file() {
        crate::profilefile::tests::root("look");
        let at = format!("{}/profile.ini", profile_dir());
        let look = || {
            let mut s = ProfileState { profile: profile_load(), books: (3, Some(at_month())), ..ProfileState::default() };
            assert!(take_count(&mut s) && !s.profile.stamps.is_empty());
        };
        look();
        assert!(std::fs::read_to_string(&at).unwrap().contains("stamp=first-notebook\nsince=2025-03"));
        for kept in [&b"\xff\xfe not a profile"[..], b"v=2\nname=Wren\n"] {
            std::fs::write(&at, kept).unwrap();
            look();
            assert_eq!(std::fs::read(&at).unwrap(), kept);
            assert_eq!(std::fs::read_dir(profile_dir()).unwrap().count(), 1);
        }
    }
    fn at_month() -> Month {
        at(2025, 3)
    }

    // Each mark that can be shown can be earned, and none by a library with nothing in it.
    #[test]
    fn every_mark_has_a_rule() {
        let mut all = ink([700, 200, 50, 60, 5]);
        all.mm = 1_000_000;
        TOOL_ORDER[..TOOL_PENS].iter().for_each(|t| all.pens[t.0 as usize] = 1);
        for m in &MARKS {
            assert!(earned(m.id, &Count { books: 1, ink: Some(&all) }), "{}", m.id);
            assert!(!earned(m.id, &Count { books: 0, ink: Some(&InkTotals::default()) }) && !earned(m.id, &Count { books: 0, ink: None }), "{}", m.id);
        }
        // (the Shader stands for the Highlighter; a pen that is gone from the picker is not asked for)
        all.pens.fill(1);
        all.pens[TOOL_HIGHLIGHTER.0 as usize] = 0;
        assert!(earned("every-pen", &Count { books: 1, ink: Some(&all) }));
        all.pens[TOOL_SHADER.0 as usize] = 0;
        assert!(!earned("every-pen", &Count { books: 1, ink: Some(&all) }));
        // a typed note is no page with ink
        assert!(!earned("pages-100", &Count { books: 1, ink: Some(&ink([99, 0, 0, 0, 500])) }));
    }

    #[test]
    fn a_clock_that_was_wrong_tells_no_month() {
        let now = 1_795_000_000;
        assert_eq!(oldest([0, 946_684_800, now + 90_000_000].into_iter(), now), None);
        assert_eq!(oldest([1_760_000_000, 1_741_770_000, 5].into_iter(), now), Some(at(2025, 3)));
    }

    // The page is whole on every screen, never larger than itself, and a place on the screen is the place on the page it shows.
    #[test]
    fn the_page_fits_every_screen() {
        for (room, size) in [
            (Rect::new(50, 222, 1760, 2202), (PAGE_W, PAGE_H)),
            (Rect::new(50, 222, 1820, 2282), (PAGE_W, PAGE_H)),
            (Rect::new(40, 200, 1324, 1648), (1320, 1512)),
            (Rect::new(50, 250, 2380, 1586), (1320, 1512)),
            (Rect::new(50, 250, 2460, 1642), (1433, 1642)),
            (Rect::new(40, 200, 1792, 1126), (983, 1126)),
        ] {
            let s = Shown::fit(room);
            // (buttons at the foot, 134 px, do not move it where there is room for them)
            let with_buttons = Shown::fit(Rect { h: room.h - 134, ..room });
            assert!(with_buttons == s || size.0 < PAGE_W, "{room:?}");
            assert!((s.r.w - size.0).abs() <= 1 && (s.r.h - size.1).abs() <= 1, "{:?}", s.r);
            assert!(rect_contains_rect(rect_inflate(room, 4), s.r), "{:?} in {room:?}", s.r);
            assert_eq!(s.page(s.r.x as f32, s.r.y as f32), Some((0, 0)));
            let (x, y) = s.page((s.r.x + s.r.w - 1) as f32, (s.r.y + s.r.h - 1) as f32).unwrap();
            assert!((PAGE_W - 3..PAGE_W).contains(&x) && (PAGE_H - 3..PAGE_H).contains(&y), "{x} {y}");
            assert_eq!(s.page((s.r.x - 1) as f32, s.r.y as f32), None);
            // (and a part of the page is inside the part of the screen it is drawn in)
            let r = Rect::new(764, 56, 932, 392);
            let on = s.screen(r);
            assert!(rect_contains_rect(s.r, on));
            for (x, y) in [(on.x + 2, on.y + 2), (on.x + on.w - 3, on.y + on.h - 3)] {
                let (x, y) = s.page(x as f32, y as f32).unwrap();
                assert!(rect_contains(r, x, y), "{x} {y}");
            }
        }
        assert_eq!(Shown::fit(Rect::new(0, 0, 10, 0)).page(0.0, 0.0), None);
    }

    #[test]
    fn what_changed_is_one_box() {
        let mut a = Canvas::default();
        canvas_init(&mut a, 40, 30);
        let mut b = a.clone();
        assert!(rect_is_empty(changed(&a, &b)));
        canvas_fill(&mut b, Rect::new(7, 4, 3, 2), 0);
        canvas_fill(&mut b, Rect::new(20, 11, 1, 1), 0);
        assert_eq!(changed(&a, &b), Rect::new(7, 4, 14, 8));
    }

    // ---- the screen ----

    const SCREENS: [(i32, i32, f32); 8] = [(1860, 2480, 300.0), (2480, 1860, 300.0), (1920, 2560, 300.0), (2560, 1920, 300.0), (1404, 1872, 300.0), (1872, 1404, 300.0), (1404, 1872, 227.0), (1872, 1404, 227.0)];

    /// The screen open on a page, with its files in a folder of its own.
    fn screen(w: i32, h: i32, dpi: f32, profile: Profile, parts: ProfileParts) -> App {
        assert_eq!(font_init(), 0);
        #[cfg(feature = "sim")]
        {
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
        }
        ui_init(dpi);
        let mut a = App { w, h, dpi, scr: ScreenId::Profile, ..App::default() };
        settings_default(&mut a.settings);
        assert_eq!(canvas_init(&mut a.screen, w, h), 0);
        let covers = profile.covers.clone();
        a.profile = Some(Box::new(ProfileState { profile, parts, covers, books: (3, None), ..ProfileState::default() }));
        with_state(&mut a, draw_all);
        a
    }
    fn full_screen(w: i32, h: i32, dpi: f32) -> App {
        let (mut profile, parts) = crate::profileview::tests::full();
        profile.stickers = (0..PROFILE_STICKERS).map(|i| StickerPlace::new(i + 1, SHEET, Corner::BottomRight, -100 - 130 * i as i32, -120, 60)).collect();
        let g = parts.stickers[0].clone().unwrap();
        let parts = ProfileParts { stickers: std::array::from_fn(|_| Some(g.clone())), ..parts };
        screen(w, h, dpi, profile, parts)
    }
    /// The names of what can be tapped, in the order a controller goes through them.
    fn names(s: &ProfileState) -> Vec<String> {
        s.hits.h.iter().map(|h| name_of(s, h)).collect()
    }
    fn finger(a: &mut App, type_: InType, (x, y): (f32, f32)) {
        profile_event(a, &InEvent { type_, x, y, t_ms: now_ms(), k_ms: now_ms(), ..InEvent::default() });
    }
    fn tap(a: &mut App, name: &str) {
        a.asked = Default::default();
        let at = profile_point(a, name).unwrap_or_else(|| panic!("no {name}"));
        finger(a, InType::TouchDown, at);
        finger(a, InType::TouchUp, at);
    }
    fn probe(a: &mut App, key: &str) -> String {
        let mut out = String::new();
        profile_probe(a, key, &mut out, 4096);
        out
    }

    // The page, its header and its row have the screen between them, every button a finger's size; and a page that has to be
    // smaller is no smaller than it has to be.
    #[test]
    fn the_screen_has_room_for_its_buttons() {
        for (w, h, dpi) in SCREENS {
            ui_init(dpi);
            let p = Places::of(w, h, ui_px(222.0));
            let whole = Rect::new(gui_margin(), ui_px(222.0), w - 2 * gui_margin(), h - ui_px(222.0));
            assert!(rect_contains_rect(whole, p.page.r) && rect_contains_rect(whole, p.foot) && !rect_overlaps(p.page.r, p.foot), "{w}x{h}: {p:?}");
            assert_eq!(p.beside, w > h);
            for n in 1..=4 {
                let b = p.buttons(n);
                assert_eq!(b.len() as i32, n);
                assert!(b.iter().all(|r| rect_contains_rect(p.foot, *r) && r.h >= gui_button_h() && r.w >= ui_px(230.0)), "{w}x{h} {n}: {b:?}");
                assert!(b.windows(2).all(|r| !rect_overlaps(r[0], r[1])), "{w}x{h} {n}");
            }
        }
        assert_eq!(Places::of(1860, 2480, 222).page.r.w, PAGE_W);
        ui_init(300.0);
    }

    // Each mark of a block has as much for a finger as the others leave it, and its own middle always; no two have the same
    // place, whatever the layout and the size the page is shown at.
    #[test]
    fn every_mark_has_its_own_place() {
        crate::profilefile::tests::root("marks");
        for (w, h, dpi) in SCREENS {
            let mut a = full_screen(w, h, dpi);
            with_state(&mut a, |s, a| {
                for l in &LAYOUTS {
                    s.arranging = true;
                    s.profile.layout = l.id.into();
                    compose(s);
                    draw_all(s, a);
                    let moved: Vec<_> = s.drawn.blocks.iter().filter(|b| b.0 != MASTHEAD).collect();
                    let at: Vec<_> = moved.iter().flat_map(|b| s.at.page.marks(b.1, s.drawn.caps)).collect();
                    let r = mark_targets(&at);
                    for (i, (x, y)) in at.iter().enumerate() {
                        assert!(rect_contains(r[i], *x, *y) && r[i].w.min(r[i].h) >= ui_px(MARK_TARGET / 2.0), "{w}x{h} {}: {:?}", l.id, r[i]);
                        assert!(r[..i].iter().all(|o| !rect_overlaps(*o, r[i])), "{w}x{h} {}", l.id);
                        // (and a tap in its middle is on it, whatever lies there)
                        let hit = name_of(s, hits_find(&s.hits, *x as f32, *y as f32).unwrap());
                        assert_eq!(hit, format!("{}.{}", if i % 2 == 0 { "grip" } else { "x" }, moved[i / 2].0), "{w}x{h} {}", l.id);
                    }
                    // (the one that takes a block off is hardly ever cut)
                    assert!(l.id != "column" || r.iter().all(|r| r.w == ui_px(MARK_TARGET) || r.h == ui_px(MARK_TARGET)), "{w}x{h}: {r:?}");
                }
            });
        }
        ui_init(300.0);
    }

    // Every state and every sheet, in every language and theme, on every screen and both ways up: no word cut, every control
    // on the screen and none on another, and fewer of them than the list holds.
    #[test]
    fn every_sheet_fits_every_screen() {
        crate::profilefile::tests::root("sheets");
        for lang in ["en", "es", "ja", "pl"] {
            i18n_apply(lang);
            for theme in UiTheme::ALL {
                ui_set_theme(theme);
                for (w, h, dpi) in SCREENS {
                    let mut full = full_screen(w, h, dpi);
                    let mut bare = screen(w, h, dpi, Profile::default(), ProfileParts::default());
                    for a in [&mut full, &mut bare] {
                        with_state(a, |s, a| {
                            let some = s.parts.picture.is_some();
                            s.library = (0..40).map(|i| Book { id: format!("20250312-0900{i:02}-a4ed"), title: format!("Notes {i}"), folder: "Field work/Coast".into() }).collect();
                            s.shelf = s.library[..if some { 4 } else { 0 }].to_vec();
                            let states: &[(&str, bool, Option<Sel>, Option<Sheet>, Over)] = &[
                                ("page", false, None, None, Over::None),
                                ("arrange", true, None, None, Over::None),
                                ("a block", true, Some(Sel::Block("stamps".into())), None, Over::None),
                                ("a sticker", true, some.then_some(Sel::Sticker(1)), None, Over::None),
                                ("you", true, None, Some(Sheet::You), Over::None),
                                ("layout", true, None, Some(Sheet::Layout), Over::None),
                                ("start over", true, None, Some(Sheet::Layout), Over::Ask),
                                ("add", true, None, Some(Sheet::Add), Over::None),
                                ("featured", true, None, Some(Sheet::Featured), Over::None),
                                ("from", true, None, Some(Sheet::Featured), Over::From(0)),
                                ("shelf", true, None, Some(Sheet::Shelf), Over::None),
                                ("ledger", true, None, Some(Sheet::Ledger), Over::None),
                            ];
                            for (what, arranging, sel, sheet, over) in states {
                                (s.arranging, s.sel, s.sheet, s.over) = (*arranging, sel.clone(), *sheet, *over);
                                for draws in [false, true] {
                                    s.draws = draws;
                                    if draws && *what != "you" {
                                        continue;
                                    }
                                    let cut = crate::font::font_cut_texts(|| draw_all(s, a));
                                    let at = format!("{what} {lang} {theme:?} {w}x{h} at {dpi}");
                                    assert!(cut.is_empty(), "{at}: {cut:?}");
                                    assert!(s.hits.h.len() < HIT_MAX, "{at}: {} controls", s.hits.h.len());
                                    let whole = Rect::new(0, 0, w, h);
                                    let buttons: Vec<&Hit> = s.hits.h.iter().filter(|h| !(H_BLOCK..=H_PLACE).contains(&h.id)).collect();
                                    assert!(!buttons.is_empty(), "{at}");
                                    for (i, b) in buttons.iter().enumerate() {
                                        assert!(b.id == H_BACK || b.id == H_CLOSE || rect_contains_rect(whole, b.r), "{at}: {} {:?}", name_of(s, b), b.r);
                                        assert!(b.r.h >= ui_px(80.0) && b.r.w >= ui_px(80.0), "{at}: {} {:?}", name_of(s, b), b.r);
                                        assert!(buttons[..i].iter().all(|o| !rect_overlaps(o.r, b.r)), "{at}: {} is on another", name_of(s, b));
                                    }
                                    assert!(sheet.is_none() || s.card.y >= s.at.head, "{at}: over the header");
                                }
                            }
                            // (what has controls of its own; the Stickers sheet and the page picker are the app's, with tests of theirs)
                            let own: &[(&str, fn(&mut ProfileState, &mut App))] = &[
                                ("a line", |s, a| open_ink(s, a, InkFor::Line)),
                                ("a note", |s, a| open_ink(s, a, InkFor::Note)),
                                ("a picture", |s, a| open_ink(s, a, InkFor::Picture)),
                                ("pixels", |s, a| open_pixels(s, a)),
                                ("the name", |s, a| open_typing(s, a, Typed::Name)),
                                ("the typed line", |s, a| open_typing(s, a, Typed::Line)),
                                ("a title", |s, a| open_typing(s, a, Typed::Title(0))),
                            ];
                            for (what, open) in own {
                                (s.arranging, s.sel, s.sheet, s.cells) = (true, None, Some(Sheet::You), 32);
                                open(s, a);
                                let cut = crate::font::font_cut_texts(|| draw_all(s, a));
                                let at = format!("{what} {lang} {theme:?} {w}x{h} at {dpi}");
                                assert!(cut.is_empty(), "{at}: {cut:?}");
                                let whole = Rect::new(0, 0, w, h);
                                match s.over {
                                    Over::Ink(_) => {
                                        for b in ["undo", "erase", "clear", "cancel", "use", "0.0", "100.100"] {
                                            let p = inkbox_point(&s.ink, b).unwrap();
                                            assert!(rect_contains(whole, p.0 as i32, p.1 as i32) && p.1 > s.at.head as f32, "{at}: {b} {p:?}");
                                        }
                                        // (half as large again as on the page: not a note as wide as all of that)
                                        let k: f32 = inkbox_probe(&s.ink, "scale").unwrap().parse().unwrap();
                                        assert!(!some || k >= 150.0 * s.at.page.k(), "{at}: at {k} percent");
                                    }
                                    Over::Kb(_) => assert!(rect_contains_rect(whole, s.kb.area), "{at}"),
                                    _ => {}
                                }
                            }
                            inkbox_close(&mut s.ink);
                            pixel_close(&mut s.pixels);
                            keyboard_close(&mut s.kb);
                            s.over = Over::None;
                        });
                    }
                }
            }
        }
        i18n_apply("en");
        ui_set_theme(UiTheme::Gothic);
        ui_init(300.0);
    }

    // My card and Choose in every language and theme on every screen, the smallest and the largest among them: nothing cut, every
    // control a finger's and none on another, the card whole; with everything on the page, with nothing, and with one of the two
    // lists there is to choose from.
    #[test]
    fn the_card_fits_every_screen() {
        crate::profilefile::tests::root("card-sheets");
        let more = [(1236, 1648, 300.0), (1648, 1236, 300.0), (1986, 2648, 300.0), (2648, 1986, 300.0)];
        for lang in ["en", "es", "ja", "pl"] {
            i18n_apply(lang);
            for theme in UiTheme::ALL {
                ui_set_theme(theme);
                for (w, h, dpi) in SCREENS.into_iter().chain(more) {
                    let mut full = full_screen(w, h, dpi);
                    let mut bare = screen(w, h, dpi, Profile::default(), ProfileParts::default());
                    let mut stamps = full_screen(w, h, dpi);
                    stamps.profile.as_mut().unwrap().profile.blocks = Some(vec![BlockLine { word: "stamps".into(), choices: String::new() }]);
                    for (k, a) in [&mut full, &mut bare, &mut stamps].into_iter().enumerate() {
                        with_state(a, |s, a| {
                            for (what, sheet) in [("page", None), ("my card", Some(Sheet::Card)), ("choose", Some(Sheet::Choose)), ("choose, more", Some(Sheet::Choose))] {
                                let at = format!("{what} {k} {lang} {theme:?} {w}x{h} at {dpi}");
                                if what == "choose, more" {
                                    s.list_page = 1;
                                } else if let Some(sheet) = sheet {
                                    sheets::open(s, sheet);
                                } else {
                                    s.sheet = None;
                                }
                                let cut = crate::font::font_cut_texts(|| draw_all(s, a));
                                assert!(cut.is_empty(), "{at}: {cut:?}");
                                let r: Vec<Rect> = s.hits.h.iter().filter(|h| !(H_BLOCK..=H_PLACE).contains(&h.id) && h.id != H_BACK && h.id != H_CLOSE).map(|h| h.r).collect();
                                let front = if sheet.is_some() { s.card } else { Rect::new(0, 0, w, h) };
                                for (i, b) in r.iter().enumerate() {
                                    assert!(rect_contains_rect(front, *b) && b.w.min(b.h) >= ui_px(72.0), "{at}: {b:?} in {front:?}");
                                    assert!(r[..i].iter().all(|o| !rect_overlaps(*o, *b)), "{at}: {b:?} is on another");
                                }
                                assert!(sheet.is_none() || s.card.y >= s.at.head && s.card.y + s.card.h <= h, "{at}: {:?}", s.card);
                                assert!(s.card_drawn.left_out.is_empty() && s.card_drawn.size == crate::profilecard::CardSize::Large || sheet != Some(Sheet::Card), "{at}: {:?}", s.card_drawn);
                            }
                            // (every list to its end)
                            sheets::open(s, Sheet::Choose);
                            let mut seen = std::collections::BTreeSet::new();
                            for page in 0..4 {
                                s.list_page = page;
                                draw_all(s, a);
                                seen.extend(names(s).into_iter().filter(|n| n.starts_with("card.")));
                            }
                            let all = [6 + MARKS.len(), 1, MARKS.len()][k];
                            assert_eq!(seen.len(), all, "{k} {lang} {theme:?} {w}x{h}: {seen:?}");
                        });
                    }
                }
            }
        }
        i18n_apply("en");
        ui_set_theme(UiTheme::Gothic);
        ui_init(300.0);
    }

    // The card from the page and back: what is chosen is kept as it is tapped, three and four at the most, and Undo of the
    // page has nothing to do with it; a newer version's page stays as it is.
    #[test]
    fn what_is_on_the_card_is_chosen_over_it() {
        crate::profilefile::tests::root("card-choose");
        let mut a = full_screen(1860, 2480, 300.0);
        let state = |a: &mut App| [probe(a, "state"), probe(a, "sheet")].join(" ");
        tap(&mut a, "card");
        assert_eq!(state(&mut a), "page card");
        tap(&mut a, "card.choose");
        assert_eq!((state(&mut a), probe(&mut a, "card.facts")), ("page choose".into(), "tool strokes pages".into()));
        tap(&mut a, "card.since");
        assert_eq!((probe(&mut a, "card.facts"), a.toast.as_str()), ("tool strokes pages".into(), "Three at most."));
        tap(&mut a, "card.strokes");
        tap(&mut a, "card.since");
        tap(&mut a, "card.every-pen");
        assert_eq!((probe(&mut a, "card.facts"), probe(&mut a, "card.stamps")), ("tool pages since".into(), "marked-up typed-note kilometer".into()));
        let kept = profile_load();
        assert_eq!((kept.card_facts.unwrap().join(" "), kept.card_stamps.unwrap().join(" ")), ("tool pages since".into(), "marked-up typed-note kilometer".into()));
        // (back to the card, and then to the page)
        for next in ["page card", "page none"] {
            profile_back(&mut a);
            assert_eq!((state(&mut a), a.scr), (next.into(), ScreenId::Profile));
        }
        tap(&mut a, "arrange");
        assert_eq!(probe(&mut a, "undo"), "0");
        tap(&mut a, "done");
        a.profile.as_mut().unwrap().profile.keep = crate::profilefile::Keep::Newer;
        tap(&mut a, "card");
        tap(&mut a, "card.choose");
        assert_eq!((state(&mut a), a.toast.as_str()), ("page card".into(), "A newer version of Grimoire made this page, so it can't be changed here."));
    }

    /// A stroke w px long in the box's area, y px down it.
    fn stroke_in_box(a: &mut App, y: f32, w: usize) {
        let area: Vec<f32> = inkbox_probe(&a.profile.as_deref().unwrap().ink, "area").unwrap().split(' ').map(|v| v.parse().unwrap()).collect();
        let at = |i: usize| (area[0] + 20.0 + i as f32, area[1] + y + (i * i % 13) as f32);
        for i in 0..w {
            let (type_, (x, y)) = (if i == 0 { InType::PenDown } else { InType::PenMove }, at(i));
            profile_event(a, &InEvent { type_, x, y, pressure: 0.2 + 0.7 * (i % 5) as f32 / 5.0, t_ms: 1000 + i as u32, k_ms: 1000 + i as u32, ..InEvent::default() });
        }
        finger(a, InType::PenUp, at(w));
        profile_tick(a, now_ms());
    }

    // What a toast says over the ink in its box covers neither the area nor a button.
    #[test]
    fn a_toast_leaves_the_box_free() {
        crate::profilefile::tests::root("toast");
        for (w, h, dpi) in SCREENS {
            let mut a = full_screen(w, h, dpi);
            for what in [InkFor::Line, InkFor::Note, InkFor::Picture] {
                with_state(&mut a, |s, a| {
                    open_ink(s, a, what);
                    draw_all(s, a);
                    app_toast(a, too_much_ink(), 1000);
                    let area: Vec<i32> = inkbox_probe(&s.ink, "area").unwrap().split(' ').map(|v| v.parse().unwrap()).collect();
                    assert!(!rect_is_empty(a.toast_rect) && !rect_overlaps(a.toast_rect, Rect::new(area[0], area[1], area[2], area[3])), "{w}x{h} {what:?}: {:?} on {area:?}", a.toast_rect);
                    for b in ["undo", "erase", "clear", "cancel", "use"] {
                        let p = inkbox_point(&s.ink, b).unwrap();
                        assert!(!rect_contains(a.toast_rect, p.0 as i32, p.1 as i32), "{w}x{h} {what:?}: on {b}");
                    }
                });
            }
        }
        ui_init(300.0);
    }

    // The room for ink is said to end before it does; and what is more than it stays in the box.
    #[test]
    fn it_says_in_time_that_there_is_little_room() {
        crate::profilefile::tests::root("room");
        let mut a = screen(1860, 2480, 300.0, Profile::default(), ProfileParts::default());
        with_state(&mut a, |s, a| {
            open_ink(s, a, InkFor::Line);
            draw_all(s, a);
        });
        stroke_in_box(&mut a, 60.0, 600);
        let one = inkbox_weight(&a.profile.as_deref().unwrap().ink).0;
        assert!(one > 500 && a.toast.as_str().is_empty(), "{one}: {}", a.toast.as_str());
        // (another file in the folder leaves it room for less than twice as much)
        std::fs::create_dir_all(profile_dir()).unwrap();
        let big = format!("{}/sticker-8.qpg", profile_dir());
        std::fs::write(&big, vec![0u8; PROFILE_MAX_BYTES - one * 3 / 2]).unwrap();
        stroke_in_box(&mut a, 160.0, 600);
        assert_eq!(a.toast.as_str(), "There is little room left for more ink.");
        let tap_use = |a: &mut App| {
            let at = inkbox_point(&a.profile.as_deref().unwrap().ink, "use").unwrap();
            finger(a, InType::PenDown, at);
            finger(a, InType::PenUp, at);
        };
        tap_use(&mut a);
        assert_eq!(a.toast.as_str(), "There is more ink here than the page has room for. Erase a little of it.");
        assert_eq!(probe(&mut a, "over"), "ink");
        assert!(a.profile.as_deref().unwrap().parts.line.is_none());
        std::fs::remove_file(&big).unwrap();
        tap_use(&mut a);
        assert_eq!(probe(&mut a, "over"), "none");
        assert_eq!(a.profile.as_deref().unwrap().parts.line.as_ref().unwrap().strokes.len(), 2);
    }

    // A work whose file cannot be shown keeps its place on the sheet, with its title, and can be taken off and brought back.
    #[test]
    fn a_work_that_cannot_be_shown_can_be_taken_off() {
        crate::profilefile::tests::root("unread-work");
        std::fs::create_dir_all(profile_dir()).unwrap();
        let (file, newer) = (format!("{}/work-2.qpg", profile_dir()), crate::profilefile::tests::newer_ink());
        std::fs::write(&file, &newer).unwrap();
        let mut p = Profile::default();
        p.works[1] = "The bell".into();
        let mut a = screen(1860, 2480, 300.0, p, profile_parts());
        with_state(&mut a, |s, a| {
            s.arranging = true;
            sheets::open(s, Sheet::Featured);
            draw_all(s, a);
            assert_eq!(names(s), ["sheet.done", "work.2.off", "work.add"]);
        });
        tap(&mut a, "work.2.off");
        assert!(!std::path::Path::new(&file).exists());
        with_state(&mut a, |s, _| assert!(s.profile.works[1].is_empty() && names(s) == ["sheet.done", "work.add"]));
        tap(&mut a, "sheet.done");
        tap(&mut a, "undo");
        assert_eq!(std::fs::read(&file).unwrap(), newer);
        assert_eq!(a.profile.as_deref().unwrap().profile.works[1], "The bell");
    }

    // The page's controls in the order they are read in: down the page after the header, then the row under it; a block and
    // then its two marks are told apart by name.
    #[test]
    fn every_control_has_a_name() {
        crate::profilefile::tests::root("names");
        let mut a = full_screen(1860, 2480, 300.0);
        with_state(&mut a, |s, a| {
            assert_eq!(names(s), ["back", "close", "arrange", "card"]);
            s.arranging = true;
            draw_all(s, a);
            let n = names(s);
            assert_eq!(n[0], "done", "nothing to take back yet");
            assert_eq!(n[n.len() - 3..], ["layout", "add", "stickers"]);
            assert!(n.iter().all(|n| !n.is_empty()));
            for sheet in [Sheet::You, Sheet::Layout, Sheet::Add, Sheet::Featured, Sheet::Ledger, Sheet::Card, Sheet::Choose] {
                sheets::open(s, sheet);
                draw_all(s, a);
                assert!(names(s).iter().all(|n| !n.is_empty() && !["back", "arrange", "layout"].contains(&n.as_str())), "{sheet:?}: {:?}", names(s));
            }
        });
    }

    // A tap on what asks for something opens the sheet that fills it and leads back to the page as it is looked at; nothing
    // else on the page answers.
    #[test]
    fn the_page_answers_where_it_asks() {
        crate::profilefile::tests::root("asks");
        let mut a = screen(1860, 2480, 300.0, Profile::default(), ProfileParts::default());
        with_state(&mut a, |s, _| assert_eq!(names(s), ["back", "close", "ask.masthead", "ask.masthead", "ask.shelf", "arrange", "card"]));
        tap(&mut a, "ask.masthead");
        assert_eq!((probe(&mut a, "state"), probe(&mut a, "sheet")), ("page".into(), "you".into()));
        tap(&mut a, "sheet.done");
        assert_eq!((probe(&mut a, "state"), probe(&mut a, "sheet")), ("page".into(), "none".into()));
        tap(&mut a, "ask.shelf");
        assert_eq!(probe(&mut a, "sheet"), "shelf");
        profile_back(&mut a);
        assert_eq!((probe(&mut a, "sheet"), a.scr), ("none".into(), ScreenId::Profile));
        let mut a = full_screen(1860, 2480, 300.0);
        let at = profile_point(&a, "page.880.1000").unwrap();
        finger(&mut a, InType::TouchDown, at);
        finger(&mut a, InType::TouchUp, at);
        assert_eq!((probe(&mut a, "state"), probe(&mut a, "sheet"), probe(&mut a, "over")), ("page".into(), "none".into(), "none".into()));
    }

    // The contact that came first has the page to its lift; and a finger is no tap on it while the pen is at the screen, for
    // the hand that holds it rests there.
    #[test]
    fn the_hand_beside_the_pen_moves_nothing() {
        crate::profilefile::tests::root("hand");
        let mut a = full_screen(1860, 2480, 300.0);
        tap(&mut a, "arrange");
        a.asked = Default::default();
        let grip = profile_point(&a, "grip.shelf").unwrap();
        finger(&mut a, InType::PenHover, (900.0, 900.0));
        finger(&mut a, InType::TouchDown, grip);
        finger(&mut a, InType::TouchUp, grip);
        assert_eq!(probe(&mut a, "picked"), "none");
        // the pen does, and a finger that lands meanwhile takes nothing from it
        finger(&mut a, InType::PenDown, grip);
        finger(&mut a, InType::TouchDown, (200.0, 2400.0));
        finger(&mut a, InType::TouchUp, (200.0, 2400.0));
        finger(&mut a, InType::PenUp, grip);
        assert_eq!((probe(&mut a, "picked"), probe(&mut a, "sheet")), ("shelf".into(), "none".into()));
        finger(&mut a, InType::PenLeave, grip);
        // (a button has no such hand on it)
        tap(&mut a, "cancel");
        assert_eq!(probe(&mut a, "picked"), "none");
    }

    // A block dropped on another takes its place; on the paper the nearest one's; on the masthead and on itself it stays.
    #[test]
    fn a_block_dropped_goes_to_the_nearest_place() {
        crate::profilefile::tests::root("drop");
        let mut a = full_screen(1860, 2480, 300.0);
        tap(&mut a, "arrange");
        let first = probe(&mut a, "blocks");
        let to = |a: &mut App, word: &str| {
            let r = a.profile.as_deref().unwrap().drawn.blocks.iter().find(|b| b.0 == word).unwrap().1;
            format!("page.{}.{}", r.x + r.w / 2, r.y + r.h / 2)
        };
        for stays in ["masthead", "note"] {
            tap(&mut a, "grip.note");
            assert_eq!(probe(&mut a, "picked"), "note");
            let at = to(&mut a, stays);
            tap(&mut a, &at);
            assert_eq!((probe(&mut a, "blocks"), probe(&mut a, "picked"), probe(&mut a, "undo")), (first.clone(), "none".into(), "0".into()), "{stays}");
        }
        tap(&mut a, "grip.note");
        let at = to(&mut a, "featured");
        tap(&mut a, &at);
        assert_eq!(probe(&mut a, "blocks"), "masthead ledger stamps note featured shelf");
        tap(&mut a, "undo");
        assert_eq!(probe(&mut a, "blocks"), first);
        // the paper under the last block of the left column
        tap(&mut a, "grip.featured");
        tap(&mut a, "page.300.1980");
        assert_ne!(probe(&mut a, "blocks"), first);
    }

    // What is open closes one after another, and only then the screen.
    #[test]
    fn back_goes_one_step_at_a_time() {
        crate::profilefile::tests::root("back");
        let mut a = full_screen(1860, 2480, 300.0);
        let state = |a: &mut App| [probe(a, "state"), probe(a, "sheet"), probe(a, "over"), probe(a, "picked")].join(" ");
        tap(&mut a, "arrange");
        tap(&mut a, "layout");
        tap(&mut a, "startover");
        assert_eq!(state(&mut a), "arrange layout question none");
        for next in ["arrange layout none none", "arrange none none none"] {
            profile_back(&mut a);
            assert_eq!(state(&mut a), next);
        }
        tap(&mut a, "featured");
        tap(&mut a, "work.1.change");
        assert_eq!(state(&mut a), "arrange featured from none");
        profile_back(&mut a);
        tap(&mut a, "work.1.title");
        assert_eq!(state(&mut a), "arrange featured keyboard none");
        for next in ["arrange featured none none", "arrange none none none"] {
            profile_back(&mut a);
            assert_eq!(state(&mut a), next);
        }
        tap(&mut a, "grip.shelf");
        for next in ["arrange none none none", "page none none none"] {
            profile_back(&mut a);
            assert_eq!(state(&mut a), next);
        }
    }
}
