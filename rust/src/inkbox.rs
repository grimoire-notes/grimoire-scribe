//! inkbox.rs: ink in a box (issue #662): a sheet with one area to write or draw in, of the shape its ink will have where it
//! goes, and larger. The line by hand, the note and a drawn picture of the profile page are made in it.
//!
//! - It feels as a notebook's page does because it is drawn as one: the pen's samples go through liveink.rs as the page's
//!   do, the stroke's own brush puts them on the area's canvas, and their box alone goes on the screen, in a Fast refresh.
//!   Only the pen draws. The refresh in grays waits until the pen rests.
//! - The strokes are kept in the target's own px (300 to the inch), and shown `k` times as large by drawing them again at
//!   `k` times the density: the area is a page at that zoom. So a line has the width of its pen where it will be seen, and
//!   what is on the screen under the pen is, larger, what will be there.
//! - Outside the area nothing is drawn and nothing is kept: a stroke that leaves it ends at its edge, and one that comes
//!   back begins there, as one does that comes down beside it. All of a contact is one step of Undo.
//! - Its host gives it every event (`inkbox_event`) and every tick (`inkbox_tick`), and before the device sleeps or turns,
//!   or the sheet goes for any other reason, calls `inkbox_finish`: a stroke under way is then a stroke that was drawn.

use crate::globalui::GUI_GRAY_MUTED;
use crate::prelude::*;
use crate::profilefile::{group_at, ink_cost, ink_thinned};
use crate::profileview::{note_room, HAND_H, HAND_LIFT, HAND_RULE, HAND_W, NOTE_ROWS, PICTURE_SIDE};

/// What the ink is for: what the sheet is called, and where in the area ink of another size stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InkFor {
    #[default]
    Line,
    Note,
    Picture,
}
/// Where the ink goes, and its size there, in px at 300 to the inch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InkTarget {
    pub what: InkFor,
    pub w: i32,
    pub h: i32,
}
impl InkTarget {
    /// The line by hand, as long as every layout has room for.
    pub fn line() -> InkTarget {
        InkTarget { what: InkFor::Line, w: HAND_W, h: HAND_H }
    }
    /// The note, in a block w px wide: as many rows of it as a block has at the most. It is kept no higher than it is written.
    pub fn note(w: i32) -> InkTarget {
        InkTarget { what: InkFor::Note, w, h: note_room(*NOTE_ROWS.end()) }
    }
    pub fn picture() -> InkTarget {
        InkTarget { what: InkFor::Picture, w: PICTURE_SIDE, h: PICTURE_SIDE }
    }
}

/// What a contact on it asks of its host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InkResult {
    #[default]
    None,
    /// close it, and leave what was there as it was
    Cancel,
    /// keep `inkbox_ink`, and close it
    Use,
}

const H_UNDO: i32 = 1;
const H_ERASE: i32 = 2;
const H_CLEAR: i32 = 3;
const H_CANCEL: i32 = 4;
const H_USE: i32 = 5;
const BUTTONS: [(i32, &str); 5] = [(H_UNDO, "undo"), (H_ERASE, "erase"), (H_CLEAR, "clear"), (H_CANCEL, "cancel"), (H_USE, "use")];

/// The ink's density: the page's.
const DPI: f32 = 300.0;
/// The most it is enlarged: past this a pen's line is no line any more.
const K_MOST: f32 = 3.0;

#[derive(Default)]
pub struct InkBox {
    pub open: bool,
    target: InkTarget,
    /// the pen it writes with, as it was set when the sheet opened
    tool: ToolKind,
    params: ToolParams,
    /// what is written, in the target's px, and the steps back
    page: Page,
    hist: History,
    /// the page has ink there: with none left in it, Use it takes that away
    had: bool,
    /// how often what is written has changed since it opened
    edits: u32,
    /// the Erase button is on
    erasing: bool,
    /// where on the screen its sheet may be (`inkbox_room`); empty, on all of it
    room: Rect,
    /// as last drawn: the sheet, the area on the screen, how many px of it a px of the target is, the area's own canvas, the
    /// buttons' row and how they looked
    rect: Rect,
    area: Rect,
    k: f32,
    ink: Canvas,
    row: Rect,
    looks: Option<[ButtonStyle; 5]>,
    hits: HitList,
    press: Press,
    press_pen: bool,
    pressed: Option<Rect>,
    /// the pen's contact in the area
    live: Option<Live>,
    pen: PenHand,
    /// what the fast refreshes left to be put right (screen px), and since when the pen has rested
    settle: Rect,
    settle_from: u32,
    wear: DuWear,
}

/// A contact of the pen in the area, from its down to its lift.
struct Live {
    act: Act,
    params: ToolParams,
    seed: u32,
    /// the stroke being drawn; None while the pen is outside the area, and in a sweep
    cur: Option<Box<Stroke>>,
    bs: BrushState,
    sm: Smoother,
    /// the last sample, in the target's px
    at: Option<PenSample>,
    /// strokes put on the page so far
    n: usize,
    /// a sweep's: the strokes there were as it began, and the ones it took, each with its place among them
    were: Vec<StrokeId>,
    gone: Vec<(i32, Box<Stroke>)>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Ink,
    /// the precise eraser: a stroke that takes ink away where it goes
    Rub,
    /// the stroke eraser: whole strokes go
    Sweep,
}

/// The pen it writes with: the one last used in a notebook, as it is set there, when that is a pen of ink (opaque, black or
/// nearly, with no grain: the pens Ink edges is for), or else the fineliner as it comes.
pub fn inkbox_pen(st: &Settings) -> (ToolKind, ToolParams) {
    let t = pen_drawing_tool(st);
    let p = st.tools[t.0 as usize];
    if brush_ink_solid(t, brush_tip_current(t), &p, 0) {
        return (t, p);
    }
    let mut p = ToolParams::default();
    tool_params_default(TOOL_FINELINER, &mut p);
    (TOOL_FINELINER, p)
}

/// Opens it for `target`, with the ink the page has there (`now`): as it was left when it was written here, and other ink where
/// the page shows it, no larger than the area. Ink that was left in the box before it was used (`draft`) comes before that.
pub fn inkbox_open(b: &mut InkBox, st: &Settings, target: InkTarget, now: Option<&Group>, draft: Option<&Group>) {
    let (tool, params) = inkbox_pen(st);
    let mut page = *page_new(target.w, target.h, PAPER_BLANK);
    page.strokes = draft.or(now).map_or(Vec::new(), |g| placed(g, target));
    let had = now.is_some();
    *b = InkBox { open: true, target, tool, params, page, had, ..InkBox::default() };
    history_init(&mut b.hist);
    qlog!("inkbox: opened, %d by %d, %d strokes", target.w, target.h, b.page.strokes.len() as i32);
}
/// The strokes of g where the page shows them in the target: a line on its rule, a note from its first row, a picture in
/// the middle.
fn placed(g: &Group, t: InkTarget) -> Vec<Box<Stroke>> {
    if g.w <= 0 || g.h <= 0 {
        return Vec::new();
    }
    let k = (t.w as f32 / g.w as f32).min(t.h as f32 / g.h as f32).min(1.0);
    let (dx, dy) = (t.w - (g.w as f32 * k) as i32, t.h - (g.h as f32 * k) as i32);
    let (dx, dy) = match t.what {
        InkFor::Line => (0, dy),
        InkFor::Note => (0, 0),
        InkFor::Picture => (dx / 2, dy / 2),
    };
    group_at(g, Spot { dx: dx as f32, dy: dy as f32, scale: k })
}

/// Where its sheet may be, before it is drawn: the most of the screen it can have, and its width.
pub fn inkbox_room(b: &mut InkBox, room: Rect) {
    b.room = room;
}

/// Closes it, what it held with it. (`inkbox_finish` first where a stroke may be under way.)
pub fn inkbox_close(b: &mut InkBox) {
    *b = InkBox::default();
}

/// What it holds, at its target's size and with no more points than its lines need, for `profile_part_save`; None when there is
/// nothing to see. A note ends with the row its last ink is in.
pub fn inkbox_ink(b: &InkBox) -> Option<Group> {
    let mut c = Canvas::default();
    if b.page.strokes.is_empty() || canvas_init(&mut c, b.target.w, b.target.h) != 0 {
        return None;
    }
    page_render(&mut c, &b.page, Rect::new(0, 0, b.target.w, b.target.h), DPI);
    let foot = c.px.chunks(c.stride as usize).rposition(|row| row.iter().any(|v| *v < 255))? as i32 + 1;
    let h = match b.target.what {
        InkFor::Note => NOTE_ROWS.map(note_room).find(|h| *h >= foot).unwrap_or(b.target.h).min(b.target.h),
        _ => b.target.h,
    };
    let rubs = b.page.strokes.iter().filter(|s| stroke_is_erase(s)).count();
    Some(ink_thinned(Group {
        w: b.target.w,
        h,
        strokes: b.page.strokes.clone(),
        box_: Rect::new(0, 0, b.target.w, h),
        ink: b.page.strokes.len() - rubs,
        carried: rubs,
        ..Group::default()
    }))
}
/// How often what it holds has changed since it opened; 0: it is as it was.
pub fn inkbox_edits(b: &InkBox) -> u32 {
    b.edits
}
/// How many bytes a file of what it holds has, and what drawing it costs: for its host to say in time that there is an end to
/// the room.
pub fn inkbox_weight(b: &InkBox) -> (usize, f64) {
    let g = Group { w: b.target.w, h: b.target.h, strokes: b.page.strokes.clone(), box_: Rect::new(0, 0, b.target.w, b.target.h), ink: b.page.strokes.len(), ..Group::default() };
    let g = ink_thinned(g);
    (sticker_bytes(&g).map_or(usize::MAX, |b| b.len()), ink_cost(&g))
}
/// The highest a toast may reach to lie neither on the area nor on the buttons, as `App::toast_floor` has it: over the header
/// where it would come down on the sheet; 0 where it does not.
pub fn inkbox_toast_floor(b: &InkBox, a: &App) -> i32 {
    let at = ui_toast_rect(Rect::new(0, 0, a.w, a.h), "");
    let foot = at.y + at.h;
    if b.open && b.rect.y + b.rect.h > foot - ui_toast_max_h() { 1 } else { 0 }
}

/// A stroke is under way: the device neither sleeps nor turns now.
pub fn inkbox_busy(b: &InkBox) -> bool {
    b.live.is_some()
}

/// Ends what is under way as a lift would, and puts the panel right at once: before a sleep, a turn, or the sheet's going.
pub fn inkbox_finish(b: &mut InkBox, a: &mut App) {
    if !b.open {
        return;
    }
    lift(b, a);
    b.press.down = false;
    let released = app_press_release(a, &mut b.pressed);
    app_invalidate(a, released, RefreshMode::Ui);
    settle(b, a);
}

// ---- the sheet ----

fn title(what: InkFor) -> &'static str {
    match what {
        // TRANSLATORS: the title of the sheet in which one line is written by hand for one's own profile page: a signature, a
        // motto. About 1500 px at 64 px.
        InkFor::Line => c_("profile", "A line by hand"),
        InkFor::Note => c_("profile", "A note"),
        // TRANSLATORS: the title of the sheet in which one draws one's own picture for the profile page. About 1500 px at 64
        // px.
        InkFor::Picture => c_("profile", "Your picture"),
    }
}
fn label(id: i32) -> &'static str {
    match id {
        H_UNDO => tr("Undo"),
        // TRANSLATORS: a button under an area one writes in with the pen: while it is on, the pen erases. Five buttons share a
        // row, each 290 px wide at 44 px: Undo, Erase, Clear, Cancel, Use it.
        H_ERASE => c_("ink", "Erase"),
        H_CLEAR => tr("Clear"),
        H_CANCEL => tr("Cancel"),
        // TRANSLATORS: as Erase: closes the sheet and puts what was written on the profile page.
        _ => c_("ink", "Use it"),
    }
}
/// How the buttons look now, in BUTTONS' order.
fn looks(b: &InkBox) -> [ButtonStyle; 5] {
    let on = |on: bool, st: ButtonStyle| if on { st } else { ButtonStyle::Disabled };
    let ink = !b.page.strokes.is_empty();
    [
        on(history_can_undo(&b.hist), ButtonStyle::Plain),
        if b.erasing { ButtonStyle::Selected } else { ButtonStyle::Plain },
        on(ink, ButtonStyle::Plain),
        ButtonStyle::Plain,
        on(ink || b.had, ButtonStyle::Primary),
    ]
}

/// How it is laid out on a screen: the sheet, the frame round the area, the area, how much larger it is, and the row of
/// buttons.
fn places(b: &InkBox, aw: i32, ah: i32) -> (Rect, Rect, Rect, f32, Rect) {
    let t = b.target;
    let (side, top) = (ui_px(40.0), crate::globalui::gui_sheet_top());
    let room = if rect_is_empty(b.room) { Rect::new(side, top, aw - 2 * side, ah - top - side) } else { b.room };
    let (bh, gap) = (ui_px(120.0), ui_px(30.0));
    // (the frame's own lines, and white between them and the ink)
    let air = ui_px(12.0).max(4 * ui_unit());
    let probe = ui_sheet_inner(Rect::new(room.x, 0, room.w, ah), true);
    let inset = ah - probe.y - probe.h;
    let room_w = probe.w - 2 * air;
    let room_h = room.h - probe.y - 2 * air - gap - bh - inset;
    let k = (room_w as f32 / t.w.max(1) as f32).min(room_h as f32 / t.h.max(1) as f32).clamp(0.1, K_MOST);
    let (w, h) = ((t.w as f32 * k) as i32, (t.h as f32 * k) as i32);
    let card_h = probe.y + 2 * air + h + gap + bh + inset;
    let card = Rect::new(room.x, ((ah - card_h) / 2).max(room.y), room.w, card_h);
    let in_ = ui_sheet_inner(card, true);
    let frame = Rect::new(in_.x + (in_.w - w - 2 * air) / 2, in_.y, w + 2 * air, h + 2 * air);
    let area = Rect::new(frame.x + air, frame.y + air, w, h);
    (card, frame, area, k, Rect::new(in_.x, frame.y + frame.h + gap, in_.w, bh))
}

/// Draws it into a.screen, on whatever it stands over; its rect.
pub fn inkbox_draw(b: &mut InkBox, a: &mut App) -> Rect {
    lift(b, a); // (the area may move under the pen)
    b.pressed = None;
    let (card, frame, area, k, row) = places(b, a.w, a.h);
    let c = &mut a.screen;
    ui_sheet(c, card, title(b.target.what));
    ui_well(c, frame, 0, 0, ui_px(3.0));
    (b.rect, b.area, b.row) = (card, area, row);
    if b.ink.w != area.w || b.ink.h != area.h || b.k != k {
        b.k = k;
        if canvas_init(&mut b.ink, area.w, area.h) != 0 {
            qlog!("inkbox: no memory for the area");
        }
        let whole = whole(b);
        render(b, whole);
    }
    lay(b, c, whole(b));
    hits_clear(&mut b.hits);
    b.looks = None;
    draw_row(b, c);
    b.settle = RECT_EMPTY;
    b.rect
}
/// The buttons, where they look otherwise than they did: whether any does.
fn draw_row(b: &mut InkBox, c: &mut Canvas) -> bool {
    let now = looks(b);
    if b.looks == Some(now) {
        return false;
    }
    let gap = ui_px(24.0);
    // (what is done to the ink at the left, what is done with it at the right)
    let w = (b.row.w - 6 * gap) / 5;
    for (i, (id, _)) in BUTTONS.iter().enumerate() {
        let x = if i < 3 { b.row.x + i as i32 * (w + gap) } else { b.row.x + b.row.w - (5 - i as i32) * (w + gap) + gap };
        let r = Rect::new(x, b.row.y, w, b.row.h);
        if b.looks.is_none_or(|was| was[i] != now[i]) {
            if b.looks.is_some() {
                canvas_fill(c, r, 255);
            }
            ui_button(c, r, IconKind::None, label(*id), now[i]);
        }
        if b.looks.is_none() {
            hits_add(&mut b.hits, r, *id, 0);
        }
    }
    b.looks = Some(now);
    true
}

fn whole(b: &InkBox) -> Rect {
    Rect::new(0, 0, b.ink.w, b.ink.h)
}
/// The part of the area a box of the target's px is in, with a px round it.
fn shown(b: &InkBox, r: Rect) -> Rect {
    if rect_is_empty(r) {
        return RECT_EMPTY;
    }
    let (x, y) = ((r.x as f32 * b.k).floor() as i32 - 1, (r.y as f32 * b.k).floor() as i32 - 1);
    let (x1, y1) = (((r.x + r.w) as f32 * b.k).ceil() as i32 + 1, ((r.y + r.h) as f32 * b.k).ceil() as i32 + 1);
    rect_intersect(Rect::new(x, y, x1 - x, y1 - y), whole(b))
}
/// Draws part r of the area's canvas again from the strokes, as they were drawn under the pen.
fn render(b: &mut InkBox, r: Rect) {
    if rect_is_empty(r) {
        return;
    }
    let mut p = page_new(b.ink.w, b.ink.h, PAPER_BLANK);
    let spot = Spot { dx: 0.0, dy: 0.0, scale: b.k };
    let meets = |s: &Stroke| is_floor_marker(s) || rect_overlaps(shown(b, s.bbox), r);
    p.strokes = b.page.strokes.iter().filter(|s| meets(s)).map(|s| translated(s, spot, DPI * b.k)).collect();
    page_render(&mut b.ink, &p, r, DPI * b.k);
}
/// Part d of the area on the screen's canvas: the ink, and over it the rule a line is written on, which no eraser takes. It is
/// quieter than the ink, and as much higher than the page's as the letters are to stand over that one.
fn lay(b: &InkBox, c: &mut Canvas, d: Rect) {
    let at = Rect::new(b.area.x + d.x, b.area.y + d.y, d.w, d.h);
    canvas_blit(c, &b.ink, d, at.x, at.y);
    if b.target.what == InkFor::Line {
        let rule = rect_intersect(Rect::new(b.area.x, b.area.y + ((HAND_RULE - HAND_LIFT) as f32 * b.k) as i32, b.area.w, ui_stroke(ui_px(2.0))), at);
        // (under the ink: what is written on it stays black)
        let gray = ui_gray(GUI_GRAY_MUTED);
        for y in rule.y..rule.y + rule.h {
            for px in &mut c.px[(y * c.stride + rule.x) as usize..(y * c.stride + rule.x + rule.w) as usize] {
                *px = (*px).min(gray);
            }
        }
    }
}
/// Puts part d of the area on the screen.
fn show(b: &InkBox, a: &mut App, d: Rect, mode: RefreshMode) {
    let d = rect_intersect(d, whole(b));
    if rect_is_empty(d) {
        return;
    }
    lay(b, &mut a.screen, d);
    app_invalidate(a, Rect::new(b.area.x + d.x, b.area.y + d.y, d.w, d.h), mode);
}

// ---- the pen in the area ----

fn begin(b: &mut InkBox, a: &App, ev: &InEvent) {
    let st = &a.settings;
    // (the pen's eraser end, and its button where that erases, as on a page; the sheet's own Erase for a pen with neither)
    let erase = b.erasing || ev.eraser || (ev.side_button && st.side_button == 1);
    let (act, params) = match pen_stroke(st, true, false).act {
        _ if !erase => (Act::Ink, b.params),
        // (as large on the glass as it is on a page)
        PenAct::Precise => (Act::Rub, eraser_at_zoom(&st.tools[TOOL_ERASER.0 as usize], DPI * b.k / a.dpi)),
        _ => (Act::Sweep, st.tools[TOOL_ERASER.0 as usize]),
    };
    b.live = Some(Live {
        act,
        params,
        seed: ev.t_ms.wrapping_mul(2_654_435_761) ^ (ev.x * 97.0) as u32,
        cur: None,
        bs: BrushState::default(),
        sm: Smoother::default(),
        at: None,
        n: 0,
        were: if act == Act::Sweep { b.page.strokes.iter().map(|s| stroke_id(s)).collect() } else { Vec::new() },
        gone: Vec::new(),
    });
    ink_live(act != Act::Ink);
}

fn sample(b: &mut InkBox, a: &mut App, ev: &InEvent) {
    let (k, w, h) = (b.k, b.target.w as f32, b.target.h as f32);
    let mut p = PenSample { x: ev.x - b.area.x as f32, y: ev.y - b.area.y as f32, pressure: ev.pressure, tilt_x: ev.tilt_x, tilt_y: ev.tilt_y, t_ms: in_sample_ms(ev) };
    let Some(l) = b.live.as_mut() else { return };
    if l.act == Act::Sweep {
        (p.x, p.y) = (p.x / k, p.y / k);
        let from = l.at.replace(p).unwrap_or(p);
        let r = mm_to_px(lerpf(l.params.size_min_mm, l.params.size_max_mm, brush_pressure(&l.params, p.pressure)), a.dpi) * 0.5 / k;
        let d = sweep(b, from, p, r);
        show(b, a, d, RefreshMode::Fast);
        return;
    }
    ink_sample(&mut l.sm, l.params.smoothing, &mut p, ev.gap, k);
    let inside = |p: &PenSample| (0.0..=w).contains(&p.x) && (0.0..=h).contains(&p.y);
    let from = l.at.replace(p);
    let d = match (from.filter(inside), inside(&p)) {
        (Some(_), true) => point(b, &p),
        (None, true) => {
            let edge = from.map(|out| crossing(&p, &out, w, h, out.t_ms));
            let d = edge.map_or(RECT_EMPTY, |e| point(b, &e));
            rect_union(d, point(b, &p))
        }
        (Some(was), false) => {
            let d = point(b, &crossing(&was, &p, w, h, p.t_ms));
            stroke_ends(b);
            d
        }
        (None, false) => RECT_EMPTY,
    };
    show(b, a, d, RefreshMode::Fast);
}
/// Where the way from a point in the area to one outside it crosses its edge, at time t.
fn crossing(inside: &PenSample, out: &PenSample, w: f32, h: f32, t_ms: u32) -> PenSample {
    let mut t = 1.0f32;
    for (a, b, most) in [(inside.x, out.x, w), (inside.y, out.y, h)] {
        if b < 0.0 {
            t = t.min(a / (a - b));
        } else if b > most {
            t = t.min((most - a) / (b - a));
        }
    }
    let on = |a: f32, b: f32| lerpf(a, b, t);
    let mut p = PenSample { x: on(inside.x, out.x).clamp(0.0, w), y: on(inside.y, out.y).clamp(0.0, h), pressure: on(inside.pressure, out.pressure), t_ms, ..*inside };
    sample_as_stored(&mut p);
    p
}

/// A point more of the stroke under way, a new one where there is none: what it drew of the area.
fn point(b: &mut InkBox, p: &PenSample) -> Rect {
    let (k, tool) = (b.k, b.tool);
    let n = b.page.strokes.len() as u32;
    let Some(l) = b.live.as_mut() else { return RECT_EMPTY };
    if l.cur.is_none() {
        let seed = l.seed ^ n.wrapping_mul(40503);
        let mut s = if l.act == Act::Rub { stroke_new(TOOL_ERASER, &l.params, erase_seed(TOOL_ERASER, seed)) } else { stroke_new(tool, &l.params, seed) };
        stroke_mark_tip(&mut s);
        // (the area's paper is white: nothing else for an eraser to bring back)
        stroke_brush_begin(&mut l.bs, &s, DPI * k, None, 0, 0, 0);
        l.cur = Some(s);
    }
    if let Some(s) = l.cur.as_deref_mut() {
        stroke_append(s, p, DPI);
    }
    brush_add(&mut l.bs, &mut b.ink, &PenSample { x: p.x * k, y: p.y * k, ..*p })
}
/// The stroke under way kept, but one of the eraser's that took nothing.
fn stroke_ends(b: &mut InkBox) {
    let Some(l) = b.live.as_mut() else { return };
    let Some(s) = l.cur.take() else { return };
    let box_ = s.bbox;
    if s.pts.is_empty() || (l.act == Act::Rub && !l.bs.restored) {
        return;
    }
    l.n += 1;
    let rub = l.act == Act::Rub;
    let worn = if rub { crate::editor::stroke_wear_area(&s, DPI) } else { 0.0 };
    page_add(&mut b.page, s);
    rests(b, box_, worn);
}
/// Part r of the target has changed under fast refreshes, `worn` px of it back to paper: to be put right when the pen rests.
fn rests(b: &mut InkBox, r: Rect, worn: f64) {
    let d = shown(b, r);
    if rect_is_empty(d) {
        return;
    }
    let d = Rect::new(b.area.x + d.x, b.area.y + d.y, d.w, d.h);
    b.settle = rect_union(b.settle, d);
    du_wear_add(&mut b.wear, d, (worn * b.k as f64 * b.k as f64) as i64, now_ms());
}
/// The stroke eraser from one point to the next, r px round it: what of the area it changed.
fn sweep(b: &mut InkBox, from: PenSample, to: PenSample, r: f32) -> Rect {
    let Some(l) = b.live.as_mut() else { return RECT_EMPTY };
    let (mut d, mut worn) = (RECT_EMPTY, 0.0);
    for i in (0..b.page.strokes.len()).rev() {
        let s = &b.page.strokes[i];
        // (an eraser's stroke stays: without it the ink it covers would come back)
        if (stroke_is_erase(s) && !stroke_white_cells(s)) || !stroke_hit_segment(s, from.x, from.y, to.x, to.y, r, DPI) {
            continue;
        }
        let s = page_remove(&mut b.page, i as i32);
        d = rect_union(d, s.bbox);
        worn += crate::editor::stroke_wear_area(&s, DPI);
        let at = l.were.iter().position(|id| *id == stroke_id(&s)).unwrap_or(i);
        l.gone.push((at as i32, s));
    }
    rests(b, d, worn);
    let d = shown(b, d);
    render(b, d);
    d
}

/// The pen has lifted, or what is under way ends for another reason: all of it is one step of Undo.
fn lift(b: &mut InkBox, a: &App) {
    stroke_ends(b);
    let Some(mut l) = b.live.take() else { return };
    ink_lifted();
    b.edits += (l.n > 0 || !l.gone.is_empty()) as u32;
    if l.n > 0 {
        history_push_add_last(&mut b.hist, &b.page, l.n);
    }
    if !l.gone.is_empty() {
        l.gone.sort_by_key(|g| g.0);
        let (at, strokes): (Vec<i32>, Vec<Box<Stroke>>) = l.gone.into_iter().unzip();
        history_push_erase(&mut b.hist, &at, strokes);
    }
    b.settle_from = now_ms();
    if a.asleep {
        b.settle = RECT_EMPTY; // (nothing of it is on the panel)
    }
}

/// What the fast refreshes left, put right, and the buttons with it.
fn settle(b: &mut InkBox, a: &mut App) {
    let r = std::mem::take(&mut b.settle);
    if du_wear_due(&b.wear, a.w, a.h) {
        app_invalidate(a, rect_union(r, b.wear.rect), RefreshMode::Clean);
        b.wear = DuWear::default();
    } else if !rect_is_empty(r) {
        ink_settle(a, r);
    }
    if draw_row(b, &mut a.screen) {
        app_invalidate(a, b.row, RefreshMode::Ui);
    }
}

/// From its host's tick, while it is open: once the pen rests, the refresh in grays that a page gets then.
pub fn inkbox_tick(b: &mut InkBox, a: &mut App, now: u32) {
    let due = !rect_is_empty(b.settle) || b.looks.is_some_and(|l| l != looks(b));
    if !b.open || b.live.is_some() || b.press.down || !due {
        return;
    }
    if ink_paused(now, b.settle_from, b.pen.near, b.pen.left) && !ink_settle_waits(a, b.settle) {
        settle(b, a);
    }
}

// ---- the events ----

/// Every event of the pen and of fingers, while it is open. In the area only the pen draws, a finger or a palm does nothing
/// there; the buttons take both, but not the hand that holds the pen (PenHand), nor a palm.
pub fn inkbox_event(b: &mut InkBox, a: &mut App, ev: &InEvent) -> InkResult {
    if !b.open {
        return InkResult::None;
    }
    let now = now_ms();
    let pen = matches!(ev.type_, InType::PenDown | InType::PenMove | InType::PenUp);
    if pen || ev.type_ == InType::PenHover {
        b.pen.hover(true, now);
    } else if ev.type_ == InType::PenLeave {
        lift(b, a); // (its lift was lost)
        b.pen.hover(false, now);
    }
    let phase = app_pointer_phase(ev);
    if phase < 0 {
        return InkResult::None;
    }
    if pen && phase == 2 {
        b.pen.up = now;
    }
    if b.live.is_some() {
        match (pen, phase) {
            (true, 1) => sample(b, a, ev),
            (true, 2) => lift(b, a),
            (true, _) => {
                lift(b, a); // (its lift was lost)
                return down(b, a, ev, true);
            }
            // (a hand laid down while the pen draws changes nothing)
            (false, _) => {}
        }
        return InkResult::None;
    }
    if !pen && b.press.down && b.press_pen {
        return InkResult::None;
    }
    if phase == 0 {
        return down(b, a, ev, pen);
    }
    if !b.press.down {
        return InkResult::None;
    }
    let broad = !pen && ev.value & TOUCH_F_BROAD != 0;
    if !pen && (broad || touch_cancelled(ev) || b.pen.holds(now)) {
        b.press.down = false;
        let released = app_press_release(a, &mut b.pressed);
        app_invalidate(a, released, RefreshMode::Ui);
        return InkResult::None;
    }
    press_move(&mut b.press, ev.x, ev.y);
    if phase != 2 {
        return InkResult::None;
    }
    b.press.down = false;
    let released = app_press_release(a, &mut b.pressed);
    app_invalidate(a, released, RefreshMode::Ui);
    tap(b, a)
}

fn down(b: &mut InkBox, a: &mut App, ev: &InEvent, pen: bool) -> InkResult {
    let on = hits_find(&b.hits, ev.x, ev.y).copied();
    // (a stroke may begin beside the area and go into it: what is not a button is there to write from)
    let on_area = rect_contains(b.area, ev.x as i32, ev.y as i32) || (pen && on.is_none());
    if !pen && (on_area || ev.value & TOUCH_F_BROAD != 0 || b.pen.holds(now_ms())) {
        return InkResult::None;
    }
    let released = app_press_release(a, &mut b.pressed);
    app_invalidate(a, released, RefreshMode::Ui);
    b.press.down = false;
    if on_area {
        begin(b, a, ev);
        sample(b, a, ev);
        return InkResult::None;
    }
    press_begin(&mut b.press, ev.x, ev.y, ev.t_ms);
    b.press_pen = pen;
    if let Some(h) = on.filter(|h| works(b, h.id)) {
        app_press_feedback(a, h.r);
        b.pressed = Some(h.r);
    }
    InkResult::None
}
/// Whether button `id` has anything to do.
fn works(b: &InkBox, id: i32) -> bool {
    BUTTONS.iter().position(|x| x.0 == id).is_some_and(|i| looks(b)[i] != ButtonStyle::Disabled)
}

fn tap(b: &mut InkBox, a: &mut App) -> InkResult {
    let Some(h) = hits_find(&b.hits, b.press.x0, b.press.y0).copied().filter(|h| press_is_tap(&b.press, h.r) && works(b, h.id)) else {
        return InkResult::None;
    };
    // (a hand that slides over it empties nothing and closes nothing)
    if !b.press_pen && b.press.moved && h.id != H_UNDO && h.id != H_ERASE {
        return InkResult::None;
    }
    let mut d = RECT_EMPTY;
    b.edits += matches!(h.id, H_UNDO | H_CLEAR) as u32;
    match h.id {
        H_UNDO => {
            history_undo(&mut b.hist, &mut b.page, &mut d);
        }
        H_CLEAR => {
            d = b.page.strokes.iter().fold(RECT_EMPTY, |d, s| rect_union(d, s.bbox));
            history_push_clear(&mut b.hist, &mut b.page);
        }
        H_ERASE => b.erasing = !b.erasing,
        H_CANCEL => return InkResult::Cancel,
        _ => return InkResult::Use,
    }
    let d = shown(b, d);
    render(b, d);
    show(b, a, d, RefreshMode::Ui);
    settle(b, a);
    InkResult::None
}

// ---- for the headless runner ----

/// The runner's "inkbox.*" keys: open, area (its rect on the screen, "x y w h"), scale (percent), strokes, ink (1 when there
/// is something to keep), erase (1 while Erase is on), live (1 while a stroke is under way), pen (the tool's number).
pub fn inkbox_probe(b: &InkBox, key: &str) -> Option<String> {
    let r = b.area;
    Some(match key {
        "open" => (b.open as i32).to_string(),
        "area" => format!("{} {} {} {}", r.x, r.y, r.w, r.h),
        "scale" => ((b.k * 100.0) as i32).to_string(),
        "strokes" => b.page.strokes.len().to_string(),
        "ink" => (inkbox_ink(b).is_some() as i32).to_string(),
        "erase" => (b.erasing as i32).to_string(),
        "live" => (b.live.is_some() as i32).to_string(),
        "pen" => b.tool.0.to_string(),
        _ => return None,
    })
}
/// Where the runner's `inkbox.NAME` touches: undo, erase, clear, cancel, use, or X.Y, a point of the area in percent of its
/// sides. None with it closed.
pub fn inkbox_point(b: &InkBox, name: &str) -> Option<(f32, f32)> {
    if !b.open {
        return None;
    }
    if let Some((x, y)) = name.split_once('.') {
        let at = |v: &str, from: i32, len: i32| v.parse::<f32>().ok().map(|v| from as f32 + v * len as f32 / 100.0);
        return Some((at(x, b.area.x, b.area.w)?, at(y, b.area.y, b.area.h)?));
    }
    let id = BUTTONS.iter().find(|x| x.1 == name)?.0;
    let r = b.hits.h.iter().find(|h| h.id == id)?.r;
    Some(((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liveink::ink_live_now;
    use crate::profilefile::{profile_part_save, profile_parts, tests::root, Art, Part};
    use crate::profilelayout::{PAGE_H, PAGE_W};

    const SCREENS: [(i32, i32, f32); 5] = [(1860, 2480, 300.0), (2480, 1860, 300.0), (1404, 1872, 300.0), (1872, 1404, 300.0), (1404, 1872, 227.0)];

    fn app(w: i32, h: i32, dpi: f32) -> App {
        #[cfg(feature = "sim")]
        {
            // (the simulator's panel, with no window and no script: a button pressed shows on it at once)
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
        }
        ui_init(dpi);
        let mut a = App { w, h, dpi, ..App::default() };
        settings_default(&mut a.settings);
        a.settings.current_tool = TOOL_BALLPOINT;
        assert_eq!(canvas_init(&mut a.screen, w, h), 0);
        a
    }
    fn opened(a: &mut App, t: InkTarget, ink: Option<&Group>) -> InkBox {
        let mut b = InkBox::default();
        inkbox_open(&mut b, &a.settings, t, ink, None);
        inkbox_draw(&mut b, a);
        b
    }
    fn ev(type_: InType, at: (f32, f32), pressure: f32) -> InEvent {
        let t = now_ms();
        InEvent { type_, x: at.0, y: at.1, pressure, t_ms: t, k_ms: t, ..InEvent::default() }
    }
    /// The pen through these points of the target.
    fn write(b: &mut InkBox, a: &mut App, pts: &[(f32, f32)]) {
        write_with(b, a, pts, false);
    }
    fn write_with(b: &mut InkBox, a: &mut App, pts: &[(f32, f32)], eraser: bool) {
        let on = |b: &InkBox, p: (f32, f32)| (b.area.x as f32 + p.0 * b.k, b.area.y as f32 + p.1 * b.k);
        for (i, p) in pts.iter().enumerate() {
            let e = InEvent { eraser, ..ev(if i == 0 { InType::PenDown } else { InType::PenMove }, on(b, *p), 0.3 + 0.6 * (i % 7) as f32 / 7.0) };
            assert_eq!(inkbox_event(b, a, &e), InkResult::None);
        }
        inkbox_event(b, a, &ev(InType::PenUp, on(b, *pts.last().unwrap()), 0.0));
    }
    fn tap_on(b: &mut InkBox, a: &mut App, name: &str, pen: bool) -> InkResult {
        let at = inkbox_point(b, name).unwrap();
        let (down, up) = if pen { (InType::PenDown, InType::PenUp) } else { (InType::TouchDown, InType::TouchUp) };
        inkbox_event(b, a, &ev(down, at, 0.5));
        inkbox_event(b, a, &ev(up, at, 0.0))
    }
    /// A wave across w px at height y.
    fn wave(w: i32, y: f32) -> Vec<(f32, f32)> {
        (0..60).map(|i| (12.0 + i as f32 * (w - 24) as f32 / 59.0, y + 9.0 * (i as f32 * 0.7).sin())).collect()
    }
    fn same(p: &[Box<Stroke>], q: &[Box<Stroke>]) -> bool {
        let bits = |s: &Stroke| s.pts.iter().map(|p| [p.x.to_bits(), p.y.to_bits(), p.pressure.to_bits(), p.t_ms]).collect::<Vec<_>>();
        p.len() == q.len() && p.iter().zip(q).all(|(p, q)| (p.tool, p.seed, p.ext, bits(p)) == (q.tool, q.seed, q.ext, bits(q)))
    }

    /// Whether two drawings are one to the eye: an edge a part of a px elsewhere, and none that is not in both.
    fn like(p: &Canvas, q: &Canvas) -> bool {
        let dark = |c: &Canvas, x: i32, y: i32| c.px[(y * c.stride + x) as usize] < 128;
        let near = |c: &Canvas, x: i32, y: i32| (-1..=1).any(|dy| (-1..=1).any(|dx| (0..c.w).contains(&(x + dx)) && (0..c.h).contains(&(y + dy)) && dark(c, x + dx, y + dy)));
        (p.w, p.h) == (q.w, q.h) && (0..p.h).all(|y| (0..p.w).all(|x| (!dark(p, x, y) || near(q, x, y)) && (!dark(q, x, y) || near(p, x, y))))
    }

    /// What the pen drew is, pixel for pixel, what its strokes draw again, however the pens' edges are drawn.
    #[test]
    fn the_ink_under_the_pen_is_the_ink_that_is_kept() {
        for edges in [InkEdges::Smooth, InkEdges::Solid] {
            ink_edges_as(edges, || {
                for tool in [TOOL_BALLPOINT, TOOL_FOUNTAIN, TOOL_INK_PEN, TOOL_PENCIL] {
                    let mut a = app(1860, 2480, 300.0);
                    a.settings.current_tool = tool;
                    a.settings.eraser_mode = 1;
                    let mut b = opened(&mut a, InkTarget::note(620), None);
                    write(&mut b, &mut a, &wave(620, 60.0));
                    write(&mut b, &mut a, &wave(620, 66.0));
                    write_with(&mut b, &mut a, &[(200.0, 20.0), (210.0, 60.0), (220.0, 100.0)], true);
                    assert_eq!(b.page.strokes.len(), 3, "{tool:?}: the precise eraser is a stroke");
                    let live = b.ink.px.clone();
                    let all = whole(&b);
                    render(&mut b, all);
                    assert!(live == b.ink.px, "{tool:?} {edges:?}");
                    let on = |x: i32, y: i32| a.screen.px[((b.area.y + y) * a.screen.stride + b.area.x + x) as usize];
                    assert!((0..b.area.h).all(|y| (0..b.area.w).all(|x| on(x, y) == b.ink.px[(y * b.ink.stride + x) as usize])));
                }
            });
        }
    }

    /// A line has its pen's width where it will be seen, and that much more in the box.
    #[test]
    fn a_line_is_as_wide_on_the_page_as_its_pen() {
        let mut a = app(1860, 2480, 300.0);
        for f in [0, 1] {
            let p = &mut a.settings.tools[TOOL_BALLPOINT.0 as usize];
            *if f == 0 { &mut p.size_min_mm } else { &mut p.size_max_mm } = 0.5;
        }
        let mut b = opened(&mut a, InkTarget::line(), None);
        assert!(b.k > 2.5, "{}", b.k);
        write(&mut b, &mut a, &(0..80).map(|i| (20.0 + 7.0 * i as f32, 40.0)).collect::<Vec<_>>());
        let thick = |c: &Canvas| (0..c.h).map(|y| (255 - c.px[(y * c.stride + c.w / 2) as usize]) as f32 / 255.0).sum::<f32>();
        let g = inkbox_ink(&b).unwrap();
        let mut c = Canvas::default();
        canvas_init(&mut c, g.w, g.h);
        let mut p = page_new(g.w, g.h, PAPER_BLANK);
        p.strokes = g.strokes;
        page_render(&mut c, &p, Rect::new(0, 0, g.w, g.h), DPI);
        // (half a millimeter: 5.9 px, less at its soft edges. One a third as wide would be 2)
        assert!((4.0..=6.5).contains(&thick(&c)), "{}", thick(&c));
        let larger = thick(&b.ink) / thick(&c);
        assert!((larger - b.k).abs() < 0.15 * b.k, "{larger} for {}", b.k);
    }

    /// A line is written on its rule: its letters' feet are on it and their tails under it, in the box and on the page; and an
    /// eraser that goes over the rule leaves it there.
    #[test]
    fn a_line_is_written_on_its_rule() {
        let mut a = app(1860, 2480, 300.0);
        a.settings.eraser_mode = 1;
        let mut b = opened(&mut a, InkTarget::line(), None);
        let y = b.area.y + ((HAND_RULE - HAND_LIFT) as f32 * b.k) as i32;
        let rule = |b: &InkBox, a: &App| (b.area.x..b.area.x + b.area.w).all(|x| a.screen.px[(y * a.screen.stride + x) as usize] <= GUI_GRAY_MUTED);
        assert!(rule(&b, &a));
        let on = (HAND_RULE - HAND_LIFT) as f32;
        let tail = |x: f32| [(x, 50.0), (x, on), (x, on + 24.0)];
        write(&mut b, &mut a, &tail(200.0));
        write(&mut b, &mut a, &tail(300.0));
        write_with(&mut b, &mut a, &tail(300.0), true);
        assert!(rule(&b, &a));
        inkbox_draw(&mut b, &mut a);
        assert!(rule(&b, &a));
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, PAGE_W, PAGE_H), 0);
        let (p, line) = (crate::profilefile::Profile::default(), inkbox_ink(&b));
        assert_eq!(line.as_ref().map(|g| g.h), Some(HAND_H));
        let parts = crate::profilefile::ProfileParts { line, ..Default::default() };
        let v = crate::profileview::View { profile: &p, parts: &parts, covers: &p.covers, counting: false, books: Some(1), visitor: true, shown_w: PAGE_W };
        let page = crate::profileview::profile_draw(&mut c, &v);
        let head = page.blocks[0].1;
        let dark = |x: i32, y: i32| c.px[(y * c.stride + x) as usize] < 128;
        let on = (head.y..head.y + head.h).find(|y| (head.x..head.x + 400).all(|x| dark(x, *y))).expect("the rule");
        // (the letter's middle, 4 px in from the page's edge: over the rule and under it)
        assert!([-20, -4, 12].iter().all(|d| dark(head.x + 204, on + d)) && !dark(head.x + 304, on + 12));
        // a letter that ends on the box's rule is clear of the page's
        let mut b = opened(&mut a, InkTarget::line(), None);
        write(&mut b, &mut a, &[(400.0, 40.0), (400.0, (HAND_RULE - HAND_LIFT) as f32)]);
        let parts = crate::profilefile::ProfileParts { line: inkbox_ink(&b), ..Default::default() };
        let v = crate::profileview::View { parts: &parts, ..v };
        crate::profileview::profile_draw(&mut c, &v);
        let dark = |x: i32, y: i32| c.px[(y * c.stride + x) as usize] < 128;
        assert!(dark(head.x + 404, on - 12) && !dark(head.x + 404, on - 2), "it stands in its rule");
    }

    /// What it keeps it opens again, in place, through the profile's own files.
    #[test]
    fn it_opens_what_it_kept() {
        root("inkbox-again");
        let mut a = app(1860, 2480, 300.0);
        for (t, part) in [(InkTarget::line(), Part::Line), (InkTarget::note(932), Part::Note), (InkTarget::picture(), Part::Picture)] {
            let mut b = opened(&mut a, t, None);
            assert!(inkbox_ink(&b).is_none(), "nothing yet");
            write(&mut b, &mut a, &wave(t.w, 30.0));
            write(&mut b, &mut a, &wave(t.w, 48.0));
            assert_eq!(tap_on(&mut b, &mut a, "use", true), InkResult::Use);
            let g = inkbox_ink(&b).unwrap();
            // (a note is as high as the rows it fills, four at the least)
            assert_eq!((g.w, g.h, g.ink, g.carried), (t.w, if part == Part::Note { note_room(4) } else { t.h }, 2, 0));
            profile_part_save(part, Some(&Art::Ink(g))).unwrap();
            let parts = profile_parts();
            let kept = match (part, parts.picture) {
                (Part::Picture, Some(Art::Ink(g))) => Some(g),
                (Part::Line, _) => parts.line,
                _ => parts.note,
            }
            .unwrap();
            let mut again = opened(&mut a, t, Some(&kept));
            assert!(same(&again.page.strokes, &kept.strokes) && again.had && inkbox_edits(&again) == 0, "{part:?}");
            assert!(like(&again.ink, &b.ink), "{part:?}");
            // (and what was left in it before it was used comes before what the page has, whose ink it still takes away)
            let had = again.page.strokes.clone();
            write(&mut again, &mut a, &wave(t.w, 60.0));
            let left = inkbox_ink(&again).unwrap();
            let mut b = InkBox::default();
            inkbox_open(&mut b, &a.settings, t, None, Some(&left));
            assert!(same(&b.page.strokes, &left.strokes) && b.page.strokes.len() == had.len() + 1 && !b.had, "{part:?}");
        }
    }

    /// Ink of another size stands where the page shows it, and is made smaller, its lines with it, where it is larger.
    #[test]
    fn other_ink_opens_where_the_page_has_it() {
        let mut a = app(1860, 2480, 300.0);
        let mut b = opened(&mut a, InkTarget { what: InkFor::Picture, w: 200, h: 60 }, None);
        write(&mut b, &mut a, &[(10.0, 10.0), (190.0, 50.0)]);
        let small = inkbox_ink(&b).unwrap();
        let first = |t: InkTarget, g: &Group| placed(g, t)[0].pts[0];
        assert_eq!((first(InkTarget::line(), &small).x.round(), first(InkTarget::line(), &small).y.round()), (10.0, HAND_H as f32 - 50.0));
        assert_eq!(first(InkTarget::note(620), &small).y.round(), 10.0);
        assert_eq!((first(InkTarget::picture(), &small).x.round(), first(InkTarget::picture(), &small).y.round()), (102.0, 172.0));
        let half = InkTarget { what: InkFor::Note, w: 100, h: 300 };
        let s = &placed(&small, half)[0];
        assert_eq!((s.pts[0].x.round(), s.pts[0].y.round()), (5.0, 5.0));
        assert_eq!(s.params.size_max_mm, small.strokes[0].params.size_max_mm / 2.0);
    }

    /// What is outside the area is neither drawn nor kept: the stroke ends at the edge and begins there again, and Undo takes
    /// the whole contact back.
    #[test]
    fn nothing_is_kept_outside_the_area() {
        let mut a = app(1860, 2480, 300.0);
        let mut b = opened(&mut a, InkTarget::line(), None);
        let before = a.screen.px.clone();
        write(&mut b, &mut a, &[(50.0, 40.0), (100.0, 40.0), (100.0, 140.0), (200.0, 140.0), (200.0, 40.0), (300.0, 40.0)]);
        assert_eq!(b.page.strokes.len(), 2);
        let ends = |s: &Stroke| (s.pts[0], *s.pts.last().unwrap());
        assert_eq!((ends(&b.page.strokes[0]).1.x, ends(&b.page.strokes[0]).1.y), (100.0, HAND_H as f32));
        assert_eq!((ends(&b.page.strokes[1]).0.x, ends(&b.page.strokes[1]).0.y), (200.0, HAND_H as f32));
        for (i, (p, q)) in a.screen.px.iter().zip(&before).enumerate() {
            let at = (i as i32 % a.w, i as i32 / a.w);
            assert!(p == q || rect_contains(b.area, at.0, at.1), "{at:?}");
        }
        assert_eq!(tap_on(&mut b, &mut a, "undo", true), InkResult::None);
        assert!(b.page.strokes.is_empty() && b.ink.px.iter().all(|v| *v == 255));
        // (and one that stays outside is nothing at all)
        write(&mut b, &mut a, &[(50.0, 40.0)]);
        let n = b.page.strokes.len();
        assert_eq!((n, b.page.strokes[0].pts.len()), (1, 1), "a dot is a stroke");
    }

    /// A stroke may begin beside the area, on whichever side, and goes on in it as one that came back does; one that comes down on
    /// a button presses that, and one that never gets there is nothing.
    #[test]
    fn a_stroke_begins_beside_the_area() {
        let mut a = app(1860, 2480, 300.0);
        let (w, h) = (620.0, 376.0);
        for (from, to, edge) in [((-20.0, 100.0), (60.0, 100.0), (0.0, 100.0)), ((640.0, 100.0), (560.0, 100.0), (w, 100.0)), ((300.0, -14.0), (300.0, 60.0), (300.0, 0.0)), ((300.0, 390.0), (300.0, 300.0), (300.0, h))] {
            let mut b = opened(&mut a, InkTarget::note(620), None);
            write(&mut b, &mut a, &[from, to, (300.0, 200.0)]);
            assert_eq!(b.page.strokes.len(), 1, "{from:?}");
            let p = &b.page.strokes[0].pts;
            assert_eq!((p.len(), p[0].x.round(), p[0].y.round()), (3, edge.0, edge.1), "{from:?}");
            tap_on(&mut b, &mut a, "undo", true);
            assert!(b.page.strokes.is_empty());
            write(&mut b, &mut a, &[from, (from.0 - 0.1, from.1 - 0.1)]);
            assert!(b.page.strokes.is_empty() && !works(&b, H_UNDO));
            write(&mut b, &mut a, &[to, (300.0, 200.0)]);
            let (x, y) = inkbox_point(&b, "clear").unwrap();
            inkbox_event(&mut b, &mut a, &ev(InType::PenDown, (x, y), 0.5));
            assert!(!inkbox_busy(&b));
            inkbox_event(&mut b, &mut a, &ev(InType::PenUp, (x, y), 0.0));
            assert!(b.page.strokes.is_empty(), "Clear");
        }
    }

    /// A pen's few hundred points a second are not all kept: a page of writing goes on for as long as somebody writes one, and
    /// looks as it was written. What a pen does while it stands is kept as well.
    #[test]
    fn what_is_kept_has_no_more_points_than_its_lines_need() {
        for tool in [TOOL_BALLPOINT, TOOL_FOUNTAIN, TOOL_INK_PEN, TOOL_CALLIGRAPHY] {
            let mut a = app(1860, 2480, 300.0);
            a.settings.current_tool = tool;
            let mut b = opened(&mut a, InkTarget::note(932), None);
            // (letters 40 px high, three a second, the hand never quite still)
            let at = |i: i32| {
                let t = i as f32 / 350.0;
                let turn = t * 3.0 * std::f32::consts::TAU;
                (20.0 + 90.0 * t + 14.0 * turn.sin() + 0.05 * (i % 3) as f32, 80.0 + 20.0 * turn.cos() + 0.04 * (i % 5) as f32)
            };
            let n = 350 * 9;
            let mut e = ev(InType::PenDown, (0.0, 0.0), 0.5);
            for i in 0..n {
                let (x, y) = at(i);
                let t_ms = 1000 + (i as f32 / 0.35) as u32;
                e = InEvent { type_: if i == 0 { InType::PenDown } else { InType::PenMove }, x: b.area.x as f32 + x * b.k, y: b.area.y as f32 + y * b.k, pressure: 0.45 + 0.2 * (i as f32 / 50.0).sin(), t_ms, k_ms: t_ms, ..e };
                inkbox_event(&mut b, &mut a, &e);
            }
            // (and it stands for a second at the end)
            for i in 0..350 {
                let t_ms = e.t_ms + (i as f32 / 0.35) as u32;
                inkbox_event(&mut b, &mut a, &InEvent { t_ms, k_ms: t_ms, ..e });
            }
            inkbox_event(&mut b, &mut a, &InEvent { type_: InType::PenUp, ..e });
            let all = b.page.strokes[0].pts.len();
            let g = inkbox_ink(&b).unwrap();
            let kept = &g.strokes[0].pts;
            assert!(all > 3000 && kept.len() * 5 < all, "{tool:?}: {} of {all}", kept.len());
            assert_eq!((kept[0], kept.last()), (b.page.strokes[0].pts[0], b.page.strokes[0].pts.last()));
            // (a page may hold a hundred times this)
            let (bytes, cost) = inkbox_weight(&b);
            assert!(bytes * 90 < crate::profilefile::PROFILE_MAX_BYTES && cost < crate::profilefile::PROFILE_COST_MAX / 20.0, "{tool:?}: {bytes} {cost}");
            let shown = |strokes: Vec<Box<Stroke>>| {
                let mut c = Canvas::default();
                canvas_init(&mut c, g.w, g.h);
                let mut p = page_new(g.w, g.h, PAPER_BLANK);
                p.strokes = strokes;
                page_render(&mut c, &p, Rect::new(0, 0, g.w, g.h), DPI);
                c
            };
            assert!(like(&shown(g.strokes.clone()), &shown(b.page.strokes.clone())), "{tool:?}");
        }
    }

    /// Only the pen draws; a hand laid down while it does changes nothing, and the hand that holds it presses no button.
    #[test]
    fn a_hand_draws_nothing() {
        let mut a = app(1860, 2480, 300.0);
        let mut b = opened(&mut a, InkTarget::note(620), None);
        let (x, y) = inkbox_point(&b, "50.50").unwrap();
        for t in [InType::TouchDown, InType::TouchMove, InType::TouchUp] {
            inkbox_event(&mut b, &mut a, &ev(t, (x, y), 0.0));
        }
        assert!(b.page.strokes.is_empty() && !inkbox_busy(&b));
        inkbox_event(&mut b, &mut a, &ev(InType::PenDown, (x, y), 0.5));
        inkbox_event(&mut b, &mut a, &ev(InType::TouchDown, (x + 300.0, y + 200.0), 0.0));
        inkbox_event(&mut b, &mut a, &ev(InType::PenMove, (x + 40.0, y), 0.5));
        inkbox_event(&mut b, &mut a, &ev(InType::TouchUp, (x + 300.0, y + 200.0), 0.0));
        assert!(inkbox_busy(&b));
        inkbox_event(&mut b, &mut a, &ev(InType::PenUp, (x + 40.0, y), 0.0));
        assert_eq!((b.page.strokes.len(), b.page.strokes[0].pts.len()), (1, 2));
        assert_eq!(tap_on(&mut b, &mut a, "clear", false), InkResult::None);
        assert_eq!(b.page.strokes.len(), 1, "the palm of the hand that wrote");
        (b.pen.near, b.pen.up) = (false, now_ms().wrapping_sub(PEN_HAND_MS));
        tap_on(&mut b, &mut a, "clear", false);
        assert!(b.page.strokes.is_empty(), "a finger that means it");
    }

    /// Under the pen there are fast refreshes alone, of what the pen drew alone, in the panel's own mode for ink; the grays
    /// come once, when the pen has gone.
    #[test]
    fn the_panel_is_kept_for_the_pen_until_it_rests() {
        let mut a = app(1860, 2480, 300.0);
        let mut b = opened(&mut a, InkTarget::line(), None);
        assert_eq!(ink_live_now(), None);
        let (x, y) = inkbox_point(&b, "10.50").unwrap();
        for i in 0..40 {
            a.dirty = RECT_EMPTY;
            inkbox_event(&mut b, &mut a, &ev(if i == 0 { InType::PenDown } else { InType::PenMove }, (x + 8.0 * i as f32, y), 0.5));
            assert_eq!((ink_live_now(), a.dirty_mode), (Some(false), RefreshMode::Fast));
            assert!(rect_contains_rect(b.area, a.dirty) && a.dirty.w < 60 && a.dirty.h < 60, "{:?}", a.dirty);
            let at = now_ms();
            inkbox_tick(&mut b, &mut a, at.wrapping_add(60_000));
            assert_eq!(a.dirty_mode, RefreshMode::Fast, "nothing else under the pen");
        }
        inkbox_event(&mut b, &mut a, &ev(InType::PenUp, (x + 312.0, y), 0.0));
        assert_eq!(ink_live_now(), None);
        inkbox_event(&mut b, &mut a, &ev(InType::PenHover, (x + 312.0, y), 0.0));
        a.dirty = RECT_EMPTY;
        let up = now_ms();
        inkbox_tick(&mut b, &mut a, up.wrapping_add(400));
        assert!(rect_is_empty(a.dirty), "the pen is near: the next word may come");
        inkbox_event(&mut b, &mut a, &ev(InType::PenLeave, (0.0, 0.0), 0.0));
        let gone = now_ms();
        inkbox_tick(&mut b, &mut a, gone.wrapping_add(SETTLE_LEFT_MS + 5));
        assert!(a.dirty_mode == RefreshMode::Ui && rect_overlaps(a.dirty, b.area) && rect_overlaps(a.dirty, b.row), "the ink, and Undo with it");
        a.dirty = RECT_EMPTY;
        inkbox_tick(&mut b, &mut a, gone.wrapping_add(60_000));
        assert!(rect_is_empty(a.dirty), "once");
    }

    #[test]
    fn the_erasers_take_ink_away_and_undo_brings_it_back() {
        let mut a = app(1860, 2480, 300.0);
        a.settings.eraser_mode = 0;
        let mut b = opened(&mut a, InkTarget::note(620), None);
        for y in [40.0, 120.0, 200.0] {
            write(&mut b, &mut a, &wave(620, y));
        }
        let (was, ink) = (b.page.strokes.clone(), b.ink.px.clone());
        // the pen's other end across two of them, one step
        write_with(&mut b, &mut a, &[(300.0, 20.0), (300.0, 80.0), (300.0, 140.0)], true);
        assert!(b.page.strokes.len() == 1 && b.page.strokes[0].seed == was[2].seed);
        tap_on(&mut b, &mut a, "undo", true);
        assert!(same(&b.page.strokes, &was) && b.ink.px == ink);
        // the sheet's own Erase, on and off again
        tap_on(&mut b, &mut a, "erase", true);
        write(&mut b, &mut a, &[(300.0, 170.0), (300.0, 230.0)]);
        assert_eq!(b.page.strokes.len(), 2);
        tap_on(&mut b, &mut a, "erase", true);
        write(&mut b, &mut a, &wave(620, 280.0));
        assert_eq!(b.page.strokes.len(), 3);
        // everything gone, and back; then all the way back
        tap_on(&mut b, &mut a, "clear", true);
        assert!(b.page.strokes.is_empty() && b.ink.px.iter().all(|v| *v == 255) && inkbox_ink(&b).is_none());
        assert!(!works(&b, H_CLEAR) && !works(&b, H_USE) && works(&b, H_UNDO));
        for _ in 0..3 {
            tap_on(&mut b, &mut a, "undo", true);
        }
        assert!(same(&b.page.strokes, &was) && b.ink.px == ink);
        for _ in 0..3 {
            tap_on(&mut b, &mut a, "undo", true);
        }
        assert!(b.page.strokes.is_empty() && !works(&b, H_UNDO));
        // a precise eraser over white takes nothing and is nothing
        a.settings.eraser_mode = 1;
        write_with(&mut b, &mut a, &[(10.0, 10.0), (60.0, 60.0)], true);
        assert!(b.page.strokes.is_empty() && !works(&b, H_UNDO));
    }

    /// All its ink taken out of a sheet that had some: Use it still works, and says there is none.
    #[test]
    fn what_was_there_can_be_taken_away() {
        let mut a = app(1860, 2480, 300.0);
        let mut b = opened(&mut a, InkTarget::line(), None);
        write(&mut b, &mut a, &wave(612, 40.0));
        let g = inkbox_ink(&b).unwrap();
        let mut b = opened(&mut a, InkTarget::line(), Some(&g));
        tap_on(&mut b, &mut a, "clear", true);
        assert_eq!((tap_on(&mut b, &mut a, "use", true), inkbox_ink(&b).is_none()), (InkResult::Use, true));
        assert_eq!(tap_on(&mut b, &mut a, "cancel", true), InkResult::Cancel);
    }

    /// The device sleeps, turns or the sheet goes while the pen is down: the stroke is kept as far as it went, the panel is out
    /// of the pen's mode and gets its grays; the turned sheet has the same strokes.
    #[test]
    fn a_stroke_under_way_is_kept_when_the_sheet_goes() {
        let mut a = app(1860, 2480, 300.0);
        let mut b = opened(&mut a, InkTarget::note(620), None);
        let (x, y) = inkbox_point(&b, "30.30").unwrap();
        inkbox_event(&mut b, &mut a, &ev(InType::PenDown, (x, y), 0.5));
        inkbox_event(&mut b, &mut a, &ev(InType::PenMove, (x + 90.0, y + 30.0), 0.5));
        assert!(inkbox_busy(&b) && ink_live_now() == Some(false));
        a.dirty = RECT_EMPTY;
        inkbox_finish(&mut b, &mut a);
        assert!(!inkbox_busy(&b) && ink_live_now().is_none() && a.dirty_mode == RefreshMode::Ui && !rect_is_empty(a.dirty));
        let was = b.page.strokes.clone();
        assert_eq!((was.len(), was[0].pts.len()), (1, 2));
        // (what the pen still sends belongs to no stroke)
        inkbox_event(&mut b, &mut a, &ev(InType::PenMove, (x + 180.0, y), 0.5));
        inkbox_event(&mut b, &mut a, &ev(InType::PenUp, (x + 180.0, y), 0.0));
        assert!(same(&b.page.strokes, &was));
        (a.w, a.h) = (2480, 1860);
        canvas_init(&mut a.screen, 2480, 1860);
        inkbox_draw(&mut b, &mut a);
        assert!(same(&b.page.strokes, &was) && b.ink.px.iter().any(|v| *v < 128));
        // a turn while the pen is down again, its lift lost
        let (x, y) = inkbox_point(&b, "50.50").unwrap();
        inkbox_event(&mut b, &mut a, &ev(InType::PenDown, (x, y), 0.5));
        inkbox_draw(&mut b, &mut a);
        assert!(!inkbox_busy(&b) && b.page.strokes.len() == 2 && ink_live_now().is_none());
        inkbox_event(&mut b, &mut a, &ev(InType::PenDown, (x, y), 0.5));
        inkbox_event(&mut b, &mut a, &ev(InType::PenLeave, (0.0, 0.0), 0.0));
        assert!(!inkbox_busy(&b) && b.page.strokes.len() == 3);
    }

    #[test]
    fn it_writes_with_the_pen_last_used_if_it_is_one_of_ink() {
        let mut st = Settings::default();
        settings_default(&mut st);
        for (t, own) in [(TOOL_BALLPOINT, true), (TOOL_FOUNTAIN, true), (TOOL_INK_PEN, true), (TOOL_CALLIGRAPHY, true), (TOOL_MARKER, true), (TOOL_PENCIL, false), (TOOL_HIGHLIGHTER, false), (TOOL_CHARCOAL, false), (TOOL_SPRAY, false)] {
            st.current_tool = t;
            let (tool, p) = inkbox_pen(&st);
            assert_eq!(tool, if own { t } else { TOOL_FINELINER }, "{t:?}");
            if own {
                assert_eq!(p.size_max_mm, st.tools[t.0 as usize].size_max_mm);
            }
        }
        // the eraser was last in the hand: the pen before it
        (st.current_tool, st.draw_tool) = (TOOL_ERASER, TOOL_FOUNTAIN);
        assert_eq!(inkbox_pen(&st).0, TOOL_FOUNTAIN);
        // a pen turned down to a light gray would hardly show on the page
        st.current_tool = TOOL_BALLPOINT;
        let p = &mut st.tools[TOOL_BALLPOINT.0 as usize];
        (p.opacity_min, p.opacity_max) = (0.2, 0.3);
        assert_eq!(inkbox_pen(&st).0, TOOL_FINELINER);
    }

    /// On every screen and in every theme the sheet is on the screen whole, and the area as much larger than its ink as there is
    /// room for.
    #[test]
    fn there_is_room_to_write_on_every_screen() {
        for theme in UiTheme::ALL {
            for (w, h, dpi) in SCREENS {
                let mut a = app(w, h, dpi);
                ui_set_theme(theme);
                for t in [InkTarget::line(), InkTarget::note(620), InkTarget::note(776), InkTarget::note(932), InkTarget::note(1632), InkTarget::picture()] {
                    let mut b = opened(&mut a, t, None);
                    let at = format!("{theme:?} {w}x{h} at {dpi}: {t:?}, {:?}", b.area);
                    let (card, frame, area, k, row) = places(&b, w, h);
                    assert!(rect_contains_rect(Rect::new(0, 0, w, h), card) && rect_contains_rect(card, frame) && rect_contains_rect(frame, area) && rect_contains_rect(card, row), "{at}");
                    assert!(row.y >= frame.y + frame.h, "{at}");
                    // (half as large again as on the page's own canvas, where the screen is wide enough; a note over the whole page
                    // is written about as large as that screen shows the page)
                    let shown = (w as f32 / PAGE_W as f32).min(h as f32 / PAGE_H as f32).min(1.0);
                    let least = if t.w < 800 || (t.w < 1000 && w >= PAGE_W) { 1.5 } else { shown * 0.9 };
                    assert!(k >= least, "{at}: {k}");
                    assert_eq!(b.hits.h.len(), 5, "{at}");
                    write(&mut b, &mut a, &wave(t.w, 40.0));
                    assert!(inkbox_ink(&b).is_some(), "{at}");
                }
            }
        }
        ui_init(300.0);
    }

    /// Its words fit in every language, and each button is held and let go as it is drawn.
    #[test]
    fn its_words_fit() {
        assert_eq!(font_init(), 0);
        for lang in ["en", "es", "ja", "pl"] {
            i18n_apply(lang);
            for theme in UiTheme::ALL {
                for (w, h, dpi) in SCREENS {
                    let mut a = app(w, h, dpi);
                    ui_set_theme(theme);
                    for t in [InkTarget::line(), InkTarget::note(620), InkTarget::picture()] {
                        let mut b = opened(&mut a, t, None);
                        write(&mut b, &mut a, &wave(t.w, 40.0));
                        let cut = crate::font::font_cut_texts(|| _ = inkbox_draw(&mut b, &mut a));
                        assert!(cut.is_empty(), "{lang} {theme:?} {w}x{h} {t:?}: {cut:?}");
                    }
                }
            }
        }
        i18n_apply("en");
        ui_set_theme(UiTheme::Gothic);
        ui_init(300.0);
    }
}
