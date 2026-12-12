//! Grimacs (Rust only, issue #492): an editor of the notes in Grimoire's `notes` folder, its keys and its
//! screens modelled on a text editor's (docs/GRIMACS.md). Owned by lane L3, which writes the screen: its buffers
//! (textview.rs's TextDoc), its frame, minibuffer and dashboard. Until then the screen is a header with Back over
//! an empty body, every entry point the other screens call answers, and the node index steps on quiet ticks.
#![allow(dead_code)]

use crate::fsview::StoragePath;
use crate::prelude::*;

// Hit ids.
const H_BACK: i32 = 1;

/// Where Grimacs was opened from, where its Back returns.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum GrimacsFrom {
    #[default]
    Library,
    Apps,
    Page {
        nb: FixedStr<STORE_ID_LEN>,
        pid: u32,
    },
    Graph,
    Files(Option<StoragePath>),
}

/// The screen's state, which grimacs_init makes (a.gm).
#[derive(Default)]
pub struct GrimacsState {
    pub open: bool,
    from: GrimacsFrom,
    hits: HitList,
    pressed: Option<Rect>,
    /// the header button a contact came down on (its id), pressed
    down: Option<i32>,
    /// the paired keyboard is read because Grimacs asked (Settings > Shortcuts is off)
    keys_forced: bool,
}

fn st(a: &mut App) -> &mut GrimacsState {
    a.gm.as_deref_mut().unwrap()
}

// ---- the screen ----

pub fn grimacs_init(a: &mut App) {
    a.gm = Some(Box::default());
}

pub fn grimacs_free(a: &mut App) {
    a.gm = None;
}

pub fn grimacs_enter(a: &mut App) {
    crate::roam::roam_revalidate();
    if !app_shortcuts_on(a) && !st(a).keys_forced {
        // (the paired keyboard is read while Grimacs is in front, Shortcuts on or off: given back on leaving)
        input_shortcuts_enable(true);
        st(a).keys_forced = true;
    }
    input_touch_context(TgView::default());
    draw_all(a);
}

/// Returns at once on a.relayout, as textnote_leave does.
pub fn grimacs_leave(a: &mut App) {
    if a.relayout {
        return;
    }
    grimacs_save_all(a);
    let s = st(a);
    s.open = false;
    s.down = None;
    s.pressed = None;
    if std::mem::take(&mut s.keys_forced) {
        let on = app_shortcuts_on(a);
        input_shortcuts_enable(on);
    }
}

/// The whole screen drawn into a.screen (the caller refreshes it): the header with Back, an empty body.
fn draw_all(a: &mut App) {
    let (aw, ah) = (a.w, a.h);
    canvas_fill(&mut a.screen, Rect::new(0, 0, aw, ah), 255);
    // TRANSLATORS: Grimacs's title (the header, about 1200 px at 56 px). Grimacs is its name: keep it as it is.
    let (head, _) = crate::globalui::gui_header(&mut a.screen, aw, tr("Grimacs"), true, &[]);
    let s = st(a);
    hits_clear(&mut s.hits);
    hits_add(&mut s.hits, head.back, H_BACK, 0);
    a.toast_floor = 0;
}

pub fn grimacs_event(a: &mut App, ev: &InEvent) {
    let phase = app_pointer_phase(ev);
    if phase < 0 || !st(a).open {
        return;
    }
    let (x, y) = (ev.x, ev.y);
    if phase == 0 {
        let s = st(a);
        s.down = None;
        if let Some(h) = hits_find(&s.hits, x, y).copied() {
            s.down = Some(h.id);
            s.pressed = Some(h.r);
            app_press_feedback(a, h.r);
        }
        return;
    }
    if phase != 2 {
        return;
    }
    let Some(id) = st(a).down.take() else { return };
    let mut p = st(a).pressed.take();
    let r = app_press_release(a, &mut p);
    if !rect_is_empty(r) {
        app_invalidate(a, r, RefreshMode::Ui);
    }
    if id == H_BACK && hits_find(&st(a).hits, x, y).is_some_and(|h| h.id == id) {
        grimacs_back(a);
    }
}

/// On a quiet tick (the input drained, 250 ms since the last), the node index takes a step.
pub fn grimacs_tick(a: &mut App, now: u32) {
    if a.input_drained && now.wrapping_sub(a.last_input) > 250 {
        crate::roam::roam_step();
    }
}

// ---- app.rs's hooks ----

/// A paired keyboard's key while Grimacs is in front (app.rs calls it before every keyboard and shortcut): Esc is
/// Back; no other key is taken yet. False unless Grimacs is in front.
pub fn grimacs_key(a: &mut App, ev: &InEvent) -> bool {
    if a.scr != ScreenId::Grimacs || !a.gm.as_deref().is_some_and(|s| s.open) {
        return false;
    }
    let mods = ev.key_mods & (KEYMOD_CTRL | KEYMOD_ALT | KEYMOD_META) as u32;
    if ev.value == 1 && mods == 0 {
        grimacs_back(a);
        return true;
    }
    false
}

/// A key let go.
pub fn grimacs_key_up(a: &mut App, ev: &InEvent) {
    let _ = (a, ev);
}

/// Back (and Esc): every buffer written, then back to where Grimacs was opened from: the All apps page, the
/// Library, the page, the Graph, or Files at its folder.
pub fn grimacs_back(a: &mut App) {
    grimacs_save_all(a);
    let from = std::mem::take(&mut st(a).from);
    match from {
        GrimacsFrom::Apps => {
            let to_apps = crate::library::library_take_apps_return(a);
            app_switch(a, ScreenId::Library);
            crate::library::library_back_to_apps(a, to_apps);
        }
        GrimacsFrom::Library => {
            crate::library::library_take_apps_return(a);
            app_switch(a, ScreenId::Library);
        }
        GrimacsFrom::Page { nb, pid } => {
            crate::library::library_take_apps_return(a);
            crate::editor::editor_return_from_grimacs(a, nb.as_str(), pid);
            if a.scr == ScreenId::Grimacs {
                // (the notebook did not open: the Library rather than nowhere)
                app_switch(a, ScreenId::Library);
            }
        }
        GrimacsFrom::Graph => {
            crate::library::library_take_apps_return(a);
            crate::library::library_return_to_graph(a);
            app_switch(a, ScreenId::Library);
        }
        GrimacsFrom::Files(folder) => {
            crate::library::library_take_apps_return(a);
            crate::library::library_files_return(a, folder);
            app_switch(a, ScreenId::Library);
        }
    }
}

/// Shutdown, app_leave, power, sleep: every dirty buffer written, except one in conflict, whose text goes to its
/// auto-save file instead (the file itself is never overwritten from here). True when nothing is left unwritten
/// somewhere. (No buffers yet: true.)
pub fn grimacs_save_all(a: &mut App) -> bool {
    let _ = a;
    true
}

/// The on-screen keyboard's area while it is up (app_keyboard_area): None when it is closed. (None yet.)
pub fn grimacs_keyboard_area(a: &App) -> Option<Rect> {
    let _ = a;
    None
}

/// What the runner's `grimacs.*` checks read (docs/SIM.md): open (1 while Grimacs is open), from (library, apps,
/// page, graph or files). -1 for any other.
pub fn grimacs_probe(a: &mut App, key: &str, out: &mut String, cap: usize) -> i32 {
    let Some(s) = a.gm.as_deref() else { return -1 };
    let v = match key {
        "open" => (s.open as i32).to_string(),
        "from" => match s.from {
            GrimacsFrom::Library => "library",
            GrimacsFrom::Apps => "apps",
            GrimacsFrom::Page { .. } => "page",
            GrimacsFrom::Graph => "graph",
            GrimacsFrom::Files(_) => "files",
        }
        .to_string(),
        _ => return -1,
    };
    csnprintf!(out, cap, "%s", &v);
    0
}

/// Where the runner's `tap grimacs NAME` taps (docs/SIM.md): `back`. None for a control not on the screen now.
pub fn grimacs_control_point(a: &App, name: &str) -> Option<(f32, f32)> {
    let s = a.gm.as_deref().filter(|s| s.open)?;
    let id = match name {
        "back" => H_BACK,
        _ => return None,
    };
    s.hits.h.iter().find(|h| h.id == id).map(|h| ((h.r.x + h.r.w / 2) as f32, (h.r.y + h.r.h / 2) as f32))
}

// ---- entry points ----

/// Grimacs opened at its start screen, from `from` (where its Back returns).
pub fn grimacs_open(a: &mut App, from: GrimacsFrom) {
    // (the All apps page's tile sets it again after: library.rs home_app)
    crate::library::library_take_apps_return(a);
    let s = st(a);
    s.from = from;
    s.open = true;
    if a.scr == ScreenId::Grimacs {
        draw_all(a);
        app_invalidate_all(a, RefreshMode::Ui);
    } else {
        app_switch(a, ScreenId::Grimacs);
    }
}

/// Visits a target: "id:X" (roam_node, at its heading), "roam:<Title>" (roam_resolve_title; none: the Create
/// question), or "file:<path relative to notes>[::search]" (roam_rel_ok + roam_abs_of; never resolved against any
/// other folder). Anything else, or a refused path: false with the echo or toast saying so. (Not yet: false.)
pub fn grimacs_open_target(a: &mut App, target: &str, from: GrimacsFrom) -> bool {
    let _ = (a, target, from);
    false
}

/// A notebook's page captured as a new note that links back to it. (Not yet: false.)
pub fn grimacs_capture_page(a: &mut App, nb: &str, pid: u32) -> bool {
    let _ = (a, nb, pid);
    false
}

/// Back from a page or the Graph Grimacs opened: Grimacs again, as it was left.
pub fn grimacs_resume(a: &mut App) {
    let s = st(a);
    s.open = true;
    if a.scr != ScreenId::Grimacs {
        app_switch(a, ScreenId::Grimacs);
    }
}
