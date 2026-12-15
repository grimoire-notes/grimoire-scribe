//! Keyboard and controller navigation (issue #526): a focus ring over the controls of the surface in front, moved by
//! the arrow keys, Tab, a controller's d-pad and its left stick, and acted on by Enter, Space or A; Esc, Back or B
//! goes back. Every screen already registers its tap targets in a HitList as it draws (ui.rs hits_add), and the
//! surface in front owns exactly one such list at a time; the engine reads that list through one front function per
//! screen module (FocusFront), moves a ring over it spatially, and acts on a target with a synthetic finger tap
//! through app_event, the path a finger takes. The ring is an overlay drawn at present time and put back after, as
//! the toast and the Live chip are (app.rs app_flush_in): screens never draw it. Like the toast it is never in Live
//! view's frame but a layer of its own, which each viewer draws from the ring's box and look (keynav_live, issue #545).
//!
//! The seam for the screen modules (stable: K1 and K2 of issue #526 fill their fronts without touching this file):
//! * `pub fn xxx_focus_front(a: &App, pad: bool) -> FocusFront`, one per screen module, called by `keynav_front`
//!   in the order of the screen's own pointer dispatch. `pad` is true for a controller's button (an on-screen
//!   keyboard is Text for a keyboard's key and a Menu over its keys for a controller's).
//! * `FocusFront::menu(key, name, hits, bounds)` for a surface the ring walks, `FocusFront::of(kind)` for the rest;
//!   `focus_key(screen, sheet, sub)` makes the surface key. The optional `scroll`, `follow` and `pen` fields are set
//!   on the value returned.
//! * Roles (ui.rs HitRole): hits_add_as, hits_mark, hits_mark_id, hits_mark_last, hits_add_slider, hits_add_pager.

use crate::globalui::{gui_gothic, gui_radius};
use crate::prelude::*;
use std::cell::Cell;

/// What the surface in front is for the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrontKind {
    /// a menu, sheet or dialog: the ring walks its hits
    Menu,
    /// the bare notebook page: the engine waits for toolbar focus (the `menus` action)
    Page,
    /// a surface with keys of its own (the Graph)
    Native,
    /// a keyboard's keys type (a text note, an open on-screen keyboard)
    Text,
    /// an open app: every key is the app's
    App,
    /// nothing for the keys (calibration's targets, a recording, a button being learned, a link sheet)
    #[default]
    Off,
}

/// A scroll hook: the focused target's rect and a direction (1 down, -1 up, 0 bring it into view); true when the
/// list moved (it redraws, and the ring follows its target).
pub type FocusScroll = fn(&mut App, Rect, i32) -> bool;
/// A follow hook: the ring moved onto this hit (a dialog whose highlight follows the ring: Exit Grimoire?).
pub type FocusFollow = fn(&mut App, &Hit);

/// The surface in front, as a screen module's front function gives it: a copy of the hits a tap would find now.
#[derive(Clone, Debug, Default)]
pub struct FocusFront {
    /// the surface key (focus_key): the ring remembers its place per surface
    pub key: u32,
    pub kind: FrontKind,
    /// the runner's name for the surface ("library", "share", "editor.toolbar")
    pub name: &'static str,
    pub hits: HitList,
    /// where the surface is: no ring leaves it (empty: the screen)
    pub bounds: Rect,
    /// a scrolled list's visible part (empty: no scrolling)
    pub view: Rect,
    pub scroll: Option<FocusScroll>,
    pub follow: Option<FocusFollow>,
    /// activation taps with the pen, not a finger (Calibrate's touch step, where a finger is a target)
    pub pen: bool,
}

impl FocusFront {
    /// A surface with no targets: what the keys do there is decided by its kind alone.
    pub fn of(kind: FrontKind) -> FocusFront {
        FocusFront { kind, ..FocusFront::default() }
    }
    /// A surface the ring walks: its hits (a copy), and where it is.
    pub fn menu(key: u32, name: &'static str, hits: &HitList, bounds: Rect) -> FocusFront {
        FocusFront { key, kind: FrontKind::Menu, name, hits: hits.clone(), bounds, ..FocusFront::default() }
    }
}

/// The sheet code of the notebook's toolbar (editor_focus_front): the editor's other surfaces use other codes.
pub const TOOLBAR_SHEET: u32 = 1;

/// Whether a front is the notebook's toolbar.
pub fn is_toolbar(f: &FocusFront) -> bool {
    f.kind == FrontKind::Menu && f.key >> 24 == ScreenId::Editor as u32 && (f.key >> 8) & 0xffff == TOOLBAR_SHEET
}

/// A surface key: the screen, the sheet in front (a Modal's number, an editor overlay's code) and what changes the
/// list wholesale (Settings' category). Two keys that differ in `sub` alone are one surface whose list changed.
pub fn focus_key(screen: ScreenId, sheet: u32, sub: u32) -> u32 {
    ((screen as u32 & 0xff) << 24) | ((sheet & 0xffff) << 8) | (sub & 0xff)
}

// ---- the keys ----

/// A direction for the arrows, the d-pad and the stick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// What a key means to the engine (2.2 of the design): the fixed keys, never rebound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    Move(Dir),
    /// Tab (Next) and Shift+Tab
    Next,
    Prev,
    First,
    Last,
    /// pad: a controller's A, which shows the ring first; else Enter, keypad Enter or Space
    Activate { pad: bool },
    /// pad: a controller's B; else Esc or Back
    Back { pad: bool },
    /// the Menu key, Shift+F10, a controller's X: a control's own menu, or a hold
    Context,
    PagePrev,
    PageNext,
    /// Start, or "+" on a Switch-layout pad: the toolbar on a page
    Toolbar,
}

const KEY_ESC: i32 = 1;
const KEY_TAB: i32 = 15;
const KEY_ENTER: i32 = 28;
const KEY_SPACE: i32 = 57;
const KEY_F10: i32 = 68;
const KEY_KPENTER: i32 = 96;
const KEY_HOME: i32 = 102;
const KEY_UP: i32 = 103;
const KEY_PAGEUP: i32 = 104;
const KEY_LEFT: i32 = 105;
const KEY_RIGHT: i32 = 106;
const KEY_END: i32 = 107;
const KEY_DOWN: i32 = 108;
const KEY_PAGEDOWN: i32 = 109;
const KEY_COMPOSE: i32 = 127;
const KEY_MENU: i32 = 139;
const KEY_BACK: i32 = 158;
const BTN_SOUTH: i32 = 304;
const BTN_EAST: i32 = 305;
const BTN_NORTH: i32 = 307;
const BTN_WEST: i32 = 308;
const BTN_TL: i32 = 310;
const BTN_TR: i32 = 311;
const BTN_TR2: i32 = 313;
const BTN_START: i32 = 315;
const BTN_DPAD_UP: i32 = 544;
const BTN_DPAD_DOWN: i32 = 545;
const BTN_DPAD_LEFT: i32 = 546;
const BTN_DPAD_RIGHT: i32 = 547;
/// A controller's Mode (Guide, Home) button: `pad.316=home` (shortcuts.rs PAD_HOME), not the engine's.
#[cfg(test)]
const BTN_MODE: i32 = 316;

/// A key's meaning to the engine: code (evdev), the modifiers held (KEYMOD_*), whether a controller sent it and
/// whether that controller numbers its buttons in the Switch layout. None: the key is not one of the engine's (a
/// letter, a digit, a Ctrl key), and goes on as it always did.
pub(crate) fn nav_key(code: i32, mods: i32, pad: bool, switch: bool) -> Option<NavKey> {
    if pad {
        let (a, b, l, r, toolbar) = if switch { (BTN_EAST, BTN_SOUTH, BTN_WEST, 309, BTN_TR2) } else { (BTN_SOUTH, BTN_EAST, BTN_TL, BTN_TR, BTN_START) };
        return match code {
            BTN_DPAD_UP => Some(NavKey::Move(Dir::Up)),
            BTN_DPAD_DOWN => Some(NavKey::Move(Dir::Down)),
            BTN_DPAD_LEFT => Some(NavKey::Move(Dir::Left)),
            BTN_DPAD_RIGHT => Some(NavKey::Move(Dir::Right)),
            BTN_NORTH => Some(NavKey::Context),
            c if c == a => Some(NavKey::Activate { pad: true }),
            c if c == b => Some(NavKey::Back { pad: true }),
            c if c == l => Some(NavKey::PagePrev),
            c if c == r => Some(NavKey::PageNext),
            c if c == toolbar => Some(NavKey::Toolbar),
            _ => None,
        };
    }
    let shift = mods & KEYMOD_SHIFT != 0;
    if mods & (KEYMOD_CTRL | KEYMOD_ALT | KEYMOD_META) != 0 {
        return None;
    }
    if shift {
        return match code {
            KEY_TAB => Some(NavKey::Prev),
            KEY_F10 => Some(NavKey::Context),
            _ => None,
        };
    }
    match code {
        KEY_UP => Some(NavKey::Move(Dir::Up)),
        KEY_DOWN => Some(NavKey::Move(Dir::Down)),
        KEY_LEFT => Some(NavKey::Move(Dir::Left)),
        KEY_RIGHT => Some(NavKey::Move(Dir::Right)),
        KEY_TAB => Some(NavKey::Next),
        KEY_HOME => Some(NavKey::First),
        KEY_END => Some(NavKey::Last),
        KEY_ENTER | KEY_KPENTER | KEY_SPACE => Some(NavKey::Activate { pad: false }),
        KEY_ESC | KEY_BACK => Some(NavKey::Back { pad: false }),
        KEY_COMPOSE | KEY_MENU => Some(NavKey::Context),
        KEY_PAGEUP => Some(NavKey::PagePrev),
        KEY_PAGEDOWN => Some(NavKey::PageNext),
        _ => None,
    }
}

/// What the engine does with a key (the fall-through table of 2.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// not the engine's: the key goes on (to a dialog's own keys, then the shortcuts)
    Pass,
    /// the ring comes up at the surface's first place, and does not move
    Show,
    Move(Dir),
    Order(i32),
    End(bool),
    Activate,
    Back,
    Page(i32),
    Context,
    ToolbarOn,
    ToolbarOff,
}

/// The decision of 2.3, pure: the front's kind, whether the ring is up, the key, whether a shortcut is bound to it in
/// this place, and whether the notebook's toolbar has the focus.
pub(crate) fn decide(kind: FrontKind, shown: bool, k: NavKey, bound: bool, toolbar: bool) -> Act {
    match kind {
        FrontKind::Menu => {}
        // (the bare page: only the way into the toolbar and back out of the notebook are the engine's, when no shortcut
        // has those keys)
        FrontKind::Page => {
            return match k {
                NavKey::Toolbar | NavKey::Next if !bound => Act::ToolbarOn,
                // (Esc goes back to the Library with no shortcut for it, as the Library's sheets do)
                NavKey::Back { .. } if !bound => Act::Back,
                _ => Act::Pass,
            };
        }
        _ => return Act::Pass,
    }
    match k {
        NavKey::Move(_) | NavKey::Next | NavKey::Prev | NavKey::First | NavKey::Last | NavKey::Activate { pad: true } if !shown => Act::Show,
        NavKey::Move(d) => Act::Move(d),
        NavKey::Next => Act::Order(1),
        NavKey::Prev => Act::Order(-1),
        NavKey::First => Act::End(false),
        NavKey::Last => Act::End(true),
        NavKey::Activate { .. } if shown => Act::Activate,
        NavKey::Activate { .. } => Act::Pass,
        NavKey::Back { .. } if toolbar => Act::ToolbarOff,
        NavKey::Back { pad: false } if bound => Act::Pass,
        NavKey::Back { .. } => Act::Back,
        NavKey::PagePrev | NavKey::PageNext if bound => Act::Pass,
        NavKey::PagePrev => Act::Page(-1),
        NavKey::PageNext => Act::Page(1),
        NavKey::Context if shown => Act::Context,
        NavKey::Context => Act::Pass,
        NavKey::Toolbar if toolbar && !bound => Act::ToolbarOff,
        NavKey::Toolbar => Act::Pass,
    }
}

// ---- targets and the spatial search (pure) ----

/// A hit the ring can be on: its index in the front's list, where it is, what it is and where a tap finds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Target {
    pub i: usize,
    pub r: Rect,
    pub id: i32,
    pub arg: i32,
    pub role: HitRole,
    /// the target this one belongs to (a card's "..."): arrows pass it by, Tab visits it after its parent
    pub parent: Option<usize>,
    pub tap: (f32, f32),
}

/// The topmost hit at a point, by index (hits_find's, which gives the hit).
fn find_index(l: &HitList, x: f32, y: f32) -> Option<usize> {
    (0..l.h.len()).rev().find(|&i| rect_contains(l.h[i].r, x as i32, y as i32))
}

/// Where a tap on hit i lands on it: its centre when the topmost hit there is it, else the first of a 3x3 grid of
/// points inset 25% that is; None when a later hit covers every one (no finger can reach it either).
pub(crate) fn tap_point(l: &HitList, i: usize) -> Option<(f32, f32)> {
    let r = l.h.get(i)?.r;
    if rect_is_empty(r) {
        return None;
    }
    let at = |fx: i32, fy: i32| ((r.x + r.w * fx / 4) as f32, (r.y + r.h * fy / 4) as f32);
    let mut pts = vec![at(2, 2)];
    for fy in 1..=3 {
        for fx in 1..=3 {
            if (fx, fy) != (2, 2) {
                pts.push(at(fx, fy));
            }
        }
    }
    pts.into_iter().find(|&(x, y)| find_index(l, x, y) == Some(i))
}

fn area(r: Rect) -> i64 {
    r.w.max(0) as i64 * r.h.max(0) as i64
}

/// The front's targets, in its list's order: its hits less the roles that are none (Skip, Disabled, the pager's),
/// the empty ones, those outside its bounds, those a later hit covers wholly, and a backdrop (a hit over 60% of the
/// bounds, when there are others). A hit inside another target, or a control's own menu (role Menu), belongs to it.
pub(crate) fn targets(f: &FocusFront, screen: Rect) -> Vec<Target> {
    let bounds = if rect_is_empty(f.bounds) { screen } else { rect_intersect(f.bounds, screen) };
    let l = &f.hits;
    let n = l.h.len();
    let mut ts: Vec<Target> = Vec::with_capacity(n);
    for i in 0..n {
        let h = l.h[i];
        let m = hits_meta(l, i);
        if matches!(m.role, HitRole::Skip | HitRole::Disabled | HitRole::PagePrev | HitRole::PageNext) {
            continue;
        }
        let r = rect_intersect(h.r, bounds);
        if rect_is_empty(r) {
            continue;
        }
        if n > 1 && area(r) * 10 >= area(bounds) * 6 {
            continue;
        }
        let Some(tap) = tap_point(l, i) else { continue };
        ts.push(Target { i, r, id: h.id, arg: h.arg, role: m.role, parent: None, tap });
    }
    // (a parent is the smallest target holding the child whole; a control's own menu belongs to the nearest target
    // with its arg, else the nearest)
    for k in 0..ts.len() {
        let t = ts[k];
        let parent = if t.role == HitRole::Menu {
            let dist = |o: &Target| gap(t.r, o.r);
            let others = (0..ts.len()).filter(|&j| j != k && ts[j].role != HitRole::Menu);
            let same: Vec<usize> = others.clone().filter(|&j| ts[j].arg == t.arg).collect();
            let pool: Vec<usize> = if same.is_empty() { others.collect() } else { same };
            pool.into_iter().min_by_key(|&j| (dist(&ts[j]), j))
        } else {
            (0..ts.len())
                .filter(|&j| j != k && rect_contains_rect(ts[j].r, t.r) && ts[j].r != t.r)
                .min_by_key(|&j| area(ts[j].r))
        };
        ts[k].parent = parent;
    }
    // (a parent that is itself a child: its own parent, so no chain is left)
    for k in 0..ts.len() {
        let mut p = ts[k].parent;
        let mut guard = 0;
        while let Some(j) = p {
            if ts[j].parent.is_none() || guard > 8 {
                break;
            }
            p = ts[j].parent;
            guard += 1;
        }
        ts[k].parent = p;
    }
    ts
}

/// The gap between two rects (0 when they touch or overlap): the larger of the gaps across and down.
fn gap(a: Rect, b: Rect) -> i64 {
    let dx = (b.x - (a.x + a.w)).max(a.x - (b.x + b.w)).max(0) as i64;
    let dy = (b.y - (a.y + a.h)).max(a.y - (b.y + b.h)).max(0) as i64;
    dx.max(dy) * 1000 + dx.min(dy)
}

fn is_candidate(c: Rect, t: Rect, d: Dir) -> bool {
    let (cl, cr, ct, cb) = (c.x, c.x + c.w, c.y, c.y + c.h);
    let (tl, tr, tt, tb) = (t.x, t.x + t.w, t.y, t.y + t.h);
    // (Android's edges, and the target's middle past the current one's far edge: a button above a row's last card,
    // a few pixels further out, is not to its right. One out of the beam is wholly past that edge: the last row of a
    // sheet's rows has nothing below it, not the sidebar's row that ends a little lower.)
    let (tcx2, tcy2) = (tl + tr, tt + tb);
    let beam = in_beam(c, t, d);
    match d {
        Dir::Right => (cl < tl || cr <= tl) && cr < tr && tcx2 >= 2 * cr && (beam || tl >= cr),
        Dir::Left => (cr > tr || cl >= tr) && cl > tl && tcx2 <= 2 * cl && (beam || tr <= cl),
        Dir::Down => (ct < tt || cb <= tt) && cb < tb && tcy2 >= 2 * cb && (beam || tt >= cb),
        Dir::Up => (cb > tb || ct >= tb) && ct > tt && tcy2 <= 2 * ct && (beam || tb <= ct),
    }
}

fn in_beam(c: Rect, t: Rect, d: Dir) -> bool {
    match d {
        Dir::Left | Dir::Right => t.y < c.y + c.h && c.y < t.y + t.h,
        Dir::Up | Dir::Down => t.x < c.x + c.w && c.x < t.x + t.w,
    }
}

/// The gap along the direction from c's far edge to t's near edge (at least 0).
fn major(c: Rect, t: Rect, d: Dir) -> i64 {
    (match d {
        Dir::Right => t.x - (c.x + c.w),
        Dir::Left => c.x - (t.x + t.w),
        Dir::Down => t.y - (c.y + c.h),
        Dir::Up => c.y - (t.y + t.h),
    })
    .max(0) as i64
}

/// From c's far edge to t's far edge along the direction (at least 1).
fn major_far(c: Rect, t: Rect, d: Dir) -> i64 {
    (match d {
        Dir::Right => t.x + t.w - (c.x + c.w),
        Dir::Left => c.x - t.x,
        Dir::Down => t.y + t.h - (c.y + c.h),
        Dir::Up => c.y - t.y,
    })
    .max(1) as i64
}

/// The distance between the centres across the direction (doubled, so it stays whole).
fn minor(c: Rect, t: Rect, d: Dir) -> i64 {
    (match d {
        Dir::Left | Dir::Right => (2 * t.y + t.h) - (2 * c.y + c.h),
        Dir::Up | Dir::Down => (2 * t.x + t.w) - (2 * c.x + c.w),
    })
    .abs() as i64
}

/// Whether a (in the beam) beats b (out of it): a horizontal move always keeps to the beam; a vertical one, unless b
/// lies wholly nearer than a begins (the TV focus finder's rule).
fn beam_beats(c: Rect, a: Rect, b: Rect, d: Dir) -> bool {
    let (ab, bb) = (in_beam(c, a, d), in_beam(c, b, d));
    if bb || !ab {
        return false;
    }
    if !is_candidate(c, b, d) || matches!(d, Dir::Left | Dir::Right) {
        return true;
    }
    major(c, a, d) < major_far(c, b, d)
}

fn weighted(c: Rect, t: Rect, d: Dir) -> i64 {
    let (ma, mi) = (major(c, t, d) * 2, minor(c, t, d));
    13 * ma * ma + mi * mi
}

/// The next target from `from` in a direction: the beam first, then the nearest by 13 * major^2 + minor^2, then the
/// nearer centre across, then reading order. Children are passed by (their parent is not a place to move to from
/// them either). None at an edge.
pub(crate) fn step(ts: &[Target], from: usize, d: Dir) -> Option<usize> {
    let c = ts.get(from)?.r;
    let own_parent = ts[from].parent;
    let order = reading_order(ts);
    let rank = |j: usize| order.iter().position(|&o| o == j).unwrap_or(usize::MAX);
    let mut best: Option<usize> = None;
    for (j, t) in ts.iter().enumerate() {
        if j == from || t.parent.is_some() || Some(j) == own_parent || !is_candidate(c, t.r, d) {
            continue;
        }
        let Some(b) = best else {
            best = Some(j);
            continue;
        };
        let br = ts[b].r;
        let better = if beam_beats(c, t.r, br, d) {
            true
        } else if beam_beats(c, br, t.r, d) {
            false
        } else {
            let (wt, wb) = (weighted(c, t.r, d), weighted(c, br, d));
            if wt != wb {
                wt < wb
            } else {
                let (mt, mb) = (minor(c, t.r, d), minor(c, br, d));
                if mt != mb { mt < mb } else { rank(j) < rank(b) }
            }
        };
        if better {
            best = Some(j);
        }
    }
    best
}

/// Reading order: rows top to bottom (a target joins a row when its centre lies in the row's first target's span),
/// left to right in a row, each target's children right after it.
pub(crate) fn reading_order(ts: &[Target]) -> Vec<usize> {
    let mut tops: Vec<usize> = (0..ts.len()).filter(|&j| ts[j].parent.is_none()).collect();
    tops.sort_by_key(|&j| (ts[j].r.y, ts[j].r.x, j));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut used = vec![false; ts.len()];
    for k in 0..tops.len() {
        let j = tops[k];
        if used[j] {
            continue;
        }
        let head = ts[j].r;
        let mut row = vec![j];
        used[j] = true;
        for &o in &tops[k + 1..] {
            let cy = ts[o].r.y + ts[o].r.h / 2;
            if !used[o] && cy >= head.y && cy < head.y + head.h {
                row.push(o);
                used[o] = true;
            }
        }
        row.sort_by_key(|&o| (ts[o].r.x, ts[o].r.y, o));
        rows.push(row);
    }
    let mut out = Vec::with_capacity(ts.len());
    for j in rows.into_iter().flatten() {
        out.push(j);
        let mut kids: Vec<usize> = (0..ts.len()).filter(|&c| ts[c].parent == Some(j)).collect();
        kids.sort_by_key(|&c| (ts[c].r.y, ts[c].r.x, c));
        out.extend(kids);
    }
    out
}

/// The ring's first place on a surface: where it was last (its id and arg, else the nearest to where that was), the
/// Primary target, the Current one, else the first in reading order that is no way back and loses nothing.
pub(crate) fn default_target(ts: &[Target], remembered: Option<(i32, i32, (i32, i32))>) -> Option<usize> {
    if ts.is_empty() {
        return None;
    }
    if let Some((id, arg, at)) = remembered {
        if let Some(j) = ts.iter().position(|t| t.id == id && t.arg == arg) {
            return Some(j);
        }
        return nearest(ts, at, RECT_EMPTY);
    }
    let order = reading_order(ts);
    for role in [HitRole::Primary, HitRole::Current] {
        if let Some(&j) = order.iter().find(|&&j| ts[j].role == role) {
            return Some(j);
        }
    }
    order.iter().copied().find(|&j| !matches!(ts[j].role, HitRole::Back | HitRole::Danger)).or(order.first().copied())
}

/// The target whose centre is nearest a point (among those inside `within`, when it is not empty and holds any);
/// children only when nothing else is there.
pub(crate) fn nearest(ts: &[Target], at: (i32, i32), within: Rect) -> Option<usize> {
    let d = |t: &Target| {
        let (cx, cy) = (t.r.x + t.r.w / 2, t.r.y + t.r.h / 2);
        let dx = (cx - at.0) as i64;
        let dy = (cy - at.1) as i64;
        dx * dx + dy * dy
    };
    let inside = |t: &Target| rect_is_empty(within) || rect_contains(within, t.r.x + t.r.w / 2, t.r.y + t.r.h / 2);
    let pick = |want_inside: bool, kids: bool| {
        (0..ts.len()).filter(|&j| (!want_inside || inside(&ts[j])) && (kids || ts[j].parent.is_none())).min_by_key(|&j| (d(&ts[j]), j))
    };
    pick(true, false).or_else(|| pick(false, false)).or_else(|| pick(false, true))
}

/// The targets a walk of the four directions from the first place cannot reach (children are reached from their
/// parent by Tab, and a pager's pages by the edges): what the runner's focus.unreachable lists.
pub(crate) fn unreachable(ts: &[Target]) -> Vec<(i32, i32)> {
    let Some(start) = default_target(ts, None) else { return Vec::new() };
    let start = ts[start].parent.unwrap_or(start);
    let mut seen = vec![false; ts.len()];
    let mut todo = vec![start];
    seen[start] = true;
    while let Some(j) = todo.pop() {
        for d in [Dir::Up, Dir::Down, Dir::Left, Dir::Right] {
            if let Some(k) = step(ts, j, d) {
                if !seen[k] {
                    seen[k] = true;
                    todo.push(k);
                }
            }
        }
    }
    (0..ts.len()).filter(|&j| !seen[j] && ts[j].parent.is_none()).map(|j| (ts[j].id, ts[j].arg)).collect()
}

/// The ring's box around a target: outset by the ring's width, kept inside the screen and the surface (where it
/// would leave them, its bands go inside the target instead).
pub(crate) fn ring_box(r: Rect, bounds: Rect, screen: Rect) -> Rect {
    let limit = if rect_is_empty(bounds) || !rect_overlaps(bounds, r) { screen } else { rect_intersect(bounds, screen) };
    rect_intersect(rect_inflate(r, ring_out(RingLook::now())), limit)
}

/// What the ring's pixels on a box depend on beside the box: the theme's corners (cut in Gothic, round in Classic),
/// its bands' widths and the controls' own radius, at the UI's scale. Live view's ring layer carries it packed in a
/// word (live.rs live_focus_ring), so a tile viewer draws the very ring the panel shows, whatever its own process
/// knows of the theme and the scale (keynav_ring_px).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RingLook {
    gothic: bool,
    /// the outer and the inner white band's width
    w: u8,
    /// the black band's width
    d: u8,
    /// the controls' corner radius (gui_radius)
    r0: u8,
}

impl RingLook {
    /// The look the panel's ring has now.
    pub(crate) fn now() -> RingLook {
        let px = |v: i32| v.clamp(0, 255) as u8;
        RingLook { gothic: gui_gothic(), w: px(ui_px(3.0).max(1)), d: px(ui_px(6.0).max(2)), r0: px(gui_radius()) }
    }
    /// As one word: w, d and r0 in its low three bytes, 1 in the top one for Gothic.
    pub(crate) fn pack(self) -> u32 {
        self.w as u32 | (self.d as u32) << 8 | (self.r0 as u32) << 16 | (self.gothic as u32) << 24
    }
    pub(crate) fn unpack(v: u32) -> RingLook {
        RingLook { gothic: (v >> 24) & 1 != 0, w: v as u8, d: (v >> 8) as u8, r0: (v >> 16) as u8 }
    }
}

/// How far the ring stands out of its control: its three bands, so the black one clears the control's own border by
/// the inner white band (a card's or a button's outline stays one line, the ring another).
fn ring_out(look: RingLook) -> i32 {
    ring_bands(look).2
}
/// The ring's three bands, from outside in: white, black, white (where each ends, in from the outer edge).
fn ring_bands(look: RingLook) -> (i32, i32, i32) {
    let (w, d) = ((look.w as i32).max(1), (look.d as i32).max(2));
    (w, w + d, 2 * w + d)
}
fn ring_radius(b: Rect, look: RingLook) -> i32 {
    (look.r0 as i32 + ring_out(look)).min(b.w.min(b.h) / 2).max(0)
}
/// Gothic's cut at the ring's outer edge: a control's own (ui_frame's, gui_radius) moved out by the ring's width, so its
/// diagonals run beside the control's at the distance its sides do.
fn ring_cut(b: Rect, look: RingLook) -> f32 {
    let r0 = look.r0 as f32;
    (r0 + r0 / 4.0 + ring_out(look) as f32 * (2.0 - std::f32::consts::SQRT_2)).min(b.w.min(b.h) as f32 * 0.5).max(0.0)
}

/// How far into the box the ring's pixels reach from each side (its corners curve or cut in): the strips a ring-only
/// present takes.
fn ring_reach(b: Rect, look: RingLook) -> i32 {
    let (_, _, t) = ring_bands(look);
    let corner = if look.gothic {
        // (the band beside a cut, x + y from cut to cut + t * sqrt 2, is in reach where min(x, y) is)
        ((ring_cut(b, look) + t as f32 * std::f32::consts::SQRT_2) * 0.5).ceil() as i32 + 1
    } else {
        let r = ring_radius(b, look) as f32;
        let inner = (r - t as f32).max(0.0);
        (r - inner * std::f32::consts::FRAC_1_SQRT_2).ceil() as i32 + 1
    };
    t.max(corner)
}

/// The ring on a w x h box at (0, 0), drawn with look: put(x, y, v) at each pixel it covers, v 255 on its white bands
/// and 0 on its black one; nothing anywhere else (outside its outer edge, Gothic's cut corners, inside its inner
/// edge). Pure black and white, never a gray (it is presented on the fast waveform), with the theme's corners. Every
/// value in the loop is a whole number or a half, so the pixels are the same wherever the box is: draw_ring puts them
/// on the panel's screen and keynav_ring_px in Live view's layer.
fn ring_each(w: i32, h: i32, look: RingLook, mut put: impl FnMut(i32, i32, u8)) {
    if w <= 0 || h <= 0 {
        return;
    }
    let b = Rect::new(0, 0, w, h);
    let (w1, w2, w3) = ring_bands(look);
    let r = ring_radius(b, look) as f32;
    let (hw, hh) = (w as f32 * 0.5, h as f32 * 0.5);
    let k = hw + hh - ring_cut(b, look);
    let reach = ring_reach(b, look).max(w3 + 1);
    for y in 0..h {
        let mid = y >= reach && y < h - reach;
        let mut x = 0;
        while x < w {
            if mid && x == reach && w - reach > x {
                x = w - reach;
                continue;
            }
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (ax, ay) = ((px - hw).abs(), (py - hh).abs());
            // (how far inside the outer edge, in px)
            let d = if look.gothic {
                -((ax - hw).max(ay - hh).max((ax + ay - k) * std::f32::consts::FRAC_1_SQRT_2))
            } else {
                let qx = ax - (hw - r);
                let qy = ay - (hh - r);
                let out = (qx.max(0.0).hypot(qy.max(0.0))) + qx.max(qy).min(0.0) - r;
                -out
            };
            let v = if d < 0.0 {
                None
            } else if d < w1 as f32 {
                Some(255)
            } else if d < w2 as f32 {
                Some(0)
            } else if d < w3 as f32 {
                Some(255)
            } else {
                None
            };
            if let Some(v) = v {
                put(x, y, v);
            }
            x += 1;
        }
    }
}

/// The ring drawn into the canvas over box b (cut to the canvas), with the look the panel's ring has now.
fn draw_ring(c: &mut Canvas, b: Rect) {
    let b = rect_intersect(b, Rect::new(0, 0, c.w, c.h));
    if rect_is_empty(b) {
        return;
    }
    let stride = c.stride as usize;
    let px = &mut c.px;
    ring_each(b.w, b.h, RingLook::now(), |x, y, v| px[(b.y + y) as usize * stride + (b.x + x) as usize] = v);
}

/// Live view's ring layer (live.rs LIVE_LAYER_RING, issue #545): the ring on a w x h box with look (a RingLook packed,
/// as live_focus_ring was told it) as gray and alpha, two bytes a pixel in rows w apart, into the first w * h * 2
/// bytes of out, every one of them written: (v, 255) where the ring is, v its white or its black, and (0, 0)
/// everywhere else, where a browser shows what it has under the ring. The panel's ring pixel for pixel (ring_each).
pub fn keynav_ring_px(w: i32, h: i32, look: u32, out: &mut [u8]) {
    let n = (w.max(0) as usize) * (h.max(0) as usize) * 2;
    debug_assert!(out.len() >= n, "keynav_ring_px: {} bytes for {w} x {h}", out.len());
    let Some(out) = out.get_mut(..n) else { return };
    out.fill(0);
    let row = w.max(0) as usize * 2;
    ring_each(w, h, RingLook::unpack(look), |x, y, v| {
        let k = y as usize * row + x as usize * 2;
        out[k] = v;
        out[k + 1] = 255;
    });
}

// ---- the engine's state ----

#[derive(Clone, Copy, Debug, Default)]
struct Remembered {
    key: u32,
    id: i32,
    arg: i32,
    at: (i32, i32),
}

/// A move key held down: platforms drop the kernel's repeats, so the engine repeats it (first at KB_HOLD_MS, then
/// every REPEAT_MS).
#[derive(Clone, Copy, Debug)]
struct Repeat {
    ev: InEvent,
    next: u32,
}

/// The lift of a synthetic hold (the context key over a control with no menu of its own).
#[derive(Clone, Copy, Debug)]
struct PendingUp {
    x: f32,
    y: f32,
    pen: bool,
    at: u32,
}

const MEMORY: usize = 24;
const REPEAT_MS: u32 = 200;

/// The engine's state (App.keynav).
#[derive(Default)]
pub struct KeyNav {
    shown: bool,
    toolbar: bool,
    /// the last key's device was a controller (an on-screen keyboard is a Menu for one)
    pad: bool,
    /// the surface the focus is on, the focused hit's identity and where it was
    key: u32,
    cur: Option<(i32, i32)>,
    cur_r: Rect,
    /// where the ring lands when its hit is gone after a page turned (and in which area)
    anchor: Option<(i32, i32)>,
    anchor_area: Rect,
    /// the ring's box on the panel now, and the one this flush wants
    drawn: Rect,
    want: Rect,
    /// Live view's ring layer was told a ring (keynav_live): it is told none once the ring goes
    live: bool,
    /// the pixels under the ring while it is drawn into the screen for a present
    under: Canvas,
    under_at: Rect,
    memory: Vec<Remembered>,
    hold: Option<Repeat>,
    up_at: Option<PendingUp>,
    /// the ring's own presents, counted (focus.presents)
    presents: u32,
    /// the Switch-layout controllers attached, by name, as of hid_changes
    switch_seen: u32,
    switch_names: Vec<FixedStr<41>>,
}

thread_local! {
    /// The engine's own contacts are under way: they hide nothing and leave toolbar focus as it is.
    static INJECTING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the contact being handled is the engine's own (a synthetic tap).
pub fn keynav_injecting() -> bool {
    INJECTING.with(|c| c.get())
}

// ---- the front ----

/// The surface in front now, for a key from a controller (pad) or a keyboard: the global overlays first (the quick
/// panel, a link sheet, an open app), then the screen's own front function.
pub fn keynav_front(a: &App, pad: bool) -> FocusFront {
    if a.quick.open {
        return crate::quick::quick_focus_front(a, pad);
    }
    if crate::linkui::is_open(a) {
        return FocusFront::of(FrontKind::Off);
    }
    if crate::apphost::apphost_open(a) {
        return FocusFront::of(FrontKind::App);
    }
    #[allow(unreachable_patterns)]
    match a.scr {
        ScreenId::Library => crate::library::library_focus_front(a, pad),
        ScreenId::Editor => crate::editor::editor_focus_front(a, pad),
        ScreenId::Penset => crate::pensettings::pensettings_focus_front(a, pad),
        ScreenId::Calib => crate::calibrate::calibrate_focus_front(a, pad),
        ScreenId::Share => crate::share::share_focus_front(a, pad),
        ScreenId::Text => crate::textnote::textnote_focus_front(a, pad),
        ScreenId::Grimacs => crate::grimacs::grimacs_focus_front(a, pad),
        _ => FocusFront::of(FrontKind::Off),
    }
}

fn screen_rect(a: &App) -> Rect {
    Rect::new(0, 0, a.w, a.h)
}

/// Whether the notebook's toolbar has the focus (editor_focus_front reads it).
pub fn keynav_toolbar_on(a: &App) -> bool {
    a.keynav.toolbar
}

/// Whether a keyboard's plain arrow is the ring's on a surface with arrows of its own (the Custom layout sheet's
/// preview): while the ring is up and Move with the keys on, the arrows walk it; with it hidden they are the
/// surface's.
pub fn keynav_ring_arrow(a: &App, ev: &InEvent) -> bool {
    a.settings.key_nav
        && a.keynav.shown
        && !a.asleep
        && !ev.gamepad
        && ev.key_mods == 0
        && matches!(ev.value, KEY_UP | KEY_DOWN | KEY_LEFT | KEY_RIGHT)
}

/// The surface's remembered place.
fn remembered(nav: &KeyNav, key: u32) -> Option<(i32, i32, (i32, i32))> {
    nav.memory.iter().rev().find(|m| m.key == key).map(|m| (m.id, m.arg, m.at))
}

fn remember(nav: &mut KeyNav, key: u32, id: i32, arg: i32, r: Rect) {
    nav.memory.retain(|m| m.key != key);
    if nav.memory.len() >= MEMORY {
        nav.memory.remove(0);
    }
    nav.memory.push(Remembered { key, id, arg, at: (r.x + r.w / 2, r.y + r.h / 2) });
}

/// Where the focus is on this front: by identity, the same surface's nearest target when its hit went (a page
/// turned, the list changed), else the surface's first place. The state follows (surface, identity, place, memory).
fn resolve(nav: &mut KeyNav, f: &FocusFront, ts: &[Target]) -> Option<usize> {
    if ts.is_empty() {
        return None;
    }
    // (a dialog that highlights its own answer: the focus is that answer, whichever moved it, the ring or the dialog's
    // own Left and Right)
    if f.follow.is_some() {
        if let Some(j) = ts.iter().position(|t| t.role == HitRole::Current) {
            set_focus(nav, f.key, &ts[j]);
            return Some(j);
        }
    }
    let same = nav.key == f.key;
    let kin = (nav.key & !0xff) == (f.key & !0xff) && nav.key != 0;
    let by_id = nav.cur.and_then(|(id, arg)| ts.iter().position(|t| t.id == id && t.arg == arg));
    let j = if (same || kin) && by_id.is_some() {
        by_id
    } else if same && (nav.cur.is_some() || nav.anchor.is_some()) {
        let at = nav.anchor.unwrap_or((nav.cur_r.x + nav.cur_r.w / 2, nav.cur_r.y + nav.cur_r.h / 2));
        nearest(ts, at, nav.anchor_area)
    } else {
        default_target(ts, remembered(nav, f.key))
    }?;
    set_focus(nav, f.key, &ts[j]);
    Some(j)
}

fn set_focus(nav: &mut KeyNav, key: u32, t: &Target) {
    nav.key = key;
    nav.cur = Some((t.id, t.arg));
    nav.cur_r = t.r;
    nav.anchor = None;
    nav.anchor_area = RECT_EMPTY;
    remember(nav, key, t.id, t.arg, t.r);
}

// ---- the keys, at the app's dispatch ----

/// Whether a shortcut is bound to this key in this place now (shortcuts on).
fn key_action(a: &App, ev: &InEvent) -> i32 {
    if !app_shortcuts_on(a) {
        return SHORTCUT_NONE;
    }
    shortcuts_lookup_at(app_key_map(a, ev), ActionSrc::from(ev.gamepad), ev.value, ev.key_mods as i32, app_place(a))
}

/// Whether the controller that sent ev numbers its buttons in the Switch layout (as input_hids says, by its name).
fn pad_switch(a: &mut App, ev: &InEvent) -> bool {
    if !ev.gamepad || ev.hid_name.is_empty() {
        return false;
    }
    if a.keynav.switch_seen != a.hid_changes || a.keynav.switch_names.is_empty() {
        let mut hids = [InputHid::default(); 8];
        let n = input_hids(&mut hids).clamp(0, 8) as usize;
        a.keynav.switch_names = hids[..n].iter().filter(|h| h.switch_layout).map(|h| h.name).collect();
        a.keynav.switch_seen = a.hid_changes;
    }
    a.keynav.switch_names.iter().any(|n| *n == ev.hid_name)
}

/// A key (IN_KEY) after the link sheets, the text surfaces, the open keyboards' typing and an open app: true when the
/// engine took it. Only the fixed navigation keys of 2.2, and on a Menu front (the bare page: only the way into its
/// toolbar); every other key goes on to the dialogs' keys and the shortcuts.
pub fn keynav_key(a: &mut App, ev: &InEvent) -> bool {
    if let Some(up) = a.keynav.up_at {
        // (a synthetic hold is under way: Esc ends it, a contact let go; every other key waits for it)
        if matches!(nav_key(ev.value, ev.key_mods as i32, ev.gamepad, false), Some(NavKey::Back { .. })) {
            a.keynav.up_at = None;
            let t = now_ms();
            let ev = InEvent { type_: if up.pen { InType::PenUp } else { InType::TouchUp }, x: -1.0, y: -1.0, t_ms: t, k_ms: t, ..Default::default() };
            inject(a, &[ev]);
        }
        return true;
    }
    if !a.settings.key_nav || a.asleep {
        a.keynav.hold = None;
        return false;
    }
    let switch = pad_switch(a, ev);
    let Some(k) = nav_key(ev.value, ev.key_mods as i32, ev.gamepad, switch) else {
        a.keynav.hold = None;
        return false;
    };
    if a.keynav.hold.is_some_and(|h| h.ev.value != ev.value || h.ev.gamepad != ev.gamepad) {
        a.keynav.hold = None;
    }
    let toolbar = a.keynav.toolbar;
    let taken = key_act(a, ev, k);
    // (a move key held repeats: the platforms drop the kernel's repeats; Tab that gave the toolbar the focus, or took
    // it back, does not, or a long press would give it and take it at once)
    if taken && matches!(k, NavKey::Move(_) | NavKey::Next | NavKey::Prev) && a.keynav.toolbar == toolbar {
        a.keynav.hold = Some(Repeat { ev: *ev, next: now_ms().wrapping_add(KB_HOLD_MS) });
    } else {
        a.keynav.hold = None;
    }
    taken
}

fn key_act(a: &mut App, ev: &InEvent, k: NavKey) -> bool {
    a.keynav.pad = ev.gamepad;
    let f = keynav_front(a, ev.gamepad);
    let action = key_action(a, ev);
    let bound = action != SHORTCUT_NONE;
    if a.scr != ScreenId::Editor {
        a.keynav.toolbar = false;
    }
    // (the keys are the page's, an app's or the Graph's there: the ring goes until the next arrow on a menu; over a
    // keyboard or a surface with no front yet it stays, and is back on the menu under it)
    if matches!(f.kind, FrontKind::Page | FrontKind::App | FrontKind::Native) {
        a.keynav.shown = false;
    }
    let toolbar = a.keynav.toolbar && is_toolbar(&f);
    // (a dialog that highlights its own answer, the highlight following the ring, shows where the focus is already:
    // the first arrow moves it, from the answer highlighted, as Exit Grimoire?'s Left and Right always did)
    if f.kind == FrontKind::Menu && !a.keynav.shown && f.follow.is_some()
        && matches!(k, NavKey::Move(_) | NavKey::Next | NavKey::Prev | NavKey::First | NavKey::Last)
    {
        let ts = targets(&f, screen_rect(a));
        if let Some(t) = ts.iter().find(|t| t.role == HitRole::Current) {
            set_focus(&mut a.keynav, f.key, t);
            a.keynav.shown = true;
        }
    }
    // (Tab gives the page back as it took the toolbar: its `menus` line, or the fixed key with none)
    if toolbar && k == NavKey::Next && (action == SHORTCUT_MENUS || !bound) {
        keynav_toolbar(a, false);
        return true;
    }
    let act = decide(f.kind, a.keynav.shown, k, bound, toolbar);
    match act {
        Act::Pass => {
            // (Left and Right at a row's end go on to their shortcut, the list's screens: the ring lands at the far
            // side of the new screen, level with where it was)
            false
        }
        Act::ToolbarOn => {
            keynav_toolbar(a, true);
            true
        }
        Act::ToolbarOff => {
            keynav_toolbar(a, false);
            true
        }
        Act::Back => {
            a.keynav.shown = a.keynav.shown || ev.gamepad;
            app_back(a, ev.gamepad);
            true
        }
        _ => menu_act(a, ev, &f, act, bound),
    }
}

/// What Back does here: the back action, as Esc's shortcut does (with shortcuts off, or for a controller's B).
fn app_back(a: &mut App, pad: bool) {
    crate::app::app_back_action(a, if pad { ActionSrc::Pad } else { ActionSrc::Key });
}

fn menu_act(a: &mut App, ev: &InEvent, f: &FocusFront, act: Act, bound: bool) -> bool {
    let screen = screen_rect(a);
    let ts = targets(f, screen);
    if ts.is_empty() {
        // (nothing to focus: the pager's keys still turn its pages)
        return match act {
            Act::Page(dir) => page_turn(a, f, None, dir, false),
            _ => !matches!(act, Act::Activate),
        };
    }
    if act == Act::Show {
        a.keynav.shown = true;
        // (the first place: where it was, else the surface's first)
        a.keynav.anchor = None;
        if let Some(j) = resolve(&mut a.keynav, f, &ts) {
            follow(a, f, &ts[j]);
        }
        return true;
    }
    let Some(cur) = resolve(&mut a.keynav, f, &ts) else { return false };
    match act {
        Act::Move(d) => {
            let t = ts[cur];
            if t.role == HitRole::Slider && matches!(d, Dir::Left | Dir::Right) {
                slide(a, f, &t, if d == Dir::Right { 1 } else { -1 });
                return true;
            }
            let next = step(&ts, cur, d);
            // (Down past a paged list's last row, and Up past its first, turn its page while it has one that way)
            if let Some(area) = pager_track(f, &t, d) {
                let leaves = next.is_none_or(|j| {
                    let r = ts[j].r;
                    !rect_contains(area, r.x + r.w / 2, r.y + r.h / 2)
                });
                if leaves && page_turn(a, f, Some(&t), if d == Dir::Down { 1 } else { -1 }, true) {
                    return true;
                }
            }
            if let Some(j) = next {
                set_focus(&mut a.keynav, f.key, &ts[j]);
                follow(a, f, &ts[j]);
                if let Some(s) = f.scroll.filter(|_| !rect_is_empty(f.view) && !rect_contains_rect(f.view, ts[j].r)) {
                    s(a, ts[j].r, 0);
                }
                return true;
            }
            // At an edge: a scrolled list scrolls a row (Down and Up: its lists scroll up and down, so Left and Right
            // never scroll one); Down and Up turn a paged list's page; Left and Right go on to their shortcut (the
            // Library's screens, as before).
            if let Some(s) = f.scroll.filter(|_| matches!(d, Dir::Down | Dir::Up)) {
                if s(a, t.r, if d == Dir::Down { 1 } else { -1 }) {
                    return true;
                }
            }
            match d {
                Dir::Down => page_turn(a, f, Some(&t), 1, true) || true,
                Dir::Up => page_turn(a, f, Some(&t), -1, true) || true,
                // (a dialog that moves its own highlight has its Left and Right: Exit Grimoire?'s)
                Dir::Left | Dir::Right if f.follow.is_some() => false,
                Dir::Left | Dir::Right if bound => {
                    let x = if d == Dir::Right { screen.x } else { screen.x + screen.w };
                    a.keynav.anchor = Some((x, t.r.y + t.r.h / 2));
                    a.keynav.anchor_area = RECT_EMPTY;
                    false
                }
                _ => true,
            }
        }
        Act::Order(dir) => {
            let order = reading_order(&ts);
            let at = order.iter().position(|&j| j == cur).unwrap_or(0) as i32;
            let n = order.len() as i32;
            let j = order[((at + dir) % n + n) as usize % n as usize];
            set_focus(&mut a.keynav, f.key, &ts[j]);
            follow(a, f, &ts[j]);
            true
        }
        Act::End(last) => {
            let order = reading_order(&ts);
            let j = if last { *order.last().unwrap_or(&cur) } else { *order.first().unwrap_or(&cur) };
            set_focus(&mut a.keynav, f.key, &ts[j]);
            follow(a, f, &ts[j]);
            true
        }
        Act::Activate => {
            let t = ts[cur];
            tap(a, t.tap.0, t.tap.1, f.pen);
            true
        }
        Act::Page(dir) => page_turn(a, f, Some(&ts[cur]), dir, false) || !bound,
        Act::Context => {
            let t = ts[cur];
            let kid = ts.iter().find(|c| c.parent == Some(cur) && c.role == HitRole::Menu);
            match kid {
                Some(c) => tap(a, c.tap.0, c.tap.1, f.pen),
                None => hold(a, t.tap.0, t.tap.1, f.pen),
            }
            let _ = ev;
            true
        }
        _ => false,
    }
}

/// The ring moved onto a target: the surface's follow hook hears of it.
fn follow(a: &mut App, f: &FocusFront, t: &Target) {
    if let (Some(fl), Some(h)) = (f.follow, f.hits.h.get(t.i).copied()) {
        fl(a, &h);
    }
}

/// The front's page arrow that way (the one nearest the focused target), tapped; the ring then lands on the new
/// page's first row (next) or last (previous), in the arrow's list area. False when there is none.
/// The list a target is in, when the surface pages it Down (or Up) from there: its pager's track.
fn pager_track(f: &FocusFront, t: &Target, d: Dir) -> Option<Rect> {
    let role = match d {
        Dir::Down => HitRole::PageNext,
        Dir::Up => HitRole::PagePrev,
        _ => return None,
    };
    let (cx, cy) = (t.r.x + t.r.w / 2, t.r.y + t.r.h / 2);
    (0..f.hits.h.len()).map(|i| hits_meta(&f.hits, i)).find(|m| m.role == role && rect_contains(m.track, cx, cy)).map(|m| m.track)
}

fn page_turn(a: &mut App, f: &FocusFront, from: Option<&Target>, dir: i32, edge: bool) -> bool {
    let role = if dir > 0 { HitRole::PageNext } else { HitRole::PagePrev };
    let at = from.map_or((a.w / 2, a.h / 2), |t| (t.r.x + t.r.w / 2, t.r.y + t.r.h / 2));
    let l = &f.hits;
    let pick = (0..l.h.len()).filter(|&i| hits_meta(l, i).role == role).min_by_key(|&i| {
        let m = hits_meta(l, i);
        let area = if rect_is_empty(m.track) { l.h[i].r } else { m.track };
        // (the list the focus is in first: its area across the focus's column)
        let off = if from.is_some_and(|t| t.r.x < area.x + area.w && area.x < t.r.x + t.r.w) { 0 } else { 1 };
        let (cx, cy) = (area.x + area.w / 2, area.y + area.h / 2);
        (off, ((cx - at.0) as i64).pow(2) + ((cy - at.1) as i64).pow(2))
    });
    let Some(i) = pick else { return false };
    let m = hits_meta(l, i);
    let Some((x, y)) = tap_point(l, i) else { return false };
    let area = m.track;
    // (into the new page at its top (next) or foot (previous), level with the focus)
    let ax = from.map_or(area.x + area.w / 2, |t| t.r.x + t.r.w / 2);
    let ay = if dir > 0 { area.y } else { area.y + area.h };
    let _ = edge;
    tap(a, x, y, f.pen);
    a.keynav.anchor = Some((ax, ay));
    a.keynav.anchor_area = area;
    // (the hit's identity may stay on the new page, a row that is there too: the anchor decides)
    a.keynav.cur = None;
    a.keynav.key = f.key;
    true
}

fn inject(a: &mut App, evs: &[InEvent]) {
    INJECTING.with(|c| c.set(true));
    for e in evs {
        app_event(a, e);
    }
    INJECTING.with(|c| c.set(false));
}

/// A tap at (x, y), as a finger's (or the pen's), through app_event: the quick panel and the link sheets get it as
/// they get a finger's, the pressed look flashes, and the screen acts as for a finger, its guards holding.
fn tap(a: &mut App, x: f32, y: f32, pen: bool) {
    let t = now_ms();
    let down = InEvent {
        type_: if pen { InType::PenDown } else { InType::TouchDown },
        x,
        y,
        pressure: if pen { 0.5 } else { 0.0 },
        t_ms: t,
        k_ms: t,
        ..Default::default()
    };
    let up = InEvent { type_: if pen { InType::PenUp } else { InType::TouchUp }, pressure: 0.0, ..down };
    inject(a, &[down, up]);
}

/// A hold at (x, y): the contact now, its lift from keynav_tick once a long press has passed.
fn hold(a: &mut App, x: f32, y: f32, pen: bool) {
    let t = now_ms();
    let down = InEvent {
        type_: if pen { InType::PenDown } else { InType::TouchDown },
        x,
        y,
        pressure: if pen { 0.5 } else { 0.0 },
        t_ms: t,
        k_ms: t,
        ..Default::default()
    };
    inject(a, &[down]);
    a.keynav.up_at = Some(PendingUp { x, y, pen, at: t.wrapping_add(HOLD_MS + 150) });
}

/// A slider's next step that way: a contact on its knob, moved to the step's place on the track, let go there.
fn slide(a: &mut App, f: &FocusFront, t: &Target, dir: i32) {
    let m = hits_meta(&f.hits, t.i);
    if m.steps == 0 || rect_is_empty(m.track) {
        return;
    }
    let to = (m.val as i32 + dir).clamp(0, m.steps as i32);
    if to == m.val as i32 {
        return;
    }
    let tr = m.track;
    let x_of = |v: i32| tr.x as f32 + tr.w as f32 * v as f32 / m.steps as f32;
    let y = tr.y as f32 + tr.h as f32 / 2.0;
    let tm = now_ms();
    let down = InEvent { type_: InType::TouchDown, x: x_of(m.val as i32), y, t_ms: tm, k_ms: tm, ..Default::default() };
    let mv = InEvent { type_: InType::TouchMove, x: x_of(to), ..down };
    let up = InEvent { type_: InType::TouchUp, x: x_of(to), ..down };
    inject(a, &[down, mv, up]);
}

/// A key let go (IN_KEY_UP): its repeat ends.
pub fn keynav_key_up(a: &mut App, ev: &InEvent) {
    if a.keynav.hold.is_some_and(|h| h.ev.value == ev.value && h.ev.gamepad == ev.gamepad) {
        a.keynav.hold = None;
    }
}

/// A finger or pen contact (pointer down, a gesture), not the engine's own: the ring goes, toolbar focus ends, and
/// the control touched is where the ring starts next on its surface.
pub fn keynav_pointer(a: &mut App, ev: &InEvent) {
    if keynav_injecting() {
        return;
    }
    a.keynav.hold = None;
    let down = app_pointer_phase(ev) == 0;
    if !down && ev.type_ != InType::Gesture {
        return;
    }
    let was_toolbar = a.keynav.toolbar;
    a.keynav.toolbar = false;
    if !a.keynav.shown && !was_toolbar {
        return;
    }
    a.keynav.shown = false;
    if !down || !a.settings.key_nav {
        return;
    }
    let f = keynav_front(a, false);
    if f.kind != FrontKind::Menu {
        return;
    }
    let ts = targets(&f, screen_rect(a));
    let Some(i) = find_index(&f.hits, ev.x, ev.y) else { return };
    if let Some(t) = ts.iter().find(|t| t.i == i) {
        set_focus(&mut a.keynav, f.key, t);
    }
}

/// Enters or leaves the notebook toolbar's focus (the `menus` action, Tab or Start on a page): the ring on the pen in
/// use; leaving, it goes (the notebook stays).
pub fn keynav_toolbar(a: &mut App, on: bool) {
    if on && !(a.settings.key_nav && a.scr == ScreenId::Editor) {
        return;
    }
    a.keynav.hold = None;
    if !on {
        a.keynav.toolbar = false;
        a.keynav.shown = false;
        return;
    }
    crate::editor::editor_toolbar_ready(a);
    a.keynav.toolbar = true;
    let f = keynav_front(a, a.keynav.pad);
    if f.kind != FrontKind::Menu {
        a.keynav.toolbar = false;
        return;
    }
    // (it starts on the pen in use each time, not where it was left)
    a.keynav.memory.retain(|m| m.key != f.key);
    a.keynav.key = 0;
    a.keynav.cur = None;
    a.keynav.shown = true;
    let ts = targets(&f, screen_rect(a));
    resolve(&mut a.keynav, &f, &ts);
}

/// The menus action (SHORTCUT_MENUS) on a page: toolbar focus on, or off again.
pub fn keynav_menus_action(a: &mut App) -> bool {
    if !a.settings.key_nav {
        return false;
    }
    let on = !a.keynav.toolbar;
    keynav_toolbar(a, on);
    true
}

/// The engine's timers: a held move key's repeat, a synthetic hold's lift.
pub fn keynav_tick(a: &mut App, now: u32) {
    if let Some(up) = a.keynav.up_at {
        if now.wrapping_sub(up.at) as i32 >= 0 {
            a.keynav.up_at = None;
            let ev = InEvent { type_: if up.pen { InType::PenUp } else { InType::TouchUp }, x: up.x, y: up.y, t_ms: now, k_ms: now, ..Default::default() };
            inject(a, &[ev]);
        }
    }
    if let Some(h) = a.keynav.hold {
        if now.wrapping_sub(h.next) as i32 >= 0 {
            let ev = h.ev;
            let switch = pad_switch(a, &ev);
            let Some(k) = nav_key(ev.value, ev.key_mods as i32, ev.gamepad, switch) else {
                a.keynav.hold = None;
                return;
            };
            let toolbar = a.keynav.toolbar;
            let taken = a.keynav.shown && key_act(a, &ev, k) && a.keynav.toolbar == toolbar;
            a.keynav.hold = if taken { Some(Repeat { ev, next: h.next.wrapping_add(REPEAT_MS).max(now.wrapping_add(1)) }) } else { None };
        }
    }
}

/// Keys stop: a keyboard or controller went, the device sleeps.
pub fn keynav_stop(a: &mut App) {
    a.keynav.hold = None;
}

/// Sleep: the ring goes (the next key brings it back).
pub fn keynav_sleep(a: &mut App) {
    a.keynav.hold = None;
    a.keynav.shown = false;
    a.keynav.toolbar = false;
    a.keynav.drawn = RECT_EMPTY;
}

/// Where the ring is wanted now (empty: none): resolved on the front in front, hidden when that is not a Menu.
fn ring_want(a: &mut App) -> Rect {
    if a.scr != ScreenId::Editor {
        a.keynav.toolbar = false;
    }
    // (toolbar focus shows the ring on the toolbar whenever it is in front again, a sheet it opened closed)
    if a.keynav.toolbar && a.settings.key_nav && !a.keynav.shown && is_toolbar(&keynav_front(a, a.keynav.pad)) {
        a.keynav.shown = true;
    }
    if !a.keynav.shown || !a.settings.key_nav {
        a.keynav.shown = false;
        return RECT_EMPTY;
    }
    let f = keynav_front(a, a.keynav.pad);
    if f.kind != FrontKind::Menu {
        // (kept over a keyboard and a surface with no front: back with the menu under them)
        if matches!(f.kind, FrontKind::Page | FrontKind::App | FrontKind::Native) {
            a.keynav.shown = false;
        }
        return RECT_EMPTY;
    }
    let screen = screen_rect(a);
    let ts = targets(&f, screen);
    match resolve(&mut a.keynav, &f, &ts) {
        Some(j) => ring_box(ts[j].r, f.bounds, screen),
        None => RECT_EMPTY,
    }
}

/// A present of the ring's own: counted, never toward the cleaning Full, its fast waveform's wear noted.
fn own_present(a: &mut App, r: Rect, m: RefreshMode) {
    if rect_is_empty(r) {
        return;
    }
    display_present(&a.screen, r, m);
    du_wear_presented(&mut a.du_wear, r, m);
    a.keynav.presents = a.keynav.presents.wrapping_add(1);
}

/// The strips of box b the ring's pixels lie in (its sides, its corners curving in): a ring-only present takes
/// these, so the grays inside the control are never sent on the fast waveform.
fn ring_strips(b: Rect) -> Vec<Rect> {
    let s = ring_reach(b, RingLook::now());
    if b.w <= 2 * s || b.h <= 2 * s {
        return vec![b];
    }
    vec![
        Rect::new(b.x, b.y, b.w, s),
        Rect::new(b.x, b.y + b.h - s, b.w, s),
        Rect::new(b.x, b.y + s, s, b.h - 2 * s),
        Rect::new(b.x + b.w - s, b.y + s, s, b.h - 2 * s),
    ]
}

/// Draws the ring into the screen over box b, keeping what it covers (put back by ring_put_back).
fn ring_put(a: &mut App, b: Rect) -> bool {
    let b = rect_intersect(b, screen_rect(a));
    if rect_is_empty(b) || !rect_is_empty(a.keynav.under_at) {
        return false;
    }
    canvas_free(&mut a.keynav.under);
    if canvas_init(&mut a.keynav.under, b.w, b.h) != 0 {
        return false;
    }
    canvas_blit(&mut a.keynav.under, &a.screen, b, 0, 0);
    a.keynav.under_at = b;
    draw_ring(&mut a.screen, b);
    true
}

fn ring_put_back(a: &mut App) {
    let b = std::mem::take(&mut a.keynav.under_at);
    if rect_is_empty(b) || a.keynav.under.px.is_empty() {
        return;
    }
    canvas_blit(&mut a.screen, &a.keynav.under, Rect::new(0, 0, b.w, b.h), b.x, b.y);
}

/// The ring's own presents at the flush, before the screen's: where it moved with nothing else to refresh there, the
/// old box again from the screen (grays: Ui) and the new ring alone (black and white: Fast), or one Ui present of
/// both when they touch. A box under an overlay goes with the screen's present instead.
pub fn keynav_flush_own(a: &mut App) {
    let want = ring_want(a);
    a.keynav.want = want;
    let old = a.keynav.drawn;
    if want == old {
        return;
    }
    a.keynav.drawn = want;
    let dirty = a.dirty;
    let old_left = !rect_is_empty(old) && !rect_contains_rect(dirty, old);
    let new_left = !rect_is_empty(want) && !rect_contains_rect(dirty, want);
    if !old_left && !new_left {
        return;
    }
    let overlay = rect_union(app_overlay_rect(a), a.chip_at);
    if rect_overlaps(overlay, old) || rect_overlaps(overlay, want) || a.dirty_mode == RefreshMode::Full {
        // (the screen's present carries them, with the overlays drawn over: keynav_cover)
        crate::app::app_dirty_join(a, rect_union(old, want), RefreshMode::Ui);
        return;
    }
    if old_left && new_left && rect_overlaps(rect_inflate(old, 1), want) {
        let both = rect_union(old, want);
        let drawn = ring_put(a, want);
        own_present(a, both, RefreshMode::Ui);
        if drawn {
            ring_put_back(a);
        }
        return;
    }
    if old_left {
        own_present(a, old, RefreshMode::Ui);
    }
    if new_left {
        if ring_put(a, want) {
            for s in ring_strips(want) {
                own_present(a, s, RefreshMode::Fast);
            }
            ring_put_back(a);
        } else {
            own_present(a, want, RefreshMode::Ui);
        }
    }
}

/// The ring over what the screen's present carries (after Live view's copy, so it is never in the frame: Live view has
/// it as a layer of its own, keynav_live; under the toast and the notice): true when it was drawn into the screen, to
/// be put back after the present (keynav_uncover).
pub fn keynav_cover(a: &mut App, dirty: &mut Rect) -> bool {
    let want = a.keynav.want;
    if rect_is_empty(want) || !rect_overlaps(*dirty, want) {
        return false;
    }
    if !ring_put(a, want) {
        return false;
    }
    *dirty = rect_union(*dirty, want);
    true
}

pub fn keynav_uncover(a: &mut App) {
    ring_put_back(a);
}

/// Live view's ring layer (live.rs LIVE_LAYER_RING; issue #545, the owner: "the new controller highlights don't show
/// in the live view"): the ring's box on the panel after this flush (drawn) and its look, told at each flush while a
/// ring is up or was told, so a browser shows the ring where the panel does, and none once it goes. The frame holds
/// no pixel of it (keynav_cover draws it after Live view's copy, and its own presents push nothing): a tile viewer
/// draws it from these words. Never while a password keyboard is up (issue #422: the ring on its keys would show
/// what is typed; library_secret_typed): app_flush_in calls this after the ring's own presents (keynav_flush_own),
/// on its early return (nothing else to present: a keyboard up was told by the full flush that drew it) and on a
/// full flush only once it has told Live view whether one is (live_set_private). With no ring and none told, two
/// loads; with Live view off, nothing. (live_focus_ring writes only a change, and tells none while the state is
/// not awake.)
pub fn keynav_live(a: &mut App) {
    if rect_is_empty(a.keynav.drawn) && !a.keynav.live {
        return;
    }
    if !live_on() {
        a.keynav.live = false;
        return;
    }
    let r = if crate::library::library_secret_typed(a) { RECT_EMPTY } else { a.keynav.drawn };
    live_focus_ring(a.w, a.h, r, RingLook::now().pack());
    a.keynav.live = !rect_is_empty(r);
}

// ---- the runner ----

fn kind_name(k: FrontKind) -> &'static str {
    match k {
        FrontKind::Menu => "menu",
        FrontKind::Page => "page",
        FrontKind::Native => "native",
        FrontKind::Text => "text",
        FrontKind::App => "app",
        FrontKind::Off => "off",
    }
}

/// The focused target now (shown or not: the one the next key shows), on the front a keyboard's key sees.
fn focus_now(a: &mut App) -> (FocusFront, Vec<Target>, Option<usize>) {
    let f = keynav_front(a, a.keynav.pad);
    let ts = if f.kind == FrontKind::Menu { targets(&f, screen_rect(a)) } else { Vec::new() };
    let j = if a.keynav.shown {
        resolve(&mut a.keynav, &f, &ts)
    } else {
        // (what the next key would show, the state left as it is)
        let mut probe = KeyNav { key: a.keynav.key, cur: a.keynav.cur, cur_r: a.keynav.cur_r, memory: a.keynav.memory.clone(), ..KeyNav::default() };
        resolve(&mut probe, &f, &ts)
    };
    (f, ts, j)
}

/// Whether the point (a control the runner names, as `tap PLACE NAME` finds it) lies in the focused target: "yes", else
/// what the focus is.
pub fn keynav_focus_at(a: &mut App, x: f32, y: f32) -> String {
    let (f, ts, j) = focus_now(a);
    match j {
        Some(j) if a.keynav.shown && rect_contains(ts[j].r, x as i32, y as i32) => "yes".into(),
        Some(j) => cformat!("%s %d:%d %d %d %d %d (%s)", if a.keynav.shown { "shown" } else { "hidden" }, ts[j].id, ts[j].arg, ts[j].r.x, ts[j].r.y, ts[j].r.w, ts[j].r.h, kind_name(f.kind)),
        None => cformat!("no focus (%s)", kind_name(f.kind)),
    }
}

/// The runner's GRIMOIRE_CHECK_FOCUS at a shot: on a Menu front, every target reachable and the ring's box on the
/// screen. None when it holds, else what fails.
pub fn keynav_check(a: &mut App) -> Option<String> {
    if !a.settings.key_nav {
        return None;
    }
    let (f, ts, j) = focus_now(a);
    if f.kind != FrontKind::Menu || ts.is_empty() {
        return None;
    }
    let lost = unreachable(&ts);
    if !lost.is_empty() {
        let v: Vec<String> = lost.iter().map(|(i, g)| format!("{i}:{g}")).collect();
        return Some(format!("{} unreachable {}", focus_surface(a, &f), v.join(",")));
    }
    let screen = screen_rect(a);
    if let Some(j) = j {
        let b = ring_box(ts[j].r, f.bounds, screen);
        if !rect_contains_rect(screen, b) || rect_is_empty(b) {
            return Some(format!("{} ring off the screen", focus_surface(a, &f)));
        }
    }
    None
}

fn focus_surface(a: &mut App, f: &FocusFront) -> String {
    if f.name == "library" || f.name == "library.sheet" {
        let mut s = String::new();
        if crate::library::library_probe(a, "sheet", &mut s, 64) == 0 && s != "none" {
            return format!("library.{s}");
        }
    }
    f.name.to_string()
}

/// The runner's focus keys (docs/SIM.md): focus, focus.shown, focus.surface, focus.kind, focus.count,
/// focus.unreachable, focus.ring, focus.presents, focus.toolbar, focus.id.
pub fn keynav_probe(a: &mut App, key: &str, out: &mut String) -> bool {
    if key != "focus" && !key.starts_with("focus.") {
        return false;
    }
    out.clear();
    let (f, ts, j) = focus_now(a);
    let shown = a.keynav.shown;
    match key {
        "focus" => match j {
            Some(j) => {
                let t = ts[j];
                out.push_str(&cformat!("%s %s %d:%d %d %d %d %d", if shown { "shown" } else { "hidden" }, &focus_surface(a, &f), t.id, t.arg, t.r.x, t.r.y, t.r.w, t.r.h));
            }
            None => out.push_str(if shown { "shown" } else { "hidden" }),
        },
        "focus.shown" => out.push_str(if shown { "1" } else { "0" }),
        "focus.surface" => out.push_str(&focus_surface(a, &f)),
        "focus.kind" => out.push_str(kind_name(f.kind)),
        "focus.count" => out.push_str(&ts.len().to_string()),
        "focus.id" => {
            if let Some(j) = j {
                out.push_str(&format!("{}:{}", ts[j].id, ts[j].arg));
            }
        }
        "focus.unreachable" => {
            let lost = unreachable(&ts);
            if lost.is_empty() {
                out.push_str("none");
            } else {
                let v: Vec<String> = lost.iter().map(|(i, g)| format!("{i}:{g}")).collect();
                out.push_str(&v.join(","));
            }
        }
        "focus.ring" => {
            let r = a.keynav.drawn;
            if !rect_is_empty(r) {
                out.push_str(&format!("{} {} {} {}", r.x, r.y, r.w, r.h));
            }
        }
        "focus.presents" => out.push_str(&a.keynav.presents.to_string()),
        "focus.toolbar" => out.push_str(if a.keynav.toolbar { "1" } else { "0" }),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(i: usize, x: i32, y: i32, w: i32, h: i32) -> Target {
        Target { i, r: Rect::new(x, y, w, h), id: i as i32, arg: 0, role: HitRole::Button, parent: None, tap: ((x + w / 2) as f32, (y + h / 2) as f32) }
    }

    /// A 3x3 grid of 100 px cells 20 px apart, read across then down (index = row * 3 + col).
    fn grid() -> Vec<Target> {
        let mut v = Vec::new();
        for row in 0..3 {
            for col in 0..3 {
                v.push(t(row * 3 + col, col as i32 * 120, row as i32 * 120, 100, 100));
            }
        }
        v
    }

    #[test]
    fn a_grid_steps_every_way_and_stops_at_its_edges() {
        let g = grid();
        for i in 0..9usize {
            let (row, col) = (i / 3, i % 3);
            assert_eq!(step(&g, i, Dir::Right), (col < 2).then_some(i + 1), "right from {i}");
            assert_eq!(step(&g, i, Dir::Left), (col > 0).then(|| i - 1), "left from {i}");
            assert_eq!(step(&g, i, Dir::Down), (row < 2).then_some(i + 3), "down from {i}");
            assert_eq!(step(&g, i, Dir::Up), (row > 0).then(|| i - 3), "up from {i}");
        }
    }

    #[test]
    fn a_wide_header_over_three_columns() {
        // a header across the three columns, the columns under it
        let v = vec![t(0, 0, 0, 340, 60), t(1, 0, 100, 100, 100), t(2, 120, 100, 100, 100), t(3, 240, 100, 100, 100)];
        // (down from the header: the column under its centre; up from any column: the header)
        assert_eq!(step(&v, 0, Dir::Down), Some(2));
        for c in 1..4 {
            assert_eq!(step(&v, c, Dir::Up), Some(0));
        }
    }

    #[test]
    fn a_button_above_a_rows_end_is_not_to_its_right() {
        // The Library's Sort button over the last card of a row, reaching 4 px further right: Right from the card has
        // nothing (its shortcut turns the screen), Up has the button.
        let card = t(0, 1406, 724, 402, 536);
        let sort = t(1, 1410, 596, 400, 88);
        let left = t(2, 954, 724, 402, 536);
        let ts = [card, sort, left];
        assert_eq!(step(&ts, 0, Dir::Right), None);
        assert_eq!(step(&ts, 0, Dir::Up), Some(1));
        assert_eq!(step(&ts, 0, Dir::Left), Some(2));
        assert_eq!(step(&ts, 2, Dir::Right), Some(0));
    }

    #[test]
    fn nothing_below_a_sheets_last_row() {
        // Settings: the sidebar's last category ends below the last content row; Down from that row has nothing,
        // Left has the category.
        let row = t(0, 656, 844, 1154, 118);
        let cat = t(1, 50, 902, 558, 120);
        let above = t(2, 656, 700, 1154, 118);
        let ts = [row, cat, above];
        assert_eq!(step(&ts, 0, Dir::Down), None);
        assert_eq!(step(&ts, 0, Dir::Left), Some(1));
        assert_eq!(step(&ts, 0, Dir::Up), Some(2));
        // a lone card on the next row, out of the column's beam, is still below
        let card = t(0, 1406, 724, 402, 536);
        let lone = t(1, 50, 1460, 402, 536);
        assert_eq!(step(&[card, lone], 0, Dir::Down), Some(1));
    }

    #[test]
    fn the_beam_rule() {
        // From c, Down: a near one out of the beam loses to a farther one in it that begins before it ends; one that
        // ends before the one in the beam begins wins.
        let c = t(0, 0, 0, 100, 50);
        let in_beam_far = t(1, 0, 120, 100, 50);
        let out_near = t(2, 300, 60, 100, 90);
        assert_eq!(step(&[c, in_beam_far, out_near], 0, Dir::Down), Some(1));
        let in_beam_farther = t(1, 0, 900, 100, 50);
        let out_much_nearer = t(2, 150, 60, 100, 20);
        assert_eq!(step(&[c, in_beam_farther, out_much_nearer], 0, Dir::Down), Some(2));
        // Right keeps to the beam however near another is
        let r_in = t(1, 800, 0, 100, 50);
        let r_out = t(2, 110, 60, 100, 50);
        assert_eq!(step(&[c, r_in, r_out], 0, Dir::Right), Some(1));
    }

    #[test]
    fn ties_go_by_the_minor_distance_then_reading_order() {
        let c = t(0, 100, 0, 100, 50);
        // two below, equally far down, one nearer across
        let a = t(1, 0, 100, 100, 50);
        let b = t(2, 140, 100, 100, 50);
        assert_eq!(step(&[c, a, b], 0, Dir::Down), Some(2));
        // the same across both: reading order (the left one)
        let a = t(1, 50, 100, 100, 50);
        let b = t(2, 150, 100, 100, 50);
        assert_eq!(step(&[c, a, b], 0, Dir::Down), Some(1));
    }

    fn front(hits: &[(Rect, i32, i32, HitRole)]) -> FocusFront {
        let mut l = HitList::default();
        for &(r, id, arg, role) in hits {
            hits_add_as(&mut l, r, id, arg, role);
        }
        FocusFront::menu(1, "test", &l, Rect::new(0, 0, 1000, 1000))
    }

    #[test]
    fn a_child_is_passed_by_and_visited_by_tab() {
        // a card with a "..." inside it, and a card to its right
        let f = front(&[
            (Rect::new(0, 0, 200, 200), 1, 0, HitRole::Button),
            (Rect::new(150, 150, 40, 40), 2, 0, HitRole::Button),
            (Rect::new(300, 0, 200, 200), 1, 1, HitRole::Button),
        ]);
        let ts = targets(&f, Rect::new(0, 0, 1000, 1000));
        assert_eq!(ts.len(), 3);
        assert_eq!(ts[1].parent, Some(0));
        assert_eq!(step(&ts, 0, Dir::Right), Some(2), "the arrows pass the child by");
        assert_eq!(reading_order(&ts), vec![0, 1, 2], "Tab visits it after its parent");
        // a control's own menu below its card belongs to it (by arg)
        let f = front(&[
            (Rect::new(0, 0, 200, 200), 9, 0, HitRole::Button),
            (Rect::new(150, 220, 50, 50), 10, 0, HitRole::Menu),
            (Rect::new(0, 300, 200, 200), 9, 1, HitRole::Button),
            (Rect::new(150, 520, 50, 50), 10, 1, HitRole::Menu),
        ]);
        let ts = targets(&f, Rect::new(0, 0, 1000, 1000));
        assert_eq!((ts[1].parent, ts[3].parent), (Some(0), Some(2)));
        assert_eq!(step(&ts, 0, Dir::Down), Some(2), "down from a card goes to the next card, not its menu");
    }

    #[test]
    fn covered_hits_and_backdrops() {
        // a hit wholly under a later one is no target; one whose centre is covered is tapped at a grid point
        let f = front(&[
            (Rect::new(0, 0, 100, 100), 1, 0, HitRole::Button),
            (Rect::new(0, 0, 100, 100), 2, 0, HitRole::Button),
            (Rect::new(200, 0, 100, 100), 3, 0, HitRole::Button),
            (Rect::new(225, 25, 50, 50), 4, 0, HitRole::Button),
        ]);
        let ts = targets(&f, Rect::new(0, 0, 1000, 1000));
        let ids: Vec<i32> = ts.iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![2, 3, 4]);
        let t3 = ts.iter().find(|t| t.id == 3).unwrap();
        assert_eq!(find_index(&f.hits, t3.tap.0, t3.tap.1), Some(2));
        // a backdrop (60% of the bounds) with other hits is none; Skip and Disabled are none
        let f = front(&[
            (Rect::new(0, 0, 1000, 700), 1, 0, HitRole::Button),
            (Rect::new(100, 800, 100, 100), 2, 0, HitRole::Skip),
            (Rect::new(300, 800, 100, 100), 3, 0, HitRole::Disabled),
            (Rect::new(500, 800, 100, 100), 4, 0, HitRole::Button),
        ]);
        let ids: Vec<i32> = targets(&f, Rect::new(0, 0, 1000, 1000)).iter().map(|t| t.id).collect();
        assert_eq!(ids, vec![4]);
    }

    #[test]
    fn the_first_place() {
        let mk = |roles: [HitRole; 4]| {
            let f = front(&[
                (Rect::new(0, 0, 100, 100), 1, 0, roles[0]),
                (Rect::new(200, 0, 100, 100), 2, 0, roles[1]),
                (Rect::new(400, 0, 100, 100), 3, 0, roles[2]),
                (Rect::new(600, 0, 100, 100), 4, 0, roles[3]),
            ]);
            targets(&f, Rect::new(0, 0, 1000, 1000))
        };
        use HitRole::*;
        let id = |ts: &[Target], r| default_target(ts, r).map(|j| ts[j].id);
        assert_eq!(id(&mk([Back, Danger, Button, Button]), None), Some(3), "never Back or Danger");
        assert_eq!(id(&mk([Button, Current, Primary, Button]), None), Some(3), "Primary before Current");
        assert_eq!(id(&mk([Button, Current, Button, Button]), None), Some(2), "Current before reading order");
        assert_eq!(id(&mk([Button, Current, Primary, Button]), Some((4, 0, (650, 50)))), Some(4), "memory before all");
        assert_eq!(id(&mk([Button, Current, Primary, Button]), Some((9, 0, (420, 60)))), Some(3), "a vanished one: the nearest");
    }

    #[test]
    fn reading_order_with_ragged_rows() {
        let v = vec![t(0, 300, 0, 100, 100), t(1, 0, 10, 100, 60), t(2, 150, 40, 100, 100), t(3, 0, 200, 100, 100), t(4, 200, 180, 100, 50)];
        // row one: 1 (x 0), 2 (x 150), 0 (x 300), their centres in the first's span (0 to 100); then 4, whose span
        // (180 to 230) does not hold 3's centre (250), then 3
        assert_eq!(reading_order(&v), vec![1, 2, 0, 4, 3]);
    }

    #[test]
    fn unreachable_finds_an_island() {
        assert!(unreachable(&grid()).is_empty());
        // a target no arrow can reach: beyond every other one's beams and edges, with the others boxed in around it
        let mut v = grid();
        v.push(t(9, 2000, 2000, 10, 10));
        // (from the grid's corner, right and down find nothing in beam, but the beam rule still lets a far one win:
        // it is reachable; an island needs another target between that always wins)
        assert!(unreachable(&v).is_empty());
        let v = vec![t(0, 0, 0, 100, 100), t(1, 0, 0, 100, 100)];
        // (two in one place: neither is beyond the other in any direction)
        assert_eq!(unreachable(&v).len(), 1);
    }

    #[test]
    fn the_keys() {
        use NavKey::*;
        // a keyboard
        assert_eq!(nav_key(KEY_UP, 0, false, false), Some(Move(Dir::Up)));
        assert_eq!(nav_key(KEY_RIGHT, 0, false, false), Some(Move(Dir::Right)));
        assert_eq!(nav_key(KEY_TAB, 0, false, false), Some(Next));
        assert_eq!(nav_key(KEY_TAB, KEYMOD_SHIFT, false, false), Some(Prev));
        assert_eq!(nav_key(KEY_HOME, 0, false, false), Some(First));
        assert_eq!(nav_key(KEY_END, 0, false, false), Some(Last));
        for k in [KEY_ENTER, KEY_KPENTER, KEY_SPACE] {
            assert_eq!(nav_key(k, 0, false, false), Some(Activate { pad: false }));
        }
        assert_eq!(nav_key(KEY_ESC, 0, false, false), Some(Back { pad: false }));
        assert_eq!(nav_key(KEY_BACK, 0, false, false), Some(Back { pad: false }));
        assert_eq!(nav_key(KEY_MENU, 0, false, false), Some(Context));
        assert_eq!(nav_key(KEY_F10, KEYMOD_SHIFT, false, false), Some(Context));
        assert_eq!(nav_key(KEY_PAGEUP, 0, false, false), Some(PagePrev));
        assert_eq!(nav_key(KEY_PAGEDOWN, 0, false, false), Some(PageNext));
        // letters, digits and Ctrl keys are never the engine's
        assert_eq!(nav_key(30, 0, false, false), None);
        assert_eq!(nav_key(2, 0, false, false), None);
        assert_eq!(nav_key(KEY_LEFT, KEYMOD_CTRL, false, false), None);
        assert_eq!(nav_key(KEY_TAB, KEYMOD_CTRL, false, false), None);
        // a controller, Linux layout
        assert_eq!(nav_key(BTN_DPAD_DOWN, 0, true, false), Some(Move(Dir::Down)));
        assert_eq!(nav_key(BTN_SOUTH, 0, true, false), Some(Activate { pad: true }));
        assert_eq!(nav_key(BTN_EAST, 0, true, false), Some(Back { pad: true }));
        assert_eq!(nav_key(BTN_NORTH, 0, true, false), Some(Context));
        assert_eq!(nav_key(BTN_TL, 0, true, false), Some(PagePrev));
        assert_eq!(nav_key(BTN_TR, 0, true, false), Some(PageNext));
        assert_eq!(nav_key(BTN_START, 0, true, false), Some(Toolbar));
        assert_eq!(nav_key(BTN_MODE, 0, true, false), None);
        // a Switch-layout one: A and B swap, L and R are 308 and 309, + is 313
        assert_eq!(nav_key(BTN_EAST, 0, true, true), Some(Activate { pad: true }));
        assert_eq!(nav_key(BTN_SOUTH, 0, true, true), Some(Back { pad: true }));
        assert_eq!(nav_key(BTN_WEST, 0, true, true), Some(PagePrev));
        assert_eq!(nav_key(309, 0, true, true), Some(PageNext));
        assert_eq!(nav_key(BTN_TR2, 0, true, true), Some(Toolbar));
        assert_eq!(nav_key(BTN_START, 0, true, true), None);
    }

    #[test]
    fn what_a_key_does() {
        use FrontKind::*;
        use NavKey::*;
        // hidden: a move shows the ring, Enter goes on (a dialog's own Enter), A shows it
        assert_eq!(decide(Menu, false, Move(Dir::Left), true, false), Act::Show);
        assert_eq!(decide(Menu, false, Activate { pad: false }, false, false), Act::Pass);
        assert_eq!(decide(Menu, false, Activate { pad: true }, false, false), Act::Show);
        assert_eq!(decide(Menu, true, Activate { pad: false }, false, false), Act::Activate);
        assert_eq!(decide(Menu, true, Move(Dir::Up), false, false), Act::Move(Dir::Up));
        assert_eq!(decide(Menu, true, Next, false, false), Act::Order(1));
        assert_eq!(decide(Menu, true, Last, false, false), Act::End(true));
        // Esc: its shortcut when bound, else the engine's back; B always the engine's
        assert_eq!(decide(Menu, true, Back { pad: false }, true, false), Act::Pass);
        assert_eq!(decide(Menu, false, Back { pad: false }, false, false), Act::Back);
        assert_eq!(decide(Menu, false, Back { pad: true }, true, false), Act::Back);
        // the pages: a shortcut that acts here first
        assert_eq!(decide(Menu, true, PageNext, true, false), Act::Pass);
        assert_eq!(decide(Menu, false, PagePrev, false, false), Act::Page(-1));
        // the context key only with the ring up
        assert_eq!(decide(Menu, false, Context, false, false), Act::Pass);
        assert_eq!(decide(Menu, true, Context, false, false), Act::Context);
        // the page: Tab and Start enter the toolbar, and Esc leaves, when no shortcut has them; nothing else is the engine's
        assert_eq!(decide(Page, false, Next, false, false), Act::ToolbarOn);
        assert_eq!(decide(Page, false, Toolbar, true, false), Act::Pass);
        assert_eq!(decide(Page, false, Move(Dir::Left), false, false), Act::Pass);
        assert_eq!(decide(Page, false, Back { pad: false }, false, false), Act::Back);
        assert_eq!(decide(Page, false, Back { pad: true }, true, false), Act::Pass);
        // in the toolbar: Esc or B leaves it
        assert_eq!(decide(Menu, true, Back { pad: false }, true, true), Act::ToolbarOff);
        assert_eq!(decide(Menu, true, Back { pad: true }, false, true), Act::ToolbarOff);
        // other fronts: nothing
        for k in [Native, Text, App, Off] {
            assert_eq!(decide(k, true, Move(Dir::Down), false, false), Act::Pass);
            assert_eq!(decide(k, true, Back { pad: true }, false, false), Act::Pass);
        }
    }

    #[test]
    fn the_ring_box() {
        for (dpi, w, h) in [(300.0, 1404, 1872), (300.0, 1920, 2560)] {
            ui_init(dpi);
            let screen = Rect::new(0, 0, w, h);
            let o = ring_out(RingLook::now());
            // outset in the open
            assert_eq!(ring_box(Rect::new(100, 100, 200, 80), RECT_EMPTY, screen), Rect::new(100 - o, 100 - o, 200 + 2 * o, 80 + 2 * o));
            // at the screen's edge: kept on it
            let b = ring_box(Rect::new(0, 0, 200, 80), RECT_EMPTY, screen);
            assert_eq!((b.x, b.y), (0, 0));
            let b = ring_box(Rect::new(w - 200, h - 80, 200, 80), RECT_EMPTY, screen);
            assert_eq!((b.x + b.w, b.y + b.h), (w, h));
            // and inside the surface's bounds
            let bounds = Rect::new(50, 50, 400, 400);
            let b = ring_box(Rect::new(50, 60, 100, 100), bounds, screen);
            assert!(rect_contains_rect(bounds, b));
        }
    }

    #[test]
    fn the_ring_is_black_and_white() {
        ui_init(300.0);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, 400, 300), 0);
        canvas_fill(&mut c, Rect::new(0, 0, 400, 300), 128);
        let b = Rect::new(50, 50, 300, 200);
        draw_ring(&mut c, b);
        let px = |x: i32, y: i32| c.px[(y * c.stride + x) as usize];
        // outside the box and in its middle: untouched
        assert_eq!(px(10, 10), 128);
        assert_eq!(px(200, 150), 128);
        // the bands across the top edge: white, black, white
        let (w1, w2, _) = ring_bands(RingLook::now());
        assert_eq!(px(200, 50), 255);
        assert_eq!(px(200, 50 + w1), 0);
        assert_eq!(px(200, 50 + w2), 255);
        // never a gray anywhere it drew
        assert!(c.px.iter().all(|&v| v == 0 || v == 255 || v == 128));
        // the strips a ring-only present takes hold every pixel it drew
        let strips = ring_strips(b);
        for y in 0..300 {
            for x in 0..400 {
                if px(x, y) != 128 {
                    assert!(strips.iter().any(|s| rect_contains(*s, x, y)), "({x}, {y}) outside the strips");
                }
            }
        }
    }

    /// Live view's ring layer (issue #545) is the panel's ring alone: (v, 255) exactly where draw_ring writes v over
    /// a canvas, (0, 0) wherever it writes nothing (outside, Gothic's cut corners, inside), every byte written
    /// whatever was there, in both themes and at any box (a corner's radius held to half a small box, wide and
    /// screen-sized boxes).
    #[test]
    fn the_ring_layer_is_the_ring_alone() {
        ui_init(300.0);
        for theme in [UiTheme::Classic, UiTheme::Gothic] {
            ui_set_theme(theme);
            for (w, h) in [(40, 30), (200, 80), (400, 300), (1404, 200), (1404, 1872)] {
                let (ox, oy) = (13, 7);
                let mut c = Canvas::default();
                assert_eq!(canvas_init(&mut c, w + 2 * ox, h + 2 * oy), 0);
                let full = Rect::new(0, 0, c.w, c.h);
                canvas_fill(&mut c, full, 128);
                draw_ring(&mut c, Rect::new(ox, oy, w, h));
                let n = (w * h * 2) as usize;
                // (stale bytes, as a viewer's buffer holds the last layer's: all n written, none after them)
                let mut px = vec![7u8; n + 3];
                keynav_ring_px(w, h, RingLook::now().pack(), &mut px);
                assert_eq!(&px[n..], &[7, 7, 7], "{theme:?} {w}x{h}: past the layer");
                let px = &px[..n];
                assert!(px.iter().all(|&v| v == 0 || v == 255), "{theme:?} {w}x{h}: only 0 and 255");
                let (mut ring, mut clear) = (0, 0);
                for y in 0..c.h {
                    for x in 0..c.w {
                        let v = c.px[(y * c.stride + x) as usize];
                        let inside = x >= ox && x < ox + w && y >= oy && y < oy + h;
                        if !inside {
                            assert_eq!(v, 128, "{theme:?} {w}x{h}: drawn outside the box at ({x}, {y})");
                            continue;
                        }
                        let k = (((y - oy) * w + (x - ox)) * 2) as usize;
                        if v == 128 {
                            assert_eq!((px[k], px[k + 1]), (0, 0), "{theme:?} {w}x{h}: ({x}, {y}) clear");
                            clear += 1;
                        } else {
                            assert_eq!((px[k], px[k + 1]), (v, 255), "{theme:?} {w}x{h}: ({x}, {y}) the ring's");
                            ring += 1;
                        }
                    }
                }
                assert!(ring > 0 && clear > 0, "{theme:?} {w}x{h}: {ring} drawn, {clear} clear");
                canvas_free(&mut c);
            }
        }
        ui_set_theme(UiTheme::Gothic);
    }

    /// The look in a word: the theme's corners, the bands and the controls' radius, at the UI's scale, back as they
    /// were.
    #[test]
    fn a_ring_look_packs_and_unpacks() {
        ui_init(300.0);
        ui_set_theme(UiTheme::Classic);
        let classic = RingLook::now();
        assert_eq!((classic.gothic, classic.w, classic.d, classic.r0), (false, 3, 6, 24));
        ui_set_theme(UiTheme::Gothic);
        let gothic = RingLook::now();
        assert_eq!((gothic.gothic, gothic.w, gothic.d, gothic.r0), (true, 3, 6, 16));
        assert_eq!(gothic.pack(), 3 | 6 << 8 | 16 << 16 | 1 << 24);
        ui_init(600.0);
        let big = RingLook::now();
        assert_eq!((big.gothic, big.w, big.d, big.r0), (true, 6, 12, 32));
        for l in [classic, gothic, big] {
            assert_eq!(RingLook::unpack(l.pack()), l);
            assert_eq!(ring_bands(l), (l.w as i32, (l.w + l.d) as i32, (2 * l.w + l.d) as i32));
        }
        ui_init(300.0);
    }

    /// A viewer draws the ring with the look it was told, not with its own process's theme: a Gothic ring told, then
    /// the theme Classic, is still Gothic's.
    #[test]
    fn the_ring_layer_keeps_the_look_it_was_told() {
        ui_init(300.0);
        ui_set_theme(UiTheme::Gothic);
        let told = RingLook::now().pack();
        let (w, h) = (300, 120);
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, w, h), 0);
        canvas_fill(&mut c, Rect::new(0, 0, w, h), 128);
        draw_ring(&mut c, Rect::new(0, 0, w, h));
        ui_set_theme(UiTheme::Classic);
        let n = (w * h * 2) as usize;
        let (mut px, mut now) = (vec![0u8; n], vec![0u8; n]);
        keynav_ring_px(w, h, told, &mut px);
        for (k, &v) in c.px.iter().take((w * h) as usize).enumerate() {
            let want = if v == 128 { (0, 0) } else { (v, 255) };
            assert_eq!((px[2 * k], px[2 * k + 1]), want, "pixel {k}");
        }
        keynav_ring_px(w, h, RingLook::now().pack(), &mut now);
        assert_ne!(now, px, "Classic's round corners are not Gothic's cut ones");
        ui_set_theme(UiTheme::Gothic);
        canvas_free(&mut c);
    }

    /// keynav_live tells Live view's ring layer the ring's box on the panel and its look, and none once it goes:
    /// nothing while Live view is off, and nothing for a screen of another size than the frame's (a turn not told
    /// yet).
    #[test]
    fn keynav_live_tells_the_ring_and_takes_it_away() {
        ui_init(300.0);
        let mut a = App::default();
        a.w = 400;
        a.h = 300;
        crate::live::live_stop();
        a.keynav.drawn = Rect::new(10, 20, 100, 50);
        keynav_live(&mut a);
        assert!(!a.keynav.live, "Live view off: nothing told");
        assert_eq!(live_start(400, 300), 0);
        keynav_live(&mut a);
        assert!(a.keynav.live);
        let (r, px) = live_layer_now(LIVE_LAYER_RING);
        assert_eq!(r, a.keynav.drawn);
        let mut want = vec![0u8; (r.w * r.h * 2) as usize];
        keynav_ring_px(r.w, r.h, RingLook::now().pack(), &mut want);
        assert_eq!(px, want);
        // moved, then gone
        a.keynav.drawn = Rect::new(200, 100, 120, 60);
        keynav_live(&mut a);
        assert_eq!(live_layer_now(LIVE_LAYER_RING).0, a.keynav.drawn);
        a.keynav.drawn = RECT_EMPTY;
        keynav_live(&mut a);
        assert!(!a.keynav.live && rect_is_empty(live_layer_now(LIVE_LAYER_RING).0));
        // turned, the frame not yet: nothing
        a.w = 300;
        a.h = 400;
        a.keynav.drawn = Rect::new(10, 20, 100, 50);
        keynav_live(&mut a);
        assert!(rect_is_empty(live_layer_now(LIVE_LAYER_RING).0));
        crate::live::live_stop();
    }
}
