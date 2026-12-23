//! profile.rs: the Profile screen (issue #659; docs/DESIGN.md, The profile page), opened by the first row of Settings: the
//! page as profileview.rs draws it, in its owner's look, under the header of the look in use here.
//!
//! - The page is drawn once, on a canvas of its own (1760 by 2016 px at 300 dpi), and shown from it: 1:1 under the header
//!   where the screen has the room, whole and smaller where it does not. A place on the screen is a place on the page
//!   through the same scale (`Shown`).
//! - Opening it starts the count of the ink (inkledger.rs), which nothing else does, and shows the numbers of the last one
//!   meanwhile. The ledger is read when the page opens and once more when the count has ended, never as it draws; then
//!   the page is drawn again, and what of it changed is refreshed.
//! - The marks earned, the month of the first notebook and the last numbers are kept in the profile. A mark is never
//!   taken back, whatever becomes of the pages it was earned with.

use crate::prelude::*;
use crate::profilefile::*;
use crate::profilelayout::*;
use crate::profileview::*;

const H_BACK: i32 = 1;
/// The X at the top right: back to the screen Settings was opened over, closing all of Settings.
const H_CLOSE: i32 = 2;

/// Where on the screen the page is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    pub r: Rect,
}
/// The most there is over the page: it stands as near its header where a screen has room to spare as it does with buttons at
/// its foot, so that it stays where it is known when it has some.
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
    fn screen(&self, r: Rect) -> Rect {
        let (kx, ky) = (self.r.w as f32 / PAGE_W as f32, self.r.h as f32 / PAGE_H as f32);
        let (x, y) = ((r.x as f32 * kx).floor() as i32, (r.y as f32 * ky).floor() as i32);
        let (x1, y1) = (((r.x + r.w) as f32 * kx).ceil() as i32, ((r.y + r.h) as f32 * ky).ceil() as i32);
        rect_intersect(Rect::new(self.r.x + x, self.r.y + y, x1 - x, y1 - y), self.r)
    }
}

/// The screen's state.
#[derive(Default)]
pub struct ProfileState {
    ret: ScreenId,
    hits: HitList,
    press: Press,
    pressed: Option<Hit>,
    pen_owner: bool,
    profile: Profile,
    parts: ProfileParts,
    covers: [String; PROFILE_COVERS],
    /// the library's notebooks as the page opened: how many, and the month the oldest was made
    books: (u64, Option<Month>),
    /// a count of the ink is under way; its end is looked for in the tick
    counting: bool,
    /// the page as it was drawn last, and where it is on the screen
    page: Canvas,
    drawn: PageDrawn,
    shown: Shown,
}

fn st(a: &mut App) -> &mut ProfileState {
    a.profile.get_or_insert_with(Box::default)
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
    st(a).ret = scr;
    app_switch(a, ScreenId::Profile);
}

pub fn profile_enter(a: &mut App) {
    if !a.relayout {
        let mut books = Vec::new();
        store_list(&mut books);
        let (p, local) = (profile_load(), profile_local_load());
        let s = st(a);
        s.covers = profile_covers(&p, &local, &books);
        s.profile = p;
        s.parts = profile_parts();
        s.books = (books.len() as u64, oldest(books.iter().map(|b| b.created), wall_time()));
        inkledger_refresh();
        s.counting = bg_pending(BgKind::InkLedger, "");
        take_count(s);
    }
    st(a).pressed = None;
    draw_all(a);
}

pub fn profile_leave(a: &mut App) {
    if !a.relayout {
        // (3.5 MB of page and all its ink: read again as it opens again)
        let ret = st(a).ret;
        a.profile = Some(Box::new(ProfileState { ret, ..ProfileState::default() }));
    }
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

/// Draws the page on its canvas, and says which part of it is new.
fn compose(s: &mut ProfileState) -> Rect {
    let t0 = now_ms();
    let mut c = Canvas::default();
    if canvas_init(&mut c, PAGE_W, PAGE_H) != 0 {
        qlog!("profile: no memory for the page");
        return RECT_EMPTY;
    }
    s.drawn = profile_draw(&mut c, &View { profile: &s.profile, parts: &s.parts, covers: &s.covers, counting: s.counting, books: Some(s.books.0), visitor: false, shown_w: s.shown.r.w });
    qlog!("profile: the page drawn in %u ms (%d blocks, %d left off)", now_ms().wrapping_sub(t0), s.drawn.blocks.len() as i32, s.drawn.left_off.len() as i32);
    let new = if s.page.px.is_empty() { Rect::new(0, 0, PAGE_W, PAGE_H) } else { changed(&s.page, &c) };
    s.page = c;
    new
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

fn draw_all(a: &mut App) {
    let (aw, ah) = (a.w, a.h);
    let App { screen: c, profile, .. } = a;
    let Some(s) = profile.as_deref_mut() else { return };
    // TRANSLATORS: the title of the profile page's screen (Settings > Profile): one page about its owner, which they set up:
    // a picture, a name, what their ink adds up to, marks earned, notebooks chosen.
    let page = crate::library::settings_page(c, aw, ah, tr("Profile"), true, false);
    hits_clear(&mut s.hits);
    hits_add(&mut s.hits, page.back, H_BACK, 0);
    hits_add(&mut s.hits, page.close, H_CLOSE, 0);
    // (clear of the edge a theme's window has at the foot)
    let (room, was) = (page.content, s.shown.r.w);
    s.shown = Shown::fit(Rect { h: room.h - ui_px(20.0), ..room });
    // (drawn as the page opens, and once more where a turn has made it another size: its lines are drawn for the one it has)
    if s.page.px.is_empty() || was != s.shown.r.w {
        compose(s);
    }
    draw_page(c, s);
}

/// The page shown where it is.
fn draw_page(c: &mut Canvas, s: &ProfileState) {
    let (r, whole) = (s.shown.r, Rect::new(0, 0, PAGE_W, PAGE_H));
    if s.page.px.is_empty() || rect_is_empty(r) {
        return;
    }
    if (r.w, r.h) == (PAGE_W, PAGE_H) {
        canvas_blit(c, &s.page, whole, r.x, r.y);
        return;
    }
    let mut small = Canvas::default();
    if canvas_init(&mut small, r.w, r.h) == 0 {
        canvas_downsample_keep_lines(&mut small, &s.page, 0.6);
        canvas_blit(c, &small, Rect::new(0, 0, r.w, r.h), r.x, r.y);
    }
}

pub fn profile_tick(a: &mut App, _now: u32) {
    // (a control held down keeps its look, and the page waits for the lift: what is new is then refreshed as itself)
    let s = st(a);
    if !s.counting || s.pressed.is_some() || bg_pending(BgKind::InkLedger, "") {
        return;
    }
    // the count has ended: the ledger read once more
    let unknown = s.profile.numbers.is_none();
    s.counting = false;
    if !take_count(s) && !unknown {
        return;
    }
    let new = compose(s);
    if rect_is_empty(new) {
        return;
    }
    let r = s.shown.screen(new);
    let App { screen, profile, .. } = &mut *a;
    if let Some(s) = profile.as_deref() {
        draw_page(screen, s);
    }
    app_invalidate(a, r, RefreshMode::Ui);
}

/// Back, by its button, its key or a controller's: Settings again, or the screen the page was opened over.
pub fn profile_back(a: &mut App) {
    let to = st(a).ret;
    app_switch(a, if to == ScreenId::Profile { ScreenId::Library } else { to });
}

pub fn profile_event(a: &mut App, ev: &InEvent) {
    let pen = matches!(ev.type_, InType::PenDown | InType::PenMove | InType::PenUp);
    let ph = app_pointer_phase(ev);
    if ph < 0 {
        return;
    }
    let s = st(a);
    if ph == 0 {
        if s.pressed.is_some() {
            return;
        }
        press_begin(&mut s.press, ev.x, ev.y, ev.t_ms);
        let Some(&h) = hits_find(&s.hits, ev.x, ev.y) else { return };
        s.pen_owner = pen;
        s.pressed = Some(h);
        app_press_feedback(a, h.r);
        return;
    }
    if pen != s.pen_owner || s.pressed.is_none() {
        return;
    }
    press_move(&mut s.press, ev.x, ev.y);
    if ph == 1 {
        return;
    }
    let Some(h) = s.pressed.take() else { return };
    draw_all(a);
    app_invalidate(a, h.r, RefreshMode::Ui);
    if touch_cancelled(ev) || !rect_contains(h.r, ev.x as i32, ev.y as i32) {
        return;
    }
    if h.id == H_CLOSE {
        // The X closes all of Settings too: nothing reopens behind the page.
        crate::library::settings_skip_reopen(a);
    }
    profile_back(a);
}

/// "profile.*" (app_probe's contract, without the prefix): "blocks", the blocks drawn, and "left_off", the ones there was no
/// room for, by their words; "ledger", its lines as they read, a | between; "stamps", the marks earned, each with its month;
/// "counting"; "rect", where the page is on the screen; "at.X.Y", the
/// control or the block at a point of the screen.
pub fn profile_probe(a: &mut App, key: &str, out: &mut String, cap: usize) -> i32 {
    let s = &*st(a);
    let text = match key {
        "blocks" => s.drawn.blocks.iter().map(|b| b.0.as_str()).collect::<Vec<_>>().join(" "),
        "left_off" => s.drawn.left_off.join(" "),
        "ledger" => profile_ledger_text(&View { profile: &s.profile, parts: &s.parts, covers: &s.covers, counting: s.counting, books: Some(s.books.0), visitor: false, shown_w: s.shown.r.w }),
        "stamps" => s.profile.stamps.iter().map(|e| e.month.map_or(e.id.clone(), |m| format!("{} {:04}-{:02}", e.id, m.y, m.m))).collect::<Vec<_>>().join(", "),
        "counting" => (s.counting as i32).to_string(),
        "rect" => format!("{} {} {} {}", s.shown.r.x, s.shown.r.y, s.shown.r.w, s.shown.r.h),
        _ => {
            let Some((x, y)) = key.strip_prefix("at.").and_then(|k| k.split_once('.')).and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))) else {
                return -1;
            };
            match (hits_find(&s.hits, x, y).map(|h| h.id), s.shown.page(x, y)) {
                (Some(H_BACK), _) => "back".into(),
                (Some(_), _) => "close".into(),
                (None, Some((x, y))) => s.drawn.blocks.iter().find(|b| rect_contains(b.1, x, y)).map_or("page".into(), |b| b.0.clone()),
                (None, None) => String::new(),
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
}
