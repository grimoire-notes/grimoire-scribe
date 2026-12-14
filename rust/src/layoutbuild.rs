//! layoutbuild.rs: the Custom layout sheet (#493), the builder: a page composed from regions, split with the pen,
//! resized and merged with a finger, each region given a block from the registry and its settings. A sheet hosted by
//! the editor (this page's paper) and New notebook (a new notebook's), nearly full screen.
//!
//! The sheet: the page's preview (one hit: regions, dividers and repeat cells are found by geometry when touched),
//! the verbs beside or under it (Split down, Split across, Merge, Remove, Parent, Undo, Redo), the inspector (tabs
//! Block, Region and Page, paged, never scrolled) and the action bar (Start from..., Planner... in New notebook,
//! Save..., Cancel, Use layout). The inspector is generated from the registry (layout.rs): a block added there gets
//! its rows here with no change to this file. Every committed edit is one step of an undo stack of canonical texts,
//! and the work is kept as a draft (lyt_draft_set) at most every DRAFT_MS from the tick.

use crate::prelude::*;

// ---- sizes (px at 300 dpi) and timings ----

/// an inspector line, and the room between two
const LINE: f32 = 96.0;
const LINE_GAP: f32 = 12.0;
const GAP: f32 = 16.0;
const CHIP_GAP: f32 = 12.0;
const BAR_H: f32 = 120.0;
const VERB_H: f32 = 100.0;
const TAB_H: f32 = 96.0;
/// a stepper's - and +, and a paged list's arrows
const STEP_W: f32 = 120.0;
const PAGER_W: f32 = 130.0;
const FIELD_MIN: f32 = 300.0;
const VALUE_MIN: f32 = 190.0;
/// the inner width from which the preview and the inspector stand side by side (Scribe and Manta both ways, Nomad
/// sideways); under it the inspector goes under the preview (Nomad upright)
const WIDE_MIN: f32 = 1500.0;
const INSP_MIN: f32 = 720.0;
/// 3 mm on a 300 dpi screen: the snap of a cut or a divider, and how near a divider a contact grabs it
const SNAP: f32 = 35.0;
/// a paper tile's least width in the paper grid and the chooser
const TILE_MIN: f32 = 190.0;
const TILE_MAX: f32 = 260.0;
const TILE_LABEL: f32 = 92.0;
const UNDO_MAX: usize = 64;
const DRAFT_MS: u32 = 2000;
const FAST_MS: u32 = 80;
/// a pen stroke splits a region when it runs over at least this share of it (percent)
const CUT_PCT: i64 = 60;
const SPOT: i32 = 1;
/// the fractions a cut and a divider snap to
const SNAPS: [(i64, i64); 5] = [(1, 4), (1, 3), (1, 2), (2, 3), (3, 4)];
/// the tokens of a date (2.5 of the design): a text holding one asks the page for a date
const DATE_TOKENS: [&str; 11] = LYT_DATE_TOKENS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LytBuildResult {
    #[default]
    None,
    /// the host shows `dirty` with RefreshMode::Ui
    Redraw,
    /// the host shows `dirty` with RefreshMode::Fast (drags)
    Fast,
    Cancel,
    Done,
    /// New notebook only: open the planner sheet
    Planner,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Block,
    Region,
    Page,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Sub {
    #[default]
    None,
    /// the paper grid of a Paper parameter, in the inspector's place
    Paper,
    /// Start from...: presets and My layouts over the middle band, the whole layout replaced
    Start,
    /// Layout...: the same, grafted into the selected region
    Graft,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Ask {
    #[default]
    None,
    Discard,
    Apply,
    Delete,
    // Save... on a layout opened from My layouts: over it, or as a new one
    Save,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum KbFor {
    #[default]
    None,
    Name,
    Text(u16, &'static str),
    Save,
    Rename,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Wide,
    Stacked,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    Down,
    Across,
    Merge,
    Remove,
    Parent,
    Undo,
    Redo,
}
const VERBS: [Verb; 7] = [Verb::Down, Verb::Across, Verb::Merge, Verb::Remove, Verb::Parent, Verb::Undo, Verb::Redo];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bar {
    Start,
    Planner,
    Save,
    Cancel,
    Use,
    StartOver,
}

/// what a tap on a control does
#[derive(Clone, Debug, PartialEq, Eq)]
enum Act {
    Preview,
    Verb(Verb),
    Tab(Tab),
    Bar(Bar),
    Name,
    InspPage(i32),
    Block(&'static str),
    Graft,
    Param(u16, &'static str, String),
    Text(u16, &'static str),
    Paper(u16, &'static str),
    PickPaper(u32),
    SizeKind(bool),
    SizeStep(i32),
    Head(&'static str, String),
    HeadStep(&'static str, i32),
    Today(bool),
    SubPage(i32),
    SubMine(bool),
    SubEdit,
    SubBack,
    SubTile(usize),
    SubRename,
    SubDelete,
    Token(&'static str),
    AskYes,
    AskNo,
    ApplyPage,
    ApplyAll,
    SaveOver,
    SaveNew,
}

/// a control drawn this time: its place, its scenario name and what it does (its hit's arg is its index)
#[derive(Clone, Debug)]
struct Spot {
    r: Rect,
    name: String,
    act: Act,
}

#[derive(Clone, Debug)]
struct Drag {
    parent: u16,
    i: usize,
    axis: LytAxis,
    /// the kids' lengths along the axis when it started (page px), their least lengths, their sizes
    lens: Vec<i64>,
    mins: Vec<i64>,
    sizes: Vec<LytSize>,
    /// where the contact came down along the axis (page px), and +1 or -1 (a mirrored Across split)
    start: i32,
    sign: i64,
    work: LytDoc,
}

#[derive(Clone, Debug, Default)]
enum Gesture {
    #[default]
    None,
    /// a finger on the preview: a tap selects, a hold selects the parent
    Tap,
    /// the pen on the preview: its points (page px); a cut or a tap at the lift
    Cut(Vec<(i32, i32)>),
    Drag(Box<Drag>),
}

#[derive(Default)]
pub struct LayoutBuild {
    pub open: bool,
    pub rect: Rect,
    pub page_w: i32,
    pub page_h: i32,
    /// hosted by New notebook (Planner... shown, Use layout picks for a new notebook)
    pub new_notebook: bool,
    doc: LytDoc,
    dpi: f32,
    /// Date this page: Today (the date chosen then)
    date: Option<CivilDate>,
    /// the bindings of the page it was opened on (a planner page's unit, date, start...): the preview and the solve
    /// draw with them, and Date this page adds its date to them
    page_vars: LytVars,
    newer: bool,
    sel: u16,
    tab: Tab,
    sub: Sub,
    sub_target: (u16, &'static str),
    sub_page: i32,
    sub_mine: bool,
    sub_edit: bool,
    sub_chosen: Option<usize>,
    lib: Vec<LytEntry>,
    music: PaperKind,
    insp_page: i32,
    undo: Vec<String>,
    redo: Vec<String>,
    changed: bool,
    draft_due: bool,
    draft_at: u32,
    others: i32,
    ask: Ask,
    finished: bool,
    done: bool,
    apply_all: bool,
    swallow: bool,
    kb: Keyboard,
    kb_for: KbFor,
    on_kb: bool,
    tok_down: Option<usize>,
    /// the saved layout it was started from (file, name): Save... with that name replaces it
    from: Option<(String, String)>,
    hits: HitList,
    spots: Vec<Spot>,
    press: Press,
    pressed: Option<Rect>,
    down_name: String,
    pen_press: bool,
    palm: bool,
    gesture: Gesture,
    hold_fired: bool,
    last_pen: u32,
    last_fast: u32,
    geom: LytGeom,
    mode: Mode,
    pv: Rect,
    pv_canvas: Canvas,
    pv_key: (u64, i32, i32),
    tiles: Vec<(u64, Canvas)>,
}

// ---- the sheet's places ----

fn px(v: f32) -> i32 {
    ui_px(v)
}

// The card: from under the status bar to the bottom, 24 px in from the screen's edges.
fn card(a: &App) -> Rect {
    let m = px(24.0);
    let top = crate::globalui::gui_sheet_top();
    Rect { x: m, y: top, w: (a.w - 2 * m).max(0), h: (a.h - top - m).max(0) }
}

fn gothic() -> bool {
    ui_theme() == UiTheme::Gothic
}

#[derive(Clone, Debug, Default)]
struct Geo {
    mode: Mode,
    card: Rect,
    band: Rect,
    pv: Rect,
    verbs: [Rect; 7],
    tabs: [Rect; 3],
    insp: Rect,
    bar: Vec<(Rect, Bar)>,
    name: Rect,
    // the room left under the verbs, where the gestures are told when they fit (empty when none is left)
    hint: Rect,
}

fn bar_label(k: Bar) -> &'static str {
    match k {
        // TRANSLATORS: the Custom layout sheet's action bar: the presets and saved layouts to start from (a button of
        // about 300 px at 44 px, or two lines at 34 px).
        Bar::Start => tr("Start from..."),
        // TRANSLATORS: the Custom layout sheet's action bar in New notebook: makes a dated planner instead (about 300
        // px at 44 px, or two lines at 34 px).
        Bar::Planner => tr("Planner..."),
        // TRANSLATORS: the Custom layout sheet's action bar: keeps the layout in My layouts under a name (about 300 px
        // at 44 px, or two lines at 34 px).
        Bar::Save => tr("Save..."),
        Bar::Cancel => tr("Cancel"),
        Bar::Use => tr("Use layout"),
        Bar::StartOver => tr("Start over"),
    }
}

fn verb_label(v: Verb) -> &'static str {
    match v {
        // TRANSLATORS: the Custom layout sheet's verbs beside the page's preview, on buttons of about 220 px at 44 px
        // (or two lines at 34 px): split the selected region in two, one part above the other; in two side by side;
        // join it with the next one; take it away (the others take its room); select the region holding it.
        Verb::Down => tr("Split down"),
        Verb::Across => tr("Split across"),
        Verb::Merge => tr("Merge"),
        Verb::Remove => tr("Remove"),
        Verb::Parent => tr("Parent"),
        Verb::Undo => tr("Undo"),
        Verb::Redo => tr("Redo"),
    }
}
fn verb_name(v: Verb) -> &'static str {
    match v {
        Verb::Down => "layout.split.down",
        Verb::Across => "layout.split.across",
        Verb::Merge => "layout.merge",
        Verb::Remove => "layout.remove",
        Verb::Parent => "layout.parent",
        Verb::Undo => "layout.undo",
        Verb::Redo => "layout.redo",
    }
}

fn tab_label(t: Tab) -> &'static str {
    match t {
        // TRANSLATORS: the tabs of the Custom layout sheet's inspector (about 230 px at 44 px each): the selected
        // region's block and its settings; the region itself (its size, frame, caption); the whole page.
        Tab::Block => c_("layout tab", "Block"),
        Tab::Region => c_("layout tab", "Region"),
        Tab::Page => c_("layout tab", "Page"),
    }
}

fn bar_items(b: &LayoutBuild) -> (Vec<Bar>, Vec<Bar>) {
    if b.newer {
        return (vec![], vec![Bar::Cancel, Bar::StartOver]);
    }
    let mut left = vec![Bar::Start];
    if b.new_notebook {
        left.push(Bar::Planner);
    }
    left.push(Bar::Save);
    (left, vec![Bar::Cancel, Bar::Use])
}

fn bar_style(k: Bar) -> ButtonStyle {
    if k == Bar::Use || k == Bar::StartOver {
        ButtonStyle::Primary
    } else {
        ButtonStyle::Plain
    }
}

// The action bar along the inner's bottom: one row where every button keeps its label on one line, else two (the
// left group over the right).
fn bar_layout(b: &LayoutBuild, inner: Rect) -> (Vec<(Rect, Bar)>, i32) {
    let (left, right) = bar_items(b);
    let h = px(BAR_H);
    let gap = px(GAP);
    let all: Vec<Bar> = left.iter().chain(right.iter()).copied().collect();
    let n = all.len() as i32;
    let need: Vec<i32> = all.iter().map(|&k| ui_button_need_w(h, IconKind::None, bar_label(k), bar_style(k)).max(px(180.0))).collect();
    let y = inner.y + inner.h - h;
    let mut out = Vec::new();
    let sum: i32 = need.iter().sum::<i32>() + gap * (n - 1) + gap * 2;
    if sum <= inner.w {
        // one row: each button its need and an equal part of the room over, up to 440 px; the left group at the
        // left, the right group at the right
        let extra = ((inner.w - sum) / n).min(px(440.0));
        let mut x = inner.x;
        for (i, &k) in left.iter().enumerate() {
            let w = need[i] + extra;
            out.push((Rect::new(x, y, w, h), k));
            x += w + gap;
        }
        let mut x = inner.x + inner.w;
        for (j, &k) in right.iter().enumerate().rev() {
            let w = need[left.len() + j] + extra;
            x -= w;
            out.push((Rect::new(x, y, w, h), k));
            x -= gap;
        }
        return (out, h);
    }
    let row = |list: &[Bar], y: i32, out: &mut Vec<(Rect, Bar)>| {
        let k = list.len() as i32;
        if k == 0 {
            return;
        }
        let w = (inner.w - gap * (k - 1)) / k;
        for (i, &bk) in list.iter().enumerate() {
            out.push((Rect::new(inner.x + i as i32 * (w + gap), y, w, h), bk));
        }
    };
    if left.is_empty() {
        row(&right, y, &mut out);
        return (out, h);
    }
    row(&left, y - h - gap, &mut out);
    row(&right, y, &mut out);
    (out, 2 * h + gap)
}

// The widest a verb's label is on two lines (the least a verb button can be).
fn verb_need() -> i32 {
    VERBS.iter().map(|&v| ui_button_two_line_w(px(VERB_H), verb_label(v), ButtonStyle::Plain)).max().unwrap_or(0).max(px(150.0))
}
fn verb_need_one() -> i32 {
    VERBS.iter().map(|&v| ui_button_need_w(px(VERB_H), IconKind::None, verb_label(v), ButtonStyle::Plain)).max().unwrap_or(0)
}

fn grid_rects(area: Rect, cols: i32, rows: i32, gap: i32) -> Vec<Rect> {
    let w = (area.w - gap * (cols - 1)) / cols.max(1);
    let h = (area.h - gap * (rows - 1)) / rows.max(1);
    let mut out = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            out.push(Rect::new(area.x + c * (w + gap), area.y + r * (h + gap), w, h));
        }
    }
    out
}

// The page at its aspect in at most w x h.
fn fit_page(b: &LayoutBuild, w: i32, h: i32) -> (i32, i32) {
    let (pw, ph) = (b.page_w.max(1) as i64, b.page_h.max(1) as i64);
    let (w, h) = (w.max(1) as i64, h.max(1) as i64);
    if w * ph <= h * pw {
        (w as i32, (w * ph / pw).max(1) as i32)
    } else {
        ((h * pw / ph).max(1) as i32, h as i32)
    }
}

// The name's chip at the title's right, where the title leaves room for one (empty where it does not).
fn name_chip(card: Rect) -> Rect {
    let title = tr("Custom layout");
    let tw = font_measure(if gothic() { FontFace::Title } else { FontFace::Bold }, ui_title_size(), title);
    let (y, h, left, right) = if gothic() {
        let th = px(130.0);
        let cx = card.x + card.w / 2;
        (card.y + px(20.0), th - px(36.0), cx + tw / 2 + px(30.0), card.x + card.w - px(64.0))
    } else {
        let th = px(120.0);
        (card.y + px(14.0), th - px(28.0), card.x + px(40.0) + tw + px(30.0), card.x + card.w - px(40.0))
    };
    let w = (right - left).min(px(560.0));
    if w < px(240.0) || h < px(72.0) {
        return RECT_EMPTY;
    }
    Rect::new(right - w, y, w, h)
}

fn geo(b: &LayoutBuild, a: &App) -> Geo {
    let card = card(a);
    let inner = ui_sheet_inner(card, true);
    let gap = px(GAP);
    let (bar, bar_h) = bar_layout(b, inner);
    let band = Rect::new(inner.x, inner.y, inner.w, (inner.h - bar_h - gap).max(0));
    let mut g = Geo { card, band, bar, name: name_chip(card), ..Default::default() };
    let tab_h = px(TAB_H);
    let vneed = verb_need();
    if inner.w >= px(WIDE_MIN) {
        g.mode = Mode::Wide;
        let imin = px(INSP_MIN);
        // (a) the verbs in a column between the preview and the inspector
        let vw = verb_need_one().clamp(px(200.0), px(340.0)).max(vneed);
        let (aw, ah) = fit_page(b, band.w - vw - imin - 2 * gap, band.h);
        // (b) the verbs in two rows under the preview
        let verbs_h = 2 * px(VERB_H) + gap;
        let (mut bw, mut bh) = fit_page(b, band.w - imin - gap, band.h - verbs_h - gap);
        let col_b = bw.max(4 * vneed + 3 * gap);
        if band.w - col_b - gap < imin {
            (bw, bh) = (0, 0);
        }
        if aw as i64 * ah as i64 >= bw as i64 * bh as i64 {
            g.pv = Rect::new(band.x, band.y + (band.h - ah) / 2, aw, ah);
            let vx = band.x + aw + gap;
            let vh = px(VERB_H).min((band.h - 6 * gap) / 7);
            for (i, r) in g.verbs.iter_mut().enumerate() {
                *r = Rect::new(vx, band.y + i as i32 * (vh + gap), vw, vh);
            }
            let ix = vx + vw + gap;
            let col = Rect::new(ix, band.y, band.x + band.w - ix, band.h);
            for (i, r) in grid_rects(Rect::new(col.x, col.y, col.w, tab_h), 3, 1, gap).into_iter().enumerate() {
                g.tabs[i] = r;
            }
            g.insp = Rect::new(col.x, col.y + tab_h + gap, col.w, col.h - tab_h - gap);
        } else {
            g.pv = Rect::new(band.x + (col_b - bw) / 2, band.y, bw, bh);
            let verbs = Rect::new(band.x, band.y + bh + gap, col_b, verbs_h);
            for (i, r) in grid_rects(verbs, 4, 2, gap).into_iter().take(7).enumerate() {
                g.verbs[i] = r;
            }
            let hy = verbs.y + verbs.h + 2 * gap;
            g.hint = Rect::new(band.x + gap, hy, col_b - 2 * gap, (band.y + band.h - hy).max(0));
            let ix = band.x + col_b + gap;
            let col = Rect::new(ix, band.y, band.x + band.w - ix, band.h);
            for (i, r) in grid_rects(Rect::new(col.x, col.y, col.w, tab_h), 3, 1, gap).into_iter().enumerate() {
                g.tabs[i] = r;
            }
            g.insp = Rect::new(col.x, col.y + tab_h + gap, col.w, col.h - tab_h - gap);
        }
    } else {
        g.mode = Mode::Stacked;
        // the preview at the left of the band's top 44%, the verbs in two columns beside it, the tabs and the
        // inspector under them at the band's width
        let verbs_w = 2 * vneed + gap;
        let (mut pw, mut ph) = fit_page(b, band.w - verbs_w - gap, band.h * 44 / 100);
        if ph < 4 * px(80.0) + 3 * gap {
            ph = 4 * px(80.0) + 3 * gap;
            pw = (ph as i64 * b.page_w.max(1) as i64 / b.page_h.max(1) as i64) as i32;
        }
        g.pv = Rect::new(band.x, band.y, pw, ph);
        let verbs = Rect::new(band.x + pw + gap, band.y, band.w - pw - gap, ph);
        let rects = grid_rects(verbs, 2, 4, gap);
        for (i, r) in rects.into_iter().take(7).enumerate() {
            g.verbs[i] = r;
        }
        let ty = band.y + ph + gap;
        for (i, r) in grid_rects(Rect::new(band.x, ty, band.w, tab_h), 3, 1, gap).into_iter().enumerate() {
            g.tabs[i] = r;
        }
        let iy = ty + tab_h + gap;
        g.insp = Rect::new(band.x, iy, band.w, (band.y + band.h - iy).max(0));
    }
    g
}

// ---- small drawing helpers ----

fn label_need(text: &str) -> i32 {
    font_measure(FontFace::Regular, ui_small_size(), text) + px(10.0)
}
fn chip_icon_w() -> i32 {
    px(LINE) - px(28.0) + px(8.0)
}
fn chip_need(icon: IconKind, text: &str) -> i32 {
    font_measure(FontFace::Bold, ui_small_size(), text) + 2 * px(18.0) + if icon != IconKind::None { chip_icon_w() } else { 0 }
}
fn auto_text() -> &'static str {
    // TRANSLATORS: a Custom layout setting left to the region itself (a paper's own line spacing, a checklist's rows
    // fitted to its room), in place of a number between the setting's - and + (about 190 px at 34 px in bold).
    c_("layout value", "Auto")
}
fn value_w() -> i32 {
    let m = |s: &str| font_measure(FontFace::Bold, ui_small_size(), s) + px(16.0);
    px(VALUE_MIN).max(m(auto_text())).max(m("100.5 mm"))
}

fn draw_label(c: &mut Canvas, r: Rect, text: &str) {
    ui_text(c, FontFace::Regular, ui_small_size(), ui_small_size() * 0.82, r, text, 2, false, 0);
}

fn draw_chip(c: &mut Canvas, r: Rect, icon: IconKind, text: &str, on: bool, off: bool) {
    let bg: u8 = if on { 0 } else { 255 };
    let fg: u8 = if on {
        255
    } else if off {
        crate::globalui::GUI_GRAY_DISABLED
    } else {
        0
    };
    ui_frame(c, r, ui_card_radius(), bg, true, 0);
    ui_frame(c, r, ui_card_radius(), if off { crate::globalui::GUI_GRAY_DISABLED } else { 0 }, false, px(3.0));
    let pad = px(18.0);
    let mut tr_ = Rect::new(r.x + pad, r.y + px(4.0), r.w - 2 * pad, r.h - px(8.0));
    if icon != IconKind::None {
        let s = (r.h - px(28.0)).max(1);
        let ir = Rect::new(r.x + pad - px(4.0), r.y + (r.h - s) / 2, s, s);
        ui_icon(c, icon, ir, fg);
        tr_.x = ir.x + s + px(8.0);
        tr_.w = r.x + r.w - pad - tr_.x;
    }
    ui_text(c, FontFace::Bold, ui_small_size(), ui_small_size() * 0.82, tr_, text, 2, true, fg);
}

// A dashed outline of r in gray (an overlay guide, not part of the paper), t px thick, clipped to clip.
fn dash_outline(c: &mut Canvas, r: Rect, t: i32, gray: u8) {
    let (on, off) = (px(14.0).max(2), px(10.0).max(2));
    let mut x = r.x;
    while x < r.x + r.w {
        let w = on.min(r.x + r.w - x);
        canvas_fill(c, Rect::new(x, r.y, w, t), gray);
        canvas_fill(c, Rect::new(x, r.y + r.h - t, w, t), gray);
        x += on + off;
    }
    let mut y = r.y;
    while y < r.y + r.h {
        let h = on.min(r.y + r.h - y);
        canvas_fill(c, Rect::new(r.x, y, t, h), gray);
        canvas_fill(c, Rect::new(r.x + r.w - t, y, t, h), gray);
        y += on + off;
    }
}

fn dash_line(c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, t: i32) {
    let (on, off) = (px(20.0).max(2), px(12.0).max(2));
    if y0 == y1 {
        let (a, b) = (x0.min(x1), x0.max(x1));
        canvas_fill(c, Rect::new(a, y0 - t / 2 - px(3.0), b - a, t + px(6.0)), 255);
        let mut x = a;
        while x < b {
            canvas_fill(c, Rect::new(x, y0 - t / 2, on.min(b - x), t), 0);
            x += on + off;
        }
    } else if x0 == x1 {
        let (a, b) = (y0.min(y1), y0.max(y1));
        canvas_fill(c, Rect::new(x0 - t / 2 - px(3.0), a, t + px(6.0), b - a), 255);
        let mut y = a;
        while y < b {
            canvas_fill(c, Rect::new(x0 - t / 2, y, t, on.min(b - y)), 0);
            y += on + off;
        }
    } else {
        canvas_dash_poly(c, &[(x0 as f32, y0 as f32), (x1 as f32, y1 as f32)], t, on, off, px(3.0), 0);
    }
}

// ---- the inspector's items and lines ----

#[derive(Clone, Debug)]
struct Chip {
    icon: IconKind,
    text: String,
    on: bool,
    act: Act,
    name: String,
}
#[derive(Clone, Debug)]
enum Kind {
    /// chips (a choice, or the block chooser when the label is None)
    Chips { label: Option<String>, chips: Vec<Chip> },
    Step { label: String, value: String, less: Option<Act>, more: Option<Act>, name: String },
    Switch { label: String, on: bool, act: Act, name: String },
    Field { label: String, value: String, placeholder: bool, act: Act, name: String },
    /// a value chosen from a list that opens over the inspector (the paper): a button with a chevron, not a field
    Picker { label: String, value: String, act: Act, name: String },
    Note(String),
}
#[derive(Clone, Debug)]
struct Item {
    /// the parameter it shows (None for the chooser, a size, a note): what the registry test counts the rows by
    #[cfg_attr(not(test), allow(dead_code))]
    key: Option<&'static str>,
    kind: Kind,
}

#[derive(Clone, Debug)]
enum Look {
    Label(String),
    Chip { icon: IconKind, text: String, on: bool },
    Step { icon: IconKind, on: bool },
    Value(String),
    Switch { text: String, on: bool },
    Field { text: String, placeholder: bool },
    Picker(String),
    Note(String),
}
#[derive(Clone, Debug)]
struct Cell {
    x: i32,
    w: i32,
    look: Look,
    act: Option<Act>,
    name: String,
}
type Line = Vec<Cell>;

fn cell(x: i32, w: i32, look: Look, act: Option<Act>, name: String) -> Cell {
    Cell { x, w, look, act, name }
}

fn mm_text(hmm: u32) -> String {
    if hmm.is_multiple_of(100) {
        format!("{} mm", hmm / 100)
    } else {
        format!("{}.{} mm", hmm / 100, hmm % 100 / 10)
    }
}

fn px_hmm(len: i64, dpi: f32) -> i64 {
    (len as f64 * 2540.0 / dpi.max(1.0) as f64).round() as i64
}

fn paper_text(v: &str, music: PaperKind) -> String {
    let k = PaperKind(v.parse::<u32>().unwrap_or(PAPER_BLANK.0));
    if paper_is_custom(k) && k == music {
        return your_music().to_string();
    }
    paper_label(k).to_string()
}
fn your_music() -> &'static str {
    // TRANSLATORS: in the Custom layout sheet's paper grid, the last layout made on the Custom music sheet (a tile's
    // label, 192 px at 31 px, one line or two).
    tr("Your custom music")
}

// One parameter's item, generated from its definition: steppers for numbers and mm, chips for a choice, a field for
// text and for a paper, a switch for on and off.
fn param_item(doc: &LytDoc, node: u16, d: &'static LytParamDef, music: PaperKind) -> Item {
    let v = lyt_param(doc, node, d.key);
    let label = c_("layout param", d.label).to_string();
    let name = format!("layout.param.{}", d.key);
    let set = |s: String| Act::Param(node, d.key, s);
    let kind = match d.ty {
        LytParamType::Int { min, max, step } => {
            let (min, max, step) = (min as i64, max as i64, step.max(1) as i64);
            let x = v.parse::<i64>().unwrap_or(min).clamp(min, max);
            let value = if min == 0 && x == 0 { auto_text().to_string() } else { x.to_string() };
            let less = (x > min).then(|| set((x - step).max(min).to_string()));
            let more = (x < max).then(|| set((x + step).min(max).to_string()));
            Kind::Step { label, value, less, more, name }
        }
        LytParamType::Mm { min, max, step } => {
            let valid = lyt_param_valid(&d.ty, v);
            let x = v.parse::<u32>().unwrap_or(0);
            // (a default out of range is the region's own: Auto, under the least value)
            let auto = !lyt_param_valid(&d.ty, d.default);
            let value = if valid { mm_text(x) } else { auto_text().to_string() };
            let less = if valid && x > min {
                Some(set(x.saturating_sub(step.max(1)).max(min).to_string()))
            } else if valid && auto {
                Some(set(d.default.to_string()))
            } else {
                None
            };
            let more = if !valid {
                Some(set(min.to_string()))
            } else if x < max {
                Some(set((x + step.max(1)).min(max).to_string()))
            } else {
                None
            };
            Kind::Step { label, value, less, more, name }
        }
        LytParamType::Choice(list) => {
            let chips = list
                .iter()
                .map(|&(val, lab)| Chip {
                    icon: IconKind::None,
                    text: c_("layout choice", lab).to_string(),
                    on: v == val,
                    act: set(val.to_string()),
                    name: format!("layout.param.{}.{}", d.key, val),
                })
                .collect();
            Kind::Chips { label: Some(label), chips }
        }
        LytParamType::Text => Kind::Field { label, value: v.to_string(), placeholder: false, act: Act::Text(node, d.key), name },
        LytParamType::Paper => Kind::Picker { label, value: paper_text(v, music), act: Act::Paper(node, d.key), name },
        LytParamType::Switch => {
            let on = v == "1";
            Kind::Switch { label, on, act: set(if on { "0" } else { "1" }.to_string()), name }
        }
    };
    Item { key: Some(d.key), kind }
}

fn blocks_in_order() -> Vec<&'static LytBlockDef> {
    let all = lyt_blocks();
    all.iter().filter(|b| !b.planner).chain(all.iter().filter(|b| b.planner)).collect()
}

fn block_label(bd: &LytBlockDef) -> &'static str {
    c_("layout block", bd.label)
}

fn graft_label() -> &'static str {
    // TRANSLATORS: the last chip of the Custom layout sheet's block chooser: puts a preset or a saved layout into the
    // selected region (mix and match; about 230 px at 34 px in bold beside an icon, two lines at most).
    tr("Layout...")
}

// A node whose word this build does not know (made by a newer Grimoire): kept and drawn as its fallback, never edited.
fn is_newer_block(n: &LytNode) -> bool {
    !n.is_container() && lyt_block(&n.word).is_none()
}

fn block_items(b: &LayoutBuild) -> Vec<Item> {
    let doc = &b.doc;
    let Some(n) = doc.node(b.sel) else { return vec![] };
    if is_newer_block(n) {
        // TRANSLATORS: the Custom layout sheet's Block tab for a region a newer Grimoire made, which this one keeps as
        // it is (one line of about 700 px at 34 px, or two).
        return vec![Item { key: None, kind: Kind::Note(tr("Newer block").to_string()) }];
    }
    let mut chips: Vec<Chip> = blocks_in_order()
        .into_iter()
        .map(|bd| Chip {
            icon: bd.icon,
            text: block_label(bd).to_string(),
            on: n.word == bd.word,
            act: Act::Block(bd.word),
            name: format!("layout.block.{}", bd.word),
        })
        .collect();
    chips.push(Chip { icon: IconKind::FolderOpen, text: graft_label().to_string(), on: false, act: Act::Graft, name: "layout.graft".to_string() });
    let mut out = vec![Item { key: None, kind: Kind::Chips { label: None, chips } }];
    if b.geom.cramped.contains(&b.sel) {
        // TRANSLATORS: the Custom layout sheet's Block tab when the selected region is smaller than its block needs to
        // be comfortable to write in (one line of about 700 px at 34 px, or two).
        out.push(Item { key: None, kind: Kind::Note(tr("Too small to write in").to_string()) });
    }
    if let Some(bd) = lyt_block(&n.word) {
        for d in bd.params {
            out.push(param_item(doc, b.sel, d, b.music));
        }
    }
    out
}

// The size of `sel` in its split as the stepper shows it: Share 1 to 9 (shares past 9 shown on that scale), or mm.
fn share_scale(sizes: &[LytSize]) -> (Vec<u32>, u32) {
    let any_share = sizes.iter().any(|s| matches!(s, LytSize::Share(_)));
    let w: Vec<u32> = sizes
        .iter()
        .map(|s| match *s {
            LytSize::Share(w) => w,
            LytSize::Auto if !any_share => 1,
            _ => 0,
        })
        .collect();
    let top = w.iter().copied().max().unwrap_or(1).max(1);
    (w, top)
}
fn share_shown(w: u32, top: u32) -> u32 {
    if top <= 9 {
        w.max(1)
    } else {
        ((w as u64 * 9 + top as u64 / 2) / top as u64).clamp(1, 9) as u32
    }
}

fn size_items(b: &LayoutBuild) -> Vec<Item> {
    let doc = &b.doc;
    let Some((p, i)) = lyt_parent(doc, b.sel) else { return vec![] };
    let Some(pn) = doc.node(p) else { return vec![] };
    if pn.axis().is_none() {
        return vec![];
    }
    let s = pn.sizes.get(i).copied().unwrap_or(LytSize::Auto);
    let fixed = matches!(s, LytSize::Mm(_));
    // TRANSLATORS: how the selected region's size is given in the Custom layout sheet's Region tab (chips, about
    // 280 px at 34 px): a share of its split (1 to 9, against its neighbours' shares), or fixed in mm.
    let share = c_("layout size", "Share");
    let fixed_l = c_("layout size", "Fixed");
    let chips = vec![
        Chip { icon: IconKind::None, text: share.to_string(), on: !fixed, act: Act::SizeKind(false), name: "layout.size.share".to_string() },
        Chip { icon: IconKind::None, text: fixed_l.to_string(), on: fixed, act: Act::SizeKind(true), name: "layout.size.fixed".to_string() },
    ];
    let mut out = vec![Item { key: None, kind: Kind::Chips { label: Some(c_("layout param", "Size").to_string()), chips } }];
    let (value, less, more) = match s {
        LytSize::Mm(v) => (mm_text(v), v > 500, v < 20_000),
        _ => {
            let sizes: Vec<LytSize> = if pn.sizes.len() == pn.kids.len() { pn.sizes.clone() } else { vec![LytSize::Auto; pn.kids.len()] };
            let (w, top) = share_scale(&sizes);
            let shown = share_shown(w[i], top);
            (shown.to_string(), shown > 1, shown < 9)
        }
    };
    out.push(Item {
        key: None,
        kind: Kind::Step {
            label: String::new(),
            value,
            less: less.then_some(Act::SizeStep(-1)),
            more: more.then_some(Act::SizeStep(1)),
            name: "layout.size".to_string(),
        },
    });
    out
}

fn region_items(b: &LayoutBuild) -> Vec<Item> {
    let doc = &b.doc;
    let Some(n) = doc.node(b.sel) else { return vec![] };
    let mut out = size_items(b);
    for d in lyt_node_params() {
        out.push(param_item(doc, b.sel, d, b.music));
    }
    let extra: &'static [LytParamDef] = if n.axis().is_some() {
        lyt_split_params()
    } else if n.is_repeat() {
        lyt_repeat_params()
    } else {
        &[]
    };
    for d in extra {
        out.push(param_item(doc, b.sel, d, b.music));
    }
    out
}

fn head_hmm(doc: &LytDoc, key: &str, def: u32) -> u32 {
    doc.head(key).and_then(|v| v.parse::<u32>().ok()).filter(|&v| v <= 10_000).unwrap_or(def)
}

// Whether a text of the layout asks for a date (a heading's {date}, a caption's {weekday}...) or a repeat counts
// days, weeks or months: only then does Date this page mean anything.
fn has_dates(doc: &LytDoc) -> bool {
    doc.nodes.iter().any(|n| {
        if n.is_repeat() && lyt_param(doc, n.id, "each") != "none" {
            return true;
        }
        let own: &'static [LytParamDef] = match lyt_block(&n.word) {
            Some(bd) => bd.params,
            None => &[],
        };
        own.iter().chain(lyt_node_params()).filter(|d| matches!(d.ty, LytParamType::Text)).any(|d| text_has_date(lyt_param(doc, n.id, d.key)))
    })
}
fn text_has_date(t: &str) -> bool {
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        let after = &rest[i + 1..];
        if let Some(a) = after.strip_prefix('{') {
            rest = a;
            continue;
        }
        let Some(j) = after.find('}') else { return false };
        let tok = &after[..j];
        if DATE_TOKENS.contains(&tok) || tok.starts_with("fmt.") {
            return true;
        }
        rest = &after[j + 1..];
    }
    false
}

fn page_items(b: &LayoutBuild) -> Vec<Item> {
    let doc = &b.doc;
    let name = doc.name();
    let mut out = vec![Item {
        key: Some("name"),
        kind: Kind::Field {
            label: tr("Name").to_string(),
            value: if name.is_empty() { tr("Name").to_string() } else { name.to_string() },
            placeholder: name.is_empty(),
            act: Act::Name,
            name: "layout.param.name".to_string(),
        },
    }];
    let side = head_hmm(doc, "side", 500);
    let top = head_hmm(doc, "top", 1200);
    // TRANSLATORS: the Custom layout sheet's Page tab, beside their - and + (one line of about 420 px at 34 px each):
    // the room at the page's sides and bottom; the room kept clear at its top (under the status bar).
    let margins = tr("Margins");
    let band = tr("Top band");
    out.push(Item {
        key: Some("side"),
        kind: Kind::Step {
            label: margins.to_string(),
            value: mm_text(side),
            less: (side > 0).then_some(Act::HeadStep("side", -100)),
            more: (side < 3000).then_some(Act::HeadStep("side", 100)),
            name: "layout.param.margins".to_string(),
        },
    });
    out.push(Item {
        key: Some("top"),
        kind: Kind::Step {
            label: band.to_string(),
            value: mm_text(top),
            less: (top > 0).then_some(Act::HeadStep("top", -100)),
            more: (top < 6000).then_some(Act::HeadStep("top", 100)),
            name: "layout.param.top".to_string(),
        },
    });
    let mirror = doc.head("mirror") == Some("1");
    out.push(Item {
        key: Some("mirror"),
        kind: Kind::Switch {
            // TRANSLATORS: the Custom layout sheet's Page tab: the layout's columns the other way round, for writing
            // with the left hand (a switch's row, about 600 px at 34 px).
            label: tr("Mirror for the left hand").to_string(),
            on: mirror,
            act: Act::Head("mirror", if mirror { "0" } else { "1" }.to_string()),
            name: "layout.param.mirror".to_string(),
        },
    });
    let ws = if doc.head("weekstart") == Some("6") { "6" } else { "0" };
    let chips = [
        // TRANSLATORS: the day a Custom layout's weeks start on (chips beside "Week starts on", about 280 px at 34 px,
        // capitalized as a choice).
        ("0", c_("week start", "Monday")),
        ("6", c_("week start", "Sunday")),
    ]
    .iter()
    .map(|&(v, t)| Chip {
        icon: IconKind::None,
        text: t.to_string(),
        on: ws == v,
        act: Act::Head("weekstart", v.to_string()),
        name: format!("layout.param.weekstart.{v}"),
    })
    .collect();
    // TRANSLATORS: the Custom layout sheet's Page tab, beside the chips Monday and Sunday (about 420 px at 34 px).
    out.push(Item { key: Some("weekstart"), kind: Kind::Chips { label: Some(tr("Week starts on").to_string()), chips } });
    // (a page that has a date already, a planner's day, week or month, keeps it: no choice shown)
    if has_dates(doc) && b.page_vars.get("date").is_none() {
        let chips = vec![
            Chip {
                icon: IconKind::None,
                text: c_("layout choice", "None").to_string(),
                on: b.date.is_none(),
                act: Act::Today(false),
                name: "layout.param.date.none".to_string(),
            },
            Chip {
                icon: IconKind::None,
                // TRANSLATORS: the date the Custom layout's page is given: today's (a chip beside "Date this page",
                // about 280 px at 34 px).
                text: tr("Today").to_string(),
                on: b.date.is_some(),
                act: Act::Today(true),
                name: "layout.param.date.today".to_string(),
            },
        ];
        // TRANSLATORS: the Custom layout sheet's Page tab when the layout prints dates: the date this page gets, none
        // or today's (about 420 px at 34 px).
        out.push(Item { key: Some("date"), kind: Kind::Chips { label: Some(tr("Date this page").to_string()), chips } });
    }
    out
}

fn items(b: &LayoutBuild, tab: Tab) -> Vec<Item> {
    match tab {
        Tab::Block => block_items(b),
        Tab::Region => region_items(b),
        Tab::Page => page_items(b),
    }
}

fn chip_grid(chips: &[Chip], w: i32, need: i32, max_cols: i32) -> Vec<Line> {
    let cg = px(CHIP_GAP);
    let n = chips.len() as i32;
    if n == 0 {
        return vec![];
    }
    let cols = (1..=n.min(max_cols)).rev().find(|&c| (w - (c - 1) * cg) / c >= need).unwrap_or(1);
    let cw = (w - (cols - 1) * cg) / cols;
    chips
        .chunks(cols as usize)
        .map(|row| {
            row.iter()
                .enumerate()
                .map(|(k, ch)| {
                    cell(k as i32 * (cw + cg), cw, Look::Chip { icon: ch.icon, text: ch.text.clone(), on: ch.on }, Some(ch.act.clone()), ch.name.clone())
                })
                .collect()
        })
        .collect()
}

// An item laid out in lines `w` px wide: on one line where its label and its controls fit side by side, else its
// label on a line of its own over them.
fn item_lines(it: &Item, w: i32) -> Vec<Line> {
    let cg = px(CHIP_GAP);
    let lg = px(GAP);
    match &it.kind {
        Kind::Chips { label, chips } => {
            let need = chips.iter().map(|c| chip_need(c.icon, &c.text)).max().unwrap_or(0).max(px(130.0));
            let Some(label) = label else { return chip_grid(chips, w, need, 5) };
            let n = chips.len() as i32;
            let lw = label_need(label);
            let cw = (w - lw - lg - (n - 1) * cg) / n.max(1);
            if lw <= w * 45 / 100 && cw >= need {
                let mut line = vec![cell(0, lw, Look::Label(label.clone()), None, String::new())];
                for (k, ch) in chips.iter().enumerate() {
                    let x = lw + lg + k as i32 * (cw + cg);
                    line.push(cell(x, cw, Look::Chip { icon: ch.icon, text: ch.text.clone(), on: ch.on }, Some(ch.act.clone()), ch.name.clone()));
                }
                return vec![line];
            }
            let mut out = vec![vec![cell(0, w, Look::Label(label.clone()), None, String::new())]];
            out.extend(chip_grid(chips, w, need, n));
            out
        }
        Kind::Step { label, value, less, more, name } => {
            let (sw, vw) = (px(STEP_W), value_w());
            let stepper = 2 * sw + vw + 2 * cg;
            let x0 = w - stepper;
            let controls = vec![
                cell(x0, sw, Look::Step { icon: IconKind::Minus, on: less.is_some() }, less.clone(), format!("{name}.less")),
                cell(x0 + sw + cg, vw, Look::Value(value.clone()), None, String::new()),
                cell(x0 + sw + cg + vw + cg, sw, Look::Step { icon: IconKind::Plus, on: more.is_some() }, more.clone(), format!("{name}.more")),
            ];
            if label.is_empty() {
                return vec![controls];
            }
            let lw = label_need(label);
            if lw + lg + stepper <= w {
                let mut line = vec![cell(0, w - stepper - lg, Look::Label(label.clone()), None, String::new())];
                line.extend(controls);
                return vec![line];
            }
            vec![vec![cell(0, w, Look::Label(label.clone()), None, String::new())], controls]
        }
        Kind::Switch { label, on, act, name } => {
            vec![vec![cell(0, w, Look::Switch { text: label.clone(), on: *on }, Some(act.clone()), name.clone())]]
        }
        Kind::Field { label, value, placeholder, act, name } => {
            let lw = label_need(label);
            let field = Look::Field { text: value.clone(), placeholder: *placeholder };
            if lw <= w / 2 && lw + lg + px(FIELD_MIN) <= w {
                return vec![vec![
                    cell(0, lw, Look::Label(label.clone()), None, String::new()),
                    cell(lw + lg, w - lw - lg, field, Some(act.clone()), name.clone()),
                ]];
            }
            vec![vec![cell(0, w, Look::Label(label.clone()), None, String::new())], vec![cell(0, w, field, Some(act.clone()), name.clone())]]
        }
        Kind::Picker { label, value, act, name } => {
            let lw = label_need(label);
            let pick = Look::Picker(value.clone());
            if lw <= w / 2 && lw + lg + px(FIELD_MIN) <= w {
                return vec![vec![
                    cell(0, lw, Look::Label(label.clone()), None, String::new()),
                    cell(lw + lg, w - lw - lg, pick, Some(act.clone()), name.clone()),
                ]];
            }
            vec![vec![cell(0, w, Look::Label(label.clone()), None, String::new())], vec![cell(0, w, pick, Some(act.clone()), name.clone())]]
        }
        Kind::Note(text) => vec![vec![cell(0, w, Look::Note(text.clone()), None, String::new())]],
    }
}

// The items in pages of lines for an area w x h: an item's lines kept on one page where a page holds them; a strip at
// the foot for the arrows when there is more than one page. (pages, lines a page)
fn paginate(list: &[Item], w: i32, h: i32) -> (Vec<Vec<Line>>, usize) {
    let unit = px(LINE) + px(LINE_GAP);
    let per_all = ((h + px(LINE_GAP)) / unit).max(1) as usize;
    let groups: Vec<Vec<Line>> = list.iter().map(|it| item_lines(it, w)).collect();
    let total: usize = groups.iter().map(Vec::len).sum();
    let per = if total <= per_all { per_all } else { (per_all - 1).max(1) };
    let mut pages: Vec<Vec<Line>> = Vec::new();
    let mut cur: Vec<Line> = Vec::new();
    for g in groups {
        if !cur.is_empty() && cur.len() + g.len() > per && g.len() <= per {
            pages.push(std::mem::take(&mut cur));
        }
        for l in g {
            if cur.len() == per {
                pages.push(std::mem::take(&mut cur));
            }
            cur.push(l);
        }
    }
    if !cur.is_empty() || pages.is_empty() {
        pages.push(cur);
    }
    (pages, per)
}

// ---- the layout's state ----

fn vars(b: &LayoutBuild) -> LytVars {
    let mut v = b.page_vars.clone();
    if let Some(d) = b.date {
        v.set("date", &civil_text(d));
    }
    v
}

fn resolve(b: &mut LayoutBuild) {
    b.geom = lyt_solve(&b.doc, &vars(b), b.page_w, b.page_h, b.dpi);
    if b.doc.node(b.sel).is_none() {
        b.sel = lyt_leaves(&b.doc).first().copied().unwrap_or(b.doc.root);
    }
}

// A change of the layout taken: one undo step (the text before), the redo steps gone, the draft due.
fn commit(b: &mut LayoutBuild, d: LytDoc) -> bool {
    if lyt_check(&d).is_err() {
        return false;
    }
    let was = lyt_write(&b.doc);
    if was == lyt_write(&d) {
        return false;
    }
    b.undo.push(was);
    if b.undo.len() > UNDO_MAX {
        b.undo.remove(0);
    }
    b.redo.clear();
    b.doc = d;
    b.changed = true;
    b.draft_due = true;
    resolve(b);
    true
}

fn step_history(b: &mut LayoutBuild, back: bool) -> bool {
    let from = if back { &mut b.undo } else { &mut b.redo };
    let Some(t) = from.pop() else { return false };
    let Ok(d) = lyt_parse(t.as_bytes()) else { return false };
    let now = lyt_write(&b.doc);
    if back {
        b.redo.push(now);
    } else {
        b.undo.push(now);
    }
    b.doc = d;
    b.changed = true;
    b.draft_due = true;
    resolve(b);
    true
}

fn select(b: &mut LayoutBuild, node: u16) {
    if b.sel != node {
        b.sel = node;
        b.insp_page = 0;
        if b.sub == Sub::Paper {
            b.sub = Sub::None;
        }
    }
}

fn default_doc() -> LytDoc {
    lyt_preset("daily").unwrap_or_else(|| lyt_new("paper"))
}

/// others: how many other pages of the notebook use the layout `start` came from (0 in New notebook): Use layout then
/// asks "This page" or "All %d pages with this layout"
pub fn layoutbuild_open(b: &mut LayoutBuild, a: &mut App, start: Option<LytDoc>, page_w: i32, page_h: i32, new_notebook: bool, others: i32) {
    let mut resumed = false;
    let doc = match start {
        Some(d) => d,
        None => match lyt_draft_get() {
            Some(d) => {
                resumed = true;
                d
            }
            None => lyt_last_get().unwrap_or_else(default_doc),
        },
    };
    *b = LayoutBuild {
        open: true,
        page_w: page_w.max(1),
        page_h: page_h.max(1),
        new_notebook,
        dpi: if a.dpi > 0.0 { a.dpi } else { 300.0 },
        others: others.max(0),
        music: a.settings.music_layout,
        ..Default::default()
    };
    b.newer = lyt_newer(&doc);
    b.doc = if !b.newer && lyt_check(&doc).is_err() { default_doc() } else { doc };
    b.changed = resumed;
    // (#527: every page made from a custom layout has its own date, the day it was made: Use layout dates the page
    // today unless it has a date already, layoutbuild_page_vars, or the owner chose None)
    b.date = Some(calendar_today());
    b.sel = lyt_leaves(&b.doc).first().copied().unwrap_or(b.doc.root);
    resolve(b);
    let g = geo(b, a);
    b.rect = g.card;
    b.pv = g.pv;
    b.mode = g.mode;
}

/// The bindings of the page the builder was opened on (after layoutbuild_open; the editor's): the preview and the
/// solve draw the page's own date, tabs and arrows with them, and Use layout with Date this page gives them back with
/// the date added, never in their place.
pub fn layoutbuild_page_vars(b: &mut LayoutBuild, v: LytVars) {
    b.page_vars = v;
    if b.page_vars.get("date").is_some() {
        b.date = None;
    }
    b.pv_key = (0, 0, 0);
    resolve(b);
}

pub fn layoutbuild_close(b: &mut LayoutBuild) {
    if b.open && !b.finished && b.draft_due && !b.newer {
        lyt_draft_set(Some(&b.doc));
    }
    b.draft_due = false;
    keyboard_close(&mut b.kb);
    b.kb_for = KbFor::None;
    b.open = false;
    b.gesture = Gesture::None;
    canvas_free(&mut b.pv_canvas);
    for (_, c) in b.tiles.iter_mut() {
        canvas_free(c);
    }
    b.tiles.clear();
}

// ---- drawing ----

fn spot(b: &mut LayoutBuild, r: Rect, name: impl Into<String>, act: Act) {
    hits_add(&mut b.hits, r, SPOT, b.spots.len() as i32);
    b.spots.push(Spot { r, name: name.into(), act });
}

fn to_page(b: &LayoutBuild, x: f32, y: f32) -> (i32, i32) {
    let pv = b.pv;
    let fx = (x - pv.x as f32) * b.page_w as f32 / pv.w.max(1) as f32;
    let fy = (y - pv.y as f32) * b.page_h as f32 / pv.h.max(1) as f32;
    (fx.round() as i32, fy.round() as i32)
}
fn sx(b: &LayoutBuild, x: i32) -> i32 {
    b.pv.x + (x as i64 * b.pv.w as i64 / b.page_w.max(1) as i64) as i32
}
fn sy(b: &LayoutBuild, y: i32) -> i32 {
    b.pv.y + (y as i64 * b.pv.h as i64 / b.page_h.max(1) as i64) as i32
}
fn to_screen(b: &LayoutBuild, r: Rect) -> Rect {
    let (x0, y0, x1, y1) = (sx(b, r.x), sy(b, r.y), sx(b, r.x + r.w), sy(b, r.y + r.h));
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}
// 3 mm on the screen, in page px
fn snap_page(b: &LayoutBuild) -> i64 {
    (px(SNAP) as i64 * b.page_w as i64 / b.pv.w.max(1) as i64).max(1)
}

fn preview_key(b: &LayoutBuild) -> (u64, i32, i32) {
    let d = b.date.map_or(0, |d| (d.y as u64) << 16 | (d.m as u64) << 8 | d.d as u64);
    (lyt_key(&b.doc) ^ d.rotate_left(40), b.pv.w, b.pv.h)
}

fn ensure_preview(b: &mut LayoutBuild) {
    let key = preview_key(b);
    if !b.pv_canvas.px.is_empty() && b.pv_key == key {
        return;
    }
    canvas_free(&mut b.pv_canvas);
    if b.pv.w <= 0 || b.pv.h <= 0 || canvas_init(&mut b.pv_canvas, b.pv.w, b.pv.h) != 0 {
        return;
    }
    let v = vars(b);
    if !lyt_preview(&b.doc, &v, b.page_w, b.page_h, b.dpi, &mut b.pv_canvas) {
        canvas_fill(&mut b.pv_canvas, Rect::new(0, 0, b.pv.w, b.pv.h), 255);
    }
    b.pv_key = key;
}

// The preview and its overlay: every region's edge a dashed gray guide, the cramped ones with a hatched corner, the
// selection a heavy black frame with corner ticks (on every cell of a repeat), a divider being dragged, the cut the
// pen is drawing.
fn draw_preview(b: &mut LayoutBuild, a: &mut App) {
    ensure_preview(b);
    let c = &mut a.screen;
    let pv = b.pv;
    if pv.w <= 0 || pv.h <= 0 {
        return;
    }
    if b.pv_canvas.px.is_empty() {
        canvas_fill(c, pv, 255);
    } else {
        canvas_blit(c, &b.pv_canvas, Rect::new(0, 0, pv.w, pv.h), pv.x, pv.y);
    }
    let saved = c.clip;
    canvas_set_clip(c, rect_intersect(pv, saved));
    let dragging = if let Gesture::Drag(d) = &b.gesture { Some(lyt_solve(&d.work, &vars(b), b.page_w, b.page_h, b.dpi)) } else { None };
    let g = dragging.as_ref().unwrap_or(&b.geom);
    let t = px(2.0).max(1);
    for bx in &g.boxes {
        dash_outline(c, to_screen(b, bx.rect), t, 136);
    }
    for bx in &g.boxes {
        let r = to_screen(b, bx.rect);
        if g.cramped.contains(&bx.node) {
            let s = px(40.0).min(r.w / 3).min(r.h / 3);
            for k in 1..=3 {
                let o = (s * k / 3) as f32;
                canvas_line_aa(c, (r.x + r.w) as f32 - o, r.y as f32, (r.x + r.w) as f32, r.y as f32 + o, px(3.0) as f32, 0);
            }
        }
        if b.doc.node(bx.node).is_some_and(is_newer_block) {
            let text = tr("Newer block");
            if font_measure(FontFace::Bold, ui_small_size(), text) + px(16.0) <= r.w && r.h >= px(50.0) {
                font_draw_centered(c, FontFace::Bold, ui_small_size(), r, text, 0);
            }
        }
    }
    let heavy = px(6.0).max(2);
    for bx in g.boxes.iter().filter(|bx| bx.node == b.sel) {
        let r = rect_inflate(to_screen(b, bx.rect), -px(2.0));
        canvas_rect_outline(c, r, heavy, 0);
        let k = px(18.0);
        for (x, y) in [(r.x, r.y), (r.x + r.w, r.y), (r.x, r.y + r.h), (r.x + r.w, r.y + r.h)] {
            canvas_fill(c, Rect::new(x - k / 2, y - k / 2, k, k), 0);
        }
    }
    if let Gesture::Drag(d) = &b.gesture {
        if let Some(dv) = g.dividers.iter().find(|dv| dv.parent == d.parent && dv.index as usize == d.i) {
            let w = px(5.0);
            if dv.axis == LytAxis::Down {
                canvas_fill(c, Rect::new(sx(b, dv.from), sy(b, dv.at) - w / 2, sx(b, dv.to) - sx(b, dv.from), w), 0);
            } else {
                canvas_fill(c, Rect::new(sx(b, dv.at) - w / 2, sy(b, dv.from), w, sy(b, dv.to) - sy(b, dv.from)), 0);
            }
        }
    }
    if let Gesture::Cut(pts) = &b.gesture {
        let t = px(5.0);
        match cut_of(b, pts) {
            Some(cut) => {
                let r = to_screen(b, cut.rect);
                if cut.axis == LytAxis::Down {
                    let y = sy(b, cut.pos);
                    dash_line(c, r.x, y, r.x + r.w, y, t);
                } else {
                    let x = sx(b, cut.pos);
                    dash_line(c, x, r.y, x, r.y + r.h, t);
                }
            }
            None => {
                if let (Some(&(x0, y0)), Some(&(x1, y1))) = (pts.first(), pts.last()) {
                    dash_line(c, sx(b, x0), sy(b, y0), sx(b, x1), sy(b, y1), t);
                }
            }
        }
    }
    c.clip = saved;
    ui_frame(c, rect_inflate(pv, px(3.0)), 0, 0, false, px(3.0));
}

fn draw_name(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    let r = g.name;
    if rect_is_empty(r) || b.newer {
        return;
    }
    let c = &mut a.screen;
    ui_frame(c, r, ui_card_radius(), 255, true, 0);
    ui_frame(c, r, ui_card_radius(), 0, false, px(3.0));
    let s = r.h - px(36.0);
    ui_icon(c, IconKind::Rename, Rect::new(r.x + px(14.0), r.y + (r.h - s) / 2, s, s), 0);
    let tr_ = Rect::new(r.x + px(24.0) + s, r.y, r.w - s - px(40.0), r.h);
    let name = b.doc.name();
    if name.is_empty() {
        font_draw_left(c, FontFace::Regular, ui_small_size(), tr_, tr("Name"), 0);
    } else {
        font_draw_left_name(c, FontFace::Bold, ui_small_size(), tr_, name, 0);
    }
    spot(b, r, "layout.name", Act::Name);
}

fn verb_enabled(b: &LayoutBuild, v: Verb) -> bool {
    let doc = &b.doc;
    let parent = lyt_parent(doc, b.sel);
    match v {
        Verb::Down | Verb::Across => doc.node(b.sel).is_some(),
        Verb::Merge => parent.is_some_and(|(p, _)| doc.node(p).is_some_and(|n| n.axis().is_some() && n.kids.len() > 1)),
        Verb::Remove | Verb::Parent => parent.is_some(),
        Verb::Undo => !b.undo.is_empty(),
        Verb::Redo => !b.redo.is_empty(),
    }
}

// (every verb's label at one size: the smallest any of them needs in its button, so the strip reads as one)
fn draw_verbs(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    let ts = VERBS.iter().enumerate().map(|(i, &v)| ui_button_text_px(g.verbs[i], verb_label(v), ButtonStyle::Plain)).fold(f32::MAX, f32::min);
    for (i, &v) in VERBS.iter().enumerate() {
        let r = g.verbs[i];
        let on = verb_enabled(b, v);
        ui_button_text_at(&mut a.screen, r, verb_label(v), if on { ButtonStyle::Plain } else { ButtonStyle::Disabled }, ts);
        if on {
            spot(b, r, verb_name(v), Act::Verb(v));
        }
    }
}

fn draw_tabs(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    for (i, t) in [Tab::Block, Tab::Region, Tab::Page].into_iter().enumerate() {
        let r = g.tabs[i];
        let st = if b.tab == t { ButtonStyle::Selected } else { ButtonStyle::Plain };
        ui_button(&mut a.screen, r, IconKind::None, tab_label(t), st);
        let name = match t {
            Tab::Block => "layout.tab.block",
            Tab::Region => "layout.tab.region",
            Tab::Page => "layout.tab.page",
        };
        spot(b, r, name, Act::Tab(t));
    }
}

fn draw_look(c: &mut Canvas, r: Rect, look: &Look) {
    match look {
        Look::Label(t) => draw_label(c, r, t),
        Look::Chip { icon, text, on } => draw_chip(c, r, *icon, text, *on, false),
        Look::Step { icon, on } => ui_button(c, r, *icon, "", if *on { ButtonStyle::Plain } else { ButtonStyle::Disabled }),
        Look::Value(t) => font_draw_centered(c, FontFace::Bold, ui_small_size(), r, t, 0),
        Look::Switch { text, on } => {
            draw_label(c, Rect::new(r.x, r.y, r.w - px(210.0), r.h), text);
            ui_switch(c, r, *on);
        }
        Look::Field { text, placeholder } => {
            ui_frame(c, r, ui_card_radius(), 255, true, 0);
            ui_frame(c, r, ui_card_radius(), 0, false, px(3.0));
            let tr_ = Rect::new(r.x + px(20.0), r.y, r.w - px(40.0), r.h);
            if *placeholder {
                font_draw_left(c, FontFace::Regular, ui_small_size(), tr_, text, crate::globalui::GUI_GRAY_DISABLED);
            } else {
                font_draw_left_name(c, FontFace::Regular, ui_small_size(), tr_, text, 0);
            }
        }
        Look::Picker(text) => {
            // (a chip's frame, the value in bold, a chevron at its right: it opens a list)
            draw_chip(c, r, IconKind::None, "", false, false);
            let ch = (r.h - px(28.0)).max(1);
            ui_icon(c, IconKind::Next, Rect::new(r.x + r.w - ch - px(16.0), r.y + (r.h - ch) / 2, ch, ch), 0);
            let tr_ = Rect::new(r.x + px(24.0), r.y, (r.w - ch - px(56.0)).max(0), r.h);
            font_draw_left_name(c, FontFace::Bold, ui_small_size(), tr_, text, 0);
        }
        Look::Note(t) => ui_text(c, FontFace::Regular, ui_small_size(), ui_small_size() * 0.82, r, t, 2, false, 0),
    }
}

fn draw_pager(b: &mut LayoutBuild, a: &mut App, area: Rect, page: i32, pages: i32, name: &str, act: fn(i32) -> Act) {
    if pages <= 1 {
        return;
    }
    let (w, h) = (px(PAGER_W), px(LINE));
    let y = area.y + area.h - h;
    let prev = Rect::new(area.x, y, w, h);
    let next = Rect::new(area.x + px(PAGER_W) + px(160.0), y, w, h);
    let c = &mut a.screen;
    ui_button(c, prev, IconKind::Prev, "", if page > 0 { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    ui_button(c, next, IconKind::Next, "", if page + 1 < pages { ButtonStyle::Plain } else { ButtonStyle::Disabled });
    let count = format!("{}/{}", page + 1, pages);
    font_draw_centered(c, FontFace::Fixed, ui_small_size(), Rect::new(prev.x + w, y, next.x - prev.x - w, h), &count, 0);
    if page > 0 {
        spot(b, prev, format!("{name}.prev"), act(-1));
    }
    if page + 1 < pages {
        spot(b, next, format!("{name}.next"), act(1));
    }
}

fn draw_inspector(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    let list = items(b, b.tab);
    let (pages, _) = paginate(&list, g.insp.w, g.insp.h);
    let n = pages.len() as i32;
    b.insp_page = clampi(b.insp_page, 0, n - 1);
    let unit = px(LINE) + px(LINE_GAP);
    for (k, line) in pages[b.insp_page as usize].iter().enumerate() {
        let y = g.insp.y + k as i32 * unit;
        for ce in line {
            let r = Rect::new(g.insp.x + ce.x, y, ce.w, px(LINE));
            draw_look(&mut a.screen, r, &ce.look);
            if let Some(act) = &ce.act {
                spot(b, r, ce.name.clone(), act.clone());
            }
        }
    }
    let page = b.insp_page;
    draw_pager(b, a, g.insp, page, n, "layout.insp", Act::InspPage);
}

// ---- the paper grid ----

fn paper_kinds(b: &LayoutBuild) -> Vec<PaperKind> {
    let mut v: Vec<PaperKind> = (0..PICKER_PAPERS).map(paper_at).collect();
    for k in [PAPER_GRAND, PAPER_BASS4, PAPER_BASS5] {
        if !v.contains(&k) {
            v.push(k);
        }
    }
    if paper_is_custom(b.music) && paper_is_known(b.music) {
        v.push(b.music);
    }
    v
}

fn paper_kind_name(k: PaperKind) -> String {
    if paper_is_custom(k) {
        "layout.paper.custom".to_string()
    } else {
        format!("layout.paper.{}", k.0)
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct TileGrid {
    area: Rect,
    cols: i32,
    rows: i32,
    tw: i32,
    th: i32,
    gap: i32,
    x0: i32,
}
impl TileGrid {
    fn per(&self) -> i32 {
        (self.cols * self.rows).max(1)
    }
    fn tile(&self, k: i32) -> Rect {
        let (c, r) = (k % self.cols, k / self.cols);
        let cell_h = self.th + px(TILE_LABEL);
        let rgap = if self.rows > 1 { ((self.area.h - self.rows * cell_h) / (self.rows - 1)).clamp(px(16.0), px(60.0)) } else { 0 };
        Rect::new(self.x0 + c * (self.tw + self.gap), self.area.y + r * (cell_h + rgap), self.tw, self.th)
    }
}

// Tiles at the page's aspect, each with its label under it, in `area`.
fn tile_grid(b: &LayoutBuild, area: Rect) -> TileGrid {
    let lab = px(TILE_LABEL);
    let g0 = px(30.0);
    let cols = ((area.w + g0) / (px(TILE_MIN) + g0)).clamp(1, 8);
    let mut tw = ((area.w - (cols - 1) * g0) / cols).min(px(TILE_MAX)).max(1);
    let mut th = (tw as i64 * b.page_h as i64 / b.page_w.max(1) as i64) as i32;
    if th + lab > area.h {
        th = (area.h - lab).max(1);
        tw = (th as i64 * b.page_w as i64 / b.page_h.max(1) as i64) as i32;
    }
    let rows = ((area.h + px(16.0)) / (th + lab + px(16.0))).max(1);
    let gap = paper_label_gap(cols, tw, area.w);
    let total = cols * tw + (cols - 1) * gap;
    TileGrid { area, cols, rows, tw, th, gap, x0: area.x + (area.w - total).max(0) / 2 }
}

fn tile_canvas(tiles: &mut Vec<(u64, Canvas)>, key: u64, make: impl FnOnce(&mut Canvas)) -> Option<&Canvas> {
    if let Some(i) = tiles.iter().position(|(k, _)| *k == key) {
        return Some(&tiles[i].1);
    }
    let mut cv = Canvas::default();
    make(&mut cv);
    if cv.px.is_empty() {
        return None;
    }
    if tiles.len() >= 64 {
        let (_, mut old) = tiles.remove(0);
        canvas_free(&mut old);
    }
    tiles.push((key, cv));
    tiles.last().map(|t| &t.1)
}

fn paper_miniature(cv: &mut Canvas, k: PaperKind, pw: i32, ph: i32, dpi: f32, tw: i32, th: i32) {
    // (a third of the page, its lines kept as it is made smaller: as the pickers' previews are)
    let (fw, fh) = ((pw / 3).max(1), (ph / 3).max(1));
    let mut full = Canvas::default();
    if canvas_init(&mut full, fw, fh) != 0 {
        return;
    }
    paper_render(&mut full, k, Rect::new(0, 0, fw, fh), dpi / 3.0);
    if canvas_init(cv, tw, th) == 0 {
        canvas_downsample_keep_lines(cv, &full, 0.6);
    }
    canvas_free(&mut full);
}

fn strip_back(b: &mut LayoutBuild, a: &mut App, area: Rect, name: &str) {
    let h = px(LINE);
    let w = ui_button_need_w(h, IconKind::None, tr("Back"), ButtonStyle::Plain).max(px(200.0));
    let r = Rect::new(area.x + area.w - w, area.y + area.h - h, w, h);
    ui_button(&mut a.screen, r, IconKind::None, tr("Back"), ButtonStyle::Plain);
    spot(b, r, name.to_string(), Act::SubBack);
}

fn draw_papers(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    let strip = px(LINE) + px(LINE_GAP);
    let area = Rect::new(g.insp.x, g.insp.y, g.insp.w, g.insp.h - strip);
    let tg = tile_grid(b, area);
    let kinds = paper_kinds(b);
    let per = tg.per();
    let pages = (kinds.len() as i32 + per - 1) / per;
    b.sub_page = clampi(b.sub_page, 0, pages - 1);
    let (node, key) = b.sub_target;
    let cur = PaperKind(lyt_param(&b.doc, node, key).parse::<u32>().unwrap_or(PAPER_BLANK.0));
    let (pw, ph, dpi) = (b.page_w, b.page_h, b.dpi);
    for k in 0..per {
        let i = (b.sub_page * per + k) as usize;
        let Some(&kind) = kinds.get(i) else { break };
        let t = tg.tile(k);
        let key = (kind.0 as u64) << 32 | (t.w as u64) << 16 | t.h as u64;
        let c = &mut a.screen;
        canvas_fill(c, t, 255);
        if let Some(cv) = tile_canvas(&mut b.tiles, key, |cv| paper_miniature(cv, kind, pw, ph, dpi, t.w, t.h)) {
            canvas_blit(c, cv, Rect::new(0, 0, t.w, t.h), t.x, t.y);
        }
        let selected = kind == cur;
        ui_frame(c, t, 0, 0, false, if selected { px(7.0) } else { px(2.0) });
        let label = if paper_is_custom(kind) { your_music().to_string() } else { paper_label(kind).to_string() };
        paper_tile_label(c, t, tg.gap, &label, selected);
        let hit = Rect::new(t.x, t.y, t.w, t.h + px(TILE_LABEL));
        spot(b, hit, paper_kind_name(kind), Act::PickPaper(kind.0));
    }
    let strip_r = Rect::new(g.insp.x, g.insp.y + g.insp.h - px(LINE), g.insp.w, px(LINE));
    let page = b.sub_page;
    draw_pager(b, a, strip_r, page, pages, "layout.paper", Act::SubPage);
    strip_back(b, a, strip_r, "layout.paper.back");
}

// ---- Start from... and Layout...: presets and My layouts ----

fn presets_in_order() -> Vec<&'static LytPreset> {
    let all = lyt_presets();
    all.iter().filter(|p| p.planner.is_none()).chain(all.iter().filter(|p| p.planner.is_some())).collect()
}

fn bad_reason(e: LytErr) -> &'static str {
    match e {
        // TRANSLATORS: on a crossed-out tile of the Custom layout sheet's My layouts: a layout file this Grimoire
        // cannot read because a newer Grimoire made it (about 190 px at 31 px, up to three lines).
        LytErr::Newer | LytErr::Major(_) => tr("Made by a newer Grimoire"),
        // TRANSLATORS: on a crossed-out tile of the Custom layout sheet's My layouts: a layout file that does not read
        // (about 190 px at 31 px).
        _ => tr("Damaged"),
    }
}

fn chooser_count(b: &LayoutBuild) -> usize {
    if b.sub_mine {
        b.lib.len()
    } else {
        presets_in_order().len()
    }
}

fn chooser_doc(b: &LayoutBuild, i: usize) -> Option<LytDoc> {
    if b.sub_mine {
        let e = b.lib.get(i)?;
        if e.bad.is_some() {
            return None;
        }
        lyt_library_read(&e.file).ok()
    } else {
        lyt_preset(presets_in_order().get(i)?.id)
    }
}

// The chooser's buttons along its top, in one line or two: Presets, My layouts, and in My layouts Edit (Done in
// Edit), with Rename and Delete in Edit.
fn chooser_buttons(b: &LayoutBuild) -> Vec<(&'static str, Act, String, ButtonStyle)> {
    let mut v = vec![
        // TRANSLATORS: the two lists of the Custom layout sheet's Start from... (tabs of about 300 px at 44 px): the
        // layouts Grimoire comes with, and the ones saved with Save...
        (tr("Presets"), Act::SubMine(false), "layout.sub.presets".to_string(), if b.sub_mine { ButtonStyle::Plain } else { ButtonStyle::Selected }),
        (tr("My layouts"), Act::SubMine(true), "layout.sub.mine".to_string(), if b.sub_mine { ButtonStyle::Selected } else { ButtonStyle::Plain }),
    ];
    if b.sub_mine && !b.lib.is_empty() {
        v.push((if b.sub_edit { tr("Done") } else { tr("Edit") }, Act::SubEdit, "layout.sub.edit".to_string(), ButtonStyle::Plain));
        if b.sub_edit {
            let st = if b.sub_chosen.is_some() { ButtonStyle::Plain } else { ButtonStyle::Disabled };
            v.push((tr("Rename"), Act::SubRename, "layout.sub.rename".to_string(), st));
            v.push((tr("Delete"), Act::SubDelete, "layout.sub.delete".to_string(), st));
        }
    }
    v
}

fn draw_chooser(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    let band = g.band;
    let h = px(LINE);
    let gap = px(GAP);
    // the buttons, wrapped to a second line where they do not fit one
    let (mut x, mut y) = (band.x, band.y);
    for (label, act, name, st) in chooser_buttons(b) {
        let w = ui_button_need_w(h, IconKind::None, label, st).max(px(200.0)).min(band.w);
        if x > band.x && x + w > band.x + band.w {
            x = band.x;
            y += h + gap;
        }
        let r = Rect::new(x, y, w, h);
        ui_button(&mut a.screen, r, IconKind::None, label, st);
        if st != ButtonStyle::Disabled {
            spot(b, r, name, act);
        }
        x += w + gap;
    }
    let top = y + h + gap;
    let strip_r = Rect::new(band.x, band.y + band.h - h, band.w, h);
    let area = Rect::new(band.x, top, band.w, (strip_r.y - px(LINE_GAP) - top).max(1));
    let n = chooser_count(b);
    if n == 0 {
        if b.sub_mine {
            // TRANSLATORS: the Custom layout sheet's My layouts with nothing saved yet (one line of about 1000 px at
            // 44 px, or two).
            let text = tr("No saved layouts yet");
            ui_text(&mut a.screen, FontFace::Regular, ui_text_size(), ui_small_size(), area, text, 2, true, 0);
        }
    } else {
        let tg = tile_grid(b, area);
        let per = tg.per();
        let pages = (n as i32 + per - 1) / per;
        b.sub_page = clampi(b.sub_page, 0, pages - 1);
        let (pw, ph, dpi) = (b.page_w, b.page_h, b.dpi);
        let v = vars(b);
        for k in 0..per {
            let i = (b.sub_page * per + k) as usize;
            if i >= n {
                break;
            }
            let t = tg.tile(k);
            let (label, bad, name) = if b.sub_mine {
                let e = &b.lib[i];
                (e.name.clone(), e.bad, format!("layout.mine.{}", i + 1))
            } else {
                let p = presets_in_order()[i];
                (c_("layout preset", p.label).to_string(), None, format!("layout.preset.{}", p.id))
            };
            let key = (b.sub_mine as u64) << 63 | (i as u64) << 32 | (t.w as u64) << 16 | t.h as u64;
            canvas_fill(&mut a.screen, t, 255);
            if bad.is_none() {
                let doc = chooser_doc(b, i);
                if let Some(cv) = tile_canvas(&mut b.tiles, key, |cv| {
                    if let Some(d) = doc {
                        if canvas_init(cv, t.w, t.h) == 0 && !lyt_preview(&d, &v, pw, ph, dpi, cv) {
                            canvas_fill(cv, Rect::new(0, 0, t.w, t.h), 255);
                        }
                    }
                }) {
                    canvas_blit(&mut a.screen, cv, Rect::new(0, 0, t.w, t.h), t.x, t.y);
                }
            }
            let chosen = b.sub_edit && b.sub_chosen == Some(i);
            let c = &mut a.screen;
            ui_frame(c, t, 0, 0, false, if chosen { px(7.0) } else { px(2.0) });
            if let Some(e) = bad {
                canvas_slash(c, rect_inflate(t, -px(10.0)), px(4.0));
                let r = rect_inflate(t, -px(16.0));
                ui_text(c, FontFace::Bold, ui_small_size() * 0.9, ui_small_size() * 0.8, r, bad_reason(e), 3, true, 0);
            }
            if b.sub_mine {
                let lr = Rect::new(t.x - tg.gap / 2 + px(8.0), t.y + t.h + px(8.0), t.w + tg.gap - px(16.0), px(80.0));
                font_draw_wrapped_name(c, if chosen { FontFace::Bold } else { FontFace::Regular }, ui_small_size() * 0.9, lr, &label, 2, 0);
            } else {
                paper_tile_label(c, t, tg.gap, &label, false);
            }
            spot(b, Rect::new(t.x, t.y, t.w, t.h + px(TILE_LABEL)), name, Act::SubTile(i));
        }
        let page = b.sub_page;
        draw_pager(b, a, strip_r, page, pages, "layout.sub", Act::SubPage);
    }
    strip_back(b, a, strip_r, "layout.sub.back");
}

// ---- the question card ----

fn ask_card(g: &Geo, lines: i32, buttons: i32, stacked: bool) -> (Rect, Rect) {
    let card = g.card;
    let w = px(1100.0).min(card.w - px(80.0));
    let line = px(62.0);
    let bh = px(BAR_H);
    let gap = px(GAP);
    let inset = if gothic() { px(44.0) } else { px(36.0) };
    let bts = if stacked { buttons * bh + (buttons - 1) * gap } else { bh };
    let h = 2 * inset + lines * line + px(30.0) + bts;
    let q = Rect::new(card.x + (card.w - w) / 2, card.y + (card.h - h) / 2, w, h);
    (q, rect_inflate(q, -inset))
}

fn draw_ask(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    let gap = px(GAP);
    let bh = px(BAR_H);
    let line = px(62.0);
    match b.ask {
        Ask::None => {}
        Ask::Discard | Ask::Delete => {
            let text = if b.ask == Ask::Discard {
                // TRANSLATORS: the question before the Custom layout sheet closes with changes not used or saved (up to
                // two lines of about 1000 px at 44 px).
                tr("Discard this layout?").to_string()
            } else {
                let name = b.sub_chosen.and_then(|i| b.lib.get(i)).map_or(String::new(), |e| e.name.clone());
                cformat!(tr("Delete \"%s\"?"), name.as_str())
            };
            let (q, in_) = ask_card(g, 2, 2, false);
            let c = &mut a.screen;
            ui_sheet(c, q, "");
            let tr_ = Rect::new(in_.x, in_.y, in_.w, 2 * line);
            let lines = clampi(font_wrap_lines(FontFace::Bold, ui_text_size(), &text, tr_.w, None), 1, 2);
            let ty = tr_.y + (tr_.h - lines * line) / 2;
            if b.ask == Ask::Delete {
                font_draw_wrapped_name(c, FontFace::Bold, ui_text_size(), Rect::new(tr_.x, ty, tr_.w, lines * line), &text, 2, 0);
            } else {
                font_draw_wrapped(c, FontFace::Bold, ui_text_size(), Rect::new(tr_.x, ty, tr_.w, lines * line), &text, 2, line, true, 0);
            }
            let bw = (in_.w - gap) / 2;
            let by = in_.y + in_.h - bh;
            let no = Rect::new(in_.x, by, bw, bh);
            let yes = Rect::new(in_.x + in_.w - bw, by, bw, bh);
            let (nl, yl) = if b.ask == Ask::Discard {
                // TRANSLATORS: the answers to "Discard this layout?" (buttons of about 480 px at 44 px): stay on the
                // sheet; close it, the changes gone.
                (tr("Keep editing"), tr("Discard"))
            } else {
                (tr("Keep it"), tr("Delete"))
            };
            ui_button(c, no, IconKind::None, nl, ButtonStyle::Plain);
            ui_button(c, yes, IconKind::None, yl, ButtonStyle::Primary);
            spot(b, no, "layout.ask.no", Act::AskNo);
            spot(b, yes, "layout.ask.yes", Act::AskYes);
        }
        Ask::Apply => {
            let n = b.others + 1;
            // TRANSLATORS: Use layout in the editor when other pages of the notebook have the layout this page had: the
            // first answer changes this page only, the second every page with it (%d, from 2, counts them; a button of
            // about 1000 px at 44 px, or two lines at 34 px). The line under it says it is for good.
            let all = cformat!(ng_("All %d page with this layout", "All %d pages with this layout", n as i64), n);
            // TRANSLATORS: under "All %d pages with this layout" (one line of about 1000 px at 34 px, or two).
            let note = tr("This can't be undone.");
            let (q, in_) = ask_card(g, 1, 3, true);
            let c = &mut a.screen;
            ui_sheet(c, q, "");
            let mut y = in_.y;
            let one = Rect::new(in_.x, y, in_.w, bh);
            // TRANSLATORS: the first answer to Use layout when other pages have the layout too (about 1000 px at 44 px).
            ui_button(c, one, IconKind::None, tr("This page"), ButtonStyle::Primary);
            y += bh + gap;
            let every = Rect::new(in_.x, y, in_.w, bh);
            ui_button(c, every, IconKind::None, &all, ButtonStyle::Plain);
            y += bh;
            ui_text(c, FontFace::Regular, ui_small_size(), ui_small_size() * 0.82, Rect::new(in_.x, y, in_.w, line + px(30.0)), note, 2, true, 0);
            let cancel = Rect::new(in_.x, in_.y + in_.h - bh, in_.w, bh);
            ui_button(c, cancel, IconKind::None, tr("Cancel"), ButtonStyle::Plain);
            spot(b, one, "layout.apply.page", Act::ApplyPage);
            spot(b, every, "layout.apply.all", Act::ApplyAll);
            spot(b, cancel, "layout.ask.no", Act::AskNo);
        }
        Ask::Save => {
            let (q, in_) = ask_card(g, 0, 3, true);
            let c = &mut a.screen;
            ui_sheet(c, q, "");
            let over = Rect::new(in_.x, in_.y, in_.w, bh);
            let new = Rect::new(in_.x, in_.y + bh + gap, in_.w, bh);
            let cancel = Rect::new(in_.x, in_.y + in_.h - bh, in_.w, bh);
            ui_button(c, over, IconKind::None, tr("Save"), ButtonStyle::Primary);
            // TRANSLATORS: the second answer to Save... on a layout opened from My layouts (a button of about 1000 px
            // at 44 px): keep the changes as another saved layout, named next on the keyboard (the first, Save, keeps
            // them in the one it came from).
            ui_button(c, new, IconKind::None, tr("Save as new..."), ButtonStyle::Plain);
            ui_button(c, cancel, IconKind::None, tr("Cancel"), ButtonStyle::Plain);
            spot(b, over, "layout.save.over", Act::SaveOver);
            spot(b, new, "layout.save.new", Act::SaveNew);
            spot(b, cancel, "layout.ask.no", Act::AskNo);
        }
    }
}

// ---- the keyboard and its tokens ----

const TOKENS: [(&str, &str); 6] = [("date", "{date}"), ("weekday", "{weekday}"), ("d", "{d}"), ("month", "{month}"), ("year", "{year}"), ("week", "{week}")];

fn token_label(k: &str) -> &'static str {
    match k {
        // TRANSLATORS: chips over the keyboard while a Custom layout heading's or caption's text is typed: each puts
        // a token in the text that prints the page's date, its weekday, its day of the month, its month, its year or
        // its week number (about 200 px at 34 px in bold, two lines at most).
        "date" => c_("layout token", "Date"),
        "weekday" => c_("layout token", "Weekday"),
        "d" => c_("layout token", "Day"),
        "month" => c_("layout token", "Month"),
        "year" => c_("layout token", "Year"),
        _ => c_("layout token", "Week"),
    }
}

// What the pen and a finger do on the preview, where the wide sheet has room for all of it under the verbs (left out
// where it does not fit whole: the verbs do the same).
fn draw_hint(a: &mut App, r: Rect) {
    // TRANSLATORS: the Custom layout sheet's note under its verbs, on a large screen only (up to five lines of about
    // 950 px at 34 px): the gestures on the page's preview. A region is one part of the page; a hold selects the
    // region holding the one under it.
    let text = tr("Draw a line across a region with the pen to split it there. Drag a line between regions to resize them. Hold a region to select the one around it.");
    let size = ui_small_size();
    if r.w <= 0 || r.h <= 0 {
        return;
    }
    let lh = font_ascent(FontFace::Regular, size) + font_descent(FontFace::Regular, size);
    let lines = font_wrap_lines(FontFace::Regular, size, text, r.w, None);
    if !(1..=5).contains(&lines) || lines * lh > r.h {
        return;
    }
    ui_text(&mut a.screen, FontFace::Regular, size, size, Rect::new(r.x, r.y, r.w, lines * lh), text, lines, false, 80);
}

fn draw_tokens(b: &mut LayoutBuild, a: &mut App, g: &Geo) {
    if !matches!(b.kb_for, KbFor::Text(..)) {
        return;
    }
    let inner = ui_sheet_inner(g.card, true);
    let h = px(LINE);
    let y = b.kb.area.y - h - px(GAP);
    if y < inner.y {
        return;
    }
    let row = Rect::new(inner.x, y, inner.w, h);
    // white from over the chips down to the keyboard, so nothing of the sheet shows between them
    let top = y - px(8.0);
    canvas_fill(&mut a.screen, Rect::new(inner.x - px(8.0), top, inner.w + px(16.0), b.kb.area.y - top), 255);
    for (i, r) in grid_rects(row, 6, 1, px(CHIP_GAP)).into_iter().enumerate() {
        let (k, _) = TOKENS[i];
        draw_chip(&mut a.screen, r, IconKind::None, token_label(k), false, false);
        spot(b, r, format!("layout.token.{k}"), Act::Token(TOKENS[i].1));
    }
}

fn kb_title(b: &LayoutBuild, f: KbFor) -> &'static str {
    match f {
        KbFor::Text(node, key) => b.doc.node(node).and_then(|n| lyt_param_def(&n.word, key)).map_or(c_("keyboard", "Name"), |d| c_("layout param", d.label)),
        _ => c_("keyboard", "Name"),
    }
}

fn kb_open(b: &mut LayoutBuild, a: &mut App, f: KbFor, initial: &str, dirty: &mut Rect) -> LytBuildResult {
    let title = kb_title(b, f);
    keyboard_open(&mut b.kb, title, initial.as_bytes());
    b.kb.area = keyboard_modal_rect(Rect::new(0, 0, a.w, a.h));
    b.kb_for = f;
    b.on_kb = false;
    b.tok_down = None;
    layoutbuild_draw(b, a);
    *dirty = rect_union(b.rect, b.kb.area);
    LytBuildResult::Redraw
}

fn kb_close(b: &mut LayoutBuild, a: &mut App, dirty: &mut Rect) -> LytBuildResult {
    let area = b.kb.area;
    keyboard_close(&mut b.kb);
    b.kb_for = KbFor::None;
    b.on_kb = false;
    b.tok_down = None;
    layoutbuild_draw(b, a);
    *dirty = rect_union(b.rect, area);
    LytBuildResult::Redraw
}

// text from the keyboard as a layout keeps it: at most LYT_TEXT_MAX bytes, cut between two characters, no controls
fn clean_text(t: &str) -> String {
    let mut out = String::new();
    for ch in t.chars().filter(|c| !c.is_control()) {
        if out.len() + ch.len_utf8() > LYT_TEXT_MAX {
            break;
        }
        out.push(ch);
    }
    out
}

fn save_error(e: LytSaveErr) -> &'static str {
    match e {
        // TRANSLATORS: toasts of the Custom layout sheet's Save... and of renaming a saved layout (one line of about
        // 1700 px at 44 px in bold, or two): the file could not be written; the name is a saved layout's already; the
        // name has no letter or number a file can be named with.
        LytSaveErr::Full | LytSaveErr::Write => tr("Couldn't save layout (storage full?)"),
        LytSaveErr::Exists => tr("A layout has that name"),
        LytSaveErr::Name => tr("Use letters and numbers"),
    }
}

fn kb_done(b: &mut LayoutBuild, a: &mut App, dirty: &mut Rect) -> LytBuildResult {
    let typed = clean_text(b.kb.text.as_str());
    match b.kb_for {
        KbFor::None => {}
        KbFor::Name => {
            let mut d = b.doc.clone();
            d.set_head("name", typed.trim());
            commit(b, d);
        }
        KbFor::Text(node, key) => {
            let mut d = b.doc.clone();
            if let Some(n) = d.node_mut(node) {
                n.set_param(key, &typed);
            }
            commit(b, d);
        }
        KbFor::Save => {
            let name = typed.trim().to_string();
            if name.is_empty() {
                return kb_refused(b, a, save_error(LytSaveErr::Name), dirty);
            }
            match save_layout(b, a, &name, None) {
                Err(e @ (LytSaveErr::Name | LytSaveErr::Exists)) => return kb_refused(b, a, save_error(e), dirty),
                Err(e) => app_toast(a, save_error(e), 3000),
                Ok(()) => {}
            }
        }
        KbFor::Rename => {
            let name = typed.trim().to_string();
            if let Some(e) = b.sub_chosen.and_then(|i| b.lib.get(i)).cloned() {
                if name != e.name {
                    match lyt_library_rename(&e.file, &name) {
                        Ok(file) => {
                            if b.from.as_ref().is_some_and(|(f, _)| *f == e.file) {
                                b.from = Some((file, name));
                            }
                            reload_lib(b);
                        }
                        Err(e @ (LytSaveErr::Name | LytSaveErr::Exists)) => return kb_refused(b, a, save_error(e), dirty),
                        Err(e) => app_toast(a, save_error(e), 3000),
                    }
                }
            }
        }
    }
    kb_close(b, a, dirty)
}

// The layout written to My layouts under name (over the file replace names, else as a new one); from then on it is the
// saved layout the sheet edits.
fn save_layout(b: &mut LayoutBuild, a: &mut App, name: &str, replace: Option<&str>) -> Result<(), LytSaveErr> {
    let mut d = b.doc.clone();
    d.set_head("name", name);
    let file = lyt_library_save(&d, name, replace)?;
    commit(b, d);
    b.from = Some((file, name.to_string()));
    // TRANSLATORS: a toast: Save... on the Custom layout sheet kept the layout (one line of about 1700 px at 44 px in
    // bold).
    app_toast(a, tr("Saved to My layouts"), 2500);
    Ok(())
}

// A name refused for itself: the toast says why and the keyboard stays up with it, to be changed.
fn kb_refused(b: &mut LayoutBuild, a: &mut App, msg: &str, dirty: &mut Rect) -> LytBuildResult {
    b.kb.open = true;
    layoutbuild_draw(b, a);
    *dirty = b.kb.area;
    app_toast(a, msg, 3000);
    LytBuildResult::Redraw
}

fn reload_lib(b: &mut LayoutBuild) {
    b.lib = lyt_library_list();
    b.sub_chosen = None;
    b.tiles.retain(|(k, _)| k >> 63 == 0);
}

pub fn layoutbuild_draw(b: &mut LayoutBuild, a: &mut App) -> Rect {
    hits_clear(&mut b.hits);
    b.spots.clear();
    if !b.open {
        return RECT_EMPTY;
    }
    let g = geo(b, a);
    b.rect = g.card;
    b.pv = g.pv;
    b.mode = g.mode;
    // TRANSLATORS: the title of the sheet that composes a page from regions (each a paper, a heading, a checklist,
    // a calendar...), opened from the Custom layout tile of the paper pickers.
    ui_sheet(&mut a.screen, b.rect, tr("Custom layout"));
    draw_name(b, a, &g);
    if b.newer {
        // TRANSLATORS: the Custom layout sheet on a layout a newer Grimoire made, which this one cannot change (two
        // lines at most of about 1200 px at 44 px); under it only Cancel and Start over.
        let text = tr("Made by a newer Grimoire");
        ui_text(&mut a.screen, FontFace::Bold, ui_text_size(), ui_small_size(), g.band, text, 2, true, 0);
    } else if matches!(b.sub, Sub::Start | Sub::Graft) {
        draw_chooser(b, a, &g);
    } else {
        draw_preview(b, a);
        spot(b, g.pv, "layout.preview", Act::Preview);
        draw_verbs(b, a, &g);
        draw_hint(a, g.hint);
        draw_tabs(b, a, &g);
        if b.sub == Sub::Paper {
            draw_papers(b, a, &g);
        } else {
            draw_inspector(b, a, &g);
        }
    }
    for (r, k) in g.bar.clone() {
        ui_button(&mut a.screen, r, IconKind::None, bar_label(k), bar_style(k));
        let name = match k {
            Bar::Start => "layout.start",
            Bar::Planner => "layout.planner",
            Bar::Save => "layout.save",
            Bar::Cancel => "layout.cancel",
            Bar::Use => "layout.done",
            Bar::StartOver => "layout.startover",
        };
        spot(b, r, name, Act::Bar(k));
    }
    if b.ask != Ask::None {
        hits_clear(&mut b.hits);
        b.spots.clear();
        draw_ask(b, a, &g);
    }
    if b.kb.open {
        hits_clear(&mut b.hits);
        b.spots.clear();
        let screen = Rect::new(0, 0, a.w, a.h);
        b.kb.area = keyboard_modal_rect(screen);
        draw_tokens(b, a, &g);
        keyboard_draw(&mut b.kb, &mut a.screen, screen);
        a.toast_floor = b.kb.area.y;
    }
    b.rect
}

// ---- edits ----

fn first_box(g: &LytGeom, node: u16) -> Option<&LytBox> {
    g.boxes.iter().find(|bx| bx.node == node)
}

// The deepest box holding (x, y) (a repeat's cells each have theirs).
fn box_at(g: &LytGeom, x: i32, y: i32) -> Option<LytBox> {
    let mut best: Option<&LytBox> = None;
    for bx in &g.boxes {
        if rect_contains(bx.rect, x, y) && best.is_none_or(|c| bx.depth >= c.depth) {
            best = Some(bx);
        }
    }
    best.copied()
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}
fn reduce(sizes: &mut [LytSize]) {
    let g = sizes.iter().filter_map(|s| if let LytSize::Share(w) = *s { Some(w as u64) } else { None }).fold(0, gcd);
    if g > 1 {
        for s in sizes.iter_mut() {
            if let LytSize::Share(w) = s {
                *w = (*w as u64 / g) as u32;
            }
        }
    }
}

// After a cut snapped to k/n: the two parts exactly k : n - k of what the region had (1/3 gives *1 | *2).
fn exact_split(d: &mut LytDoc, node: u16, k: i64, n: i64, before: Option<(u16, Vec<LytSize>)>) {
    let Some((p, i)) = lyt_parent(d, node) else { return };
    let Some(pn) = d.node(p) else { return };
    if pn.kids.get(i + 1).is_none() {
        return;
    }
    let mut sizes: Vec<LytSize>;
    match before.filter(|(bp, _)| *bp == p) {
        None => sizes = vec![LytSize::Share(k as u32), LytSize::Share((n - k) as u32)],
        Some((_, old)) => {
            if old.len() + 1 != pn.kids.len() {
                return;
            }
            let any_share = old.iter().any(|s| matches!(s, LytSize::Share(_)));
            let w = match old[i] {
                LytSize::Share(w) => w as i64,
                LytSize::Auto if !any_share => 1,
                _ => return,
            };
            sizes = Vec::new();
            for (j, s) in old.iter().enumerate() {
                let s = match *s {
                    LytSize::Auto if !any_share => LytSize::Share(1),
                    s => s,
                };
                if j == i {
                    sizes.push(LytSize::Share((w * k) as u32));
                    sizes.push(LytSize::Share((w * (n - k)) as u32));
                } else if let LytSize::Share(v) = s {
                    sizes.push(LytSize::Share((v as i64 * n) as u32));
                } else {
                    sizes.push(s);
                }
            }
            if sizes.iter().any(|s| matches!(*s, LytSize::Share(v) if v == 0 || v > LYT_SHARE_MAX)) {
                return;
            }
        }
    }
    reduce(&mut sizes);
    lyt_set_sizes(d, p, &sizes);
}

#[derive(Clone, Copy, Debug)]
struct Cut {
    node: u16,
    rect: Rect,
    axis: LytAxis,
    /// where the cut is, page px (y for Down, x for Across)
    pos: i32,
    at: u32,
    frac: Option<(i64, i64)>,
}

// The cut a pen stroke makes, if it makes one: across a region over at least CUT_PCT of it, mostly horizontal (a Down
// split at its mean y) or mostly vertical (an Across split at its mean x), snapped to a quarter, a third or a half
// within SNAP on the screen, else to a whole mm.
fn cut_of(b: &LayoutBuild, pts: &[(i32, i32)]) -> Option<Cut> {
    if pts.len() < 2 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let (mut mx, mut my) = (0i64, 0i64);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
        mx += x as i64;
        my += y as i64;
    }
    let n = pts.len() as i64;
    let (mx, my) = ((mx / n) as i32, (my / n) as i32);
    let (dx, dy) = ((x1 - x0) as i64, (y1 - y0) as i64);
    let horiz = dx >= dy;
    let (cx, cy) = if horiz { ((x0 + x1) / 2, my) } else { (mx, (y0 + y1) / 2) };
    let bx = box_at(&b.geom, cx, cy)?;
    let n_ = b.doc.node(bx.node)?;
    if n_.is_container() || is_newer_block(n_) {
        return None;
    }
    let r = bx.rect;
    let (run, across) = if horiz { (dx, r.w as i64) } else { (dy, r.h as i64) };
    if across <= 0 || run * 100 < across * CUT_PCT {
        return None;
    }
    let (start, len, mean) = if horiz { (r.y, r.h as i64, my) } else { (r.x, r.w as i64, mx) };
    if len < 2 {
        return None;
    }
    let off = ((mean - start) as i64).clamp(1, len - 1);
    let snap = snap_page(b);
    let mut best: Option<(i64, (i64, i64))> = None;
    for (k, q) in SNAPS {
        let at = len * k / q;
        let dist = (off - at).abs();
        if dist <= snap && best.is_none_or(|(d, _)| dist < d) {
            best = Some((dist, (k, q)));
        }
    }
    let axis = if horiz { LytAxis::Down } else { LytAxis::Across };
    if let Some((_, (k, q))) = best {
        let at = ((10_000 * k + q / 2) / q) as u32;
        return Some(Cut { node: bx.node, rect: r, axis, pos: start + (len * k / q) as i32, at, frac: Some((k, q)) });
    }
    // a whole mm from the region's start
    let off_hmm = (px_hmm(off, b.dpi) + 50) / 100 * 100;
    let len_hmm = px_hmm(len, b.dpi).max(1);
    let at = ((off_hmm * 10_000 + len_hmm / 2) / len_hmm).clamp(1, 9_999) as u32;
    let pos = start + lyt_mm_px(off_hmm, b.dpi);
    Some(Cut { node: bx.node, rect: r, axis, pos, at, frac: None })
}

fn do_cut(b: &mut LayoutBuild, cut: Cut) -> bool {
    let mut d = b.doc.clone();
    let before = lyt_parent(&d, cut.node).and_then(|(p, _)| {
        let pn = d.node(p)?;
        (pn.axis() == Some(cut.axis)).then(|| (p, if pn.sizes.len() == pn.kids.len() { pn.sizes.clone() } else { vec![LytSize::Auto; pn.kids.len()] }))
    });
    if lyt_split(&mut d, cut.node, cut.axis, cut.at).is_none() {
        return false;
    }
    if let Some((k, q)) = cut.frac {
        exact_split(&mut d, cut.node, k, q, before);
    }
    let ok = commit(b, d);
    if ok {
        select(b, cut.node);
    }
    ok
}

// The least size of a region and what it holds, hundredths of a mm: its block's comfortable minimum (a block whose
// minimum is oriented, three times longer one way, takes its short side both ways), splits adding up along their axis,
// a repeat its template's times its columns and rows, each with its padding and caption.
fn min_hmm(doc: &LytDoc, id: u16, depth: usize) -> (u32, u32) {
    let Some(n) = doc.node(id) else { return (0, 0) };
    if depth > LYT_DEPTH_MAX {
        return (0, 0);
    }
    let pad = 2 * lyt_param(doc, id, "pad").parse::<u32>().unwrap_or(0);
    let cap = if lyt_param(doc, id, "caption").is_empty() { 0 } else { 600 };
    let (w, h) = match n.word.as_str() {
        "down" | "across" => {
            let gap = lyt_param(doc, id, "gap").parse::<u32>().unwrap_or(0) * n.kids.len().saturating_sub(1) as u32;
            let kids: Vec<(u32, u32)> = n.kids.iter().map(|&k| min_hmm(doc, k, depth + 1)).collect();
            if n.word == "down" {
                (kids.iter().map(|k| k.0).max().unwrap_or(0), kids.iter().map(|k| k.1).sum::<u32>() + gap)
            } else {
                (kids.iter().map(|k| k.0).sum::<u32>() + gap, kids.iter().map(|k| k.1).max().unwrap_or(0))
            }
        }
        "repeat" => {
            let (tw, th) = n.kids.first().map_or((0, 0), |&k| min_hmm(doc, k, depth + 1));
            let count = lyt_param(doc, id, "count").parse::<u32>().unwrap_or(1).max(1);
            let cols = lyt_param(doc, id, "cols").parse::<u32>().unwrap_or(1).clamp(1, count);
            (tw * cols, th * count.div_ceil(cols))
        }
        _ => {
            let (mw, mh) = lyt_block_of(n).map_or((500, 500), |bd| (bd.min_w, bd.min_h));
            if mw * 3 <= mh || mh * 3 <= mw {
                (mw.min(mh), mw.min(mh))
            } else {
                (mw, mh)
            }
        }
    };
    (w.saturating_add(pad), h.saturating_add(pad + cap))
}

fn begin_drag(b: &LayoutBuild, idx: usize) -> Option<Drag> {
    let dv = *b.geom.dividers.get(idx)?;
    let pn = b.doc.node(dv.parent)?;
    let mid = (dv.from + dv.to) / 2;
    let (mx, my) = if dv.axis == LytAxis::Down { (mid, dv.at) } else { (dv.at, mid) };
    let pbox = b.geom.boxes.iter().rfind(|bx| bx.node == dv.parent && rect_contains(rect_inflate(bx.rect, 1), mx, my))?;
    let mut lens = Vec::new();
    let mut mins = Vec::new();
    for &k in &pn.kids {
        let kb = b.geom.boxes.iter().find(|bx| bx.node == k && rect_contains_rect(pbox.rect, bx.rect))?;
        lens.push((if dv.axis == LytAxis::Down { kb.rect.h } else { kb.rect.w }) as i64);
        let (mw, mh) = min_hmm(&b.doc, k, 0);
        mins.push(lyt_mm_px((if dv.axis == LytAxis::Down { mh } else { mw }) as i64, b.dpi) as i64);
    }
    let sizes = if pn.sizes.len() == pn.kids.len() { pn.sizes.clone() } else { vec![LytSize::Auto; pn.kids.len()] };
    let sign = if dv.axis == LytAxis::Across && b.doc.head("mirror") == Some("1") { -1 } else { 1 };
    Some(Drag { parent: dv.parent, i: dv.index as usize, axis: dv.axis, lens, mins, sizes, start: dv.at, sign, work: b.doc.clone() })
}

// The kids' sizes with kid i at a px and kid i + 1 at bb px (the rest as they were): shares stay shares (scaled so the
// two divide finely, exactly k : n - k when snapped), fixed sizes become whole mm.
fn drag_sizes(d: &Drag, a: i64, bb: i64, frac: Option<(i64, i64)>, dpi: f32) -> Vec<LytSize> {
    let i = d.i;
    let mut lens = d.lens.clone();
    lens[i] = a;
    lens[i + 1] = bb;
    let whole_mm = |len: i64| LytSize::Mm(((px_hmm(len, dpi) + 50) / 100 * 100).clamp(0, LYT_SIZE_MM_MAX as i64) as u32);
    let mut out: Vec<LytSize>;
    if d.sizes.contains(&LytSize::Auto) {
        // (autos: every share and auto becomes a share of its length now)
        out = d.sizes.iter().enumerate().map(|(j, s)| if let LytSize::Mm(_) = s { if j == i || j == i + 1 { whole_mm(lens[j]) } else { *s } } else { LytSize::Share(lens[j].clamp(1, LYT_SHARE_MAX as i64) as u32) }).collect();
    } else {
        out = d.sizes.clone();
        match (d.sizes[i], d.sizes[i + 1]) {
            (LytSize::Share(sa), LytSize::Share(sb)) => {
                let t = (sa + sb) as i64;
                let top = d.sizes.iter().filter_map(|s| if let LytSize::Share(w) = *s { Some(w as i64) } else { None }).max().unwrap_or(1).max(t);
                let (f, pa) = match frac {
                    Some((k, n)) if top * n <= LYT_SHARE_MAX as i64 => (n, t * k),
                    _ => {
                        let f = (LYT_SHARE_MAX as i64 / top).max(1);
                        let p = t * f;
                        (f, ((p * a + (a + bb) / 2) / (a + bb).max(1)).clamp(1, p - 1))
                    }
                };
                for (j, s) in out.iter_mut().enumerate() {
                    if j == i {
                        *s = LytSize::Share(pa as u32);
                    } else if j == i + 1 {
                        *s = LytSize::Share((t * f - pa).max(1) as u32);
                    } else if let LytSize::Share(w) = s {
                        *w = (*w as i64 * f).min(LYT_SHARE_MAX as i64) as u32;
                    }
                }
            }
            (sa, sb) => {
                if let LytSize::Mm(_) = sa {
                    out[i] = whole_mm(a);
                }
                if let LytSize::Mm(_) = sb {
                    out[i + 1] = whole_mm(bb);
                }
            }
        }
    }
    reduce(&mut out);
    out
}

fn drag_to(b: &mut LayoutBuild, along: i32) {
    let snap = snap_page(b);
    let dpi = b.dpi;
    let Gesture::Drag(d) = &mut b.gesture else { return };
    let i = d.i;
    let total = d.lens[i] + d.lens[i + 1];
    let (lo, hi) = (d.mins[i], total - d.mins[i + 1]);
    if lo > hi {
        return;
    }
    let mut a = (d.lens[i] + (along - d.start) as i64 * d.sign).clamp(lo, hi);
    let mut frac = None;
    for (k, n) in SNAPS {
        let at = total * k / n;
        if (a - at).abs() <= snap && at >= lo && at <= hi {
            a = at;
            frac = Some((k, n));
            break;
        }
    }
    if frac.is_none() {
        let hmm = (px_hmm(a, dpi) + 50) / 100 * 100;
        a = (lyt_mm_px(hmm, dpi) as i64).clamp(lo, hi);
    }
    let sizes = drag_sizes(d, a, total - a, frac, dpi);
    let mut w = d.work.clone();
    if lyt_set_sizes(&mut w, d.parent, &sizes) {
        d.work = w;
    }
}

fn set_head_step(d: &mut LytDoc, key: &str, delta: i32) {
    let (def, max) = if key == "top" { (1200, 6000) } else { (500, 3000) };
    let v = (head_hmm(d, key, def) as i32 + delta).clamp(0, max);
    d.set_head(key, &v.to_string());
    if key == "side" {
        d.set_head("bottom", &v.to_string());
    }
}

fn size_kind(b: &mut LayoutBuild, fixed: bool) -> bool {
    let Some((p, i)) = lyt_parent(&b.doc, b.sel) else { return false };
    let Some(pn) = b.doc.node(p) else { return false };
    let axis = pn.axis();
    let Some(axis) = axis else { return false };
    let sizes: Vec<LytSize> = if pn.sizes.len() == pn.kids.len() { pn.sizes.clone() } else { vec![LytSize::Auto; pn.kids.len()] };
    let len_of = |k: u16| first_box(&b.geom, k).map_or(0, |bx| if axis == LytAxis::Down { bx.rect.h } else { bx.rect.w }) as i64;
    let mut out = sizes.clone();
    if fixed {
        if matches!(sizes[i], LytSize::Mm(_)) {
            return false;
        }
        let hmm = ((px_hmm(len_of(b.sel), b.dpi) + 50) / 100 * 100).clamp(500, 20_000);
        out[i] = LytSize::Mm(hmm as u32);
    } else {
        if !matches!(sizes[i], LytSize::Mm(_)) {
            return false;
        }
        // a share as big against the others' shares as the region is against their lengths
        let (mut sw, mut sl) = (0i64, 0i64);
        for (j, &k) in pn.kids.iter().enumerate() {
            if let LytSize::Share(w) = sizes[j] {
                sw += w as i64;
                sl += len_of(k);
            }
        }
        let share = if sw > 0 && sl > 0 { ((len_of(b.sel) * sw + sl / 2) / sl).clamp(1, LYT_SHARE_MAX as i64) } else { 1 };
        out[i] = LytSize::Share(share as u32);
        reduce(&mut out);
    }
    let mut d = b.doc.clone();
    lyt_set_sizes(&mut d, p, &out) && commit(b, d)
}

fn size_step(b: &mut LayoutBuild, dir: i32) -> bool {
    let Some((p, i)) = lyt_parent(&b.doc, b.sel) else { return false };
    let Some(pn) = b.doc.node(p) else { return false };
    let sizes: Vec<LytSize> = if pn.sizes.len() == pn.kids.len() { pn.sizes.clone() } else { vec![LytSize::Auto; pn.kids.len()] };
    let mut out = sizes.clone();
    match sizes[i] {
        LytSize::Mm(v) => {
            let v = if dir < 0 { (v.saturating_sub(1) / 500 * 500).max(500) } else { (v / 500 + 1) * 500 };
            out[i] = LytSize::Mm(v.min(20_000));
        }
        _ => {
            let (w, top) = share_scale(&sizes);
            for (j, s) in out.iter_mut().enumerate() {
                match *s {
                    LytSize::Share(_) => *s = LytSize::Share(share_shown(w[j], top)),
                    LytSize::Auto => *s = LytSize::Share(share_shown(w[j].max(1), top)),
                    _ => {}
                }
            }
            let LytSize::Share(cur) = out[i] else { return false };
            out[i] = LytSize::Share((cur as i32 + dir).clamp(1, 9) as u32);
        }
    }
    let mut d = b.doc.clone();
    lyt_set_sizes(&mut d, p, &out) && commit(b, d)
}

// ---- what a tap does ----

fn redraw(b: &mut LayoutBuild, a: &mut App, dirty: &mut Rect) -> LytBuildResult {
    layoutbuild_draw(b, a);
    *dirty = b.rect;
    LytBuildResult::Redraw
}

fn cancel(b: &mut LayoutBuild, dirty: &mut Rect) -> LytBuildResult {
    b.finished = true;
    b.open = false;
    b.draft_due = false;
    lyt_draft_set(None);
    *dirty = b.rect;
    LytBuildResult::Cancel
}

fn finish(b: &mut LayoutBuild, all: bool, dirty: &mut Rect) -> LytBuildResult {
    b.done = true;
    b.apply_all = all;
    b.finished = true;
    b.open = false;
    b.draft_due = false;
    b.ask = Ask::None;
    lyt_last_set(&b.doc);
    lyt_draft_set(None);
    *dirty = b.rect;
    LytBuildResult::Done
}

fn ask(b: &mut LayoutBuild, a: &mut App, k: Ask, dirty: &mut Rect) -> LytBuildResult {
    b.ask = k;
    let r = redraw(b, a, dirty);
    app_ask(a);
    r
}

fn cancel_or_ask(b: &mut LayoutBuild, a: &mut App, dirty: &mut Rect) -> LytBuildResult {
    if b.changed && !b.newer {
        return ask(b, a, Ask::Discard, dirty);
    }
    cancel(b, dirty)
}

fn open_sub(b: &mut LayoutBuild, k: Sub) {
    b.sub = k;
    b.sub_page = 0;
    b.sub_edit = false;
    b.sub_chosen = None;
    b.lib = lyt_library_list();
    b.sub_mine = false;
}

fn sub_tile(b: &mut LayoutBuild, a: &mut App, i: usize, dirty: &mut Rect) -> LytBuildResult {
    if b.sub_mine {
        let Some(e) = b.lib.get(i).cloned() else { return LytBuildResult::None };
        if b.sub_edit {
            b.sub_chosen = if b.sub_chosen == Some(i) { None } else { Some(i) };
            return redraw(b, a, dirty);
        }
        if let Some(err) = e.bad {
            app_toast(a, bad_reason(err), 3000);
            return LytBuildResult::None;
        }
        let Ok(doc) = lyt_library_read(&e.file) else {
            app_toast(a, bad_reason(LytErr::Header), 3000);
            return LytBuildResult::None;
        };
        take_doc(b, doc, Some((e.file.clone(), e.name.clone())));
    } else {
        let Some(doc) = chooser_doc(b, i) else { return LytBuildResult::None };
        take_doc(b, doc, None);
    }
    b.sub = Sub::None;
    redraw(b, a, dirty)
}

// A preset or a saved layout tapped: the whole layout replaced (Start from...), or grafted into the selection.
fn take_doc(b: &mut LayoutBuild, doc: LytDoc, from: Option<(String, String)>) {
    if b.sub == Sub::Graft {
        let mut d = b.doc.clone();
        if let Some(r) = lyt_graft(&mut d, b.sel, &doc) {
            if commit(b, d) {
                b.sel = r;
                b.insp_page = 0;
            }
        }
        return;
    }
    if lyt_newer(&doc) {
        return;
    }
    commit(b, doc);
    b.from = from;
    b.sel = lyt_leaves(&b.doc).first().copied().unwrap_or(b.doc.root);
    b.insp_page = 0;
    resolve(b);
}

fn act(b: &mut LayoutBuild, a: &mut App, act: Act, dirty: &mut Rect) -> LytBuildResult {
    match act {
        Act::Preview => LytBuildResult::None,
        Act::Verb(v) => {
            let sel = b.sel;
            let mut d = b.doc.clone();
            match v {
                Verb::Down | Verb::Across => {
                    let axis = if v == Verb::Down { LytAxis::Down } else { LytAxis::Across };
                    if lyt_split(&mut d, sel, axis, 5000).is_some() {
                        commit(b, d);
                    }
                }
                Verb::Merge => {
                    if let Some(n) = lyt_merge(&mut d, sel) {
                        commit(b, d);
                        select(b, n);
                    }
                }
                Verb::Remove => {
                    if let Some(n) = lyt_remove(&mut d, sel) {
                        commit(b, d);
                        select(b, n);
                    }
                }
                Verb::Parent => {
                    if let Some((p, _)) = lyt_parent(&b.doc, sel) {
                        select(b, p);
                    }
                }
                Verb::Undo => {
                    step_history(b, true);
                }
                Verb::Redo => {
                    step_history(b, false);
                }
            }
            redraw(b, a, dirty)
        }
        Act::Tab(t) => {
            b.tab = t;
            b.insp_page = 0;
            b.sub = Sub::None;
            redraw(b, a, dirty)
        }
        Act::Bar(k) => match k {
            Bar::Start => {
                open_sub(b, Sub::Start);
                redraw(b, a, dirty)
            }
            Bar::Planner => {
                if b.draft_due {
                    lyt_draft_set(Some(&b.doc));
                    b.draft_due = false;
                }
                LytBuildResult::Planner
            }
            Bar::Save => {
                if b.from.is_some() {
                    ask(b, a, Ask::Save, dirty)
                } else {
                    let name = b.doc.name().to_string();
                    kb_open(b, a, KbFor::Save, &name, dirty)
                }
            }
            Bar::Cancel => cancel_or_ask(b, a, dirty),
            Bar::Use => {
                if b.others > 0 && !b.new_notebook {
                    ask(b, a, Ask::Apply, dirty)
                } else {
                    finish(b, false, dirty)
                }
            }
            Bar::StartOver => {
                b.doc = default_doc();
                b.newer = false;
                b.undo.clear();
                b.redo.clear();
                b.changed = true;
                b.draft_due = true;
                b.from = None;
                b.sel = 0;
                resolve(b);
                redraw(b, a, dirty)
            }
        },
        Act::Name => {
            let name = b.doc.name().to_string();
            kb_open(b, a, KbFor::Name, &name, dirty)
        }
        Act::InspPage(d) => {
            b.insp_page += d;
            redraw(b, a, dirty)
        }
        Act::Block(word) => {
            let mut d = b.doc.clone();
            if lyt_set_block(&mut d, b.sel, word) {
                commit(b, d);
            }
            redraw(b, a, dirty)
        }
        Act::Graft => {
            open_sub(b, Sub::Graft);
            redraw(b, a, dirty)
        }
        Act::Param(node, key, v) => {
            let mut d = b.doc.clone();
            if let Some(n) = d.node_mut(node) {
                n.set_param(key, &v);
            }
            commit(b, d);
            redraw(b, a, dirty)
        }
        Act::Text(node, key) => {
            let v = lyt_param(&b.doc, node, key).to_string();
            kb_open(b, a, KbFor::Text(node, key), &v, dirty)
        }
        Act::Paper(node, key) => {
            b.sub = Sub::Paper;
            b.sub_target = (node, key);
            let cur = PaperKind(lyt_param(&b.doc, node, key).parse::<u32>().unwrap_or(PAPER_BLANK.0));
            // (opened at the page holding the paper chosen now)
            let g = geo(b, a);
            let strip = px(LINE) + px(LINE_GAP);
            let per = tile_grid(b, Rect::new(g.insp.x, g.insp.y, g.insp.w, g.insp.h - strip)).per();
            b.sub_page = paper_kinds(b).iter().position(|&k| k == cur).map_or(0, |i| i as i32 / per);
            redraw(b, a, dirty)
        }
        Act::PickPaper(k) => {
            let (node, key) = b.sub_target;
            let mut d = b.doc.clone();
            if let Some(n) = d.node_mut(node) {
                n.set_param(key, &k.to_string());
            }
            commit(b, d);
            b.sub = Sub::None;
            redraw(b, a, dirty)
        }
        Act::SizeKind(fixed) => {
            size_kind(b, fixed);
            redraw(b, a, dirty)
        }
        Act::SizeStep(dir) => {
            size_step(b, dir);
            redraw(b, a, dirty)
        }
        Act::Head(key, v) => {
            let mut d = b.doc.clone();
            d.set_head(key, &v);
            commit(b, d);
            redraw(b, a, dirty)
        }
        Act::HeadStep(key, delta) => {
            let mut d = b.doc.clone();
            set_head_step(&mut d, key, delta);
            commit(b, d);
            redraw(b, a, dirty)
        }
        Act::Today(on) => {
            b.date = if on { Some(calendar_today()) } else { None };
            resolve(b);
            redraw(b, a, dirty)
        }
        Act::SubPage(d) => {
            b.sub_page += d;
            redraw(b, a, dirty)
        }
        Act::SubMine(m) => {
            b.sub_mine = m;
            b.sub_page = 0;
            b.sub_edit = false;
            b.sub_chosen = None;
            redraw(b, a, dirty)
        }
        Act::SubEdit => {
            b.sub_edit = !b.sub_edit;
            b.sub_chosen = None;
            redraw(b, a, dirty)
        }
        Act::SubBack => {
            b.sub = Sub::None;
            redraw(b, a, dirty)
        }
        Act::SubTile(i) => sub_tile(b, a, i, dirty),
        Act::SubRename => {
            let Some(name) = b.sub_chosen.and_then(|i| b.lib.get(i)).map(|e| e.name.clone()) else { return LytBuildResult::None };
            kb_open(b, a, KbFor::Rename, &name, dirty)
        }
        Act::SubDelete => {
            if b.sub_chosen.is_none() {
                return LytBuildResult::None;
            }
            ask(b, a, Ask::Delete, dirty)
        }
        Act::Token(t) => {
            let mut d = RECT_EMPTY;
            for ch in t.chars() {
                keyboard_input(&mut b.kb, &KbInput::Char(ch as u32), &mut d);
            }
            redraw(b, a, dirty)
        }
        Act::AskNo => {
            b.ask = Ask::None;
            redraw(b, a, dirty)
        }
        Act::AskYes => match b.ask {
            Ask::Discard => {
                b.ask = Ask::None;
                cancel(b, dirty)
            }
            Ask::Delete => {
                if let Some(e) = b.sub_chosen.and_then(|i| b.lib.get(i)).cloned() {
                    lyt_library_delete(&e.file);
                    if b.from.as_ref().is_some_and(|(f, _)| *f == e.file) {
                        b.from = None;
                    }
                }
                b.ask = Ask::None;
                reload_lib(b);
                redraw(b, a, dirty)
            }
            _ => LytBuildResult::None,
        },
        Act::ApplyPage => finish(b, false, dirty),
        Act::ApplyAll => finish(b, true, dirty),
        Act::SaveOver => {
            b.ask = Ask::None;
            if let Some((file, saved)) = b.from.clone() {
                let name = if b.doc.name().is_empty() { saved } else { b.doc.name().to_string() };
                if let Err(e) = save_layout(b, a, &name, Some(&file)) {
                    app_toast(a, save_error(e), 3000);
                }
            }
            redraw(b, a, dirty)
        }
        Act::SaveNew => {
            b.ask = Ask::None;
            let name = b.doc.name().to_string();
            kb_open(b, a, KbFor::Save, &name, dirty)
        }
    }
}

// ---- pointer ----

fn is_pen(ev: &InEvent) -> bool {
    matches!(ev.type_, InType::PenDown | InType::PenMove | InType::PenUp)
}

fn select_at(b: &mut LayoutBuild, x: f32, y: f32, parent: bool) -> bool {
    let (px_, py_) = to_page(b, x, y);
    let Some(mut n) = lyt_hit(&b.geom, px_, py_) else { return false };
    if parent {
        if let Some((p, _)) = lyt_parent(&b.doc, n) {
            n = p;
        }
    }
    if n == b.sel {
        return false;
    }
    select(b, n);
    true
}

// Only the preview drawn again (a cut or a drag on its way): Fast, its rect.
fn preview_fast(b: &mut LayoutBuild, a: &mut App, t: u32, dirty: &mut Rect) -> LytBuildResult {
    if t.wrapping_sub(b.last_fast) < FAST_MS {
        return LytBuildResult::None;
    }
    b.last_fast = t;
    draw_preview(b, a);
    *dirty = rect_inflate(b.pv, px(4.0));
    LytBuildResult::Fast
}

fn pointer_down(b: &mut LayoutBuild, a: &mut App, pen: bool, ev: &InEvent) -> LytBuildResult {
    press_begin(&mut b.press, ev.x, ev.y, ev.t_ms);
    b.pen_press = pen;
    b.hold_fired = false;
    b.gesture = Gesture::None;
    b.down_name.clear();
    let Some(h) = hits_find(&b.hits, ev.x, ev.y).copied() else { return LytBuildResult::None };
    let Some(sp) = b.spots.get(h.arg as usize).cloned() else { return LytBuildResult::None };
    b.down_name = sp.name.clone();
    if sp.act == Act::Preview {
        let (x, y) = to_page(b, ev.x, ev.y);
        let slop = snap_page(b) as i32;
        b.last_fast = ev.t_ms.wrapping_sub(FAST_MS);
        if let Some(d) = lyt_divider_at(&b.geom, x, y, slop).and_then(|i| begin_drag(b, i)) {
            b.gesture = Gesture::Drag(Box::new(d));
        } else if pen {
            b.gesture = Gesture::Cut(vec![(x, y)]);
        } else {
            b.gesture = Gesture::Tap;
        }
        return LytBuildResult::None;
    }
    app_press_feedback(a, sp.r);
    b.pressed = Some(sp.r);
    LytBuildResult::None
}

fn pointer_move(b: &mut LayoutBuild, a: &mut App, ev: &InEvent, dirty: &mut Rect) -> LytBuildResult {
    if !b.press.down {
        return LytBuildResult::None;
    }
    press_move(&mut b.press, ev.x, ev.y);
    let (x, y) = to_page(b, ev.x, ev.y);
    match &mut b.gesture {
        Gesture::Cut(pts) => {
            if pts.len() < 4096 {
                pts.push((x, y));
            }
            preview_fast(b, a, ev.t_ms, dirty)
        }
        Gesture::Drag(d) => {
            let along = if d.axis == LytAxis::Down { y } else { x };
            drag_to(b, along);
            preview_fast(b, a, ev.t_ms, dirty)
        }
        _ => LytBuildResult::None,
    }
}

fn pointer_up(b: &mut LayoutBuild, a: &mut App, ev: &InEvent, dirty: &mut Rect) -> LytBuildResult {
    if !b.press.down {
        return LytBuildResult::None;
    }
    let cancelled = touch_cancelled(ev);
    press_move(&mut b.press, ev.x, ev.y);
    b.press.down = false;
    let released = app_press_release(a, &mut b.pressed);
    let gesture = std::mem::take(&mut b.gesture);
    let r = match gesture {
        Gesture::Cut(pts) => {
            let cut = if cancelled { None } else { cut_of(b, &pts) };
            match cut {
                Some(c) => {
                    do_cut(b, c);
                }
                None => {
                    if !b.press.moved && !cancelled {
                        let (x0, y0) = (b.press.x0, b.press.y0);
                        select_at(b, x0, y0, false);
                    }
                }
            }
            redraw(b, a, dirty)
        }
        Gesture::Drag(d) => {
            if !cancelled && lyt_write(&d.work) != lyt_write(&b.doc) {
                commit(b, d.work);
            }
            redraw(b, a, dirty)
        }
        Gesture::Tap => {
            let held = ev.t_ms.wrapping_sub(b.press.t0) >= HOLD_MS;
            let (x0, y0) = (b.press.x0, b.press.y0);
            if cancelled || b.press.moved || b.hold_fired {
                LytBuildResult::None
            } else if select_at(b, x0, y0, held) {
                redraw(b, a, dirty)
            } else {
                LytBuildResult::None
            }
        }
        Gesture::None => {
            if cancelled || b.down_name.is_empty() {
                LytBuildResult::None
            } else {
                let at = hits_find(&b.hits, b.press.x0, b.press.y0).and_then(|h| b.spots.get(h.arg as usize)).cloned();
                match at {
                    Some(sp) if sp.name == b.down_name && press_is_tap(&b.press, sp.r) => act(b, a, sp.act, dirty),
                    _ => LytBuildResult::None,
                }
            }
        }
    };
    *dirty = rect_union(*dirty, released);
    r
}

// With the keyboard up: a contact on it types (app_keyboard_pointer, a hardware key's too), one on a token chip puts
// the token in at its lift, and one anywhere else closes the keyboard at its lift.
fn kb_pointer(b: &mut LayoutBuild, a: &mut App, phase: i32, ev: &InEvent, dirty: &mut Rect) -> LytBuildResult {
    if phase == 0 {
        b.on_kb = a.kb_inject.is_some() || rect_contains(b.kb.area, ev.x as i32, ev.y as i32);
        b.tok_down = if b.on_kb { None } else { hits_find(&b.hits, ev.x, ev.y).map(|h| h.arg as usize) };
    }
    if b.on_kb {
        let mut kb = b.kb;
        let r = app_keyboard_pointer(a, &mut kb, phase, ev);
        b.kb = kb;
        return match r {
            KbResult::Done => kb_done(b, a, dirty),
            KbResult::Cancel => kb_close(b, a, dirty),
            _ => LytBuildResult::None,
        };
    }
    if phase != 2 {
        return LytBuildResult::None;
    }
    if let Some(i) = b.tok_down.take() {
        let up = hits_find(&b.hits, ev.x, ev.y).map(|h| h.arg as usize);
        if up == Some(i) {
            if let Some(Act::Token(t)) = b.spots.get(i).map(|s| s.act.clone()) {
                let mut d = RECT_EMPTY;
                for ch in t.chars() {
                    keyboard_input(&mut b.kb, &KbInput::Char(ch as u32), &mut d);
                }
                keyboard_draw(&mut b.kb, &mut a.screen, Rect::new(0, 0, a.w, a.h));
                *dirty = b.kb.area;
                return LytBuildResult::Redraw;
            }
        }
        return LytBuildResult::None;
    }
    kb_close(b, a, dirty)
}

/// phase: app_pointer_phase (0 down, 1 move, 2 up); pen or finger from ev.type_
pub fn layoutbuild_pointer(b: &mut LayoutBuild, a: &mut App, phase: i32, ev: &InEvent, dirty: &mut Rect) -> LytBuildResult {
    *dirty = RECT_EMPTY;
    if !b.open || !(0..=2).contains(&phase) {
        return LytBuildResult::None;
    }
    let pen = is_pen(ev);
    if pen {
        b.last_pen = ev.t_ms.max(1);
    }
    if b.kb.open {
        return kb_pointer(b, a, phase, ev, dirty);
    }
    if !pen {
        // The palm of the hand that writes: a finger within PEN_HAND_MS of the pen, a broad contact, or one while the
        // pen is down, is let go down to its lift.
        if phase == 0 {
            let recent = b.last_pen != 0 && ev.t_ms.wrapping_sub(b.last_pen) < PEN_HAND_MS;
            if recent || ev.value & TOUCH_F_BROAD != 0 || (b.press.down && b.pen_press) {
                b.palm = true;
            }
        }
        if b.palm {
            if phase == 2 {
                b.palm = false;
            }
            return LytBuildResult::None;
        }
        if b.press.down && b.pen_press {
            return LytBuildResult::None;
        }
    } else if b.press.down && !b.pen_press {
        // the pen came while a finger was down: the finger's press is let go
        b.press.down = false;
        let released = app_press_release(a, &mut b.pressed);
        let was_drag = matches!(b.gesture, Gesture::Drag(_));
        b.gesture = Gesture::None;
        if was_drag {
            draw_preview(b, a);
            *dirty = rect_union(released, b.pv);
        } else {
            *dirty = released;
        }
        if phase != 0 {
            return if rect_is_empty(*dirty) { LytBuildResult::None } else { LytBuildResult::Redraw };
        }
    }
    if b.swallow {
        if phase == 2 {
            b.swallow = false;
        }
        return LytBuildResult::None;
    }
    if phase == 0 && b.ask != Ask::None && !app_asked_seen(a, ev) {
        // The question has not been shown, or only just: this contact came down on what was there before it. It
        // answers nothing, down to its lift.
        b.swallow = true;
        return LytBuildResult::None;
    }
    let before = *dirty;
    let r = match phase {
        0 => pointer_down(b, a, pen, ev),
        1 => pointer_move(b, a, ev, dirty),
        _ => pointer_up(b, a, ev, dirty),
    };
    *dirty = rect_union(*dirty, before);
    if r == LytBuildResult::None && !rect_is_empty(*dirty) {
        return LytBuildResult::Redraw;
    }
    r
}

/// Back: the keyboard closes first, then the question, then a sub-picker; then as Cancel (asking first when there are
/// changes).
pub fn layoutbuild_back(b: &mut LayoutBuild, a: &mut App, dirty: &mut Rect) -> LytBuildResult {
    *dirty = RECT_EMPTY;
    if !b.open {
        return LytBuildResult::None;
    }
    b.swallow = false;
    if b.kb.open {
        return kb_close(b, a, dirty);
    }
    if b.ask != Ask::None {
        b.ask = Ask::None;
        return redraw(b, a, dirty);
    }
    if b.sub != Sub::None {
        b.sub = Sub::None;
        return redraw(b, a, dirty);
    }
    cancel_or_ask(b, a, dirty)
}

/// From the host's tick while it is open: a finger held still on the preview selects the region holding what is under
/// it (HOLD_MS); the draft is written at most every DRAFT_MS, never under a contact. True with *dirty when something
/// was drawn to show.
pub fn layoutbuild_tick(b: &mut LayoutBuild, a: &mut App, now: u32, dirty: &mut Rect) -> bool {
    *dirty = RECT_EMPTY;
    if !b.open {
        return false;
    }
    if b.kb.open {
        let mut kb = b.kb;
        app_keyboard_tick(a, &mut kb, now);
        b.kb = kb;
    }
    let mut shown = false;
    if b.press.down && !b.pen_press && !b.press.moved && !b.hold_fired && matches!(b.gesture, Gesture::Tap) && now.wrapping_sub(b.press.t0) >= HOLD_MS {
        b.hold_fired = true;
        let (x0, y0) = (b.press.x0, b.press.y0);
        if select_at(b, x0, y0, true) {
            layoutbuild_draw(b, a);
            *dirty = b.rect;
            shown = true;
        }
    }
    if b.draft_due && !b.press.down && !b.newer && now.wrapping_sub(b.draft_at) >= DRAFT_MS {
        lyt_draft_set(Some(&b.doc));
        b.draft_due = false;
        b.draft_at = now;
    }
    shown
}

/// after Done: the layout, and the bindings when Date this page was chosen (the page's own with the date added)
pub fn layoutbuild_result(b: &LayoutBuild) -> Option<(LytDoc, Option<LytVars>)> {
    if !b.done {
        return None;
    }
    Some((b.doc.clone(), b.date.map(|_| vars(b))))
}

/// after Done in the editor: the owner chose "All pages with this layout"
pub fn layoutbuild_apply_all(b: &LayoutBuild) -> bool {
    b.done && b.apply_all
}

/// the sheet's own keyboard while it is open (host: hardware keys, typing rollover)
pub fn layoutbuild_keyboard(b: &mut LayoutBuild) -> Option<&mut Keyboard> {
    if b.open && b.kb.open {
        Some(&mut b.kb)
    } else {
        None
    }
}

pub fn layoutbuild_keyboard_area(b: &LayoutBuild) -> Option<Rect> {
    (b.open && b.kb.open).then_some(b.kb.area)
}

fn kb_key_code(name: &str) -> Option<u32> {
    Some(match name {
        "done" => KB_KEY_DONE,
        "cancel" => KB_KEY_CANCEL,
        "bksp" => KB_KEY_BKSP,
        "shift" => KB_KEY_SHIFT,
        "space" => ' ' as u32,
        _ => {
            let mut it = name.chars();
            let ch = it.next()?;
            if it.next().is_some() {
                return None;
            }
            ch as u32
        }
    })
}

/// "layout.*" control names for scenarios and editor.at./library.ui_at
pub fn layoutbuild_point(b: &LayoutBuild, name: &str) -> Option<(f32, f32)> {
    if !b.open {
        return None;
    }
    let mid = |r: Rect| ((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
    if let Some(k) = name.strip_prefix("layout.key.") {
        if !b.kb.open {
            return None;
        }
        let mut r = RECT_EMPTY;
        return keyboard_key_rect(&b.kb, kb_key_code(k)?, &mut r).then(|| mid(r));
    }
    if let Some(sp) = b.spots.iter().find(|s| s.name == name) {
        return Some(mid(sp.r));
    }
    // regions and dividers, found by geometry (on the preview, while it is the sheet's)
    if !b.spots.iter().any(|s| s.act == Act::Preview) {
        return None;
    }
    if let Some(n) = name.strip_prefix("layout.region.").and_then(|s| s.parse::<usize>().ok()) {
        let leaf = *lyt_leaves(&b.doc).get(n.checked_sub(1)?)?;
        let bx = first_box(&b.geom, leaf)?;
        return Some(mid(to_screen(b, bx.rect)));
    }
    if let Some(n) = name.strip_prefix("layout.divider.").and_then(|s| s.parse::<usize>().ok()) {
        let dv = b.geom.dividers.get(n.checked_sub(1)?)?;
        let m = (dv.from + dv.to) / 2;
        return Some(if dv.axis == LytAxis::Down { (sx(b, m) as f32, sy(b, dv.at) as f32) } else { (sx(b, dv.at) as f32, sy(b, m) as f32) });
    }
    None
}

// The selection as the probe gives it: its leaf number (1-based, reading order), or a container's word and the
// leaves it holds ("down:1-3"), 0 for none.
fn sel_text(b: &LayoutBuild) -> String {
    let leaves = lyt_leaves(&b.doc);
    if let Some(i) = leaves.iter().position(|&l| l == b.sel) {
        return (i + 1).to_string();
    }
    let Some(n) = b.doc.node(b.sel) else { return "0".to_string() };
    let under = |mut l: u16| {
        for _ in 0..=LYT_DEPTH_MAX {
            if l == b.sel {
                return true;
            }
            match lyt_parent(&b.doc, l) {
                Some((p, _)) => l = p,
                None => return false,
            }
        }
        false
    };
    let idx: Vec<usize> = leaves.iter().enumerate().filter(|&(_, &l)| under(l)).map(|(i, _)| i + 1).collect();
    match (idx.first(), idx.last()) {
        (Some(f), Some(l)) => format!("{}:{}-{}", n.word, f, l),
        _ => n.word.clone(),
    }
}

/// probe keys: recipe, sel, tab, name, dirty, cramped, keyboard, asking, undo, redo, mode (wide or stacked), hits (the
/// controls drawn), sub (paper, start, graft or empty), page (the inspector's, from 1), text (the keyboard's), newer,
/// vars (the bindings the preview draws with)
pub fn layoutbuild_probe(b: &LayoutBuild, key: &str) -> Option<String> {
    Some(match key {
        "recipe" => lyt_recipe(&b.doc),
        "sel" => sel_text(b),
        "tab" => match b.tab {
            Tab::Block => "block",
            Tab::Region => "region",
            Tab::Page => "page",
        }
        .to_string(),
        "name" => b.doc.name().to_string(),
        "dirty" => (b.changed as i32).to_string(),
        "cramped" => b.geom.cramped.len().to_string(),
        "keyboard" => ((b.open && b.kb.open) as i32).to_string(),
        "asking" => match b.ask {
            Ask::None => "0",
            Ask::Discard => "discard",
            Ask::Apply => "apply",
            Ask::Delete => "delete",
            Ask::Save => "save",
        }
        .to_string(),
        "undo" => b.undo.len().to_string(),
        "redo" => b.redo.len().to_string(),
        "mode" => match b.mode {
            Mode::Wide => "wide",
            Mode::Stacked => "stacked",
        }
        .to_string(),
        "hits" => b.spots.len().to_string(),
        "sub" => match b.sub {
            Sub::None => "",
            Sub::Paper => "paper",
            Sub::Start => "start",
            Sub::Graft => "graft",
        }
        .to_string(),
        "page" => (b.insp_page + 1).to_string(),
        "text" => if b.kb.open { b.kb.text.as_str().to_string() } else { String::new() },
        "newer" => (b.newer as i32).to_string(),
        "vars" => lyt_vars_write(&vars(b)),
        _ => return None,
    })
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
    fn cuts() -> Vec<String> {
        CUTS.with(|c| std::mem::take(&mut *c.borrow_mut()))
    }

    fn setup() {
        assert_eq!(font_init(), 0);
        ui_init(300.0);
    }
    fn reset() {
        font_set_overflow_hook(None);
        i18n_set("en");
        ui_set_theme(UiTheme::Gothic);
        gui_status_style(1, false);
        // (the simulator's panel upright again, as the tests after these find it)
        #[cfg(feature = "sim")]
        {
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
        }
    }

    fn app(w: i32, h: i32) -> App {
        let mut a = App { w, h, dpi: 300.0, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, w, h), 0);
        // (the simulator's build presents a pressed control's look at once: its panel, turned as the screen is)
        #[cfg(feature = "sim")]
        {
            let (mut sw, mut sh) = (w, h);
            crate::sim_sdl::display_set_orientation(if w > h { 1 } else { 0 }, &mut sw, &mut sh);
        }
        a
    }

    // The page a screen of this size shows: upright.
    fn page_of(a: &App) -> (i32, i32) {
        (a.w.min(a.h), a.w.max(a.h))
    }

    fn open(a: &mut App, doc: LytDoc, new_notebook: bool, others: i32) -> LayoutBuild {
        let mut b = LayoutBuild::default();
        let (pw, ph) = page_of(a);
        layoutbuild_open(&mut b, a, Some(doc), pw, ph, new_notebook, others);
        layoutbuild_draw(&mut b, a);
        b
    }

    // Five regions, each another block: a heading over a paper and a month (one over the other) beside a checklist
    // over a tracker.
    fn mixed() -> LytDoc {
        let mut d = lyt_new("heading");
        let root = d.root;
        let body = lyt_split(&mut d, root, LytAxis::Down, 1500).unwrap();
        assert!(lyt_set_block(&mut d, body, "paper"));
        let right = lyt_split(&mut d, body, LytAxis::Across, 5000).unwrap();
        assert!(lyt_set_block(&mut d, right, "checklist"));
        let low = lyt_split(&mut d, body, LytAxis::Down, 6000).unwrap();
        assert!(lyt_set_block(&mut d, low, "month"));
        let low_r = lyt_split(&mut d, right, LytAxis::Down, 5000).unwrap();
        assert!(lyt_set_block(&mut d, low_r, "tracker"));
        assert_eq!(lyt_leaves(&d).len(), 5);
        d
    }

    fn twelve() -> LytDoc {
        let mut d = lyt_new("paper");
        for i in 0..11 {
            let leaves = lyt_leaves(&d);
            let n = leaves[i % leaves.len()];
            lyt_split(&mut d, n, if i % 2 == 0 { LytAxis::Down } else { LytAxis::Across }, 5000).unwrap();
        }
        assert_eq!(lyt_leaves(&d).len(), 12);
        d
    }

    fn ev(type_: InType, (x, y): (f32, f32), t: u32) -> InEvent {
        InEvent { type_, x, y, t_ms: t, ..Default::default() }
    }

    fn point(b: &LayoutBuild, name: &str) -> (f32, f32) {
        layoutbuild_point(b, name).unwrap_or_else(|| panic!("no {name}: {:?}", b.spots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>()))
    }

    fn tap(b: &mut LayoutBuild, a: &mut App, name: &str) -> LytBuildResult {
        let p = point(b, name);
        let mut d = RECT_EMPTY;
        layoutbuild_pointer(b, a, 0, &ev(InType::TouchDown, p, 10_000), &mut d);
        layoutbuild_pointer(b, a, 2, &ev(InType::TouchUp, p, 10_050), &mut d)
    }

    fn probe(b: &LayoutBuild, k: &str) -> String {
        layoutbuild_probe(b, k).unwrap()
    }

    // Every control drawn is on the card, at least 72 px each way, none over another, no text cut short, at most
    // 100 of them, none dropped (HIT_MAX); with the keyboard up, none under it.
    fn check(b: &LayoutBuild, a: &App, at: &str) {
        let r = b.rect;
        assert!(r.x >= 0 && r.x + r.w <= a.w && r.y >= gui_status_h() && r.y + r.h <= a.h, "{at}: the card {r:?}");
        assert!(b.spots.len() <= 100, "{at}: {} hits", b.spots.len());
        assert_eq!(b.hits.h.len(), b.spots.len(), "{at}: hits dropped");
        for (i, x) in b.spots.iter().enumerate() {
            assert!(rect_contains_rect(r, x.r), "{at}: {} at {:?} off the card {r:?}", x.name, x.r);
            assert!(x.r.w >= ui_px(72.0) && x.r.h >= ui_px(72.0), "{at}: {} at {:?}", x.name, x.r);
            if b.kb.open {
                assert!(!rect_overlaps(x.r, b.kb.area), "{at}: {} at {:?} under the keyboard {:?}", x.name, x.r, b.kb.area);
            }
            for y in &b.spots[i + 1..] {
                assert!(!rect_overlaps(x.r, y.r), "{at}: {} at {:?} and {} at {:?}", x.name, x.r, y.name, y.r);
            }
        }
        let c = cuts();
        assert!(c.is_empty(), "{at}: {c:?}");
    }

    // Each page of the inspector (or of a grid) drawn and checked, from the first.
    fn every_page(b: &mut LayoutBuild, a: &mut App, at: &str, sub: bool) {
        for k in 0..12 {
            if sub {
                b.sub_page = k;
            } else {
                b.insp_page = k;
            }
            layoutbuild_draw(b, a);
            if (if sub { b.sub_page } else { b.insp_page }) != k {
                break;
            }
            check(b, a, &format!("{at} page {}", k + 1));
        }
    }

    const SCREENS: [(i32, i32); 8] = [(1404, 1872), (1872, 1404), (1860, 2480), (2480, 1860), (1920, 2560), (2560, 1920), (1986, 2648), (2648, 1986)];

    // The sheet on every screen, upright and sideways, at every status bar size, in both themes and in English,
    // Spanish, Japanese and Polish: each tab's every page (a heading's, then a paper's Block tab), the paper grid's
    // every page, Start from... (Presets and My layouts), the keyboard with its token chips, and the two questions.
    #[test]
    fn the_sheet_fits_every_screen_in_every_state() {
        setup();
        font_set_overflow_hook(Some(hear_cut));
        for lang in ["en", "es", "ja", "pl"] {
            i18n_set(lang);
            for theme in [UiTheme::Gothic, UiTheme::Classic] {
                ui_set_theme(theme);
                for size in 0..STATUS_SIZES {
                    gui_status_style(size, false);
                    for (w, h) in SCREENS {
                        let at = format!("{lang} {theme:?} bar {size} {w}x{h}");
                        let mut a = app(w, h);
                        let mut b = open(&mut a, mixed(), true, 0);
                        let leaves = lyt_leaves(&b.doc);
                        let mut dirty = RECT_EMPTY;
                        for t in [Tab::Block, Tab::Region, Tab::Page] {
                            b.tab = t;
                            every_page(&mut b, &mut a, &format!("{at} heading {t:?}"), false);
                        }
                        select(&mut b, leaves[1]);
                        b.tab = Tab::Block;
                        every_page(&mut b, &mut a, &format!("{at} paper Block"), false);
                        act(&mut b, &mut a, Act::Paper(leaves[1], "kind"), &mut dirty);
                        assert_eq!(b.sub, Sub::Paper);
                        every_page(&mut b, &mut a, &format!("{at} paper grid"), true);
                        b.sub = Sub::None;
                        open_sub(&mut b, Sub::Start);
                        layoutbuild_draw(&mut b, &mut a);
                        check(&b, &a, &format!("{at} start from"));
                        b.sub_mine = true;
                        layoutbuild_draw(&mut b, &mut a);
                        check(&b, &a, &format!("{at} my layouts"));
                        b.sub = Sub::None;
                        kb_open(&mut b, &mut a, KbFor::Text(leaves[0], "text"), "{date}", &mut dirty);
                        check(&b, &a, &format!("{at} keyboard"));
                        assert_eq!(b.spots.len(), TOKENS.len(), "{at}: the token chips");
                        assert_eq!(layoutbuild_keyboard_area(&b), Some(b.kb.area));
                        kb_close(&mut b, &mut a, &mut dirty);
                        assert_eq!(layoutbuild_keyboard_area(&b), None);
                        b.new_notebook = false;
                        b.others = 11;
                        ask(&mut b, &mut a, Ask::Apply, &mut dirty);
                        check(&b, &a, &format!("{at} apply"));
                        ask(&mut b, &mut a, Ask::Discard, &mut dirty);
                        check(&b, &a, &format!("{at} discard"));
                        b.from = Some(("week.layout".to_string(), "Week".to_string()));
                        ask(&mut b, &mut a, Ask::Save, &mut dirty);
                        check(&b, &a, &format!("{at} save"));
                        layoutbuild_close(&mut b);
                        canvas_free(&mut a.screen);
                    }
                }
            }
        }
        reset();
    }

    // The busiest state, the paper grid open on the Block tab of a 12-region layout, keyboard down and up, registers at
    // most 100 controls on the smallest screen and the largest.
    #[test]
    fn the_busiest_state_keeps_to_100_hits() {
        setup();
        for (w, h) in [(1404, 1872), (2560, 1920)] {
            let mut a = app(w, h);
            let mut b = open(&mut a, twelve(), true, 3);
            let mut dirty = RECT_EMPTY;
            let leaf = lyt_leaves(&b.doc)[0];
            select(&mut b, leaf);
            b.tab = Tab::Block;
            layoutbuild_draw(&mut b, &mut a);
            check(&b, &a, &format!("{w}x{h} block"));
            act(&mut b, &mut a, Act::Paper(leaf, "kind"), &mut dirty);
            check(&b, &a, &format!("{w}x{h} paper grid"));
            println!("{w}x{h}: {} hits with the paper grid open", b.spots.len());
            assert!(b.spots.len() <= 100);
            kb_open(&mut b, &mut a, KbFor::Name, "Week", &mut dirty);
            check(&b, &a, &format!("{w}x{h} keyboard"));
            assert!(b.spots.len() <= 100);
            canvas_free(&mut a.screen);
        }
        reset();
    }

    // The page's place on the preview, in screen px: (x, y) a fraction of the way across its root region.
    fn at_root(b: &LayoutBuild, fx: f32, fy: f32) -> (f32, f32) {
        let r = to_screen(b, b.geom.boxes[0].rect);
        (r.x as f32 + r.w as f32 * fx, r.y as f32 + r.h as f32 * fy)
    }

    fn pen_line(b: &mut LayoutBuild, a: &mut App, from: (f32, f32), to: (f32, f32), t: u32) -> LytBuildResult {
        let mut d = RECT_EMPTY;
        layoutbuild_pointer(b, a, 0, &ev(InType::PenDown, from, t), &mut d);
        for k in 1..=10 {
            let f = k as f32 / 10.0;
            let p = (from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f);
            layoutbuild_pointer(b, a, 1, &ev(InType::PenMove, p, t + k * 20), &mut d);
        }
        layoutbuild_pointer(b, a, 2, &ev(InType::PenUp, to, t + 220), &mut d)
    }

    // A pen line across the middle of a region splits it there in two halves; one near a third snaps to it; one off
    // the snaps cuts at a whole mm.
    #[test]
    fn a_pen_line_across_a_region_splits_it() {
        setup();
        let mut a = app(1860, 2480);
        let mut b = open(&mut a, lyt_new("paper"), false, 0);
        assert_eq!(probe(&b, "mode"), "wide");
        let (from, to) = (at_root(&b, 0.05, 0.5), at_root(&b, 0.95, 0.5));
        let r = pen_line(&mut b, &mut a, from, to, 1000);
        assert_eq!(r, LytBuildResult::Redraw);
        assert_eq!(probe(&b, "recipe"), "down[paper:10 *1 | paper:10 *1]");
        assert_eq!(probe(&b, "undo"), "1");

        // near a third, within the snap
        let mut b = open(&mut a, lyt_new("paper"), false, 0);
        let root = to_screen(&b, b.geom.boxes[0].rect);
        let third = root.y as f32 + root.h as f32 / 3.0;
        let y = third - ui_px(SNAP) as f32 * 0.5;
        pen_line(&mut b, &mut a, (root.x as f32 + 20.0, y), ((root.x + root.w) as f32 - 20.0, y), 1000);
        assert_eq!(probe(&b, "recipe"), "down[paper:10 *1 | paper:10 *2]");

        // 37%: past the snap of a third and of a half, a whole mm
        let mut b = open(&mut a, lyt_new("paper"), false, 0);
        let root = to_screen(&b, b.geom.boxes[0].rect);
        let y = root.y as f32 + root.h as f32 * 0.37;
        for f in [1.0 / 3.0, 0.5] {
            assert!((y - (root.y as f32 + root.h as f32 * f)).abs() > ui_px(SNAP) as f32, "the test's line is in a snap");
        }
        pen_line(&mut b, &mut a, (root.x as f32 + 20.0, y), ((root.x + root.w) as f32 - 20.0, y), 1000);
        let recipe = probe(&b, "recipe");
        assert!(recipe.starts_with("down[paper:10 *") && recipe != "down[paper:10 *1 | paper:10 *2]", "{recipe}");
        let first = first_box(&b.geom, lyt_leaves(&b.doc)[0]).unwrap().rect;
        let hmm = px_hmm(first.h as i64, 300.0);
        assert!((hmm - (hmm + 50) / 100 * 100).abs() <= 20, "the cut at {hmm} hundredths of a mm");

        // a short pen line is a tap: it selects, it splits nothing
        let mut b = open(&mut a, mixed(), false, 0);
        let before = probe(&b, "recipe");
        let c = point(&b, "layout.region.3");
        pen_line(&mut b, &mut a, c, (c.0 + 10.0, c.1), 1000);
        assert_eq!(probe(&b, "recipe"), before);
        assert_eq!(probe(&b, "sel"), "3");
        canvas_free(&mut a.screen);
        reset();
    }

    // A finger only selects (a slide across a region splits nothing); a finger within PEN_HAND_MS of the pen is the
    // palm and does nothing; a hold selects the region holding the one under it.
    #[test]
    fn a_finger_selects_and_the_palm_is_let_go() {
        setup();
        let mut a = app(1404, 1872);
        let mut b = open(&mut a, mixed(), false, 0);
        assert_eq!(probe(&b, "mode"), "stacked");
        let before = probe(&b, "recipe");
        let mut d = RECT_EMPTY;
        let p2 = point(&b, "layout.region.2");
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, p2, 1000), &mut d);
        assert_eq!(layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, p2, 1080), &mut d), LytBuildResult::Redraw);
        assert_eq!(probe(&b, "sel"), "2");
        // a finger slid across region 2: nothing cut
        let r2 = to_screen(&b, first_box(&b.geom, lyt_leaves(&b.doc)[1]).unwrap().rect);
        let (y, x0, x1) = ((r2.y + r2.h / 2) as f32, (r2.x + 30) as f32, (r2.x + r2.w - 30) as f32);
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, (x0, y), 2000), &mut d);
        layoutbuild_pointer(&mut b, &mut a, 1, &ev(InType::TouchMove, ((x0 + x1) / 2.0, y), 2050), &mut d);
        layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, (x1, y), 2100), &mut d);
        assert_eq!(probe(&b, "recipe"), before);
        // the pen taps region 1; a finger 300 ms later on region 3 is the palm; one a second later selects
        let p1 = point(&b, "layout.region.1");
        let p3 = point(&b, "layout.region.3");
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::PenDown, p1, 5000), &mut d);
        layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::PenUp, p1, 5040), &mut d);
        assert_eq!(probe(&b, "sel"), "1");
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, p3, 5340), &mut d);
        assert_eq!(layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, p3, 5400), &mut d), LytBuildResult::None);
        assert_eq!(probe(&b, "sel"), "1");
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, p3, 6400), &mut d);
        layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, p3, 6450), &mut d);
        assert_eq!(probe(&b, "sel"), "3");
        // a hold on region 4 (the checklist, over the tracker in their split) selects that split, at the lift
        let p4 = point(&b, "layout.region.4");
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, p4, 8000), &mut d);
        layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, p4, 8000 + HOLD_MS + 20), &mut d);
        assert_eq!(probe(&b, "sel"), "down:4-5");
        // and from the tick, while the finger is still down
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, p2, 9000), &mut d);
        assert!(!layoutbuild_tick(&mut b, &mut a, 9000 + HOLD_MS - 50, &mut d));
        assert!(layoutbuild_tick(&mut b, &mut a, 9000 + HOLD_MS + 10, &mut d));
        assert_eq!(probe(&b, "sel"), "down:2-3");
        assert_eq!(layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, p2, 9000 + HOLD_MS + 100), &mut d), LytBuildResult::None);
        assert_eq!(probe(&b, "sel"), "down:2-3");
        assert_eq!(probe(&b, "recipe"), before);
        canvas_free(&mut a.screen);
        reset();
    }

    // A divider dragged with a finger moves live (Fast) and is one undo step at the lift (Redraw).
    #[test]
    fn a_divider_drag_is_one_undo_step() {
        setup();
        let mut a = app(1872, 1404);
        let mut d0 = lyt_new("paper");
        let root = d0.root;
        lyt_split(&mut d0, root, LytAxis::Down, 5000).unwrap();
        let mut b = open(&mut a, d0, false, 0);
        let before = probe(&b, "recipe");
        let (x, y) = point(&b, "layout.divider.1");
        let mut d = RECT_EMPTY;
        layoutbuild_pointer(&mut b, &mut a, 0, &ev(InType::TouchDown, (x, y), 1000), &mut d);
        assert!(matches!(b.gesture, Gesture::Drag(_)));
        let mut fast = 0;
        for k in 1..=6 {
            let r = layoutbuild_pointer(&mut b, &mut a, 1, &ev(InType::TouchMove, (x, y + k as f32 * 25.0), 1000 + k * 100), &mut d);
            fast += (r == LytBuildResult::Fast) as i32;
        }
        assert!(fast >= 5, "{fast} fast refreshes");
        assert_eq!(probe(&b, "undo"), "0");
        assert_eq!(layoutbuild_pointer(&mut b, &mut a, 2, &ev(InType::TouchUp, (x, y + 150.0), 1800), &mut d), LytBuildResult::Redraw);
        assert_eq!(probe(&b, "undo"), "1");
        let after = probe(&b, "recipe");
        assert_ne!(after, before);
        // the lower part smaller now
        let leaves = lyt_leaves(&b.doc);
        let (r1, r2) = (first_box(&b.geom, leaves[0]).unwrap().rect, first_box(&b.geom, leaves[1]).unwrap().rect);
        assert!(r1.h > r2.h, "{r1:?} {r2:?}");
        tap(&mut b, &mut a, "layout.undo");
        assert_eq!(probe(&b, "recipe"), before);
        canvas_free(&mut a.screen);
        reset();
    }

    // The verbs, and undo and redo back to where it started, text for text.
    #[test]
    fn the_verbs_undo_and_redo_come_back_to_the_start() {
        setup();
        let mut a = app(1860, 2480);
        let mut b = open(&mut a, lyt_new("paper"), false, 0);
        let start = lyt_write(&b.doc);
        tap(&mut b, &mut a, "layout.split.down");
        assert_eq!(probe(&b, "recipe"), "down[paper:10 *1 | paper:10 *1]");
        tap(&mut b, &mut a, "layout.split.across");
        assert_eq!(probe(&b, "recipe"), "down[across[paper:10 *1 | paper:10 *1] *1 | paper:10 *1]");
        tap(&mut b, &mut a, "layout.merge");
        assert_eq!(probe(&b, "recipe"), "down[paper:10 *1 | paper:10 *1]");
        tap(&mut b, &mut a, "layout.remove");
        assert_eq!(probe(&b, "recipe"), "paper:10");
        assert_eq!(probe(&b, "undo"), "4");
        for _ in 0..4 {
            tap(&mut b, &mut a, "layout.undo");
        }
        assert_eq!(lyt_write(&b.doc), start);
        assert!(layoutbuild_point(&b, "layout.undo").is_none(), "Undo is off with nothing to undo");
        for _ in 0..4 {
            tap(&mut b, &mut a, "layout.redo");
        }
        assert_eq!(probe(&b, "recipe"), "paper:10");
        assert_eq!(probe(&b, "redo"), "0");
        // Parent selects the split; Remove takes a region and its neighbour its room
        let mut b = open(&mut a, mixed(), false, 0);
        tap(&mut b, &mut a, "layout.region.4");
        tap(&mut b, &mut a, "layout.parent");
        assert_eq!(probe(&b, "sel"), "down:4-5");
        tap(&mut b, &mut a, "layout.region.5");
        tap(&mut b, &mut a, "layout.remove");
        assert_eq!(lyt_leaves(&b.doc).len(), 4);
        tap(&mut b, &mut a, "layout.undo");
        assert_eq!(lyt_leaves(&b.doc).len(), 5);
        canvas_free(&mut a.screen);
        reset();
    }

    // Built to grow: each block's Block tab has one row for each of its registry parameters, and each row's controls
    // are drawn (on some page); a split's and a repeat's Region tab has theirs. Nothing here names a block.
    #[test]
    fn the_inspector_is_generated_from_the_registry() {
        setup();
        let mut a = app(1404, 1872);
        let names_on_pages = |b: &mut LayoutBuild, a: &mut App| {
            let mut names = Vec::new();
            for k in 0..12 {
                b.insp_page = k;
                layoutbuild_draw(b, a);
                if b.insp_page != k {
                    break;
                }
                names.extend(b.spots.iter().map(|s| s.name.clone()));
            }
            names
        };
        let wants = |d: &LytParamDef| -> Vec<String> {
            let n = format!("layout.param.{}", d.key);
            match d.ty {
                LytParamType::Int { .. } | LytParamType::Mm { .. } => vec![format!("{n}.more")],
                LytParamType::Choice(list) => list.iter().map(|(v, _)| format!("{n}.{v}")).collect(),
                _ => vec![n],
            }
        };
        for bd in lyt_blocks() {
            let mut b = open(&mut a, lyt_new(bd.word), false, 0);
            b.tab = Tab::Block;
            let list = items(&b, Tab::Block);
            assert_eq!(list.iter().filter(|it| it.key.is_some()).count(), bd.params.len(), "{}", bd.word);
            let names = names_on_pages(&mut b, &mut a);
            assert!(names.contains(&format!("layout.block.{}", bd.word)), "{}: {names:?}", bd.word);
            assert!(names.contains(&"layout.graft".to_string()));
            for d in bd.params {
                for w in wants(d) {
                    assert!(names.contains(&w), "{}: no {w} in {names:?}", bd.word);
                }
            }
        }
        for (word, params) in [("down", lyt_split_params()), ("repeat", lyt_repeat_params())] {
            let mut b = open(&mut a, lyt_new(word), false, 0);
            let root = b.doc.root;
            select(&mut b, root);
            b.tab = Tab::Region;
            let list = items(&b, Tab::Region);
            assert_eq!(list.iter().filter(|it| it.key.is_some()).count(), lyt_node_params().len() + params.len(), "{word}");
            let names = names_on_pages(&mut b, &mut a);
            for d in lyt_node_params().iter().chain(params) {
                for w in wants(d) {
                    assert!(names.contains(&w), "{word}: no {w} in {names:?}");
                }
            }
        }
        canvas_free(&mut a.screen);
        reset();
    }

    // A choice, a switch and a stepper of the inspector change the layout; the paper grid sets a paper.
    #[test]
    fn the_inspector_edits_the_selected_region() {
        setup();
        let mut a = app(1860, 2480);
        let mut b = open(&mut a, mixed(), false, 0);
        tap(&mut b, &mut a, "layout.region.1");
        tap(&mut b, &mut a, "layout.param.align.center");
        assert_eq!(lyt_param(&b.doc, b.sel, "align"), "center");
        tap(&mut b, &mut a, "layout.param.rule");
        assert_eq!(lyt_param(&b.doc, b.sel, "rule"), "1");
        tap(&mut b, &mut a, "layout.block.checklist");
        assert_eq!(b.doc.node(b.sel).unwrap().word, "checklist");
        tap(&mut b, &mut a, "layout.param.rows.more");
        assert_eq!(lyt_param(&b.doc, b.sel, "rows"), "1");
        tap(&mut b, &mut a, "layout.region.2");
        tap(&mut b, &mut a, "layout.param.kind");
        assert_eq!(probe(&b, "sub"), "paper");
        tap(&mut b, &mut a, &format!("layout.paper.{}", PAPER_GRID.0));
        assert_eq!(lyt_param(&b.doc, b.sel, "kind"), PAPER_GRID.0.to_string());
        assert_eq!(probe(&b, "sub"), "");
        tap(&mut b, &mut a, "layout.tab.region");
        tap(&mut b, &mut a, "layout.size.fixed");
        let (p, i) = lyt_parent(&b.doc, b.sel).unwrap();
        assert!(matches!(b.doc.node(p).unwrap().sizes[i], LytSize::Mm(_)));
        tap(&mut b, &mut a, "layout.param.frame.heavy");
        assert_eq!(lyt_param(&b.doc, b.sel, "frame"), "heavy");
        tap(&mut b, &mut a, "layout.tab.page");
        tap(&mut b, &mut a, "layout.param.weekstart.6");
        assert_eq!(b.doc.head("weekstart"), Some("6"));
        tap(&mut b, &mut a, "layout.param.margins.more");
        assert_eq!((b.doc.head("side"), b.doc.head("bottom")), (Some("600"), Some("600")));
        tap(&mut b, &mut a, "layout.param.mirror");
        assert_eq!(b.doc.head("mirror"), Some("1"));
        assert_eq!(probe(&b, "dirty"), "1");
        canvas_free(&mut a.screen);
        reset();
    }

    // Back takes one layer at a time, then asks before changes are thrown away; Cancel with none closes.
    #[test]
    fn back_asks_before_changes_go() {
        setup();
        let mut a = app(1404, 1872);
        a.asked = Asked::No;
        let mut d = RECT_EMPTY;
        let mut b = open(&mut a, lyt_new("paper"), false, 0);
        assert_eq!(layoutbuild_back(&mut b, &mut a, &mut d), LytBuildResult::Cancel);
        assert!(!b.open);
        let mut b = open(&mut a, lyt_new("paper"), false, 0);
        tap(&mut b, &mut a, "layout.split.down");
        tap(&mut b, &mut a, "layout.name");
        assert_eq!(probe(&b, "keyboard"), "1");
        assert_eq!(layoutbuild_back(&mut b, &mut a, &mut d), LytBuildResult::Redraw);
        assert_eq!(probe(&b, "keyboard"), "0");
        tap(&mut b, &mut a, "layout.start");
        assert_eq!(probe(&b, "sub"), "start");
        layoutbuild_back(&mut b, &mut a, &mut d);
        assert_eq!(probe(&b, "sub"), "");
        assert_eq!(layoutbuild_back(&mut b, &mut a, &mut d), LytBuildResult::Redraw);
        assert_eq!(probe(&b, "asking"), "discard");
        layoutbuild_back(&mut b, &mut a, &mut d);
        assert_eq!(probe(&b, "asking"), "0");
        tap(&mut b, &mut a, "layout.cancel");
        assert_eq!(probe(&b, "asking"), "discard");
        a.asked = Asked::No;
        tap(&mut b, &mut a, "layout.ask.no");
        assert!(b.open);
        tap(&mut b, &mut a, "layout.cancel");
        a.asked = Asked::No;
        assert_eq!(tap(&mut b, &mut a, "layout.ask.yes"), LytBuildResult::Cancel);
        assert!(!b.open && layoutbuild_result(&b).is_none());
        canvas_free(&mut a.screen);
        reset();
    }

    // Use layout gives the layout back, with today's date when Date this page is Today; with other pages on the
    // layout it asks first, and says which was chosen.
    #[test]
    fn use_layout_returns_the_layout_and_asks_about_the_others() {
        setup();
        let mut a = app(1872, 1404);
        a.asked = Asked::No;
        let mut b = open(&mut a, mixed(), true, 0);
        tap(&mut b, &mut a, "layout.tab.page");
        tap(&mut b, &mut a, "layout.param.date.today");
        assert_eq!(tap(&mut b, &mut a, "layout.done"), LytBuildResult::Done);
        let (doc, vars) = layoutbuild_result(&b).unwrap();
        assert_eq!(lyt_recipe(&doc), lyt_recipe(&mixed()));
        assert_eq!(vars.unwrap().get("date"), Some(civil_text(calendar_today()).as_str()));
        assert!(!layoutbuild_apply_all(&b));

        let mut b = open(&mut a, mixed(), false, 4);
        assert_eq!(tap(&mut b, &mut a, "layout.done"), LytBuildResult::Redraw);
        assert_eq!(probe(&b, "asking"), "apply");
        a.asked = Asked::No;
        assert_eq!(tap(&mut b, &mut a, "layout.apply.all"), LytBuildResult::Done);
        assert!(layoutbuild_apply_all(&b));
        // (the open page dated today unless the owner chose None, #527: every page made from a layout has a date)
        assert_eq!(layoutbuild_result(&b).unwrap().1.unwrap().get("date"), Some(civil_text(calendar_today()).as_str()));
        let mut b = open(&mut a, mixed(), false, 4);
        tap(&mut b, &mut a, "layout.tab.page");
        tap(&mut b, &mut a, "layout.param.date.none");
        tap(&mut b, &mut a, "layout.done");
        a.asked = Asked::No;
        assert_eq!(tap(&mut b, &mut a, "layout.apply.all"), LytBuildResult::Done);
        assert!(layoutbuild_result(&b).unwrap().1.is_none());

        let mut b = open(&mut a, mixed(), false, 4);
        tap(&mut b, &mut a, "layout.done");
        a.asked = Asked::No;
        assert_eq!(tap(&mut b, &mut a, "layout.apply.page"), LytBuildResult::Done);
        assert!(!layoutbuild_apply_all(&b));
        canvas_free(&mut a.screen);
        reset();
    }

    // Opened on a page with bindings (review, #493): the preview draws with them, and Date this page adds today's date
    // to them rather than putting a date alone in their place; a page that has a date already is offered no choice.
    #[test]
    fn the_page_bindings_are_kept_and_date_this_page_adds_to_them() {
        setup();
        let mut a = app(1872, 1404);
        a.asked = Asked::No;
        let mut page = LytVars::default();
        page.set("unit", "notes");
        page.set("start", "2027-01");
        page.set("months", "12");
        let mut b = open(&mut a, mixed(), true, 0);
        layoutbuild_page_vars(&mut b, page.clone());
        // (dated today from the start, #527)
        assert_eq!(probe(&b, "vars"), lyt_vars_write(&lyt_vars_dated(&page, calendar_today())));
        tap(&mut b, &mut a, "layout.tab.page");
        tap(&mut b, &mut a, "layout.param.date.today");
        assert_eq!(tap(&mut b, &mut a, "layout.done"), LytBuildResult::Done);
        let vars = layoutbuild_result(&b).unwrap().1.expect("the bindings, dated");
        for k in ["unit", "start", "months"] {
            assert_eq!(vars.get(k), page.get(k), "{k} kept");
        }
        assert_eq!(vars.get("date"), Some(civil_text(calendar_today()).as_str()));

        // a planner's day page: its own date drawn, no Date this page, and Use layout keeps its bindings
        let mut day = LytVars::default();
        day.set("unit", "day");
        day.set("date", "2027-01-06");
        let mut b = open(&mut a, mixed(), true, 0);
        layoutbuild_page_vars(&mut b, day.clone());
        assert_eq!(probe(&b, "vars"), lyt_vars_write(&day));
        tap(&mut b, &mut a, "layout.tab.page");
        assert!(layoutbuild_point(&b, "layout.param.date.today").is_none());
        assert_eq!(tap(&mut b, &mut a, "layout.done"), LytBuildResult::Done);
        assert!(layoutbuild_result(&b).unwrap().1.is_none(), "the page's bindings left as they are");
        canvas_free(&mut a.screen);
        reset();
    }

    // A tap on the question before its frame was shown answers nothing (the second of two quick taps).
    #[test]
    fn a_tap_before_the_question_shows_answers_nothing() {
        setup();
        let mut a = app(1404, 1872);
        let mut b = open(&mut a, lyt_new("paper"), false, 2);
        a.asked = Asked::No;
        tap(&mut b, &mut a, "layout.done");
        assert_eq!(a.asked, Asked::Drawn);
        assert_eq!(tap(&mut b, &mut a, "layout.apply.all"), LytBuildResult::None);
        assert_eq!(probe(&b, "asking"), "apply");
        canvas_free(&mut a.screen);
        reset();
    }

    // Save... names a new layout on the keyboard; on one opened from My layouts it asks first: Save (over it) or Save
    // as new... (the keyboard). The base's library refuses every write, which the toast says; the sheet stays.
    #[test]
    fn save_asks_over_or_new_for_a_saved_layout() {
        setup();
        let mut a = app(1860, 2480);
        let mut b = open(&mut a, mixed(), false, 0);
        tap(&mut b, &mut a, "layout.save");
        assert_eq!(probe(&b, "keyboard"), "1");
        assert_eq!(probe(&b, "asking"), "0");
        for k in ["w", "k", "done"] {
            tap(&mut b, &mut a, &format!("layout.key.{k}"));
        }
        assert_eq!(probe(&b, "keyboard"), "0");
        assert!(b.open && b.from.is_none());

        b.from = Some(("week.layout".to_string(), "Week".to_string()));
        layoutbuild_draw(&mut b, &mut a);
        a.asked = Asked::No;
        tap(&mut b, &mut a, "layout.save");
        assert_eq!(probe(&b, "asking"), "save");
        a.asked = Asked::No;
        tap(&mut b, &mut a, "layout.save.new");
        assert_eq!((probe(&b, "asking").as_str(), probe(&b, "keyboard").as_str()), ("0", "1"));
        tap(&mut b, &mut a, "layout.key.cancel");
        assert_eq!(probe(&b, "keyboard"), "0");
        a.asked = Asked::No;
        tap(&mut b, &mut a, "layout.save");
        a.asked = Asked::No;
        assert_eq!(tap(&mut b, &mut a, "layout.save.over"), LytBuildResult::Redraw);
        assert_eq!(probe(&b, "asking"), "0");
        assert!(b.open);
        canvas_free(&mut a.screen);
        reset();
    }

    // A layout a newer Grimoire made is shown with Cancel and Start over only.
    #[test]
    fn a_newer_layout_offers_cancel_and_start_over() {
        setup();
        let mut a = app(1404, 1872);
        let mut d = lyt_new("paper");
        d.set_head("need", "shapes2");
        assert!(lyt_newer(&d));
        let mut b = open(&mut a, d, false, 0);
        assert_eq!(probe(&b, "newer"), "1");
        let mut names: Vec<&str> = b.spots.iter().map(|s| s.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["layout.cancel", "layout.startover"]);
        tap(&mut b, &mut a, "layout.startover");
        assert_eq!(probe(&b, "newer"), "0");
        assert_eq!(probe(&b, "recipe"), lyt_recipe(&default_doc()));
        assert!(layoutbuild_point(&b, "layout.preview").is_some());
        canvas_free(&mut a.screen);
        reset();
    }

    // The heading's token chips over the keyboard put their token in at the caret; Done sets the text.
    #[test]
    fn the_token_chips_type_a_date() {
        setup();
        let mut a = app(1860, 2480);
        let mut b = open(&mut a, lyt_new("heading"), false, 0);
        tap(&mut b, &mut a, "layout.param.text");
        assert_eq!(probe(&b, "keyboard"), "1");
        assert_eq!(probe(&b, "text"), "{date}");
        tap(&mut b, &mut a, "layout.token.weekday");
        assert_eq!(probe(&b, "text"), "{date}{weekday}");
        assert!(layoutbuild_point(&b, "layout.key.done").is_some());
        tap(&mut b, &mut a, "layout.key.done");
        assert_eq!(probe(&b, "keyboard"), "0");
        assert_eq!(lyt_param(&b.doc, b.sel, "text"), "{date}{weekday}");
        canvas_free(&mut a.screen);
        reset();
    }

    // Save...'s messages and its confirmation fit a toast (two lines at most) in every language and both themes.
    #[test]
    fn the_save_messages_fit_a_toast() {
        setup();
        for lang in ["en", "es", "ja", "pl"] {
            i18n_set(lang);
            for theme in [UiTheme::Gothic, UiTheme::Classic] {
                ui_set_theme(theme);
                for (w, h) in [(1404, 1872), (1860, 2480)] {
                    let room = ui_toast_room(Rect::new(0, 0, w, h));
                    for s in [save_error(LytSaveErr::Full), save_error(LytSaveErr::Exists), save_error(LytSaveErr::Name), tr("Saved to My layouts")] {
                        let n = font_wrap_lines(FontFace::Bold, ui_text_size(), s, room, None);
                        assert!((1..=2).contains(&n), "{lang} {theme:?} {w}: {s:?} on {n} lines");
                    }
                }
            }
        }
        reset();
    }
}
