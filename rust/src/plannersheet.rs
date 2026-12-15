//! plannersheet.rs: the New planner sheet (#493): the span (start month, months, the week's first day), the page
//! kinds and the layout of each, a summary of pages and links, then Create planner. Hosted by the Library (New
//! notebook's Custom layout sheet, and the Home's + menu).
//!
//! Every change makes the plan's pages again at once (their count, or why there can be none), and its links once
//! the owner has paused for PLAN_IDLE_MS (planner_plan at the size the planner will have and store_dpi(): a few
//! hundred page layouts solved, too slow on the device to run at every tap), so the summary line says what Create
//! makes, or why it cannot: the same plan is then what planner_create writes (a Create before the pause makes it then). Each
//! kind's layout chip opens a paged list of layouts in the same card (the presets for that kind first, then the
//! other presets, then My layouts): mix and match per kind of page. Controls are hits registered as drawn, a few
//! dozen at most (HIT_MAX is 128).

use crate::prelude::*;

const B_CANCEL: i32 = 1;
const B_CREATE: i32 = 2;
/// arg -1 or 1: a month back or on
const B_START: i32 = 3;
/// arg -1 or 1
const B_MONTHS: i32 = 4;
/// arg CAL_MONDAY or CAL_SUNDAY
const B_WEEK: i32 = 5;
/// arg the kind: its switch
const B_KIND: i32 = 6;
/// arg the kind: its layout's chip, which opens the list
const B_LAYOUT: i32 = 7;
/// arg -1 or 1
const B_NOTES: i32 = 8;
/// arg the list's item
const B_CHOICE: i32 = 9;
/// arg -1 or 1: the list's page
const B_PAGE: i32 = 10;
/// the list's Cancel
const B_BACK: i32 = 11;

/// the Notes pages a planner starts with, at most (the stepper's top)
const NOTES_MAX: u8 = 20;
/// how long the choices rest before the plan's links are made (each change makes its pages at once)
const PLAN_IDLE_MS: u32 = 300;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PsResult {
    #[default]
    None,
    Redraw,
    Cancel,
    Created(String),
}

/// Where a kind's layout came from: a preset (its id), the owner's library (its name and file), or plain paper (what
/// a kind gets when this build has no layout for it).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Src {
    #[default]
    Plain,
    Preset(&'static str),
    Mine(String, String),
}

/// A row of a kind's list of layouts.
#[derive(Clone, Debug)]
struct Item {
    label: String,
    src: Src,
}

#[derive(Default)]
pub struct PlannerSheet {
    pub open: bool,
    pub rect: Rect,
    hits: HitList,
    press: Press,
    /// the span, and each kind's layout whether the kind is on or not (`on`)
    spec: PlannerSpec,
    on: [bool; 6],
    src: [Src; 6],
    /// the pages' size (wider than tall for a landscape planner)
    page_w: i32,
    page_h: i32,
    landscape: bool,
    folder: String,
    /// the plan of what the sheet shows, made again at every change (its links once `due` has passed)
    plan: Option<Result<PlannerPlan, PlannerErr>>,
    /// a change's time while the plan holds its pages alone (its links still to be made: tick, Create)
    due: Option<u32>,
    /// why the last Create made nothing (or a layout could not be read), until the next change
    error: String,
    error_code: String,
    making: bool,
    /// the kind whose list of layouts is open, its rows and page
    chooser: Option<usize>,
    items: Vec<Item>,
    page: i32,
}

/// The sheet's word for a kind of page (PLANNER_KINDS order).
fn kind_label(k: usize) -> &'static str {
    match k {
        // TRANSLATORS: the New planner sheet's rows of page kinds, each with an on/off switch and the chip of its
        // layout: the planner's index page, its year page, its month pages, week pages, day pages and pages of
        // notes (about 150 px at 44 px on the narrowest screen, or two lines at 34 px).
        0 => c_("planner sheet", "Index"),
        1 => c_("planner sheet", "Year"),
        // TRANSLATORS: also the label of the planner's length in months (its - and + buttons beside it).
        2 => c_("planner sheet", "Months"),
        3 => c_("planner sheet", "Weeks"),
        4 => c_("planner sheet", "Days"),
        _ => c_("planner sheet", "Notes"),
    }
}

/// A month and year as the planner's pages print them ("January 2027"): the date format's words in the language in
/// use.
fn month_year(y: i32, m: u8) -> String {
    const MONTHS: [&str; 12] =
        ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let name = c_("month name", MONTHS[(m.clamp(1, 12) - 1) as usize]);
    c_("date format", "{month} {year}").replace("{month}", name).replace("{year}", &y.to_string())
}

/// What a kind's layout is called on its chip and in its list: a preset's name, a saved layout's, or the Paper
/// block's for plain paper. And whether it is a name the owner gave (drawn as names are, cut with an ellipsis).
fn src_label(src: &Src) -> (String, bool) {
    match src {
        Src::Preset(id) => {
            let p = lyt_presets().iter().find(|p| p.id == *id);
            (p.map_or_else(block_paper, |p| c_("layout preset", p.label).to_string()), false)
        }
        Src::Mine(name, _) => (name.clone(), true),
        Src::Plain => (block_paper(), false),
    }
}

fn block_paper() -> String {
    lyt_block("paper").map_or_else(String::new, |b| c_("layout block", b.label).to_string())
}

/// The spec as it is made: the kinds that are off have no layout.
fn spec_on(s: &PlannerSheet) -> PlannerSpec {
    let mut sp = s.spec.clone();
    for k in 0..6 {
        if !s.on[k] {
            sp.kinds[k] = None;
        }
    }
    sp
}

fn replan(s: &mut PlannerSheet) {
    s.plan = Some(planner_plan(&spec_on(s), s.page_w, s.page_h, store_dpi()));
    s.due = None;
}

// After a change: the plan's pages at once (no page's links solved), its links from the tick once the choices have
// rested PLAN_IDLE_MS (or at Create).
fn replan_soon(s: &mut PlannerSheet, now: u32) {
    s.plan = Some(planner_plan_with(&spec_on(s), s.page_w, s.page_h, store_dpi(), &|_, _| Vec::new()));
    s.due = matches!(s.plan, Some(Ok(_))).then_some(now);
}

/// The planner's name: "Planner 2027", or "Planner 2027-2028" for a span across a new year.
fn planner_name(spec: &PlannerSpec) -> String {
    let (y1, _) = civil_add_months(spec.start_y, spec.start_m, spec.months.max(1) as i32 - 1);
    if y1 == spec.start_y {
        // TRANSLATORS: the name a new planner gets (renamed in the Library like any notebook): %d its year.
        cformat!(tr("Planner %d"), spec.start_y)
    } else {
        // TRANSLATORS: the same for a planner from one year into the next (one starting in July): its two years.
        cformat!(tr("Planner %d-%d"), spec.start_y, y1)
    }
}

/// The line a plan that cannot be made shows, and the `error` probe's code.
fn refusal(e: PlannerErr) -> (String, String) {
    match e {
        PlannerErr::Links(n) => (
            // TRANSLATORS: the New planner sheet's summary line (bold, about 1200 px at 44 px, or two lines) when the
            // planner would have more document links than a notebook keeps: how many, and the most.
            cformat!(tr("Too many links: %d of %d"), n as i32, PLANNER_LINKS_MAX as i32),
            format!("links {n}"),
        ),
        PlannerErr::PageLinks(n) => (
            // TRANSLATORS: the same when one page would have more links than a page keeps: how many, and the most.
            cformat!(tr("Too many links on one page: %d of %d"), n as i32, PLANNER_PAGE_LINKS_MAX as i32),
            format!("pagelinks {n}"),
        ),
        PlannerErr::Pages(n) => (
            // TRANSLATORS: the same when the planner would have more pages than a notebook keeps.
            cformat!(tr("Too many pages: %d of %d"), n as i32, STORE_MAX_PAGES as i32),
            format!("pages {n}"),
        ),
        // TRANSLATORS: the same when every kind of page is switched off (or there would be no page at all).
        PlannerErr::NoPages => (tr("Turn on at least one kind of page.").to_string(), "nopages".to_string()),
        PlannerErr::Layout(k) => (
            // TRANSLATORS: the same when the layout chosen for a kind of page cannot be used (made by a newer
            // Grimoire, or damaged): %s is the kind ("Days").
            cformat!(tr("Can't use the layout for: %s"), kind_label(k as usize)),
            format!("layout {}", PLANNER_KINDS.get(k as usize).copied().unwrap_or("?")),
        ),
        PlannerErr::Write => (write_failed().to_string(), "write".to_string()),
    }
}

fn write_failed() -> &'static str {
    // TRANSLATORS: the New planner sheet's summary line (bold, about 1200 px at 44 px, or two lines) when Create
    // planner made nothing: the storage is full or a file could not be written.
    tr("Couldn't make the planner (storage full?)")
}

/// The summary line, and whether it is a refusal (bold).
fn summary(s: &PlannerSheet) -> (String, bool) {
    if !s.error.is_empty() {
        return (s.error.clone(), true);
    }
    if s.making {
        return (making_text().to_string(), false);
    }
    match &s.plan {
        Some(Ok(p)) if s.due.is_some() => {
            let n = p.pages.len() as i64;
            (cformat!(ng_("%d page", "%d pages", n), n as i32), false)
        }
        Some(Ok(p)) => {
            let (n, l) = (p.pages.len() as i64, p.links.len() as i64);
            let pages = cformat!(ng_("%d page", "%d pages", n), n as i32);
            let links = cformat!(ng_("%d link", "%d links", l), l as i32);
            (format!("{pages}, {links}"), false)
        }
        Some(Err(e)) => (refusal(*e).0, true),
        None => (String::new(), false),
    }
}

fn making_text() -> &'static str {
    // TRANSLATORS: the staying notice (in the toast's place, bold, about 1700 px at 44 px) while Create planner
    // writes the planner's pages (a few seconds), and the sheet's summary line meanwhile.
    tr("Making your planner...")
}

// ---- the card ----

/// What a titled sheet's title and edges take of its height (ui_sheet_inner: the theme's).
fn sheet_chrome() -> i32 {
    let r = Rect { x: 0, y: 0, w: ui_px(1000.0), h: ui_px(1000.0) };
    r.h - ui_sheet_inner(r, true).h
}

/// The sheet's parts, from the screen's size: one column upright, two sideways (the span's rows left, the page
/// kinds right), every row as tall as the screen lets it be between a touch target's 92 px and 124.
#[derive(Clone, Copy, Debug, Default)]
struct Geo {
    card: Rect,
    inner: Rect,
    two: bool,
    rh: i32,
    start: Rect,
    months: Rect,
    week: Rect,
    notes: Rect,
    head: Rect,
    kinds: [Rect; 6],
    summary: Rect,
    cancel: Rect,
    create: Rect,
}

const ROW_MIN: f32 = 92.0;
const ROW_MAX: f32 = 124.0;
const HEAD_H: f32 = 76.0;
const SUM_H: f32 = 110.0;
const BTN_H: f32 = 140.0;
const GAP: f32 = 24.0;

fn geo(a: &App) -> Geo {
    let m = ui_px(24.0);
    let top = crate::globalui::gui_sheet_top();
    let two = a.w > a.h;
    let w = (a.w - 2 * m).min(ui_px(if two { 2000.0 } else { 1560.0 }));
    let chrome = sheet_chrome();
    let (hh, sh, bh, gap) = (ui_px(HEAD_H), ui_px(SUM_H), ui_px(BTN_H), ui_px(GAP));
    let avail = a.h - top - m - chrome;
    // one column: the span's three rows, the heading, six kinds, Notes pages, the summary, the buttons; two
    // columns: the heading and six kinds on the right (the span's four rows and the summary are shorter, left)
    let (fixed, rows) = if two { (hh + gap + bh, 6) } else { (hh + sh + bh + 3 * gap, 10) };
    let rh = clampi((avail - fixed) / rows, ui_px(ROW_MIN), ui_px(ROW_MAX));
    let h = chrome + fixed + rows * rh;
    let card = Rect { x: (a.w - w) / 2, y: ((a.h - h) / 3).max(top), w, h };
    let inner = ui_sheet_inner(card, true);
    let mut g = Geo { card, inner, two, rh, ..Default::default() };
    let row = |x: i32, y: i32, w: i32| Rect { x, y, w, h: rh };
    if two {
        let cg = ui_px(48.0);
        let lw = (inner.w - cg) * 52 / 100;
        let (lx, rx, rw) = (inner.x, inner.x + lw + cg, inner.w - lw - cg);
        g.start = row(lx, inner.y, lw);
        g.months = row(lx, inner.y + rh, lw);
        g.week = row(lx, inner.y + 2 * rh, lw);
        g.notes = row(lx, inner.y + 3 * rh, lw);
        let sy = inner.y + 4 * rh + gap;
        g.summary = Rect { x: lx, y: sy, w: lw, h: inner.y + hh + 6 * rh - sy };
        g.head = Rect { x: rx, y: inner.y, w: rw, h: hh };
        for k in 0..6 {
            g.kinds[k] = row(rx, inner.y + hh + k as i32 * rh, rw);
        }
    } else {
        let (x, w) = (inner.x, inner.w);
        g.start = row(x, inner.y, w);
        g.months = row(x, inner.y + rh, w);
        g.week = row(x, inner.y + 2 * rh, w);
        let hy = inner.y + 3 * rh + gap;
        g.head = Rect { x, y: hy, w, h: hh };
        for k in 0..6 {
            g.kinds[k] = row(x, hy + hh + k as i32 * rh, w);
        }
        g.notes = row(x, hy + hh + 6 * rh, w);
        g.summary = Rect { x, y: g.notes.y + rh + gap, w, h: sh };
    }
    let by = inner.y + inner.h - bh;
    let half = (inner.w - gap) / 2;
    let need = |label: &str| ui_button_need_w(bh, IconKind::None, label, ButtonStyle::Plain).max(ui_px(380.0)).min(half);
    let cw = need(tr("Cancel"));
    let dw = need(create_label());
    g.cancel = Rect { x: inner.x, y: by, w: cw, h: bh };
    g.create = Rect { x: inner.x + inner.w - dw, y: by, w: dw, h: bh };
    g
}

fn create_label() -> &'static str {
    // TRANSLATORS: the New planner sheet's main button: makes the planner as a new notebook (a button of 380 px or
    // more, at the buttons' size).
    tr("Create planner")
}

// The card: from under the status bar, sized to what it holds.
fn card(a: &App) -> Rect {
    geo(a).card
}

/// The kind of page whose list is open, its rows and the page showing the current one.
fn items_for(k: usize) -> Vec<Item> {
    let word = PLANNER_KINDS[k];
    let presets = lyt_presets();
    let mut srcs: Vec<Src> = Vec::new();
    srcs.extend(presets.iter().filter(|p| p.planner == Some(word)).map(|p| Src::Preset(p.id)));
    srcs.extend(presets.iter().filter(|p| p.planner != Some(word)).map(|p| Src::Preset(p.id)));
    srcs.extend(lyt_library_list().into_iter().filter(|e| e.bad.is_none()).map(|e| Src::Mine(e.name, e.file)));
    if srcs.is_empty() {
        srcs.push(Src::Plain);
    }
    srcs.into_iter().map(|src| Item { label: src_label(&src).0, src }).collect()
}

pub fn plannersheet_open(s: &mut PlannerSheet, a: &mut App, page_w: i32, page_h: i32, landscape: bool, folder: &str) {
    let (lo, hi) = (page_w.min(page_h), page_w.max(page_h));
    let (pw, ph) = if lo < 1 {
        store_new_page_size(landscape)
    } else if landscape {
        (hi, lo)
    } else {
        (lo, hi)
    };
    *s = PlannerSheet { open: true, page_w: pw, page_h: ph, landscape, folder: folder.to_string(), ..Default::default() };
    s.spec = planner_default_spec(calendar_today());
    s.on = [true; 6];
    for (k, word) in PLANNER_KINDS.iter().enumerate() {
        let id = format!("planner-{word}");
        s.src[k] = lyt_presets().iter().find(|p| p.id == id).map_or(Src::Plain, |p| Src::Preset(p.id));
    }
    replan(s);
    s.rect = card(a);
}

pub fn plannersheet_close(s: &mut PlannerSheet) {
    s.open = false;
    s.chooser = None;
    s.items.clear();
    s.plan = None;
    s.due = None;
}

// A row's label at the left of its control (one line, a smaller size, or two lines before it is cut).
fn row_label(c: &mut Canvas, r: Rect, text: &str) {
    ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), r, text, 2, false, 0);
}

// [-] value [+] (or [<] value [>]) at the right of row r, `cw` wide; hits id with args -1 and 1 where `less` and
// `more` allow.
#[allow(clippy::too_many_arguments)]
fn stepper(c: &mut Canvas, hits: &mut HitList, r: Rect, cw: i32, id: i32, icons: (IconKind, IconKind), value: &str, less: bool, more: bool) {
    let pad = ui_px(16.0);
    let bs = r.h - pad;
    let x0 = r.x + r.w - cw;
    let a = Rect { x: x0, y: r.y + pad / 2, w: bs, h: bs };
    let b = Rect { x: r.x + r.w - bs, y: r.y + pad / 2, w: bs, h: bs };
    ui_button(c, a, icons.0, "", if less { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    ui_button(c, b, icons.1, "", if more { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    if less {
        hits_add(hits, a, id, -1);
    }
    if more {
        hits_add(hits, b, id, 1);
    }
    let v = Rect { x: a.x + bs + pad, y: r.y, w: (b.x - a.x - bs - 2 * pad).max(0), h: r.h };
    ui_text(c, FontFace::Bold, ui_text_size(), ui_small_size(), v, value, 1, true, 0);
}

/// The width of the controls at the right of the span's rows: a stepper's two buttons and its value, or the two
/// first days of the week.
fn control_w(g: &Geo) -> i32 {
    let pad = ui_px(16.0);
    let bs = g.rh - pad;
    let days = [c_("planner sheet", "Monday"), c_("planner sheet", "Sunday")];
    let day_w = days.iter().map(|d| ui_button_need_w(bs, IconKind::None, d, ButtonStyle::Plain)).max().unwrap_or(0).max(ui_px(200.0));
    let value_w = if g.two { ui_px(380.0) } else { ui_px(420.0) };
    (2 * bs + 2 * pad + value_w).max(2 * day_w + pad).min(g.start.w * 7 / 10)
}

fn draw_main(s: &mut PlannerSheet, c: &mut Canvas, g: &Geo) {
    let pad = ui_px(16.0);
    let cw = control_w(g);
    let label_r = |r: Rect| Rect { x: r.x, y: r.y, w: (r.w - cw - ui_px(24.0)).max(0), h: r.h };
    let live = !s.making;
    // Starts: [<] January 2027 [>]
    // TRANSLATORS: the New planner sheet's first row: the month the planner starts with, between < and > buttons
    // (the row's label: about 260 px at 44 px sideways on the narrowest screen, or two lines at 34 px).
    row_label(c, label_r(g.start), c_("planner sheet", "Starts"));
    let sp = &s.spec;
    let can = |n: i32| {
        let (y, m) = civil_add_months(sp.start_y, sp.start_m, n);
        let moved = (y, m) != (sp.start_y, sp.start_m);
        moved && span_ok(y, m, sp.months)
    };
    let (back, on_) = (live && can(-1), live && can(1));
    stepper(c, &mut s.hits, g.start, cw, B_START, (IconKind::Prev, IconKind::Next), &month_year(sp.start_y, sp.start_m), back, on_);
    // Months: [-] 12 [+]
    row_label(c, label_r(g.months), kind_label(2));
    let n = s.spec.months;
    let (less, more) = (live && n > 1, live && n < PLANNER_MONTHS_MAX && span_ok(s.spec.start_y, s.spec.start_m, n + 1));
    stepper(c, &mut s.hits, g.months, cw, B_MONTHS, (IconKind::Minus, IconKind::Plus), &n.to_string(), less, more);
    // Week starts on: Monday | Sunday
    // TRANSLATORS: the New planner sheet's row choosing the first day of the planner's weeks, beside its two
    // choices (about 260 px at 44 px sideways on the narrowest screen, or two lines at 34 px).
    row_label(c, label_r(g.week), c_("planner sheet", "Week starts on"));
    let bs = g.week.h - pad;
    let bw = (cw - pad) / 2;
    // TRANSLATORS: the two choices of the first day of a planner's week (buttons of about 200 px, capitals).
    let days = [(CAL_MONDAY, c_("planner sheet", "Monday")), (CAL_SUNDAY, c_("planner sheet", "Sunday"))];
    for (i, (wd, label)) in days.into_iter().enumerate() {
        let r = Rect { x: g.week.x + g.week.w - cw + i as i32 * (bw + pad), y: g.week.y + pad / 2, w: bw, h: bs };
        let chosen = s.spec.week_start == wd;
        ui_button(c, r, IconKind::None, label, if chosen { ButtonStyle::Selected } else if live { ButtonStyle::Plain } else { ButtonStyle::Disabled });
        if live && !chosen {
            hits_add(&mut s.hits, r, B_WEEK, wd as i32);
        }
    }
    // the page kinds: each a switch and its layout's chip
    // TRANSLATORS: the New planner sheet's heading over the kinds of pages the planner has, each with its switch
    // and the chip of its layout (bold, about 700 px at 44 px).
    font_draw_left(c, FontFace::Bold, ui_text_size(), g.head, c_("planner sheet", "Pages"), 0);
    for k in 0..6 {
        let r = g.kinds[k];
        let sw = Rect { x: r.x, y: r.y + pad / 2, w: r.w * 46 / 100, h: r.h - pad };
        let chip = Rect { x: sw.x + sw.w + pad, y: sw.y, w: r.x + r.w - sw.x - sw.w - pad, h: sw.h };
        let mut row = Row::toggled(IconKind::None, kind_label(k), s.on[k]);
        if !live {
            row.style = ButtonStyle::Disabled;
        }
        ui_row(c, sw, &row);
        if live {
            hits_add(&mut s.hits, sw, B_KIND, k as i32);
        }
        let usable = live && s.on[k];
        ui_card(c, chip, if usable { ButtonStyle::Plain } else { ButtonStyle::Disabled });
        let fg = if usable { 0 } else { crate::globalui::GUI_GRAY_DISABLED };
        let arrow_w = ui_px(56.0);
        let name_r = Rect { x: chip.x + ui_row_pad(), y: chip.y, w: (chip.w - 2 * ui_row_pad() - arrow_w).max(0), h: chip.h };
        let (label, named) = src_label(&s.src[k]);
        if named {
            ui_text_name(c, FontFace::Regular, ui_text_size(), ui_small_size(), name_r, &label, 2, fg);
        } else {
            ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), name_r, &label, 2, false, fg);
        }
        let arrow = Rect { x: chip.x + chip.w - ui_row_pad() / 2 - arrow_w, y: chip.y, w: arrow_w, h: chip.h };
        font_draw_centered(c, FontFace::Bold, ui_text_size(), arrow, "\u{203a}", fg);
        if usable {
            hits_add(&mut s.hits, chip, B_LAYOUT, k as i32);
        }
    }
    // Notes pages: [-] 1 [+]
    // TRANSLATORS: the New planner sheet's row of how many pages of notes the planner ends with, beside its - and +
    // buttons (about 260 px at 44 px sideways on the narrowest screen, or two lines at 34 px).
    row_label(c, label_r(g.notes), c_("planner sheet", "Notes pages"));
    let n = s.spec.notes_pages;
    let notes_on = live && s.on[5];
    stepper(c, &mut s.hits, g.notes, cw, B_NOTES, (IconKind::Minus, IconKind::Plus), &n.to_string(), notes_on && n > 0, notes_on && n < NOTES_MAX);
    // the summary: pages and links, or why there can be no planner
    let (text, bold) = summary(s);
    let face = if bold { FontFace::Bold } else { FontFace::Regular };
    ui_text(c, face, ui_text_size(), ui_small_size(), Rect { h: g.summary.h.min(ui_px(SUM_H)), ..g.summary }, &text, 2, false, 0);
    // Cancel, Create planner
    let ok = live && matches!(s.plan, Some(Ok(_)));
    ui_button(c, g.cancel, IconKind::None, tr("Cancel"), if live { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    ui_button(c, g.create, IconKind::None, create_label(), if ok { ButtonStyle::Primary } else { ButtonStyle::Disabled });
    if live {
        hits_add(&mut s.hits, g.cancel, B_CANCEL, 0);
    }
    if ok {
        hits_add(&mut s.hits, g.create, B_CREATE, 0);
    }
}

/// Whether a planner of `months` months can start in month m of year y (it ends by December 9999).
fn span_ok(y: i32, m: u8, months: u8) -> bool {
    civil_valid(y, m as u32, 1) && (y as i64 * 12 + m as i64 - 1 + months as i64 - 1) <= CAL_YEAR_MAX as i64 * 12 + 11
}

/// The list area of the layouts list in the card.
fn list_area(g: &Geo) -> Rect {
    let (hh, gap) = (ui_px(HEAD_H), ui_px(GAP));
    let y = g.inner.y + hh + gap;
    Rect { x: g.inner.x, y, w: g.inner.w, h: (g.cancel.y - gap - y).max(0) }
}

fn list_page(s: &PlannerSheet, g: &Geo) -> RowPage {
    ui_row_page(list_area(g), s.items.len(), s.page, ui_px(112.0), ui_px(84.0))
}

fn draw_chooser(s: &mut PlannerSheet, c: &mut Canvas, g: &Geo, k: usize) {
    let hh = ui_px(HEAD_H);
    let head = Rect { x: g.inner.x, y: g.inner.y, w: g.inner.w, h: hh };
    // TRANSLATORS: the heading of the list of layouts a kind of page of the planner can have (bold, at the left of
    // the kind's name: about 800 px at 44 px).
    let title = c_("planner sheet", "Choose a layout");
    let kind = kind_label(k);
    let kw = font_measure(FontFace::Regular, ui_text_size(), kind).min(head.w / 3);
    ui_text(c, FontFace::Bold, ui_text_size(), ui_small_size(), Rect { w: head.w - kw - ui_px(24.0), ..head }, title, 2, false, 0);
    ui_text(c, FontFace::Regular, ui_text_size(), ui_small_size(), Rect { x: head.x + head.w - kw, w: kw, ..head }, kind, 1, false, 0);
    let p = list_page(s, g);
    s.page = p.page;
    for (i, r) in p.rows.iter().enumerate() {
        let at = p.first + i;
        let Some(it) = s.items.get(at) else { break };
        let chosen = it.src == s.src[k];
        let mut row = if chosen { Row::selected(IconKind::None, &it.label) } else { Row::new(IconKind::None, &it.label) };
        if matches!(it.src, Src::Mine(..)) {
            row = row.named();
        }
        ui_row(c, *r, &row);
        hits_add(&mut s.hits, *r, B_CHOICE, at as i32);
    }
    ui_row_pager(c, &p);
    if p.pages > 1 {
        if p.page > 0 {
            hits_add(&mut s.hits, p.prev, B_PAGE, -1);
        }
        if p.page + 1 < p.pages {
            hits_add(&mut s.hits, p.next, B_PAGE, 1);
        }
    }
    ui_button(c, g.cancel, IconKind::None, tr("Cancel"), ButtonStyle::Plain);
    hits_add(&mut s.hits, g.cancel, B_BACK, 0);
}

pub fn plannersheet_draw(s: &mut PlannerSheet, a: &mut App) -> Rect {
    hits_clear(&mut s.hits);
    let g = geo(a);
    s.rect = g.card;
    let c = &mut a.screen;
    // TRANSLATORS: the title of the sheet that makes a dated planner (a notebook of year, month, week and day pages
    // whose tabs are links); also the Home's + menu row that opens it.
    ui_sheet(c, s.rect, tr("New planner"));
    match s.chooser {
        Some(k) => draw_chooser(s, c, &g, k),
        None => draw_main(s, c, &g),
    }
    s.rect
}

/// Create planner: the notice on the panel first (the writing holds the main loop for a few seconds), then the
/// notebook, made from the plan the summary shows.
fn create(s: &mut PlannerSheet, a: &mut App, dirty: &mut Rect) -> PsResult {
    if s.due.is_some() {
        // (tapped before the choices rested: the links made now; a refusal shows instead)
        replan(s);
        if !matches!(s.plan, Some(Ok(_))) {
            plannersheet_draw(s, a);
            *dirty = s.rect;
            return PsResult::Redraw;
        }
    }
    let Some(Ok(plan)) = s.plan.take() else { return PsResult::None };
    s.making = true;
    s.error.clear();
    s.error_code.clear();
    plannersheet_draw(s, a);
    app_notice(a, NoticeKey::Loading, making_text());
    app_invalidate(a, s.rect, RefreshMode::Ui);
    app_flush(a);
    let mut nb = NotebookInfo::default();
    let made = planner_create(&plan, &planner_name(&s.spec), &s.folder, s.landscape, &mut nb);
    app_notice_clear(a, NoticeKey::Loading);
    s.making = false;
    s.plan = Some(Ok(plan));
    *dirty = s.rect;
    if made.is_err() {
        s.error = write_failed().to_string();
        s.error_code = "write".to_string();
        plannersheet_draw(s, a);
        return PsResult::Redraw;
    }
    s.open = false;
    // TRANSLATORS: a toast (about 1700 px at 44 px in bold, or two lines) as a new planner opens: its tabs and day
    // cells are links a finger follows (the pen writes on them).
    app_toast(a, tr("Tap a tab with your finger to go there."), 5000);
    PsResult::Created(nb.id.as_str().to_string())
}

pub fn plannersheet_pointer(s: &mut PlannerSheet, a: &mut App, phase: i32, ev: &InEvent, dirty: &mut Rect) -> PsResult {
    *dirty = RECT_EMPTY;
    if !s.open || s.making {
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
    // (a tap outside the card does nothing: the choices made are never lost that way)
    let Some(&h) = hits_find(&s.hits, s.press.x0, s.press.y0) else { return PsResult::None };
    if !press_is_tap(&s.press, h.r) {
        return PsResult::None;
    }
    let mut again = true;
    match h.id {
        B_CANCEL => {
            plannersheet_close(s);
            *dirty = s.rect;
            return PsResult::Cancel;
        }
        B_CREATE => return create(s, a, dirty),
        B_START => {
            let (y, m) = civil_add_months(s.spec.start_y, s.spec.start_m, h.arg.signum());
            if !span_ok(y, m, s.spec.months) {
                return PsResult::None;
            }
            s.spec.start_y = y;
            s.spec.start_m = m;
        }
        B_MONTHS => {
            let n = (s.spec.months as i32 + h.arg.signum()).clamp(1, PLANNER_MONTHS_MAX as i32) as u8;
            if !span_ok(s.spec.start_y, s.spec.start_m, n) {
                return PsResult::None;
            }
            s.spec.months = n;
        }
        B_WEEK => s.spec.week_start = if h.arg as u8 == CAL_SUNDAY { CAL_SUNDAY } else { CAL_MONDAY },
        B_KIND => {
            let k = h.arg.clamp(0, 5) as usize;
            s.on[k] = !s.on[k];
        }
        B_NOTES => s.spec.notes_pages = (s.spec.notes_pages as i32 + h.arg.signum()).clamp(0, NOTES_MAX as i32) as u8,
        B_LAYOUT => {
            let k = h.arg.clamp(0, 5) as usize;
            s.items = items_for(k);
            s.chooser = Some(k);
            // the page holding the layout the kind has
            let at = s.items.iter().position(|it| it.src == s.src[k]).unwrap_or(0);
            let per = ui_row_page_fit(list_area(&geo(a)).h, s.items.len(), ui_px(112.0), ui_px(84.0)).2.max(1);
            s.page = (at / per) as i32;
            again = false;
        }
        B_PAGE => {
            s.page += h.arg.signum();
            again = false;
        }
        B_BACK => {
            s.chooser = None;
            s.items.clear();
            again = false;
        }
        B_CHOICE => {
            let (Some(k), Some(it)) = (s.chooser, s.items.get(h.arg.max(0) as usize).cloned()) else { return PsResult::None };
            s.chooser = None;
            s.items.clear();
            let doc = match &it.src {
                Src::Preset(id) => lyt_preset(id),
                Src::Mine(_, file) => lyt_library_read(file).ok(),
                Src::Plain => Some(lyt_new("paper")),
            };
            match doc {
                Some(doc) => {
                    s.spec.kinds[k] = Some(doc);
                    s.src[k] = it.src;
                    s.on[k] = true;
                }
                None => {
                    let (text, code) = refusal(PlannerErr::Layout(k as u8));
                    s.error = text;
                    s.error_code = code;
                    plannersheet_draw(s, a);
                    *dirty = s.rect;
                    return PsResult::Redraw;
                }
            }
        }
        _ => return PsResult::None,
    }
    if again {
        s.error.clear();
        s.error_code.clear();
        replan_soon(s, now_ms());
    }
    plannersheet_draw(s, a);
    *dirty = s.rect;
    PsResult::Redraw
}

/// The page keys (Left and Right, Page Up and Page Down, issue #526): a kind's list of layouts turns a screen that way,
/// as its arrows; None with no list up or no screen that way.
pub fn plannersheet_turn(s: &mut PlannerSheet, a: &mut App, dir: i32, dirty: &mut Rect) -> PsResult {
    *dirty = RECT_EMPTY;
    if !s.open || s.making || s.chooser.is_none() || dir == 0 {
        return PsResult::None;
    }
    let p = list_page(s, &geo(a));
    let to = s.page + dir.signum();
    if to < 0 || to >= p.pages {
        return PsResult::None;
    }
    s.page = to;
    plannersheet_draw(s, a);
    *dirty = s.rect;
    PsResult::Redraw
}

/// Back: the list of layouts closes (the main rows again), else the sheet does, as Cancel.
pub fn plannersheet_back(s: &mut PlannerSheet, a: &mut App, dirty: &mut Rect) -> PsResult {
    *dirty = RECT_EMPTY;
    if !s.open || s.making {
        return PsResult::None;
    }
    if s.chooser.is_some() {
        s.chooser = None;
        s.items.clear();
        plannersheet_draw(s, a);
        *dirty = s.rect;
        return PsResult::Redraw;
    }
    plannersheet_close(s);
    *dirty = s.rect;
    PsResult::Cancel
}

/// The sheet for the keys and a controller (keynav.rs, issue #526), over the surface `screen` and `sheet`: its controls
/// as drawn, Create planner where the ring starts and Cancel the way back; a kind's list of layouts a place of its own,
/// starting on the layout the kind has, its pager turned by Down past its last row and Up past its first.
pub fn plannersheet_focus_front(s: &PlannerSheet, a: &App, screen: ScreenId, sheet: u32) -> crate::keynav::FocusFront {
    use crate::keynav::{focus_key, FocusFront, FrontKind};
    if !s.open {
        return FocusFront::of(FrontKind::Off);
    }
    let mut hits = s.hits.clone();
    hits_retain(&mut hits, |h| h.id != B_PAGE);
    hits_mark_id(&mut hits, B_CREATE, None, HitRole::Primary);
    hits_mark_id(&mut hits, B_CANCEL, None, HitRole::Back);
    hits_mark_id(&mut hits, B_BACK, None, HitRole::Back);
    let sub = match s.chooser {
        Some(k) => {
            if let Some(at) = s.items.iter().position(|it| it.src == s.src[k]) {
                hits_mark_id(&mut hits, B_CHOICE, Some(at as i32), HitRole::Current);
            }
            let p = list_page(s, &geo(a));
            hits_add_pager(&mut hits, &p, (B_PAGE, -1), (B_PAGE, 1));
            1 + k as u32
        }
        None => 0,
    };
    FocusFront::menu(focus_key(screen, sheet, sub), "library.sheet", &hits, s.rect)
}

/// The plan's links, once the choices have rested PLAN_IDLE_MS after a change: the summary drawn again with them (or
/// with why there can be no planner).
pub fn plannersheet_tick(s: &mut PlannerSheet, a: &mut App, now: u32, dirty: &mut Rect) -> bool {
    *dirty = RECT_EMPTY;
    let Some(at) = s.due else { return false };
    if !s.open || s.making || (now.wrapping_sub(at) as i32) < PLAN_IDLE_MS as i32 {
        return false;
    }
    replan(s);
    plannersheet_draw(s, a);
    *dirty = s.rect;
    true
}

/// "planner.*" control names
pub fn plannersheet_point(s: &PlannerSheet, name: &str) -> Option<(f32, f32)> {
    if !s.open {
        return None;
    }
    let rest = name.strip_prefix("planner.")?;
    let (id, arg) = match rest {
        "create" => (B_CREATE, 0),
        "cancel" => (if s.chooser.is_some() { B_BACK } else { B_CANCEL }, 0),
        "start.prev" => (B_START, -1),
        "start.next" => (B_START, 1),
        "months.less" => (B_MONTHS, -1),
        "months.more" => (B_MONTHS, 1),
        "week.mon" => (B_WEEK, CAL_MONDAY as i32),
        "week.sun" => (B_WEEK, CAL_SUNDAY as i32),
        "notes.less" => (B_NOTES, -1),
        "notes.more" => (B_NOTES, 1),
        "choice.prev" => (B_PAGE, -1),
        "choice.next" => (B_PAGE, 1),
        "choice.cancel" => (B_BACK, 0),
        _ => {
            if let Some(n) = rest.strip_prefix("choice.") {
                (B_CHOICE, n.parse::<i32>().ok()? - 1)
            } else {
                let kind = rest.strip_prefix("kind.")?;
                let (word, layout) = match kind.strip_suffix(".layout") {
                    Some(w) => (w, true),
                    None => (kind, false),
                };
                let k = PLANNER_KINDS.iter().position(|&w| w == word)?;
                (if layout { B_LAYOUT } else { B_KIND }, k as i32)
            }
        }
    };
    s.hits.h.iter().find(|h| h.id == id && h.arg == arg).map(|h| ((h.r.x + h.r.w / 2) as f32, (h.r.y + h.r.h / 2) as f32))
}

// What Create makes, for the probes: while the links wait for the pause, the whole plan made here.
fn full_plan(s: &PlannerSheet) -> Option<Result<PlannerPlan, PlannerErr>> {
    if s.due.is_some() {
        return Some(planner_plan(&spec_on(s), s.page_w, s.page_h, store_dpi()));
    }
    s.plan.clone()
}

/// probe keys: summary ("2027-01 12 mon index,year,month,week,day,notes 433 8501"), making, error; also chooser (the
/// kind whose list is open, "" for none) and choices (its rows, in order, joined by `|`)
pub fn plannersheet_probe(s: &PlannerSheet, key: &str) -> Option<String> {
    if !s.open {
        return None;
    }
    match key {
        "summary" => {
            let kinds: Vec<&str> = (0..6).filter(|&k| s.on[k]).map(|k| PLANNER_KINDS[k]).collect();
            let (pages, links) = match &full_plan(s) {
                Some(Ok(p)) => (p.pages.len(), p.links.len()),
                _ => (0, 0),
            };
            Some(format!(
                "{} {} {} {} {} {}",
                civil_month_text(s.spec.start_y, s.spec.start_m),
                s.spec.months,
                if s.spec.week_start == CAL_SUNDAY { "sun" } else { "mon" },
                if kinds.is_empty() { "-".to_string() } else { kinds.join(",") },
                pages,
                links
            ))
        }
        "making" => Some(if s.making { "1" } else { "0" }.to_string()),
        "error" => Some(if !s.error_code.is_empty() {
            s.error_code.clone()
        } else if let Some(Err(e)) = &full_plan(s) {
            refusal(*e).1
        } else {
            String::new()
        }),
        "chooser" => Some(s.chooser.map_or(String::new(), |k| PLANNER_KINDS[k].to_string())),
        "choices" => Some(s.items.iter().map(|it| it.label.as_str()).collect::<Vec<_>>().join("|")),
        "name" => Some(planner_name(&s.spec)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::globalui::{gui_status_h, gui_status_style};
    use crate::status::STATUS_SIZES;
    use std::cell::RefCell;

    thread_local! {
        static CUTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }
    fn hear_cut(text: &str, need: i32, have: i32) {
        CUTS.with(|c| c.borrow_mut().push(format!("{text:?} needs {need}, has {have}")));
    }

    /// What a state of the sheet is checked in: its rows as opened, its longest refusal, a layout list of many pages.
    #[derive(Clone, Copy, Debug)]
    enum State {
        Main,
        Refused,
        Chooser,
    }

    fn checked(s: &PlannerSheet, a: &App, at: &str) -> i32 {
        let (w, h) = (a.w, a.h);
        let r = s.rect;
        assert!(r.x >= 0 && r.x + r.w <= w, "{at}: the card {r:?}");
        assert!(r.y >= gui_status_h() + ui_px(8.0) && r.y + r.h <= h - ui_px(8.0), "{at}: the card {r:?}");
        let hits = &s.hits.h;
        assert!(hits.len() <= 100, "{at}: {} hits", hits.len());
        let mut least = i32::MAX;
        for (i, x) in hits.iter().enumerate() {
            assert!(
                x.r.x >= r.x && x.r.y >= r.y && x.r.x + x.r.w <= r.x + r.w && x.r.y + x.r.h <= r.y + r.h,
                "{at}: hit {} {} at {:?} off the card {r:?}",
                x.id,
                x.arg,
                x.r
            );
            assert!(x.r.w >= ui_px(72.0) && x.r.h >= ui_px(72.0), "{at}: hit {} {} at {:?}", x.id, x.arg, x.r);
            least = least.min(x.r.w.min(x.r.h));
            for y in &hits[i + 1..] {
                let apart = x.r.x + x.r.w <= y.r.x || y.r.x + y.r.w <= x.r.x || x.r.y + x.r.h <= y.r.y || y.r.y + y.r.h <= x.r.y;
                assert!(apart, "{at}: hits {} {} at {:?} and {} {} at {:?}", x.id, x.arg, x.r, y.id, y.arg, y.r);
            }
        }
        let cuts = CUTS.with(|c| std::mem::take(&mut *c.borrow_mut()));
        assert!(cuts.is_empty(), "{at}: {cuts:?}");
        least
    }

    // New planner on every screen it runs on (the 1404 x 1872 one and the Scribes'), upright and sideways, at every
    // status bar size, in both themes and in English, Spanish, Japanese and Polish: the card is under the status bar
    // and inside the screen, every control is on it, none overlaps another, each is a touch target (72 px or more),
    // and no text is cut short: as opened (its longest month), with its longest refusal on the summary line, and with
    // a kind's list of layouts open (paged, the longest names).
    #[test]
    fn the_planner_sheet_fits_every_screen() {
        assert_eq!(font_init(), 0);
        ui_init(300.0);
        font_set_overflow_hook(Some(hear_cut));
        // (a list of many pages: rows a preset's length, drawn as labels are, between names the owner gave, cut as
        // names are)
        let many: Vec<Item> = (0..30)
            .map(|i| match i % 2 {
                0 => Item { label: format!("Day with schedule, tasks and notes {i}"), src: Src::Plain },
                _ => Item { label: format!("Week on two pages with a notes column and a habit tracker {i}"), src: Src::Mine(format!("n{i}"), format!("f{i}")) },
            })
            .collect();
        for lang in ["en", "es", "ja", "pl"] {
            i18n_set(lang);
            for theme in [UiTheme::Gothic, UiTheme::Classic] {
                ui_set_theme(theme);
                for size in 0..STATUS_SIZES {
                    gui_status_style(size, false);
                    for (w, h) in [(1404, 1872), (1872, 1404), (1860, 2480), (2480, 1860), (1920, 2560), (2560, 1920)] {
                        let mut a = App { w, h, dpi: 300.0, ..Default::default() };
                        assert_eq!(canvas_init(&mut a.screen, w, h), 0);
                        for state in [State::Main, State::Refused, State::Chooser] {
                            let at = format!("{lang} {theme:?} bar {size} {w}x{h} {state:?}");
                            let mut s = PlannerSheet::default();
                            plannersheet_open(&mut s, &mut a, 1860, 2480, false, "");
                            // (September: the longest month's name in these languages)
                            s.spec.start_m = 9;
                            replan(&mut s);
                            match state {
                                State::Main => {}
                                State::Refused => {
                                    s.error = refusal(PlannerErr::PageLinks(PLANNER_PAGE_LINKS_MAX * 10)).0;
                                    s.error_code = "pagelinks".into();
                                }
                                State::Chooser => {
                                    s.chooser = Some(4);
                                    s.items = many.clone();
                                    s.page = 1;
                                }
                            }
                            plannersheet_draw(&mut s, &mut a);
                            let least = checked(&s, &a, &at);
                            let need: &[&str] = match state {
                                State::Chooser => &["planner.cancel", "planner.choice.1", "planner.choice.prev"],
                                _ => &[
                                    "planner.create",
                                    "planner.cancel",
                                    "planner.start.prev",
                                    "planner.start.next",
                                    "planner.months.less",
                                    "planner.week.sun",
                                    "planner.kind.day",
                                    "planner.kind.day.layout",
                                    "planner.notes.more",
                                ],
                            };
                            let page_first = s.chooser.map(|_| list_page(&s, &geo(&a)).first + 1);
                            for name in need {
                                let name = match (*name, page_first) {
                                    ("planner.choice.1", Some(n)) => format!("planner.choice.{n}"),
                                    _ => name.to_string(),
                                };
                                assert!(plannersheet_point(&s, &name).is_some(), "{at}: no {name}");
                            }
                            if lang == "en" && size == 1 && matches!(state, State::Main) && theme == UiTheme::Gothic {
                                println!("{at}: the card {:?}, the smallest hit {least} px", s.rect);
                            }
                        }
                        canvas_free(&mut a.screen);
                    }
                }
            }
        }
        font_set_overflow_hook(None);
        i18n_set("en");
        ui_set_theme(UiTheme::Gothic);
        gui_status_style(1, false);
    }

    // The sheet's choices change the plan and the summary probe says so; a kind off leaves its layout chip dead; all
    // kinds off refuses with nothing to make (Create gone); Back closes a list first, then the sheet.
    #[test]
    fn the_planner_sheet_steps_and_refuses() {
        assert_eq!(font_init(), 0);
        ui_init(300.0);
        i18n_set("en");
        let mut a = App { w: 1860, h: 2480, dpi: 300.0, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, 1860, 2480), 0);
        let mut s = PlannerSheet::default();
        plannersheet_open(&mut s, &mut a, 1860, 2480, false, "");
        s.spec.start_y = 2027;
        s.spec.start_m = 1;
        replan(&mut s);
        plannersheet_draw(&mut s, &mut a);
        // (8,501 links: DESIGN 1.5's count with the real presets and link slots, test_planner's full_year_with_real_links)
        assert_eq!(plannersheet_probe(&s, "summary").as_deref(), Some("2027-01 12 mon index,year,month,week,day,notes 433 8501"));
        let tap = |s: &mut PlannerSheet, a: &mut App, name: &str| {
            let (x, y) = plannersheet_point(s, name).unwrap_or_else(|| panic!("no {name}"));
            let ev = InEvent { x, y, ..Default::default() };
            let mut d = RECT_EMPTY;
            plannersheet_pointer(s, a, 0, &ev, &mut d);
            plannersheet_pointer(s, a, 2, &ev, &mut d)
        };
        assert_eq!(tap(&mut s, &mut a, "planner.months.less"), PsResult::Redraw);
        assert_eq!(tap(&mut s, &mut a, "planner.week.sun"), PsResult::Redraw);
        assert!(plannersheet_probe(&s, "summary").is_some_and(|p| p.starts_with("2027-01 11 sun index,year,month,week,day,notes 397 ") && !p.ends_with(" 0")));
        tap(&mut s, &mut a, "planner.start.next");
        assert!(plannersheet_probe(&s, "summary").is_some_and(|p| p.starts_with("2027-02 11 sun")));
        assert_eq!(plannersheet_probe(&s, "name").as_deref(), Some("Planner 2027"));
        tap(&mut s, &mut a, "planner.months.more");
        assert!(plannersheet_probe(&s, "summary").is_some_and(|p| p.starts_with("2027-02 12 sun")));
        assert_eq!(plannersheet_probe(&s, "name").as_deref(), Some("Planner 2027-2028"));
        assert!(plannersheet_point(&s, "planner.months.more").is_none());
        tap(&mut s, &mut a, "planner.kind.week");
        assert!(plannersheet_point(&s, "planner.kind.week.layout").is_none());
        assert!(plannersheet_probe(&s, "summary").is_some_and(|p| p.contains(" index,year,month,day,notes ")));
        for k in ["index", "year", "month", "day", "notes"] {
            tap(&mut s, &mut a, &format!("planner.kind.{k}"));
        }
        assert!(plannersheet_probe(&s, "summary").is_some_and(|p| p.ends_with(" - 0 0")));
        assert_eq!(plannersheet_probe(&s, "error").as_deref(), Some("nopages"));
        assert!(plannersheet_point(&s, "planner.create").is_none());
        tap(&mut s, &mut a, "planner.kind.day");
        tap(&mut s, &mut a, "planner.kind.day.layout");
        assert_eq!(plannersheet_probe(&s, "chooser").as_deref(), Some("day"));
        let mut d = RECT_EMPTY;
        assert_eq!(plannersheet_back(&mut s, &mut a, &mut d), PsResult::Redraw);
        assert_eq!(plannersheet_probe(&s, "chooser").as_deref(), Some(""));
        assert_eq!(plannersheet_back(&mut s, &mut a, &mut d), PsResult::Cancel);
        assert!(!s.open && plannersheet_probe(&s, "summary").is_none());
        canvas_free(&mut a.screen);
    }

    // The sheet for the keys and a controller (issue #526): Create planner where the ring starts, Cancel the way back;
    // a kind's list a place of its own (another surface key), the ring starting on the layout the kind has, its pager
    // the d-pad's at the list's ends (PageNext and, past the first screen, PagePrev: no targets of their own).
    #[test]
    fn the_planner_sheet_for_the_keys() {
        use crate::keynav::{focus_key, FrontKind};
        assert_eq!(font_init(), 0);
        ui_init(300.0);
        i18n_set("en");
        let mut a = App { w: 1860, h: 2480, dpi: 300.0, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, 1860, 2480), 0);
        let mut s = PlannerSheet::default();
        assert_eq!(plannersheet_focus_front(&s, &a, ScreenId::Library, 9).kind, FrontKind::Off);
        plannersheet_open(&mut s, &mut a, 1860, 2480, false, "");
        plannersheet_draw(&mut s, &mut a);
        let role = |f: &crate::keynav::FocusFront, id: i32, arg: Option<i32>| {
            (0..f.hits.h.len()).find(|&i| f.hits.h[i].id == id && arg.is_none_or(|g| f.hits.h[i].arg == g)).map(|i| hits_meta(&f.hits, i).role)
        };
        let f = plannersheet_focus_front(&s, &a, ScreenId::Library, 9);
        assert_eq!((f.kind, f.name, f.key), (FrontKind::Menu, "library.sheet", focus_key(ScreenId::Library, 9, 0)));
        assert_eq!(role(&f, B_CREATE, None), Some(HitRole::Primary));
        assert_eq!(role(&f, B_CANCEL, None), Some(HitRole::Back));
        let (x, y) = plannersheet_point(&s, "planner.kind.day.layout").unwrap();
        let ev = InEvent { x, y, ..Default::default() };
        let mut d = RECT_EMPTY;
        plannersheet_pointer(&mut s, &mut a, 0, &ev, &mut d);
        plannersheet_pointer(&mut s, &mut a, 2, &ev, &mut d);
        assert_eq!(plannersheet_probe(&s, "chooser").as_deref(), Some("day"));
        let f = plannersheet_focus_front(&s, &a, ScreenId::Library, 9);
        assert_ne!(f.key, focus_key(ScreenId::Library, 9, 0));
        assert_eq!(role(&f, B_CHOICE, Some(0)), Some(HitRole::Current));
        assert_eq!(role(&f, B_CHOICE, Some(1)), Some(HitRole::Button));
        assert_eq!(role(&f, B_BACK, None), Some(HitRole::Back));
        assert_eq!(role(&f, B_PAGE, Some(1)), Some(HitRole::PageNext));
        assert_eq!(role(&f, B_PAGE, Some(-1)), None, "the first screen: no screen before it");
        canvas_free(&mut a.screen);
    }

    // A tap makes the plan's pages alone (review, #493: a whole plan, every page's links solved, at every tap was too
    // slow for the device): the summary counts pages, then the tick makes the links once the choices have rested
    // PLAN_IDLE_MS, and the summary counts them too. A Create before then makes them first.
    #[test]
    fn the_planner_sheet_makes_its_links_once_the_choices_rest() {
        assert_eq!(font_init(), 0);
        ui_init(300.0);
        i18n_set("en");
        let mut a = App { w: 1860, h: 2480, dpi: 300.0, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, 1860, 2480), 0);
        let mut s = PlannerSheet::default();
        plannersheet_open(&mut s, &mut a, 1860, 2480, false, "");
        s.spec.start_y = 2027;
        s.spec.start_m = 1;
        replan(&mut s);
        plannersheet_draw(&mut s, &mut a);
        let (x, y) = plannersheet_point(&s, "planner.months.less").unwrap();
        let ev = InEvent { x, y, ..Default::default() };
        let mut d = RECT_EMPTY;
        plannersheet_pointer(&mut s, &mut a, 0, &ev, &mut d);
        assert_eq!(plannersheet_pointer(&mut s, &mut a, 2, &ev, &mut d), PsResult::Redraw);
        let at = s.due.expect("the links wait");
        assert!(matches!(&s.plan, Some(Ok(p)) if p.pages.len() == 397 && p.links.is_empty()));
        assert_eq!(summary(&s).0, "397 pages");
        // (the probe says what Create makes: the links too)
        let probed = plannersheet_probe(&s, "summary").unwrap();
        assert!(probed.contains(" 397 ") && !probed.ends_with(" 0"));
        assert!(!plannersheet_tick(&mut s, &mut a, at.wrapping_add(PLAN_IDLE_MS - 10), &mut d));
        assert!(plannersheet_tick(&mut s, &mut a, at.wrapping_add(PLAN_IDLE_MS), &mut d));
        assert!(s.due.is_none() && !rect_is_empty(d));
        let links = match &s.plan {
            Some(Ok(p)) => p.links.len(),
            _ => 0,
        };
        assert!(links > 0 && summary(&s).0 == format!("397 pages, {links} links"));
        assert_eq!(plannersheet_probe(&s, "summary").unwrap(), probed);
        assert!(!plannersheet_tick(&mut s, &mut a, at.wrapping_add(10 * PLAN_IDLE_MS), &mut d), "nothing more to make");
        // Create before the pause: the links are made then (here the plan alone is checked, not the writing)
        replan_soon(&mut s, at);
        assert!(s.due.is_some());
        replan(&mut s);
        assert!(s.due.is_none() && matches!(&s.plan, Some(Ok(p)) if p.links.len() == links));
        canvas_free(&mut a.screen);
    }
}
