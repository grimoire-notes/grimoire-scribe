// test_kit_input.rs: the package kit's input (kithost.rs, docs/KIT.md, Events): the recogniser of a contact
// (`KitPointer`: a tap, a press at HOLD_MS, the slop of TAP_SLOP_MM each way, a drag's start, gathered samples and
// end, a cancel, the pen and a finger, more samples than a DRAG_MOVE holds), the pace of the passes input owes
// (`KitInput`), the part of the screen a pass changed (`kit_keep`, `kit_keep_into`, `canvas_changed_rect`), and `kit_event`, `event_points` and `key_char`
// in both hosts, with modules written for the purpose (tests/kitfix): their numbers, limits and charges, the body
// before the first pass, the budget and stop rules of an event.
mod kitfix;

use grimoire::kithost::*;
use grimoire::prelude::*;
use kitfix::*;

/// A Scribe's screen, the slop at its 300 dpi (TAP_SLOP_MM), and the bodies of test_kit.rs.
const SCREEN: (i32, i32) = (1860, 2480);
const WIDGET_BODY: Rect = Rect { x: 214, y: 192, w: 1272, h: 2200 };
const HOSTS: [Host; 2] = [Host::Widget, Host::App];

fn slop() -> i32 {
    mm_to_px(TAP_SLOP_MM, 300.0) as i32
}

fn app_body() -> Rect {
    let top = grimoire::globalui::gui_status_h();
    Rect { x: 0, y: top, w: SCREEN.0, h: SCREEN.1 - top }
}

fn kinds(evs: &[KitEvent]) -> Vec<i32> {
    evs.iter().map(|e| e.kind).collect()
}

// ---- the recogniser ----

#[test]
fn a_lift_within_the_slop_before_the_hold_is_a_tap_from_a_finger_or_the_pen() {
    for source in [0, 1] {
        let mut p = KitPointer::default();
        assert!(p.down(100, 200, source, 7, 1000, slop(), false).is_empty(), "a contact that comes down is nothing yet");
        assert!(p.is_down() && p.undecided());
        assert!(p.moved(100 + slop(), 200 - slop(), false).is_empty(), "within the slop");
        assert_eq!(p.tick(1000 + HOLD_MS - 1), None, "not yet held");
        assert_eq!(p.up(100 + slop(), 200, false), vec![KitEvent::new(EV_TAP, 7, 100, 200, source)], "a TAP at where it came down, on its region");
        assert!(!p.is_down());
        // (and nothing more for that contact)
        assert_eq!(p.tick(1000 + HOLD_MS), None);
        assert!(p.up(100, 200, false).is_empty());
    }
}

#[test]
fn a_contact_held_still_for_the_hold_is_a_press_once_and_its_lift_is_no_tap() {
    let mut p = KitPointer::default();
    p.down(50, 60, 0, -1, u32::MAX - 100, slop(), false);
    // (the app's clock wraps: the hold is counted across it)
    assert_eq!(p.tick((u32::MAX - 100).wrapping_add(HOLD_MS - 1)), None);
    assert_eq!(p.tick((u32::MAX - 100).wrapping_add(HOLD_MS)), Some(KitEvent::new(EV_PRESS, -1, 50, 60, 0)));
    assert_eq!(p.tick((u32::MAX - 100).wrapping_add(HOLD_MS + 500)), None, "once");
    assert!(!p.undecided() && p.still());
    assert!(p.up(50, 60, false).is_empty(), "a press's lift is no tap");
}

#[test]
fn the_slop_is_tap_slop_mm_each_way_its_bound_still_a_tap_one_pixel_more_a_drag() {
    assert_eq!(slop(), 59, "5 mm at 300 dpi");
    for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let mut p = KitPointer::default();
        p.down(500, 500, 0, 3, 0, slop(), false);
        assert!(p.moved(500 + dx * slop(), 500 + dy * slop(), false).is_empty(), "at the bound ({dx}, {dy})");
        assert_eq!(kinds(&p.up(500 + dx * slop(), 500 + dy * slop(), false)), [EV_TAP]);
        let mut p = KitPointer::default();
        p.down(500, 500, 0, 3, 0, slop(), false);
        assert_eq!(p.moved(500 + dx * (slop() + 1), 500 + dy * (slop() + 1), false), vec![KitEvent::new(EV_DRAG_START, 3, 500, 500, 0)], "past it ({dx}, {dy})");
        assert_eq!(kinds(&p.up(500, 500, false)), [EV_DRAG_MOVE, EV_DRAG_END], "and its lift, back where it began, ends a drag");
    }
}

#[test]
fn a_drag_starts_once_gathers_its_samples_oldest_first_and_ends_at_its_lift() {
    let mut p = KitPointer::default();
    p.down(100, 100, 1, 2, 0, slop(), false);
    assert_eq!(p.moved(130, 100, false), vec![], "within the slop: nothing gathered");
    assert_eq!(p.moved(200, 110, false), vec![KitEvent::new(EV_DRAG_START, 2, 100, 100, 1)], "DRAG_START at where it came down");
    assert!(p.moved(250, 120, false).is_empty(), "once");
    assert!(p.has_moves());
    let m = p.take_moves().unwrap();
    assert_eq!((m.kind, m.id, m.a, m.b, m.c), (EV_DRAG_MOVE, 2, 250, 120, 2), "at the newest, with how many");
    assert_eq!(m.points, vec![(200, 110), (250, 120)], "oldest first");
    assert_eq!(p.take_moves(), None, "none until more come");
    p.moved(300, 130, false);
    let end = p.up(320, 140, false);
    assert_eq!(kinds(&end), [EV_DRAG_MOVE, EV_DRAG_END]);
    assert_eq!(end[0].points, vec![(300, 130), (320, 140)], "the samples left, and the lift");
    assert_eq!((end[1].a, end[1].b, end[1].c), (320, 140, 0), "DRAG_END at the lift, not cancelled");
    // (a lift where the last sample was is not gathered twice)
    p.down(0, 0, 0, -1, 0, slop(), false);
    p.moved(100, 0, false);
    let end = p.up(100, 0, false);
    assert_eq!(end[0].points, vec![(100, 0)]);
}

#[test]
fn a_press_that_then_moves_past_the_slop_is_a_drag() {
    let mut p = KitPointer::default();
    p.down(10, 10, 0, 4, 0, slop(), false);
    assert_eq!(p.tick(HOLD_MS).map(|e| e.kind), Some(EV_PRESS));
    assert_eq!(kinds(&p.moved(200, 10, false)), [EV_DRAG_START]);
    assert_eq!(kinds(&p.up(200, 10, false)), [EV_DRAG_MOVE, EV_DRAG_END]);
}

#[test]
fn a_lift_past_the_slop_whose_moves_were_not_seen_ends_a_drag() {
    let mut p = KitPointer::default();
    p.down(10, 10, 0, -1, 0, slop(), false);
    let end = p.up(10, 900, false);
    assert_eq!(kinds(&end), [EV_DRAG_START, EV_DRAG_MOVE, EV_DRAG_END], "no TAP");
    assert_eq!(end[1].points, vec![(10, 900)]);
}

#[test]
fn a_cancelled_contact_is_no_tap_and_no_press_and_a_drag_it_was_ends_cancelled() {
    // the platform took the contact (a gesture, the pen came): no TAP
    let mut p = KitPointer::default();
    p.down(10, 10, 0, 1, 0, slop(), false);
    assert!(p.up(-10000, -10000, true).is_empty());
    // nor a PRESS afterwards, nor a TAP after a press
    p.down(10, 10, 0, 1, 0, slop(), false);
    assert!(p.up(-10000, -10000, true).is_empty());
    assert_eq!(p.tick(HOLD_MS), None);
    // a drag ends marked cancelled, at its newest sample (not at the cancel's place); the samples gathered since the
    // last DRAG_MOVE are dropped with it
    p.down(10, 10, 0, 1, 0, slop(), false);
    p.moved(400, 10, false);
    p.moved(500, 20, false);
    assert_eq!(p.up(-10000, -10000, true), vec![KitEvent::new(EV_DRAG_END, 1, 500, 20, 1)]);
    // a palm-sized contact: at its down it is nothing, ever (no press, no tap)
    p.down(10, 10, 0, 1, 0, slop(), true);
    assert_eq!(p.tick(HOLD_MS), None);
    assert!(p.moved(500, 10, false).is_empty(), "no drag");
    assert!(p.up(500, 10, false).is_empty(), "no tap, no end");
    // palm-sized on a move: a tap candidate is dropped, a drag ends cancelled and its later samples are not taken
    p.down(10, 10, 0, 1, 0, slop(), false);
    assert!(p.moved(12, 10, true).is_empty());
    assert!(p.up(12, 10, false).is_empty());
    p.down(10, 10, 0, 1, 0, slop(), false);
    p.moved(400, 10, false);
    assert_eq!(p.moved(420, 10, true), vec![KitEvent::new(EV_DRAG_END, 1, 400, 10, 1)]);
    assert!(p.moved(600, 10, false).is_empty() && !p.has_moves());
    assert!(p.up(600, 10, false).is_empty());
    // a contact that comes down while another was still down (its lift never seen) ends that one first
    p.down(10, 10, 0, 1, 0, slop(), false);
    p.moved(400, 10, false);
    assert_eq!(p.down(50, 50, 0, 2, 0, slop(), false), vec![KitEvent::new(EV_DRAG_END, 1, 400, 10, 1)]);
    assert_eq!(kinds(&p.up(50, 50, false)), [EV_TAP]);
}

#[test]
fn a_drag_move_holds_the_newest_256_samples_however_many_came() {
    let mut p = KitPointer::default();
    p.down(0, 0, 0, -1, 0, slop(), false);
    for k in 1..=100_000 {
        p.moved(k, k % 7, false);
    }
    let m = p.take_moves().unwrap();
    assert_eq!((m.c, m.points.len(), KIT_POINTS_MAX), (256, 256, 256));
    assert_eq!(m.points.first(), Some(&(100_000 - 255, (100_000 - 255) % 7)));
    assert_eq!((m.a, m.b), (100_000, 100_000 % 7));
    // and at the lift, the same bound
    for k in 1..=1000 {
        p.moved(k, 0, false);
    }
    let end = p.up(5000, 0, false);
    assert_eq!(end[0].points.len(), 256);
    assert_eq!(end[0].points.last(), Some(&(5000, 0)));
}

// ---- the pace of the passes input owes ----

#[test]
fn a_pass_input_owes_waits_while_a_tap_may_come_is_paced_while_a_contact_is_down_and_is_at_once_after() {
    assert_eq!(KIT_PASS_MS, 120);
    let mut k = KitInput::default();
    assert_eq!(k.pass_now(false, false, false), None, "nothing owed");
    k.owe();
    assert_eq!(k.pass_now(false, false, false), Some(RefreshMode::Ui), "no contact: at once, as the UI");
    assert_eq!(k.pass_now(false, true, false), None, "never while the last fast refresh is showing");
    k.answered();
    assert!(!k.owed());
    // a contact that may still be a tap: no turn, no pass
    k.pointer.down(0, 0, 0, -1, 1000, slop(), false);
    k.owe();
    assert!(!k.turn(1000, false));
    assert!(!k.turn(1000 + HOLD_MS - 1, false));
    assert_eq!(k.pass_now(false, false, false), None);
    // a drag: a turn now, then none for KIT_PASS_MS; on each turn the pass is drawn, refreshed fast
    k.pointer.moved(200, 0, false);
    assert!(k.turn(2000, false));
    assert_eq!(k.pass_now(true, false, false), Some(RefreshMode::Fast));
    assert_eq!(k.pass_now(false, false, false), None, "not between turns");
    assert!(!k.turn(2000 + KIT_PASS_MS - 1, false));
    assert!(!k.turn(2000 + KIT_PASS_MS, true), "not while the last fast refresh is showing");
    assert!(k.turn(2000 + KIT_PASS_MS, false));
    // a press is decided too
    let mut k = KitInput::default();
    k.pointer.down(0, 0, 0, -1, 0, slop(), false);
    k.owe();
    k.pointer.tick(HOLD_MS);
    assert!(k.turn(HOLD_MS, false));
    assert_eq!(k.pass_now(true, false, false), Some(RefreshMode::Fast));
    // the lift: at once
    k.pointer.up(0, 0, false);
    assert_eq!(k.pass_now(false, false, false), Some(RefreshMode::Ui));
    assert!(!k.turn(HOLD_MS + 1000, false), "no contact, no turn");
}

/// With no contact down, the pass input owes a body that is animating (an app whose fast refreshes go on: apphost.rs
/// apphost_tick) is refreshed fast, and still waits while the panel's last fast refresh shows; with a contact down,
/// `animating` changes nothing.
#[test]
fn a_pass_input_owes_with_no_contact_down_is_fast_while_the_body_animates() {
    let mut k = KitInput::default();
    k.owe();
    assert_eq!(k.pass_now(false, false, true), Some(RefreshMode::Fast), "animating: fast");
    assert_eq!(k.pass_now(false, true, true), None, "it waits while the last fast refresh shows");
    assert_eq!(k.pass_now(false, false, false), Some(RefreshMode::Ui), "not animating: as the UI");
    k.pointer.down(0, 0, 0, -1, 0, slop(), false);
    assert_eq!(k.pass_now(false, false, true), None, "a contact that may be a tap: no pass, animating or not");
    k.pointer.tick(HOLD_MS);
    assert_eq!(k.pass_now(true, false, true), Some(RefreshMode::Fast));
    assert_eq!(k.pass_now(false, false, true), None, "a contact down: on the pace's turn alone");
}

/// A redraw request asked after the `now` a host's tick read (in a pass that tick drew for input) is not due in that
/// tick: its delay runs from when it was asked, at any uptime and across the clock's wrap. Asked farther ahead than
/// REDRAW_AHEAD_MAX, it is a request asked about 2^32 ms before, long due.
#[test]
fn a_redraw_request_asked_after_the_ticks_now_waits_its_delay_from_when_it_was_asked() {
    use grimoire::wasmhost::{Redraw, REDRAW_AHEAD_MAX};
    for base in UPTIMES {
        let t = |dt: u32| base.wrapping_add(dt);
        let r = Redraw::asked(None, t(5), 300);
        assert!(!r.due(t(0)), "{base:#x}: not due in the tick whose pass asked");
        assert_eq!(r.left(t(0)), 305, "{base:#x}");
        assert!(!r.due(t(304)) && r.due(t(305)), "{base:#x}: due its delay after it was asked");
        assert!(!Redraw::asked(None, t(REDRAW_AHEAD_MAX), 100).due(t(0)), "{base:#x}");
        assert!(Redraw::asked(None, t(REDRAW_AHEAD_MAX + 1), 100).due(t(0)), "{base:#x}");
    }
}

/// Where the app's clock (`now_ms`, a u32 of milliseconds) may stand when a contact begins: soon after a start, 256 ms
/// before 2^31 ms (24.8 days awake), at it and past it, and near the clock's wrap at 2^32 (49.7 days), 451 ms before
/// it, so that a hold or a pace runs across it.
const UPTIMES: [u32; 6] = [1_000_000, 0x7fff_ff00, 0x8000_0000, 0x8000_0000 + 1_000_000, 0xf000_0000, u32::MAX - 450];

#[test]
fn the_hold_the_pace_and_a_redraw_request_are_durations_the_same_at_any_uptime_and_across_the_wrap() {
    for base in UPTIMES {
        let t = |dt: u32| base.wrapping_add(dt);
        // the hold: a PRESS at HOLD_MS after the down, not before
        let mut p = KitPointer::default();
        p.down(50, 60, 0, -1, t(0), slop(), false);
        assert_eq!(p.tick(t(HOLD_MS - 1)), None, "{base:#x}");
        assert_eq!(p.tick(t(HOLD_MS)).map(|e| e.kind), Some(EV_PRESS), "{base:#x}");
        // the pace: a contact that drags has its first turn at once, then one every KIT_PASS_MS
        let mut k = KitInput::default();
        k.pointer.down(0, 0, 0, -1, t(0), slop(), false);
        k.pointer.moved(200, 0, false);
        assert!(k.turn(t(10), false), "{base:#x}: the first turn at once");
        for n in 1..=5u32 {
            assert!(!k.turn(t(10 + n * KIT_PASS_MS - 1), false), "{base:#x}: turn {n} not before its time");
            assert!(k.turn(t(10 + n * KIT_PASS_MS), false), "{base:#x}: turn {n}");
        }
        // a redraw request asked for 300 ms later: due then, not before; the soonest of two stands
        let r = grimoire::wasmhost::Redraw::asked(None, t(0), 300);
        assert!(!r.due(t(299)) && r.due(t(300)) && r.due(t(5000)), "{base:#x}");
        assert_eq!(grimoire::wasmhost::Redraw::asked(Some(r), t(100), 500), r, "{base:#x}: a later ask does not put it off");
        let sooner = grimoire::wasmhost::Redraw::asked(Some(r), t(100), 100);
        assert!(!sooner.due(t(199)) && sooner.due(t(200)), "{base:#x}: a sooner ask stands in its place");
        // and each still so once 2^31 ms have gone (where a signed difference of the clock turns negative)
        let half = 0x8000_0000u32;
        let mut p = KitPointer::default();
        p.down(50, 60, 0, -1, t(0), slop(), false);
        assert_eq!(p.tick(t(half)).map(|e| e.kind), Some(EV_PRESS), "{base:#x}: a hold 2^31 ms long");
        assert!(k.turn(t(10 + 5 * KIT_PASS_MS + half), false), "{base:#x}: a turn 2^31 ms after the last");
        assert!(r.due(t(300 + half)), "{base:#x}: a request whose time came 2^31 ms ago");
    }
}

#[test]
fn what_fast_refreshes_covered_while_a_contact_was_down_is_owed_one_full_depth_refresh_after_its_lift() {
    let mut k = KitInput::default();
    k.pointer.down(0, 0, 0, -1, 0, slop(), false);
    k.refreshed(Rect::new(10, 10, 100, 50), RefreshMode::Fast);
    k.refreshed(Rect::new(300, 200, 20, 20), RefreshMode::Fast);
    k.refreshed(Rect::new(0, 0, 5, 5), RefreshMode::Ui);
    assert_eq!(k.take_worn(), None, "not while the contact is down");
    k.pointer.up(0, 0, false);
    assert_eq!(k.take_worn(), Some(Rect::new(10, 10, 310, 210)), "all the fast refreshes covered, whatever the lift's pass changed");
    assert_eq!(k.take_worn(), None, "taken once");
    // a contact whose passes were refreshed as the UI alone (a tap's) owes nothing
    k.pointer.down(0, 0, 0, -1, 0, slop(), false);
    k.pointer.up(0, 0, false);
    k.refreshed(Rect::new(10, 10, 100, 50), RefreshMode::Ui);
    assert_eq!(k.take_worn(), None);
}

// ---- what a pass changed ----

#[test]
fn the_part_a_pass_changed_is_the_box_of_the_pixels_that_differ_inside_the_part_kept() {
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, 400, 300), 0);
    canvas_fill(&mut c, Rect::new(0, 0, 400, 300), 255);
    let at = Rect::new(100, 50, 200, 200);
    let (kept, cut) = kit_keep(&c, at).unwrap();
    assert_eq!(cut, at);
    assert!(rect_is_empty(canvas_changed_rect(&kept, &c, cut)), "nothing changed");
    canvas_fill(&mut c, Rect::new(150, 60, 10, 20), 0);
    canvas_fill(&mut c, Rect::new(280, 230, 5, 5), 0);
    // (a change outside the part kept is not the pass's)
    canvas_fill(&mut c, Rect::new(10, 10, 5, 5), 0);
    assert_eq!(canvas_changed_rect(&kept, &c, cut), Rect::new(150, 60, 135, 175));
    // a part reaching off the screen is cut to it
    let (kept, cut) = kit_keep(&c, Rect::new(350, 250, 200, 200)).unwrap();
    assert_eq!(cut, Rect::new(350, 250, 50, 50));
    canvas_fill(&mut c, Rect::new(399, 299, 1, 1), 0);
    assert_eq!(canvas_changed_rect(&kept, &c, cut), Rect::new(399, 299, 1, 1));
    assert!(kit_keep(&c, Rect::new(500, 500, 10, 10)).is_none(), "nothing of it on the screen");
    canvas_free(&mut c);
}

/// The copy an app's passes keep (#598) answers as kit_keep's, pass after pass: the same memory while the part's size
/// stays, a new copy when it changes, and none when nothing of the part is on the screen.
#[test]
fn the_copy_kept_from_pass_to_pass_answers_as_a_new_one_and_keeps_its_memory_while_the_size_stays() {
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, 400, 300), 0);
    let mut kept = KitKept::default();
    let screen = Rect::new(0, 0, 400, 300);
    assert_eq!(kit_keep_into(&c, screen, &mut kept), Some(screen));
    let memory = kept.canvas().px.as_ptr();
    for (i, at) in [Rect::new(150, 60, 10, 20), Rect::new(280, 230, 5, 5), Rect::new(0, 0, 1, 1), Rect::new(399, 0, 1, 300)].into_iter().enumerate() {
        canvas_fill(&mut c, at, (i * 40) as u8);
        assert_eq!(canvas_changed_rect(kept.canvas(), &c, screen), at, "pass {i}");
        let (new, cut) = kit_keep(&c, screen).unwrap();
        assert_eq!(kit_keep_into(&c, screen, &mut kept), Some(cut));
        assert_eq!(kept.canvas().px, new.px, "pass {i}: the copy is the screen's");
        assert_eq!(kept.canvas().px.as_ptr(), memory, "pass {i}: in the same memory");
        assert!(rect_is_empty(canvas_changed_rect(kept.canvas(), &c, screen)));
    }
    // another size: a copy of it, and the change inside it alone
    let part = Rect::new(350, 250, 200, 200);
    assert_eq!(kit_keep_into(&c, part, &mut kept), Some(Rect::new(350, 250, 50, 50)));
    assert_eq!((kept.canvas().w, kept.canvas().h), (50, 50));
    canvas_fill(&mut c, Rect::new(399, 299, 1, 1), 0);
    assert_eq!(canvas_changed_rect(kept.canvas(), &c, Rect::new(350, 250, 50, 50)), Rect::new(399, 299, 1, 1));
    assert_eq!(kit_keep_into(&c, Rect::new(500, 500, 10, 10), &mut kept), None, "nothing of it on the screen");
    canvas_free(&mut c);
}

// ---- kit_event, event_points and key_char in both hosts ----

/// A fresh data root for one test (the Makefile's test rules set GRIMOIRE_TEST_TMP), the UI at 300 dpi.
fn fresh_root(name: &str) -> std::path::PathBuf {
    let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
    let root = base.join(format!("kitinput-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    assert_eq!(store_init(root.to_str().unwrap()), 0);
    ui_init(300.0);
    assert_eq!(font_init(), 0);
    ui_set_theme(UiTheme::Gothic);
    root
}

enum Rt {
    W(WidgetRuntime),
    A(AppRuntime),
}

impl Rt {
    fn draw(&mut self) {
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, SCREEN.0, SCREEN.1), 0);
        match self {
            Rt::W(r) => r.draw(&mut c, WIDGET_BODY),
            Rt::A(r) => r.draw(&mut c, app_body(), 0),
        }
        canvas_free(&mut c);
    }
    fn event(&mut self, e: &KitEvent) -> Option<bool> {
        match self {
            Rt::W(r) => r.event(e),
            Rt::A(r) => r.event(e),
        }
    }
    fn status(&self) -> String {
        match self {
            Rt::W(r) => r.status().to_string(),
            Rt::A(r) => r.status().to_string(),
        }
    }
    fn error(&self) -> Option<&str> {
        match self {
            Rt::W(r) => r.error(),
            Rt::A(r) => r.error(),
        }
    }
    fn fuel(&self) -> u64 {
        match self {
            Rt::W(r) => r.fuel_used(),
            Rt::A(r) => r.fuel_used(),
        }
    }
}

/// Installs a module as a package of its host, loads it (a widget for a frame whose body is WIDGET_BODY) and
/// removes the package.
fn loaded(id: &str, kit: &Kit) -> Rt {
    let module = kit.bytes();
    match kit.host {
        Host::Widget => {
            let m = widget_manifest(id, "Test", &WIDGET_BOTH, 400, 300, &module);
            widget_package_install(&m, &module, "", SCREEN.0, SCREEN.1).unwrap();
            let rt = WidgetRuntime::new(id, (WIDGET_BODY.w, WIDGET_BODY.h)).map(Rt::W);
            widget_package_remove(id, false).unwrap();
            rt.unwrap()
        }
        Host::App => {
            let m = app_manifest(id, "Test", &[], true, &module);
            app_package_install(&m, &module, None, "", SCREEN.0, SCREEN.1).unwrap();
            let rt = AppRuntime::open(id, SCREEN.0, SCREEN.1, false).map(Rt::A);
            app_package_remove(id, false).unwrap();
            rt.unwrap()
        }
    }
}

fn tag(host: Host) -> &'static str {
    match host {
        Host::Widget => "w",
        Host::App => "a",
    }
}

/// Where the probe modules keep what their calls answered (a word each), the points `event_points` wrote, and their
/// status line.
const R_AT: i32 = 2048;
const SAID_AT: i32 = 2200;

/// A probe module: its `kit_event` copies the event's points with `event_points(pts_at, cap)`, asks `key_char` of
/// the event's id and `a` (a key's code and modifiers), and the body's size (`metric` BODY_W, BODY_H), and returns
/// 1; its drawing pass asks `event_points` too (where no event is), and says them all in its status line: `n` the
/// points written, `k` the character, `w` and `h` the body, `x` and `y` the first point, `l` the last point's x,
/// `d` what the pass's own `event_points` wrote.
fn probe(host: Host, pts_at: i32, cap: i32) -> Kit {
    let r = |n: i32| R_AT + 4 * n;
    let event = seq(&[
        store(r(0), seq(&[i(pts_at), i(cap), invoke("event_points")])),
        store(r(1), seq(&[arg(1), arg(2), invoke("key_char")])),
        store(r(2), seq(&[i(36), invoke("metric")])),
        store(r(3), seq(&[i(37), invoke("metric")])),
        // (when it wrote one: the first point, and the last, at pts_at + 8 x (n - 1))
        when(
            load(r(0)),
            seq(&[store(r(4), load(pts_at)), store(r(5), load(pts_at + 4)), store(r(6), seq(&[load(r(0)), i(8), vec![MUL], i(pts_at - 8), vec![ADD], vec![0x28, 0x02, 0x00]]))]),
        ),
        i(1),
    ]);
    let fields: [(&str, usize, i32); 8] = [("n", 3, r(0)), ("k", 5, r(1)), ("w", 5, r(2)), ("h", 5, r(3)), ("x", 5, r(4)), ("y", 5, r(5)), ("l", 5, r(6)), ("d", 3, r(7))];
    let mut say = Vec::new();
    let mut template = String::new();
    for (letter, n, from) in fields {
        if !template.is_empty() {
            template.push(' ');
        }
        template.push_str(letter);
        let at = SAID_AT + template.len() as i32;
        template.push_str(&"0".repeat(n));
        say.extend(seq(&[load(from), digits_of(at, n)]));
    }
    let draw = seq(&[store(r(7), seq(&[i(pts_at), i(64), invoke("event_points")])), say, host_status(SAID_AT, template.len() as i32)]);
    let mut k = Kit::new(host, draw);
    k.data = vec![(SAID_AT as u32, template.into_bytes())];
    k.event = Some(event);
    k
}

fn host_status(ptr: i32, len: i32) -> Vec<u8> {
    kitfix::host("status", &[ptr, len])
}

/// A number of a probe's status line, by its letter.
fn said(s: &str, letter: char) -> i32 {
    s.split(' ').find(|f| f.starts_with(letter)).and_then(|f| f[1..].parse().ok()).unwrap_or_else(|| panic!("no {letter} in {s}"))
}

fn drag_move(points: &[(i32, i32)]) -> KitEvent {
    let &(x, y) = points.last().unwrap_or(&(0, 0));
    KitEvent { points: points.to_vec(), ..KitEvent::new(EV_DRAG_MOVE, -1, x, y, points.len() as i32) }
}

#[test]
fn kit_event_is_called_with_the_events_numbers_and_says_whether_the_picture_changed() {
    let root = fresh_root("event");
    for host in HOSTS {
        // every event answered: TAP, PRESS and the drag's, counted by kind; the touch's place and region kept
        let mut rt = loaded(&format!("test.ki.all.{}", tag(host)), &input(host, true, Some(true)));
        for e in [KitEvent::new(EV_TAP, 1, 30, 40, 0), KitEvent::new(EV_PRESS, 2, 50, 60, 1), KitEvent::new(EV_DRAG_START, -1, 1, 2, 0), drag_move(&[(5, 6), (7, 8), (9, 10)]), KitEvent::new(EV_DRAG_END, -1, 9, 10, 1), KitEvent::new(EV_SETTINGS, 0, 0, 0, 0)] {
            assert_eq!(rt.event(&e), Some(true), "{host:?} {e:?}");
        }
        rt.draw();
        assert_eq!(rt.status(), "p001 n000 t01 r01 s01 m01 e01 c01 q003 k00 a00 g01 h0", "{host:?}");
        // TAP alone answered
        let mut rt = loaded(&format!("test.ki.quiet.{}", tag(host)), &input(host, false, Some(false)));
        assert_eq!(rt.event(&KitEvent::new(EV_TAP, 1, 30, 40, 0)), Some(true));
        assert_eq!(rt.event(&drag_move(&[(1, 1)])), Some(false), "{host:?}: a DRAG_MOVE that returned 0 changed nothing");
        assert_eq!(rt.event(&KitEvent::new(EV_KEY, 30, 0, 1, 0)), Some(false));
        // no kit_event: never called
        let mut rt = loaded(&format!("test.ki.none.{}", tag(host)), &input(host, true, None));
        assert_eq!(rt.event(&KitEvent::new(EV_TAP, 1, 30, 40, 0)), None, "{host:?}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn event_points_writes_whole_points_within_its_room_and_the_memory_and_none_outside_a_drag_move() {
    let root = fresh_root("points");
    let pts: Vec<(i32, i32)> = (0..256).map(|k| (1000 + k, 2000 + k)).collect();
    for host in HOSTS {
        // (cap, the place, the points of the event) -> the points written, the first, the last x
        for (cap, at, n, want) in [
            (2048, 4096, 256, (256, (1000, 2000), 1255)),
            (4096, 4096, 256, (256, (1000, 2000), 1255)), // (more room than 256 points: still 256)
            (2047, 4096, 256, (255, (1000, 2000), 1254)), // (whole points only)
            (8, 4096, 256, (1, (1000, 2000), 1000)),
            (7, 4096, 256, (0, (0, 0), 0)),
            (0, 4096, 256, (0, (0, 0), 0)),
            (-5, 4096, 256, (0, (0, 0), 0)),
            (2048, 4096, 3, (3, (1000, 2000), 1002)),
            (2048, 4096, 0, (0, (0, 0), 0)),
            (2048, 65536 - 20, 256, (2, (1000, 2000), 1001)), // (the memory's end: 20 bytes there, two whole points)
            (2048, 65536, 256, (0, (0, 0), 0)),
            (2048, -8, 256, (0, (0, 0), 0)),
        ] {
            let id = format!("test.ki.pts.{}.{}.{}.{n}", tag(host), cap.max(0), at.max(0));
            let mut rt = loaded(&id, &probe(host, at, cap));
            assert_eq!(rt.event(&drag_move(&pts[..n])), Some(true));
            rt.draw();
            let s = rt.status();
            let (wn, (wx, wy), wl) = want;
            assert_eq!((said(&s, 'n'), said(&s, 'x'), said(&s, 'y'), said(&s, 'l')), (wn, wx, wy, wl), "{host:?} cap {cap} at {at} n {n}: {s}");
            assert_eq!(said(&s, 'd'), 0, "{host:?}: a drawing pass is no DRAG_MOVE: {s}");
            // and in another event, nothing
            assert_eq!(rt.event(&KitEvent::new(EV_TAP, 1, 0, 0, 0)), Some(true));
            rt.draw();
            assert!(rt.status().starts_with("n000"), "{host:?}: a TAP has no points: {}", rt.status());
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn key_char_is_the_character_a_hardware_key_types_and_0_for_none() {
    let root = fresh_root("keychar");
    for host in HOSTS {
        let mut rt = loaded(&format!("test.ki.kc.{}", tag(host)), &probe(host, 4096, 0));
        // (code, mods) -> the character: A, Shift+A, 1, Shift+1, Space, keypad 7, Enter, Ctrl+A, an arrow, a far code
        for (code, mods, want) in [(30, 0, 'a' as i32), (30, KEYMOD_SHIFT, 'A' as i32), (2, 0, '1' as i32), (2, KEYMOD_SHIFT, '!' as i32), (57, 0, ' ' as i32), (71, 0, '7' as i32), (28, 0, 0), (30, KEYMOD_CTRL, 0), (106, 0, 0), (100_000, 0, 0), (-1, 0, 0)] {
            assert_eq!(rt.event(&KitEvent::new(EV_KEY, code, mods, 1, 0)), Some(true));
            rt.draw();
            let s = rt.status();
            assert_eq!(said(&s, 'k'), want, "{host:?} key {code} mods {mods}: {s}");
            assert_eq!(keyboard_hw_char(code, mods as u32).map_or(0, |c| c as i32), want, "the same map as Grimoire's keyboards");
        }
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_module_has_its_body_from_its_first_call_on_before_its_first_pass() {
    let root = fresh_root("body");
    for host in HOSTS {
        let mut rt = loaded(&format!("test.ki.body.{}", tag(host)), &probe(host, 4096, 0));
        // (an event before any pass: BODY_W and BODY_H are the frame's body, the app's under its status bar)
        assert_eq!(rt.event(&KitEvent::new(EV_TAP, -1, 0, 0, 0)), Some(true));
        rt.draw();
        let s = rt.status();
        let want = match host {
            Host::Widget => (WIDGET_BODY.w, WIDGET_BODY.h),
            Host::App => (app_body().w, app_body().h),
        };
        assert_eq!((said(&s, 'w'), said(&s, 'h')), want, "{host:?}: {s}");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_event_has_the_budget_and_the_stop_rules_of_the_hosts_other_calls() {
    let root = fresh_root("budget");
    for host in HOSTS {
        let mut k = input(host, true, Some(true));
        k.event = Some(seq(&[forever(&[]), i(1)]));
        let mut rt = loaded(&format!("test.ki.loop.{}", tag(host)), &k);
        assert_eq!(rt.event(&KitEvent::new(EV_TAP, 1, 0, 0, 0)), Some(true), "{host:?}: a call that stopped changed the picture");
        let budget = match host {
            Host::Widget => grimoire::widgetwasm::WIDGET_CALL_FUEL,
            Host::App => grimoire::apphost::APP_CALL_FUEL,
        };
        assert_eq!(rt.fuel(), budget, "{host:?}: stopped when its budget was used up");
        let says = match host {
            Host::Widget => "The widget stopped while handling an event.",
            Host::App => "The app stopped while handling an event.",
        };
        assert_eq!(rt.error(), Some(says));
        assert_eq!(rt.event(&KitEvent::new(EV_TAP, 1, 0, 0, 0)), None, "{host:?}: not called again");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn event_points_and_key_char_take_their_charges_from_the_events_budget() {
    let root = fresh_root("charges");
    let pts: Vec<(i32, i32)> = (0..256).map(|k| (k, k)).collect();
    for host in HOSTS {
        // (the same event, its kit_event with and without the call; each the module's second call of it)
        let fuel = |id: &str, event: Vec<u8>| -> u64 {
            let mut k = Kit::new(host, Vec::new());
            k.event = Some(seq(&[event, i(1)]));
            let mut rt = loaded(&format!("test.ki.ch.{}.{id}", tag(host)), &k);
            rt.event(&drag_move(&pts));
            rt.event(&drag_move(&pts));
            assert_eq!(rt.error(), None);
            rt.fuel()
        };
        let none = fuel("none", Vec::new());
        let all = fuel("all", call("event_points", &[4096, 2048]));
        let room = fuel("room", call("event_points", &[4096, 7]));
        let key = fuel("key", call("key_char", &[30, 0]));
        let near = |got: u64, want: u64, what: &str| assert!(got.abs_diff(want) <= 64, "{host:?} {what}: charged {got}, expected {want}");
        near(all - none, KIT_CHARGE_CALL + 2048 / 4, "event_points of 256 points: 500, and 1 for every 4 bytes");
        near(room - none, KIT_CHARGE_CALL, "event_points with no room for a point: 500");
        near(key - none, KIT_CHARGE_CALL, "key_char: 500");
    }
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn an_open_app_is_told_its_settings_were_saved_and_drawn_once_for_it() {
    let root = fresh_root("settings");
    let id = "test.ki.settings";
    let module = input(Host::App, true, Some(true)).bytes();
    // (with the status bar hidden: its minute brings passes of its own)
    let m = format!("{}{INPUT_SETTINGS}", app_manifest(id, "Settings", &[], false, &module));
    app_package_install(&m, &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    assert_eq!(a.app_view.status(), "p001 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0");
    // (what the app's settings page does when the reader changes a value, the app open)
    assert_eq!(app_settings_save(id, &[("mode".to_string(), "false".to_string())]), 0);
    a.app_view.reload_settings();
    assert_eq!(a.app_view.status(), "p001 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0", "the pass is owed, not drawn at once");
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p002 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g01 h0", "one SETTINGS event, and one pass for it");
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p002 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g01 h0", "and no other");
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = std::fs::remove_dir_all(root);
}

/// A module whose start section asks for the body's size (`metric` BODY_W, BODY_H), and whose drawing passes say
/// what it was given there, as `w` and `h`, and their own body, as `x` and `y`.
fn starting(host: Host) -> Kit {
    let r = |n: i32| R_AT + 4 * n;
    let mut k = Kit::new(host, Vec::new());
    k.start = Some(seq(&[store(r(0), seq(&[i(36), invoke("metric")])), store(r(1), seq(&[i(37), invoke("metric")]))]));
    let template = "w00000 h00000 x00000 y00000";
    let mut say = Vec::new();
    for (at, from) in [(1, r(0)), (8, r(1))] {
        say.extend(seq(&[load(from), digits_of(SAID_AT + at, 5)]));
    }
    for (at, id) in [(15, 36), (22, 37)] {
        say.extend(seq(&[i(id), invoke("metric"), digits_of(SAID_AT + at, 5)]));
    }
    k.code[0] = seq(&[say, host_status(SAID_AT, template.len() as i32)]);
    k.data = vec![(SAID_AT as u32, template.as_bytes().to_vec())];
    k
}

#[test]
fn a_frames_module_and_an_apps_have_their_body_in_their_start_section() {
    let root = fresh_root("start");
    // a frame loads its module with the frame's body (WidgetFrame::ensure_runtime), which its start section is given
    let id = "test.ki.start.w";
    let module = starting(Host::Widget).bytes();
    widget_package_install(&widget_manifest(id, "Start", &WIDGET_BOTH, 400, 300, &module), &module, "", SCREEN.0, SCREEN.1).unwrap();
    let mut f = grimoire::widgets::WidgetFrame::new(grimoire::widgets::widget_def(id).unwrap());
    f.layout = grimoire::widgets::WidgetLayout { x: 100, y: 200, w: 700, h: 900, minimized: false, z: 0 };
    let body = f.body_rect();
    f.ensure_runtime();
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, SCREEN.0, SCREEN.1), 0);
    let rt = f.runtime.as_mut().unwrap();
    rt.draw(&mut c, body);
    assert_eq!(rt.status(), format!("w{:05} h{:05} x{:05} y{:05}", body.w, body.h, body.w, body.h), "the frame's body, from the start");
    widget_package_remove(id, false).unwrap();
    // an app's start section is given the screen under the status bar its manifest asks for
    let mut rt = loaded("test.ki.start.a", &starting(Host::App));
    rt.draw();
    let b = app_body();
    assert_eq!(rt.status(), format!("w{:05} h{:05} x{:05} y{:05}", b.w, b.h, b.w, b.h));
    canvas_free(&mut c);
    let _ = std::fs::remove_dir_all(root);
}

/// An app's `elapsed_ms` is the time since its last drawing pass by the app's clock, which the script holds here (the
/// machine's clock moves on meanwhile), across the clock's wrap too.
#[cfg(feature = "sim")]
#[test]
fn an_apps_elapsed_time_is_counted_on_the_apps_clock() {
    let root = fresh_root("elapsed");
    let id = "test.ki.elapsed";
    let mut k = Kit::new(Host::App, seq(&[arg(3), digits_of(SAID_AT, 6), host_status(SAID_AT, 6)]));
    k.data = vec![(SAID_AT as u32, b"000000".to_vec())];
    let module = k.bytes();
    app_package_install(&app_manifest(id, "Elapsed", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    sim_clock_set(Some(5000));
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    assert_eq!(a.app_view.status(), "000000", "the first pass, at the launch");
    std::thread::sleep(std::time::Duration::from_millis(30));
    sim_clock_set(Some(5000 + 1234));
    grimoire::apphost::apphost_draw(&mut a);
    assert_eq!(a.app_view.status(), "001234", "1,234 ms of the app's clock, whatever the machine's did");
    sim_clock_set(Some(5000 + 1234));
    grimoire::apphost::apphost_draw(&mut a);
    assert_eq!(a.app_view.status(), "000000", "none since");
    sim_clock_set(Some(u32::MAX - 99));
    grimoire::apphost::apphost_draw(&mut a);
    sim_clock_set(Some(400));
    grimoire::apphost::apphost_draw(&mut a);
    assert_eq!(a.app_view.status(), "000500", "across the clock's wrap");
    sim_clock_set(None);
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = std::fs::remove_dir_all(root);
}

/// A drawing pass that input brings when a redraw request's time has come answers the request too: one pass, not
/// two, in that tick; a request whose time has not come stands through it.
#[cfg(feature = "sim")]
#[test]
fn an_input_pass_drawn_when_a_request_is_due_answers_it() {
    let root = fresh_root("dueinput");
    let id = "test.ki.dueinput";
    // (each pass counts itself in the status line and asks to be drawn again 100 ms later; app_key is there, empty)
    let count = seq(&[bump(R_AT, i(1)), load(R_AT), digits_of(SAID_AT, 6), host_status(SAID_AT, 6)]);
    let mut k = Kit::new(Host::App, Vec::new());
    k.imports.push(("grimoire", "request_redraw", "i", 'v'));
    k.code[0] = seq(&[count, extra(&k, 0, &[100])]);
    k.code.extend([Vec::new(), Vec::new()]);
    k.data = vec![(SAID_AT as u32, b"000000".to_vec())];
    let module = k.bytes();
    app_package_install(&app_manifest(id, "Due", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    sim_clock_set(Some(10_000));
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    assert_eq!(a.app_view.status(), "000001");
    // a key 50 ms later: its pass, and the request (due at 10,100) stands
    sim_clock_set(Some(10_050));
    grimoire::apphost::apphost_key(&mut a, 30, 0, true, 0);
    grimoire::apphost::apphost_tick(&mut a, 10_050);
    assert_eq!(a.app_view.status(), "000002");
    // a key when the request is due: one pass answers both
    sim_clock_set(Some(10_150));
    grimoire::apphost::apphost_key(&mut a, 30, 0, false, 0);
    grimoire::apphost::apphost_tick(&mut a, 10_150);
    assert_eq!(a.app_view.status(), "000003", "one pass for the key and the request");
    // and the request that pass asked for comes 100 ms later, once
    sim_clock_set(Some(10_249));
    grimoire::apphost::apphost_tick(&mut a, 10_249);
    assert_eq!(a.app_view.status(), "000003");
    sim_clock_set(Some(10_250));
    grimoire::apphost::apphost_tick(&mut a, 10_250);
    assert_eq!(a.app_view.status(), "000004");
    sim_clock_set(None);
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = std::fs::remove_dir_all(root);
}

/// In an open app, a contact the panel calls palm-sized, or one the platform cancels (a gesture took it, the pen came),
/// is no TAP; app_pointer is still called for each of its phases, and its pass drawn.
#[test]
fn an_apps_palm_and_its_cancelled_contact_are_no_tap() {
    let root = fresh_root("palm");
    let id = "test.ki.palm";
    let module = input(Host::App, true, Some(true)).bytes();
    app_package_install(&app_manifest(id, "Palm", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    let touch = |a: &mut App, type_: InType, x: f32, y: f32, value: i32| {
        assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x, y, value, t_ms: now_ms(), ..Default::default() }));
    };
    // a palm: its down and its lift
    touch(&mut a, InType::TouchDown, 600.0, 1000.0, TOUCH_F_BROAD);
    touch(&mut a, InType::TouchUp, 600.0, 1000.0, TOUCH_F_BROAD);
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p002 n002 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0", "no TAP for a palm");
    // a finger the platform cancels: the off-screen lift
    touch(&mut a, InType::TouchDown, 600.0, 1000.0, 0);
    touch(&mut a, InType::TouchUp, -10000.0, -10000.0, TOUCH_F_CANCEL);
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p003 n004 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0", "no TAP for a cancelled contact");
    // and a finger that lifts where it came down: a TAP
    touch(&mut a, InType::TouchDown, 600.0, 1000.0, 0);
    touch(&mut a, InType::TouchUp, 600.0, 1000.0, 0);
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p004 n006 t01 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0");
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = std::fs::remove_dir_all(root);
}

/// A widget's redraw request stands across its other calls, as an app's does: a tap (`widget_tap`) or an event does not
/// drop the one a pass asked for, and a later call's later request does not put it off (the soonest stands).
#[test]
fn a_widgets_redraw_request_stands_across_its_other_calls_the_soonest_kept() {
    let root = fresh_root("request");
    for events in [false, true] {
        let id = format!("test.ki.request.{events}");
        let mut k = Kit::new(Host::Widget, Vec::new());
        k.imports.push(("grimoire", "request_redraw", "i", 'v'));
        k.code[0] = extra(&k, 0, &[1000]);
        let asks_later = extra(&k, 0, &[5000]);
        k = k.touch(asks_later);
        if events {
            k.event = Some(seq(&[extra(&k, 0, &[5000]), i(0)]));
        }
        let module = k.bytes();
        widget_package_install(&widget_manifest(&id, "Request", &WIDGET_BOTH, 400, 300, &module), &module, "", SCREEN.0, SCREEN.1).unwrap();
        let mut rt = WidgetRuntime::new(&id, (WIDGET_BODY.w, WIDGET_BODY.h)).unwrap();
        widget_package_remove(&id, false).unwrap();
        let mut c = Canvas::default();
        assert_eq!(canvas_init(&mut c, SCREEN.0, SCREEN.1), 0);
        let t = now_ms();
        rt.draw(&mut c, WIDGET_BODY);
        // (a tap, or a TAP event, that asks for a pass 5 s later)
        if events {
            assert_eq!(rt.event(&KitEvent::new(EV_TAP, -1, 0, 0, 0)), Some(false));
        } else {
            assert!(rt.tap(5, 5));
        }
        assert!(!rt.redraw_due(t.wrapping_add(900)), "events {events}: not before its time");
        assert!(rt.redraw_due(t.wrapping_add(1000 + 500)), "events {events}: the pass's request stands, the soonest");
        canvas_free(&mut c);
    }
    let _ = std::fs::remove_dir_all(root);
}

/// An app's passes while a finger drags and while it is held are the same whatever the app's clock reads when the
/// contact begins (UPTIMES: past 2^31 ms too, and across its wrap at 2^32): a drag's first turn at once and its
/// DRAG_MOVEs at the pace, a press at HOLD_MS, a pass on each.
#[cfg(feature = "sim")]
#[test]
fn an_apps_passes_while_a_finger_drags_or_is_held_are_the_same_at_any_uptime() {
    let root = fresh_root("uptime");
    let id = "test.ki.uptime";
    let module = input(Host::App, true, Some(true)).bytes();
    app_package_install(&app_manifest(id, "Uptime", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut seen = Vec::new();
    for base in UPTIMES {
        sim_clock_set(Some(base));
        let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
        grimoire::library::library_init(&mut a);
        assert!(grimoire::apphost::apphost_launch(&mut a, id));
        // (each touch at the app's clock as it stands; each tick `dt` ms after the first touch)
        let touch = |a: &mut App, type_: InType, x: f32, y: f32| {
            assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x, y, t_ms: now_ms(), ..Default::default() }));
        };
        let tick = |a: &mut App, dt: u32| {
            sim_clock_set(Some(base.wrapping_add(dt)));
            grimoire::apphost::apphost_tick(a, base.wrapping_add(dt));
        };
        touch(&mut a, InType::TouchDown, 300.0, 1000.0);
        tick(&mut a, 100);
        touch(&mut a, InType::TouchMove, 500.0, 1000.0);
        tick(&mut a, 200);
        touch(&mut a, InType::TouchMove, 600.0, 1000.0);
        tick(&mut a, 400);
        touch(&mut a, InType::TouchMove, 700.0, 1000.0);
        tick(&mut a, 600);
        let during = a.app_view.status().to_string();
        touch(&mut a, InType::TouchUp, 700.0, 1000.0);
        tick(&mut a, 700);
        let after = a.app_view.status().to_string();
        touch(&mut a, InType::TouchDown, 900.0, 1500.0);
        tick(&mut a, 800);
        tick(&mut a, 700 + HOLD_MS - 1);
        let not_yet = a.app_view.status().to_string();
        tick(&mut a, 700 + HOLD_MS);
        let held = a.app_view.status().to_string();
        touch(&mut a, InType::TouchUp, 900.0, 1500.0);
        tick(&mut a, 1500);
        grimoire::apphost::apphost_close(&mut a);
        grimoire::library::library_free(&mut a);
        canvas_free(&mut a.screen);
        seen.push((base, [during, after, not_yet, held]));
    }
    sim_clock_set(None);
    // (a pass on each of the three turns; at the lift a DRAG_MOVE of its place and DRAG_END, and a pass; held under
    // HOLD_MS no pass, the status line still the last pass's; at HOLD_MS a PRESS and a pass)
    let want = [
        "p004 n004 t00 r00 s01 m03 e00 c00 q003 k00 a00 g00 h0",
        "p005 n005 t00 r00 s01 m04 e01 c00 q004 k00 a00 g00 h0",
        "p005 n005 t00 r00 s01 m04 e01 c00 q004 k00 a00 g00 h0",
        "p006 n006 t00 r01 s01 m04 e01 c00 q004 k00 a00 g00 h0",
    ];
    for (base, got) in seen {
        assert_eq!(got, want, "the clock from {base:#x}: during the drag, after its lift, held under HOLD_MS, held HOLD_MS");
    }
    let _ = app_package_remove(id, false);
    let _ = std::fs::remove_dir_all(root);
}

/// The scenarios of the kit's input run again with app time started past 2^31 ms and across its wrap at 2^32
/// (z_kit_input_app_half.qs and _wrap.qs, z_kit_input_widget_half.qs and _wrap.qs) are their bases line for line
/// but for the start (GRIMOIRE_SIM_UPTIME_MS) and a note: they expect the same passes and refreshes.
#[test]
fn the_kit_input_scenarios_at_other_uptimes_are_their_bases_but_for_the_start() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/scenarios");
    for (base, tag, ms) in [("z_kit_input_app", "half", 2147480000u32), ("z_kit_input_app", "wrap", 4294961000), ("z_kit_input_widget", "half", 2147480000), ("z_kit_input_widget", "wrap", 4294961000)] {
        let b = std::fs::read_to_string(dir.join(format!("{base}.qs"))).unwrap();
        let c = std::fs::read_to_string(dir.join(format!("{base}_{tag}.qs"))).unwrap();
        let (b, c): (Vec<&str>, Vec<&str>) = (b.lines().collect(), c.lines().collect());
        let env = format!("{} GRIMOIRE_SIM_UPTIME_MS={ms}", b[2]);
        assert_eq!((c[0], c[1], c[2], c[3]), (b[0], b[1], env.as_str(), b[3]), "{base}_{tag}.qs: its first lines");
        let rest = &c[c.len() - (b.len() - 4)..];
        assert_eq!(rest, &b[4..], "{base}_{tag}.qs: the lines after its note are {base}.qs's from its fifth on");
        assert!(c[4..c.len() - rest.len()].iter().all(|l| l.starts_with("# ")), "{base}_{tag}.qs: a note of comment lines");
    }
}

/// A frame's pass answers a redraw request whose time has come only when it draws the whole body: one drawn with the
/// canvas clipped to part of the body (a region of another frame's, or of the page, that the editor composes) leaves
/// the request standing for the editor's tick, which draws the frame whole.
#[cfg(feature = "sim")]
#[test]
fn a_frames_due_request_is_answered_only_by_a_pass_of_its_whole_body() {
    let root = fresh_root("partial");
    let id = "test.ki.partial";
    let mut k = Kit::new(Host::Widget, Vec::new());
    k.imports.push(("grimoire", "request_redraw", "i", 'v'));
    k.code[0] = extra(&k, 0, &[1000]);
    let module = k.bytes();
    widget_package_install(&widget_manifest(id, "Partial", &WIDGET_BOTH, 400, 300, &module), &module, "", SCREEN.0, SCREEN.1).unwrap();
    let mut rt = WidgetRuntime::new(id, (WIDGET_BODY.w, WIDGET_BODY.h)).unwrap();
    widget_package_remove(id, false).unwrap();
    let mut c = Canvas::default();
    assert_eq!(canvas_init(&mut c, SCREEN.0, SCREEN.1), 0);
    sim_clock_set(Some(50_000));
    rt.draw(&mut c, WIDGET_BODY);
    sim_clock_set(Some(51_500));
    assert!(rt.redraw_due(51_500), "the pass's request, due");
    // a pass of the body's lower half
    let whole = c.clip;
    c.clip = Rect { y: WIDGET_BODY.y + WIDGET_BODY.h / 2, h: WIDGET_BODY.h / 2, ..WIDGET_BODY };
    rt.draw(&mut c, WIDGET_BODY);
    assert!(rt.redraw_due(51_500), "a pass of part of the body leaves it standing");
    c.clip = whole;
    rt.draw(&mut c, WIDGET_BODY);
    assert!(!rt.redraw_due(51_500) && rt.redraw_due(52_500), "a pass of the whole body answers it, and asks again");
    sim_clock_set(None);
    canvas_free(&mut c);
    let _ = std::fs::remove_dir_all(root);
}

/// In an open app the recogniser takes a contact's moves and its lift only from the source that began it, as the
/// editor does: the pen coming down while a finger drags ends the finger's drag (cancelled) and begins the pen's
/// contact, which the finger's later samples do not move; app_pointer is still told of every phase.
#[test]
fn an_apps_contact_takes_its_moves_and_lift_from_the_source_that_began_it() {
    let root = fresh_root("source");
    let id = "test.ki.source";
    let module = input(Host::App, true, Some(true)).bytes();
    app_package_install(&app_manifest(id, "Source", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    let ev = |a: &mut App, type_: InType, x: f32, y: f32| {
        assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x, y, t_ms: now_ms(), ..Default::default() }));
    };
    let tick = |a: &mut App, ms: u32| grimoire::apphost::apphost_tick(a, now_ms().wrapping_add(ms));
    // a finger drags; the pen comes down elsewhere; the finger moves and lifts; the pen taps where it came down
    ev(&mut a, InType::TouchDown, 300.0, 1000.0);
    ev(&mut a, InType::TouchMove, 500.0, 1000.0);
    tick(&mut a, 200);
    ev(&mut a, InType::PenDown, 1200.0, 2000.0);
    ev(&mut a, InType::TouchMove, 700.0, 1000.0);
    ev(&mut a, InType::TouchUp, 700.0, 1000.0);
    ev(&mut a, InType::PenMove, 1210.0, 2005.0);
    ev(&mut a, InType::PenUp, 1210.0, 2005.0);
    tick(&mut a, 400);
    assert_eq!(a.app_view.status(), "p003 n007 t01 r00 s01 m01 e01 c01 q001 k00 a00 g00 h0", "the finger's drag ended cancelled, the pen's tap a TAP");
    // a finger resting while the pen taps: the pen's TAP, and the finger's lift is nothing
    ev(&mut a, InType::TouchDown, 300.0, 1000.0);
    ev(&mut a, InType::PenDown, 1200.0, 2000.0);
    ev(&mut a, InType::PenUp, 1200.0, 2000.0);
    ev(&mut a, InType::TouchUp, 300.0, 1000.0);
    tick(&mut a, 600);
    assert_eq!(a.app_view.status(), "p004 n011 t02 r00 s01 m01 e01 c01 q001 k00 a00 g00 h0");
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = app_package_remove(id, false);
    let _ = std::fs::remove_dir_all(root);
}

/// A contact that began in an app's body is seen whole by the recogniser, also where it leaves the body (into the
/// status bar over it), as a frame's is: one that leaves the body and comes back to lift within the slop before
/// HOLD_MS is a drag in both hosts, no TAP, its samples outside the body among its points. app_pointer is told of
/// what it always was: the samples inside the body, and the lift.
#[test]
fn an_apps_drag_is_seen_whole_where_it_leaves_the_body_and_app_pointer_only_inside() {
    let root = fresh_root("outside");
    let id = "test.ki.outside";
    let module = input(Host::App, true, Some(true)).bytes();
    app_package_install(&app_manifest(id, "Outside", &[], true, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    let bar = grimoire::globalui::gui_status_h();
    assert!(bar > 30, "the app shows the status bar over its body");
    // (the status bar's first minute: a pass of its own)
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    let ev = |a: &mut App, type_: InType, x: f32, y: f32| {
        assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x, y, t_ms: now_ms(), ..Default::default() }));
    };
    ev(&mut a, InType::TouchDown, 600.0, 1000.0);
    ev(&mut a, InType::TouchMove, 600.0, 10.0);
    ev(&mut a, InType::TouchMove, 610.0, 1000.0);
    ev(&mut a, InType::TouchUp, 610.0, 1000.0);
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p003 n003 t00 r00 s01 m01 e01 c00 q002 k00 a00 g00 h0", "a drag of two points; app_pointer told of three phases");
    // a contact that begins in the status bar is none of the app's
    ev(&mut a, InType::TouchDown, 600.0, 10.0);
    ev(&mut a, InType::TouchMove, 600.0, 1000.0);
    ev(&mut a, InType::TouchUp, 600.0, 1000.0);
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p004 n005 t00 r00 s01 m01 e01 c00 q002 k00 a00 g00 h0", "app_pointer told of the move and the lift inside, as before; no event");
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = app_package_remove(id, false);
    let _ = std::fs::remove_dir_all(root);
}

/// What a flood of input makes a module do between two screen updates (KIT.md, How a pass follows input): an input
/// event makes at most three events for `kit_event` (a lift past the slop whose moves were not seen: DRAG_START,
/// DRAG_MOVE and DRAG_END), whatever the contact was, and a tick at most one more (a PRESS or a DRAG_MOVE); the main
/// loop's batch ends at INPUT_BATCH_MAX events. In an app, the review's case: a batch of downs and lifts past the slop.
/// (A keyboard's going calls nothing itself, and each let-go it owes is an input event of its own:
/// one_device_holding_many_keys_never_pushes_out_anothers_and_each_let_go_is_an_input_event.)
#[test]
fn an_input_event_makes_at_most_three_events_and_a_tick_one_more() {
    // the recogniser in each of its states, given each kind of sample
    let states: [(&str, fn() -> KitPointer); 6] = [
        ("up", KitPointer::default),
        ("down", || { let mut p = KitPointer::default(); p.down(0, 0, 0, -1, 0, slop(), false); p }),
        ("pressed", || { let mut p = KitPointer::default(); p.down(0, 0, 0, -1, 0, slop(), false); p.tick(HOLD_MS); p }),
        ("dragging", || { let mut p = KitPointer::default(); p.down(0, 0, 0, -1, 0, slop(), false); p.moved(200, 0, false); p }),
        ("dragging, its samples handed over", || { let mut p = KitPointer::default(); p.down(0, 0, 0, -1, 0, slop(), false); p.moved(200, 0, false); p.take_moves(); p }),
        ("cancelled", || { let mut p = KitPointer::default(); p.down(0, 0, 0, -1, 0, slop(), true); p }),
    ];
    let samples: [(&str, fn(&mut KitPointer) -> usize); 8] = [
        ("a down", |p| p.down(500, 500, 0, -1, 0, slop(), false).len()),
        ("a palm's down", |p| p.down(500, 500, 0, -1, 0, slop(), true).len()),
        ("a move within the slop", |p| p.moved(1, 1, false).len()),
        ("a move past it", |p| p.moved(900, 900, false).len()),
        ("a palm's move", |p| p.moved(900, 900, true).len()),
        ("a lift within the slop", |p| p.up(1, 1, false).len()),
        ("a lift past it", |p| p.up(900, 900, false).len()),
        ("a cancel", |p| p.up(-10000, -10000, true).len()),
    ];
    let mut most = 0;
    for (state, make) in states {
        for (sample, give) in samples {
            let n = give(&mut make());
            assert!(n <= 3, "{sample} on a contact {state}: {n} events");
            most = most.max(n);
        }
        let mut p = make();
        let n = p.tick(HOLD_MS * 2).into_iter().count() + p.take_moves().into_iter().count();
        assert!(n <= 1, "a tick of a contact {state}: {n} events");
    }
    assert_eq!(most, 3, "a lift past the slop of a contact not yet a drag makes three");
    // an app given a batch of INPUT_BATCH_MAX events, each lift past the slop, and its tick
    let root = fresh_root("batch");
    let id = "test.ki.batch";
    let module = input(Host::App, true, Some(true)).bytes();
    app_package_install(&app_manifest(id, "Batch", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    let batch = grimoire::mainloop::INPUT_BATCH_MAX as i32;
    assert_eq!((batch, grimoire::mainloop::INPUT_BATCH_MS), (64, 8));
    for k in 0..batch / 2 {
        for (type_, x) in [(InType::TouchDown, 300.0), (InType::TouchUp, 900.0)] {
            assert!(grimoire::apphost::apphost_event(&mut a, &InEvent { type_, x, y: 1000.0 + k as f32, t_ms: now_ms(), ..Default::default() }));
        }
    }
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    let s = a.app_view.status().to_string();
    let events: i32 = ['t', 'r', 's', 'm', 'e'].iter().map(|&l| said(&s, l)).sum();
    assert_eq!((said(&s, 'n'), said(&s, 's'), said(&s, 'm'), said(&s, 'e'), events), (64, 32, 32, 32, 96), "{s}");
    assert!(events <= 3 * batch + 1, "{events} calls of kit_event for {batch} events and a tick");
    assert_eq!(said(&s, 'p'), 2, "one pass for the batch");
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = app_package_remove(id, false);
    let _ = std::fs::remove_dir_all(root);
}

/// A module that keeps what its last KEY event and its last `app_key` call said, each counted: its pass says `k` the
/// KEY events, `i` the last one's id, `m` its modifiers, `d` its down flag; `a` the app_key calls, `c` the last one's
/// code, `o` its modifiers, `w` its down flag.
fn key_probe() -> Kit {
    let r = |n: i32| R_AT + 4 * n;
    let fields: [(&str, usize, i32); 8] = [("k", 3, r(0)), ("i", 5, r(1)), ("m", 5, r(2)), ("d", 1, r(3)), ("a", 3, r(4)), ("c", 5, r(5)), ("o", 5, r(6)), ("w", 1, r(7))];
    let mut say = Vec::new();
    let mut template = String::new();
    for (letter, n, from) in fields {
        if !template.is_empty() {
            template.push(' ');
        }
        template.push_str(letter);
        let at = SAID_AT + template.len() as i32;
        template.push_str(&"0".repeat(n));
        say.extend(seq(&[load(from), digits_of(at, n)]));
    }
    let mut k = Kit::new(Host::App, seq(&[say, host_status(SAID_AT, template.len() as i32)]));
    k.data = vec![(SAID_AT as u32, template.into_bytes())];
    k.code.push(Vec::new()); // app_pointer
    k.code.push(seq(&[bump(r(4), i(1)), store(r(5), arg(0)), store(r(6), arg(1)), store(r(7), arg(2))])); // app_key
    k.event = Some(seq(&[
        when(seq(&[arg(0), i(EV_KEY), vec![EQ]]), seq(&[bump(r(0), i(1)), store(r(1), arg(1)), store(r(2), arg(2)), store(r(3), arg(3))])),
        i(1),
    ]));
    k
}

/// An App with an app of `module` open (no status bar), shortcuts on with `shortcuts` as shortcuts.ini.
fn app_open_with(root: &std::path::Path, id: &str, module: &[u8], shortcuts: &str) -> App {
    app_package_install(&app_manifest(id, "Keys", &[], false, module), module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    a.scr = ScreenId::Library;
    a.settings.shortcuts_enabled = true;
    let ini = root.join("shortcuts.ini");
    std::fs::write(&ini, shortcuts).unwrap();
    shortcuts_load_all(&mut a.shortcuts, ini.to_str().unwrap(), "/nonexistent/controller.ini");
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    a
}

fn app_done(mut a: App, id: &str) {
    grimoire::apphost::apphost_close(&mut a);
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = app_package_remove(id, false);
}

/// A key or a controller's button, pressed or let go, through the App's input (app::app_event), and the tick after.
fn press(a: &mut App, code: i32, mods: u32, pad: bool, down: bool) {
    let type_ = if down { InType::Key } else { InType::KeyUp };
    grimoire::app::app_event(a, &InEvent { type_, value: code, key_mods: mods, gamepad: pad, t_ms: now_ms(), ..Default::default() });
    grimoire::apphost::apphost_tick(a, now_ms());
}

/// While an app is open, a key pressed and let go reaches it twice, through `app_key` and a KEY event: with its code
/// (the KEY's id), its modifiers (`a`) and 1 pressed, 0 let go (`b`). While the Kindle sleeps no key and no release
/// reaches it.
#[test]
fn an_open_apps_keys_reach_it_pressed_and_let_go_with_their_code_and_modifiers_and_none_while_asleep() {
    let root = fresh_root("keys");
    let id = "test.ki.keys";
    let mut a = app_open_with(&root, id, &key_probe().bytes(), "key.Escape=back\n");
    assert_eq!(a.app_view.status(), "k000 i00000 m00000 d0 a000 c00000 o00000 w0");
    press(&mut a, 30, KEYMOD_SHIFT as u32, false, true);
    assert_eq!(a.app_view.status(), "k001 i00030 m00002 d1 a001 c00030 o00002 w1", "Shift+A pressed");
    press(&mut a, 30, KEYMOD_SHIFT as u32, false, false);
    assert_eq!(a.app_view.status(), "k002 i00030 m00002 d0 a002 c00030 o00002 w0", "and let go");
    a.asleep = true;
    press(&mut a, 31, 0, false, true);
    press(&mut a, 31, 0, false, false);
    a.asleep = false;
    grimoire::apphost::apphost_draw(&mut a);
    assert_eq!(a.app_view.status(), "k002 i00030 m00002 d0 a002 c00030 o00002 w0", "nothing while asleep");
    assert!(a.app_view.open);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// #586: a key's own time (InEvent.k_ms: the kernel's on the Kindle, the OS's on a computer) reaches the app as its
/// KEY event's `c`, pressed and let go; a key with none says 0.
#[test]
fn a_keys_own_time_reaches_the_app_in_its_key_event() {
    let root = fresh_root("keytime");
    let id = "test.ki.keytime";
    let r = |n: i32| R_AT + 4 * n;
    // (its pass says `k` the KEY events and `t` the last one's c)
    let template = "k000 t00000";
    let say = seq(&[load(r(0)), digits_of(SAID_AT + 1, 3), load(r(1)), digits_of(SAID_AT + 6, 5)]);
    let mut k = Kit::new(Host::App, seq(&[say, host_status(SAID_AT, template.len() as i32)]));
    k.data = vec![(SAID_AT as u32, template.as_bytes().to_vec())];
    k.code.push(Vec::new()); // app_pointer
    k.code.push(Vec::new()); // app_key
    k.event = Some(seq(&[when(seq(&[arg(0), i(EV_KEY), vec![EQ]]), seq(&[bump(r(0), i(1)), store(r(1), arg(4))])), i(1)]));
    let mut a = app_open_with(&root, id, &k.bytes(), "key.Escape=back\n");
    for (down, k_ms) in [(true, 12_345u32), (false, 12_399)] {
        let type_ = if down { InType::Key } else { InType::KeyUp };
        grimoire::app::app_event(&mut a, &InEvent { type_, value: 30, t_ms: now_ms(), k_ms, ..Default::default() });
        grimoire::apphost::apphost_tick(&mut a, now_ms());
    }
    assert_eq!(a.app_view.status(), "k002 t12399", "pressed at 12,345 and let go at 12,399");
    press(&mut a, 30, 0, false, true);
    assert_eq!(a.app_view.status(), "k003 t00000", "a key with no time of its own: 0");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// An App with an app of `module` open whose manifest gives it the keys bound to `back` (`spec.back_key: app`, #516),
/// shortcuts on with `shortcuts` as shortcuts.ini.
fn app_open_back_key(root: &std::path::Path, id: &str, module: &[u8], shortcuts: &str) -> App {
    let m = app_manifest(id, "Keys", &[], false, module).replace("  status_bar: false\n", "  status_bar: false\n  back_key: app\n");
    assert!(m.contains("back_key: app"));
    app_package_install(&m, module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    a.scr = ScreenId::Library;
    a.settings.shortcuts_enabled = true;
    let ini = root.join("shortcuts.ini");
    std::fs::write(&ini, shortcuts).unwrap();
    shortcuts_load_all(&mut a.shortcuts, ini.to_str().unwrap(), "/nonexistent/controller.ini");
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    a
}

/// An app whose manifest says `spec.back_key: app` gets the key bound to `back` (Esc, code 1) as a key of its own,
/// pressed and let go, and a controller's button bound to `back` too, with its own code; it stays open. A key bound
/// to `home` still leaves it, and so does the two-finger swipe (#516).
#[test]
fn an_app_that_asks_for_the_back_key_gets_it_and_home_and_the_swipe_still_leave() {
    let root = fresh_root("backkey");
    let id = "test.ki.backkey";
    let keys = "key.Escape=back\nkey.h=home\npad.305=back\n";
    let mut a = app_open_back_key(&root, id, &key_probe().bytes(), keys);
    assert!(grimoire::apphost::apphost_back_key(&a));
    press(&mut a, 1, 0, false, true);
    assert!(a.app_view.open, "Esc is the app's");
    assert_eq!(a.app_view.status(), "k001 i00001 m00000 d1 a001 c00001 o00000 w1", "Esc pressed: app_key and KEY, code 1");
    press(&mut a, 1, 0, false, false);
    assert_eq!(a.app_view.status(), "k002 i00001 m00000 d0 a002 c00001 o00000 w0", "and let go");
    press(&mut a, 305, 0, true, true);
    assert!(a.app_view.open, "a button bound to back is the app's");
    assert_eq!(a.app_view.status(), "k003 i00305 m00000 d1 a003 c00305 o00000 w1");
    press(&mut a, 35, 0, false, true);
    assert!(!a.app_view.open, "a key bound to home leaves it");
    app_done(a, id);
    // the two-finger swipe up from the bottom to the middle
    let mut a = app_open_back_key(&root, id, &key_probe().bytes(), keys);
    assert!(grimoire::apphost::apphost_event(&mut a, &InEvent { type_: InType::Gesture, value: grimoire::touchgest::G_2_UP, x: 930.0, y: 2300.0, x2: 930.0, y2: 1200.0, ..Default::default() }));
    assert!(!a.app_view.open, "the swipe leaves it");
    app_done(a, id);
    // without the field, Esc leaves as before
    let mut a = app_open_with(&root, id, &key_probe().bytes(), keys);
    assert!(!grimoire::apphost::apphost_back_key(&a));
    press(&mut a, 1, 0, false, true);
    assert!(!a.app_view.open, "Esc leaves an app that did not ask for it");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The kit's metric BACK_KEY (51) is 1 in an app whose manifest says `spec.back_key: app`, 0 in one that does not
/// (#516). The probe says the metric plus one in its status line.
#[test]
fn the_back_key_metric_says_whether_the_back_key_is_the_apps() {
    let root = fresh_root("backkeymetric");
    let probe = || {
        let mut k = Kit::new(Host::App, seq(&[i(grimoire::apphost::M_BACK_KEY), invoke("metric"), i(1), vec![ADD], digits_of(SAID_AT + 1, 1), host_status(SAID_AT, 2)]));
        k.data = vec![(SAID_AT as u32, b"b0".to_vec())];
        k
    };
    let id = "test.ki.backkeymetric";
    let a = app_open_back_key(&root, id, &probe().bytes(), "");
    assert_eq!(a.app_view.status(), "b2", "asked for: 1");
    app_done(a, id);
    let a = app_open_with(&root, id, &probe().bytes(), "");
    assert_eq!(a.app_view.status(), "b1", "not asked for: 0");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A controller's buttons reach an open app as keys (`app_key` and KEY, with the button's code), and one leaves the
/// app when the controller's bindings bind it to `back`, looked up among the controller's bindings, not the keys'.
#[test]
fn a_controllers_buttons_reach_an_open_app_and_one_bound_to_back_leaves_it() {
    let root = fresh_root("pad");
    let id = "test.ki.pad";
    // (a key with the code of the controller's button is bound to nothing; the button is bound to back)
    let mut a = app_open_with(&root, id, &key_probe().bytes(), "key.Escape=back\npad.305=back\npad.304=undo\n");
    press(&mut a, 304, 0, true, true);
    press(&mut a, 304, 0, true, false);
    assert_eq!(a.app_view.status(), "k002 i00304 m00000 d0 a002 c00304 o00000 w0", "a button bound to undo is the app's");
    press(&mut a, 305, 0, true, true);
    assert!(!a.app_view.open, "a button bound to back leaves the app");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A modifier key alone, pressed and let go, reaches an open app as its own key (#495): KEY 42 for the left Shift
/// (and `app_key`), its press with Shift's bit, its let-go with none; the right Ctrl as 97. No shortcut acts on one,
/// not even one bound to `back` or `home`; and Shift with a letter is still the letter with Shift's bit.
#[test]
fn a_modifier_alone_reaches_an_open_app_as_its_key_pressed_and_let_go_and_leaves_it_never() {
    let root = fresh_root("modkeys");
    let id = "test.ki.modkeys";
    let shift = KEYMOD_SHIFT as u32;
    let ini = "key.Escape=back\nkey.Shift+code42=back\nkey.code42=home\nkey.Ctrl+code97=back\n";
    let mut a = app_open_with(&root, id, &key_probe().bytes(), ini);
    press(&mut a, 42, shift, false, true);
    assert_eq!(a.app_view.status(), "k001 i00042 m00002 d1 a001 c00042 o00002 w1", "Shift pressed alone");
    assert!(a.app_view.open, "bound to back or home, it is the app's all the same");
    press(&mut a, 42, 0, false, false);
    assert_eq!(a.app_view.status(), "k002 i00042 m00000 d0 a002 c00042 o00000 w0", "and let go");
    press(&mut a, 97, KEYMOD_CTRL as u32, false, true);
    assert_eq!(a.app_view.status(), "k003 i00097 m00001 d1 a003 c00097 o00001 w1", "the right Ctrl");
    press(&mut a, 97, 0, false, false);
    assert!(a.app_view.open);
    // Shift+A: Shift's press, then A with Shift's bit (the letter as before), then their let-gos
    press(&mut a, 42, shift, false, true);
    press(&mut a, 30, shift, false, true);
    assert_eq!(a.app_view.status(), "k006 i00030 m00002 d1 a006 c00030 o00002 w1", "A with Shift's bit");
    press(&mut a, 30, shift, false, false);
    press(&mut a, 42, 0, false, false);
    assert_eq!(a.app_view.status(), "k008 i00042 m00000 d0 a008 c00042 o00000 w0");
    // while the Kindle sleeps none reaches it, as no key does
    a.asleep = true;
    press(&mut a, 42, shift, false, true);
    press(&mut a, 42, 0, false, false);
    a.asleep = false;
    grimoire::apphost::apphost_draw(&mut a);
    assert_eq!(a.app_view.status(), "k008 i00042 m00000 d0 a008 c00042 o00000 w0", "nothing while asleep");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// With no app open a modifier alone is nothing to Grimoire's screens (#495): no shortcut is looked up for it, even
/// one bound to it, and Shift with a letter is the letter with Shift's bit, one key, as before.
#[test]
fn grimoires_own_screens_take_no_event_for_a_modifier_alone() {
    let root = fresh_root("modscreens");
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    a.scr = ScreenId::Library;
    a.settings.shortcuts_enabled = true;
    let ini = root.join("shortcuts.ini");
    std::fs::write(&ini, "key.Shift+code42=settings\nkey.code42=settings\nkey.Ctrl+code29=settings\n").unwrap();
    shortcuts_load_all(&mut a.shortcuts, ini.to_str().unwrap(), "/nonexistent/controller.ini");
    let shift = KEYMOD_SHIFT as u32;
    for (code, mods) in [(42, shift), (54, shift), (29, KEYMOD_CTRL as u32), (56, KEYMOD_ALT as u32), (125, KEYMOD_META as u32)] {
        press(&mut a, code, mods, false, true);
        press(&mut a, code, 0, false, false);
        assert_eq!(a.last_shortcut_code, 0, "no shortcut looked up for {code}");
    }
    press(&mut a, 42, shift, false, true);
    press(&mut a, 30, shift, false, true);
    assert_eq!((a.last_shortcut_code, a.last_shortcut_mods), (30, KEYMOD_SHIFT), "Shift+A is A with Shift's bit");
    press(&mut a, 30, shift, false, false);
    press(&mut a, 42, 0, false, false);
    assert_eq!((a.last_shortcut_code, a.last_shortcut_mods), (30, KEYMOD_SHIFT), "and their let-gos are no keys");
    grimoire::library::library_free(&mut a);
    canvas_free(&mut a.screen);
    let _ = std::fs::remove_dir_all(root);
}

/// A probe of let-gos: its `kit_event` counts the KEYs let go (`u`), adds up their codes (`s`) and keeps the last
/// one's (`l`); its `app_key` counts and adds up its own let-gos (`v`, `t`). Presses count nothing.
fn let_go_probe() -> Kit {
    let r = |n: i32| R_AT + 4 * n;
    let fields: [(&str, usize, i32); 5] = [("u", 3, r(0)), ("s", 5, r(1)), ("l", 5, r(2)), ("v", 3, r(3)), ("t", 5, r(4))];
    let mut say = Vec::new();
    let mut template = String::new();
    for (letter, n, from) in fields {
        if !template.is_empty() {
            template.push(' ');
        }
        template.push_str(letter);
        let at = SAID_AT + template.len() as i32;
        template.push_str(&"0".repeat(n));
        say.extend(seq(&[load(from), digits_of(at, n)]));
    }
    let mut k = Kit::new(Host::App, seq(&[say, host_status(SAID_AT, template.len() as i32)]));
    k.data = vec![(SAID_AT as u32, template.into_bytes())];
    k.code.push(Vec::new()); // app_pointer
    k.code.push(when(seq(&[arg(2), i(0), vec![EQ]]), seq(&[bump(r(3), i(1)), bump(r(4), arg(0))]))); // app_key
    let up = seq(&[bump(r(0), i(1)), bump(r(1), arg(1)), store(r(2), arg(1))]);
    k.event = Some(seq(&[when(seq(&[arg(0), i(EV_KEY), vec![EQ]]), when(seq(&[arg(3), i(0), vec![EQ]]), up)), i(1)]));
    k
}

/// A key or button of the device `name` (its numbers 0x05ac and the name's length, no connection number), pressed or
/// let go, through the App's input, and the tick after.
fn press_from(a: &mut App, name: &str, code: i32, pad: bool, down: bool) {
    press_at(a, name, 0, code, pad, down);
}

/// The same, of the device's connection `attach` (InEvent::hid_attach).
fn press_at(a: &mut App, name: &str, attach: u32, code: i32, pad: bool, down: bool) {
    let type_ = if down { InType::Key } else { InType::KeyUp };
    let mut ev = InEvent { type_, value: code, gamepad: pad, t_ms: now_ms(), hid_vendor: 0x05ac, hid_product: name.len() as u16, hid_attach: attach, ..Default::default() };
    ev.hid_name.set(name);
    grimoire::app::app_event(a, &ev);
    grimoire::apphost::apphost_tick(a, now_ms());
}

/// The device `name` goes (as press_from names it): its IN_HID_DETACH through the App's input, then the let-gos the app
/// is owed, as the main loop hands them over (apphost_let_go_next), and the tick after.
fn gone(a: &mut App, name: &str, pad: bool) {
    gone_at(a, name, 0, pad);
}

/// The same, of the device's connection `attach`; how many let-gos the main loop handed over.
fn gone_at(a: &mut App, name: &str, attach: u32, pad: bool) -> usize {
    let mut ev = InEvent { type_: InType::HidDetach, gamepad: pad, t_ms: now_ms(), hid_vendor: 0x05ac, hid_product: name.len() as u16, hid_attach: attach, ..Default::default() };
    ev.hid_name.set(name);
    grimoire::app::app_event(a, &ev);
    let mut n = 0;
    while grimoire::apphost::apphost_let_go_next(a) {
        n += 1;
    }
    grimoire::apphost::apphost_tick(a, now_ms());
    n
}

/// A keyboard or controller that goes while keys or buttons of it are held lets each of them go in the open app
/// (#495): one let-go each, `app_key` and KEY, the one pressed last last; none for a key of another device, one let go
/// already, or one of no device; and while the Kindle sleeps none, then each at the wake, before anything else.
#[test]
fn a_device_that_goes_lets_go_of_each_key_it_held_in_an_open_app() {
    let root = fresh_root("modgone");
    let id = "test.ki.modgone";
    let mut a = app_open_with(&root, id, &let_go_probe().bytes(), "key.Escape=back\n");
    assert_eq!(a.app_view.status(), "u000 s00000 l00000 v000 t00000");
    // two keys held on the keyboard, a button on the controller, a key of the script's own keyboard (no device)
    press_from(&mut a, "Keyboard", 30, false, true);
    press_from(&mut a, "Keyboard", 31, false, true);
    press_from(&mut a, "Pad", 304, true, true);
    press(&mut a, 32, 0, false, true);
    // and one pressed and let go on the keyboard: let go once
    press_from(&mut a, "Keyboard", 44, false, true);
    press_from(&mut a, "Keyboard", 44, false, false);
    assert_eq!(a.app_view.status(), "u001 s00044 l00044 v001 t00044");
    gone(&mut a, "Keyboard", false);
    assert_eq!(a.app_view.status(), "u003 s00105 l00031 v003 t00105", "two let-gos, 30 and 31, in their order");
    gone(&mut a, "Keyboard", false);
    assert_eq!(a.app_view.status(), "u003 s00105 l00031 v003 t00105", "nothing more for it");
    // a device of the same name with other numbers is another device: the controller's button stays held
    let mut other = InEvent { type_: InType::HidDetach, gamepad: true, t_ms: now_ms(), hid_vendor: 0x2dc8, hid_product: 3, ..Default::default() };
    other.hid_name.set("Pad");
    grimoire::app::app_event(&mut a, &other);
    assert_eq!(a.app_view.status(), "u003 s00105 l00031 v003 t00105");
    gone(&mut a, "Pad", true);
    assert_eq!(a.app_view.status(), "u004 s00409 l00304 v004 t00409", "the controller's button");
    // a modifier held on a keyboard that goes is let go as any key
    press_from(&mut a, "Keyboard", 42, false, true);
    gone(&mut a, "Keyboard", false);
    assert_eq!(a.app_view.status(), "u005 s00451 l00042 v005 t00451", "Shift");
    // while the Kindle sleeps: nothing, the let-go waits for the wake; then it comes before anything the main loop
    // reads, and once
    press_from(&mut a, "Keyboard", 30, false, true);
    a.asleep = true;
    gone(&mut a, "Keyboard", false);
    assert!(!grimoire::apphost::apphost_let_go_owed(&a), "none handed over while asleep");
    assert_eq!(a.app_view.status(), "u005 s00451 l00042 v005 t00451", "none while asleep");
    a.asleep = false;
    assert!(grimoire::apphost::apphost_let_go_owed(&a), "owed at the wake");
    assert!(grimoire::apphost::apphost_let_go_next(&mut a));
    assert!(!grimoire::apphost::apphost_let_go_next(&mut a), "one let-go for it");
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "u006 s00481 l00030 v006 t00481", "A, at the wake");
    gone(&mut a, "Keyboard", false);
    assert_eq!(a.app_view.status(), "u006 s00481 l00030 v006 t00481", "nothing more");
    // the script's own keyboard's key is still held: its let-go comes as any
    press(&mut a, 32, 0, false, false);
    assert_eq!(a.app_view.status(), "u007 s00513 l00032 v007 t00513");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// Two devices of one name and numbers are two devices when their connections are numbered (InEvent::hid_attach, as
/// the Kindle's and the runner's are): when one goes only its own buttons are let go in the open app, and the other's
/// real let-go later is the only one of its button (#495).
#[test]
fn of_two_devices_alike_only_the_one_that_goes_lets_go_of_its_own() {
    let root = fresh_root("modtwins");
    let id = "test.ki.modtwins";
    let mut a = app_open_with(&root, id, &let_go_probe().bytes(), "key.Escape=back\n");
    press_at(&mut a, "Pad", 1, 304, true, true);
    press_at(&mut a, "Pad", 2, 305, true, true);
    assert_eq!(gone_at(&mut a, "Pad", 1, true), 1);
    assert_eq!(a.app_view.status(), "u001 s00304 l00304 v001 t00304", "the first one's button alone");
    press_at(&mut a, "Pad", 2, 305, true, false);
    assert_eq!(a.app_view.status(), "u002 s00609 l00305 v002 t00609", "the second one's, let go on it");
    assert_eq!(gone_at(&mut a, "Pad", 2, true), 0);
    assert_eq!(a.app_view.status(), "u002 s00609 l00305 v002 t00609", "and never again");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The held keys an app is owed let-gos for are kept per device (#495): a keyboard holding more than
/// APP_HELD_PER_DEVICE forgets its own oldest, never a controller's buttons, and each device's going lets go of what
/// is kept of it. A detach calls the module for nothing itself: each let-go is an input event of its own
/// (apphost_let_go_next), one KEY and one `app_key` each, as KIT.md's bound for an input event says.
#[test]
fn one_device_holding_many_keys_never_pushes_out_anothers_and_each_let_go_is_an_input_event() {
    use grimoire::apphost::{apphost_let_go_next, APP_HELD_PER_DEVICE};
    assert_eq!(APP_HELD_PER_DEVICE, 32);
    let root = fresh_root("modmany");
    let id = "test.ki.modmany";
    let mut a = app_open_with(&root, id, &let_go_probe().bytes(), "key.Escape=back\n");
    for code in 304..=319 {
        press_at(&mut a, "Pad", 1, code, true, true);
    }
    for code in 2..=40 {
        press_at(&mut a, "Keyboard", 2, code, false, true);
    }
    // the keyboard goes: its detach alone calls nothing
    let mut ev = InEvent { type_: InType::HidDetach, t_ms: now_ms(), hid_vendor: 0x05ac, hid_product: 8, hid_attach: 2, ..Default::default() };
    ev.hid_name.set("Keyboard");
    grimoire::app::app_event(&mut a, &ev);
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "u000 s00000 l00000 v000 t00000", "the detach event itself calls no export");
    // then one let-go at a time: one KEY and one app_key each, for its newest 32 keys (9 to 40) in their order
    let mut n = 0;
    while apphost_let_go_next(&mut a) {
        n += 1;
        grimoire::apphost::apphost_tick(&mut a, now_ms());
        let s = a.app_view.status().to_string();
        assert_eq!((said(&s, 'u'), said(&s, 'v'), said(&s, 'l')), (n, n, 8 + n), "let-go {n}: {s}");
    }
    assert_eq!(n, 32);
    assert_eq!(a.app_view.status(), "u032 s00784 l00040 v032 t00784");
    // the controller's sixteen buttons were kept: its going lets each go
    assert_eq!(gone_at(&mut a, "Pad", 1, true), 16);
    assert_eq!(a.app_view.status(), "u048 s05768 l00319 v048 t05768");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A modifier's let-go reaches an open app only when the app was told of its press (#495): Shift held before the app
/// opened, or pressed while the Kindle slept, is let go unseen; one pressed in the app is let go as before.
#[test]
fn a_modifier_let_go_whose_press_the_app_never_saw_reaches_it_never() {
    let root = fresh_root("modunseen");
    let id = "test.ki.modunseen";
    let shift = KEYMOD_SHIFT as u32;
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    a.scr = ScreenId::Library;
    a.settings.shortcuts_enabled = true;
    let module = key_probe().bytes();
    app_package_install(&app_manifest(id, "Keys", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    // Shift pressed in the Library, the app opened, A pressed and let go with Shift's bit, then Shift let go
    press(&mut a, 42, shift, false, true);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    press(&mut a, 30, shift, false, true);
    press(&mut a, 30, shift, false, false);
    assert_eq!(a.app_view.status(), "k002 i00030 m00002 d0 a002 c00030 o00002 w0");
    press(&mut a, 42, 0, false, false);
    assert_eq!(a.app_view.status(), "k002 i00030 m00002 d0 a002 c00030 o00002 w0", "Shift's let-go, its press unseen");
    // pressed while asleep, let go awake: unseen too
    a.asleep = true;
    press(&mut a, 54, shift, false, true);
    a.asleep = false;
    press(&mut a, 54, 0, false, false);
    assert_eq!(a.app_view.status(), "k002 i00030 m00002 d0 a002 c00030 o00002 w0", "the right Shift's");
    // pressed in the app: both
    press(&mut a, 42, shift, false, true);
    press(&mut a, 42, 0, false, false);
    assert_eq!(a.app_view.status(), "k004 i00042 m00000 d0 a004 c00042 o00000 w0");
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A SETTINGS event owes a drawing pass only when `kit_event` says the picture changed: in an app and in a frame, a
/// module that answers SETTINGS with 0 is told and not drawn for it.
#[test]
fn a_settings_event_owes_a_pass_only_when_the_module_says_its_picture_changed() {
    let root = fresh_root("settings0");
    // an app: Quiet's kit_event answers a TAP alone
    let id = "test.ki.settings0";
    let module = input(Host::App, false, Some(false)).bytes();
    let m = format!("{}{INPUT_SETTINGS}", app_manifest(id, "Settings", &[], false, &module));
    app_package_install(&m, &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    assert_eq!(app_settings_save(id, &[("mode".to_string(), "false".to_string())]), 0);
    a.app_view.reload_settings();
    grimoire::apphost::apphost_tick(&mut a, now_ms());
    assert_eq!(a.app_view.status(), "p001 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0", "told, and not drawn for it");
    grimoire::apphost::apphost_draw(&mut a);
    assert_eq!(a.app_view.status(), "p002 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g01 h0", "the SETTINGS event came");
    app_done(a, id);
    // a frame: Quiet widget owes nothing, Input widget a pass
    for (wid, events, owes) in [("test.ki.settings0w", false, false), ("test.ki.settings1w", true, true)] {
        let module = input(Host::Widget, true, Some(events)).bytes();
        let m = format!("{}{INPUT_SETTINGS}", widget_manifest(wid, "Settings", &WIDGET_BOTH, 400, 300, &module));
        widget_package_install(&m, &module, "", SCREEN.0, SCREEN.1).unwrap();
        widget_catalog_invalidate();
        let mut host = grimoire::widgets::WidgetHost::new();
        host.frames.push(grimoire::widgets::WidgetFrame::new(grimoire::widgets::widget_def(wid).unwrap()));
        host.frames[0].ensure_runtime();
        assert!(host.frames[0].runtime.is_some());
        host.reload_settings(wid);
        assert_eq!(host.frames[0].input.owed(), owes, "{wid}");
        widget_package_remove(wid, false).unwrap();
    }
    let _ = std::fs::remove_dir_all(root);
}

/// An app's pass that input owes waits while the panel's last fast refresh is still showing: a press's PRESS is told
/// at once, its pass comes once the refresh has ended; a drag's turn waits likewise.
#[cfg(feature = "sim")]
#[test]
fn an_apps_input_pass_waits_while_the_last_fast_refresh_shows() {
    let root = fresh_root("fastbusy");
    let id = "test.ki.fastbusy";
    let module = input(Host::App, true, Some(true)).bytes();
    app_package_install(&app_manifest(id, "Busy", &[], false, &module), &module, None, "", SCREEN.0, SCREEN.1).unwrap();
    let mut a = App { w: SCREEN.0, h: SCREEN.1, dpi: 300.0, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    sim_clock_set(Some(100_000));
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    let at = |a: &mut App, t: u32| {
        sim_clock_set(Some(t));
        grimoire::apphost::apphost_tick(a, t);
    };
    assert!(grimoire::apphost::apphost_event(&mut a, &InEvent { type_: InType::TouchDown, x: 600.0, y: 1000.0, t_ms: now_ms(), ..Default::default() }));
    sim_fast_busy_set(true);
    at(&mut a, 100_000 + HOLD_MS);
    at(&mut a, 100_000 + HOLD_MS + 200);
    assert_eq!(a.app_view.status(), "p001 n000 t00 r00 s00 m00 e00 c00 q000 k00 a00 g00 h0", "no pass while the fast refresh shows");
    sim_fast_busy_set(false);
    at(&mut a, 100_000 + HOLD_MS + 300);
    assert_eq!(a.app_view.status(), "p002 n001 t00 r01 s00 m00 e00 c00 q000 k00 a00 g00 h0", "the PRESS's pass once it has ended");
    sim_fast_busy_set(false);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The refresh each tick of an app sends, if any: the part of the screen and the mode (the clock set to `t` first).
#[cfg(feature = "sim")]
fn asked_tick(a: &mut App, t: u32) -> Option<(Rect, RefreshMode)> {
    sim_clock_set(Some(t));
    a.dirty = RECT_EMPTY;
    grimoire::apphost::apphost_tick(a, t);
    (!rect_is_empty(a.dirty)).then_some((a.dirty, a.dirty_mode))
}

/// An App with the app `id` of `module` open (no status bar), launched at `t` by the app's clock.
#[cfg(feature = "sim")]
fn asked_open(id: &str, module: &[u8], t: u32) -> App {
    asked_open_as(id, &app_manifest(id, "Asked", &[], false, module), module, t)
}

/// asked_open with the manifest given.
#[cfg(feature = "sim")]
fn asked_open_as(id: &str, manifest: &str, module: &[u8], t: u32) -> App {
    asked_open_on(SCREEN, id, manifest, module, t)
}

/// asked_open_as, on a screen of `size`.
#[cfg(feature = "sim")]
fn asked_open_on(size: (i32, i32), id: &str, manifest: &str, module: &[u8], t: u32) -> App {
    app_package_install(manifest, module, None, "", size.0, size.1).unwrap();
    let mut a = App { w: size.0, h: size.1, dpi: 300.0, input_drained: true, ..Default::default() };
    assert_eq!(canvas_init(&mut a.screen, a.w, a.h), 0);
    grimoire::library::library_init(&mut a);
    sim_clock_set(Some(t));
    assert!(grimoire::apphost::apphost_launch(&mut a, id));
    a
}

/// The square of `changing_square` in an app without the status bar: 200 px a side about 200, 200 of the body.
const ASKED_SQUARE: Rect = Rect { x: 100, y: 100, w: 200, h: 200 };

/// A pass an app asks for (`request_redraw`) refreshes only the part of the screen it changed, nothing when it changed
/// nothing. After a rest (nothing owed a clean, and no requested pass that refreshed something and no fast refresh
/// within the pause: 150 ms with the pen away, editor.rs SETTLE_LEFT_MS; 1.5 s with it near, SETTLE_NEAR_MS) as the UI
/// is, at full depth, owing nothing; back to back fast, and what those covered is owed one Clean refresh the pause
/// after the last, so passes back to back are cleaned once, after the last.
#[cfg(feature = "sim")]
#[test]
fn a_pass_an_app_asks_for_is_refreshed_at_full_depth_after_a_rest_and_fast_back_to_back_then_cleaned_once() {
    let root = fresh_root("asked");
    let (ui, fast, clean) = (Some((ASKED_SQUARE, RefreshMode::Ui)), Some((ASKED_SQUARE, RefreshMode::Fast)), Some((ASKED_SQUARE, RefreshMode::Clean)));
    // A square of 160 and 96 by turns, a pass asked 100 ms after each of the first three: four passes in all.
    let id = "test.ki.asked";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(4)).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_099), None, "no pass before its time");
    assert_eq!(asked_tick(&mut a, 10_100), ui, "the first after the launch: a rest, so the square at full depth");
    assert_eq!(asked_tick(&mut a, 10_200), fast, "100 ms after a pass asked for: back to back, fast");
    assert_eq!(asked_tick(&mut a, 10_300), fast);
    assert!(a.app_view.status().starts_with("p004 "), "{}", a.app_view.status());
    assert_eq!(asked_tick(&mut a, 10_350), None, "no clean 150 ms after the first fast pass: the next one refreshed fast and stamped it again");
    assert_eq!(asked_tick(&mut a, 10_449), None, "no clean before the pause has passed since the last pass");
    assert_eq!(asked_tick(&mut a, 10_450), clean, "one clean of all the fast passes covered");
    assert_eq!(asked_tick(&mut a, 11_450), None, "and nothing more: the app asked for no other pass");
    app_done(a, id);
    // A pass a second: each after a rest with the pen away, at full depth, nothing to clean. With the pen near the
    // pause is 1.5 s, so a pass a second is back to back: fast, and the clean waits until the passes are the pause
    // apart; once the pen has left, the clean comes 150 ms after the last pass, and the next pass is after a rest.
    let id = "test.ki.asked.second";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 1000, None).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 11_000), ui);
    assert_eq!(asked_tick(&mut a, 11_500), None, "no clean: nothing was refreshed fast");
    assert_eq!(asked_tick(&mut a, 12_000), ui);
    grimoire::status::status_pen(&InEvent { type_: InType::PenHover, x: 900.0, y: 1200.0, ..Default::default() });
    assert_eq!(asked_tick(&mut a, 13_000), fast, "the pen near: a second after the last pass is within the pause");
    assert_eq!(asked_tick(&mut a, 14_000), fast);
    assert_eq!(asked_tick(&mut a, 14_999), None, "no clean with the pen near: the next pass comes first");
    assert_eq!(asked_tick(&mut a, 15_000), fast);
    grimoire::status::status_pen(&InEvent { type_: InType::PenLeave, ..Default::default() });
    assert_eq!(asked_tick(&mut a, 15_149), None);
    assert_eq!(asked_tick(&mut a, 15_150), clean, "the pen gone: the clean 150 ms after the last pass");
    assert_eq!(asked_tick(&mut a, 16_000), ui, "and the next pass is after a rest again");
    assert!(a.app_view.status().starts_with("p007 "), "{}", a.app_view.status());
    app_done(a, id);
    // A square that stays as it was, a pass asked 100 ms after each: each pass is drawn, and nothing is refreshed.
    let id = "test.ki.asked.same";
    let mut a = asked_open(id, &input_square(Host::App, 200, 128, Some(100)).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_100), None, "a pass that changed nothing refreshes nothing");
    assert_eq!(asked_tick(&mut a, 10_200), None);
    assert_eq!(asked_tick(&mut a, 10_500), None, "and owes no clean");
    assert!(a.app_view.status().starts_with("p004 "), "{}", a.app_view.status());
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The code that leaves a square's gray from what `count` leaves: white (255) when it is odd, black when it is even.
#[cfg(feature = "sim")]
fn black_or_white(count: Vec<u8>) -> Vec<u8> {
    seq(&[count, i(1), vec![AND], i(255), vec![MUL]])
}

/// asked_tick, and whether what the pass left to flush is quick (App::dirty_quick).
#[cfg(feature = "sim")]
fn quick_tick(a: &mut App, t: u32) -> Option<(Rect, RefreshMode, bool)> {
    a.dirty_quick = false;
    asked_tick(a, t).map(|(r, m)| (r, m, a.dirty_quick))
}

/// An app whose manifest sets `spec.quick_refresh` has each fast pass that is black and white where it changed, before
/// and after, left to flush quick (app_invalidate_quick, so its present says display_quick: the Kindle's A2, #599). A
/// pass at full depth, the clean, a fast pass with a gray where it changed, and any pass of an app that did not ask,
/// are refreshed as before.
#[cfg(feature = "sim")]
#[test]
fn a_fast_pass_black_and_white_where_it_changed_is_quick_when_the_app_asked() {
    let root = fresh_root("quick");
    let (ui, fast, clean) = (Some((ASKED_SQUARE, RefreshMode::Ui, false)), Some((ASKED_SQUARE, RefreshMode::Fast, false)), Some((ASKED_SQUARE, RefreshMode::Clean, false)));
    let quick = Some((ASKED_SQUARE, RefreshMode::Fast, true));
    let bw = square(Host::App, 200, black_or_white(load(value(V_PASSES))), Some((100, Some(4)))).bytes();
    let asking = |id: &str, module: &[u8]| app_manifest(id, "Quick", &[], false, module) + "  quick_refresh: true\n";
    // Black and white by turns (the launch's pass white on white, then black, white, black), asked for.
    let id = "test.ki.quick";
    let mut a = asked_open_as(id, &asking(id, &bw), &bw, 10_000);
    assert!(a.app_view.quick_refresh);
    assert_eq!(quick_tick(&mut a, 10_100), ui, "after a rest, at full depth: no quick one");
    assert_eq!(quick_tick(&mut a, 10_200), quick, "white where black was");
    assert_eq!(quick_tick(&mut a, 10_300), quick, "black where white was");
    assert_eq!(quick_tick(&mut a, 10_450), clean, "the clean of what they covered, as before");
    app_done(a, id);
    // Grays (160 and 96), asked for: fast as before.
    let id = "test.ki.quick.gray";
    let gray = changing_square(Host::App, 200, 100, Some(4)).bytes();
    let mut a = asked_open_as(id, &asking(id, &gray), &gray, 10_000);
    assert_eq!(quick_tick(&mut a, 10_100), ui);
    assert_eq!(quick_tick(&mut a, 10_200), fast, "a gray where it changed: no quick one");
    assert_eq!(quick_tick(&mut a, 10_300), fast);
    app_done(a, id);
    // Black and white, not asked for: fast as before.
    let id = "test.ki.quick.not";
    let mut a = asked_open(id, &bw, 10_000);
    assert!(!a.app_view.quick_refresh);
    assert_eq!(quick_tick(&mut a, 10_100), ui);
    assert_eq!(quick_tick(&mut a, 10_200), fast, "not asked for: no quick one");
    assert_eq!(quick_tick(&mut a, 10_300), fast);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// An app whose passes turn two squares far apart black and white by turns, with a still gray one between them and
/// another whose gray changes in the pass `gray_at` alone; it asks for a pass 100 ms after each while it has drawn
/// fewer than `until`.
#[cfg(feature = "sim")]
fn squares_about_a_caption(gray_at: i32, until: i32) -> Kit {
    let mut k = Kit::new(Host::App, Vec::new());
    k.imports.push(("grimoire", "request_redraw", "i", 'v'));
    let mut draw = bump(R_AT, i(1));
    let bw = || black_or_white(load(R_AT));
    draw.extend(seq(&[i(100), i(100), i(60), i(60), bw(), invoke("fill")]));
    draw.extend(call("fill", &[300, 300, 200, 200, 144]));
    // (its gray 200, and 90 in that one pass)
    let odd = seq(&[load(R_AT), i(gray_at), vec![EQ], i(-110), vec![MUL], i(200), vec![ADD]]);
    draw.extend(seq(&[i(600), i(300), i(50), i(50), odd, invoke("fill")]));
    draw.extend(seq(&[i(1000), i(900), i(60), i(60), bw(), invoke("fill")]));
    draw.extend(when(seq(&[load(R_AT), i(until), vec![LT_U]]), extra(&k, 0, &[100])));
    k.code[0] = draw;
    k
}

/// A gray that a pass did not change does not keep it from being quick, though it lies in the box of what it changed
/// (a caption between two moving pieces, #651); one that it did change does, in that pass and in the one that changes
/// it back.
#[cfg(feature = "sim")]
#[test]
fn a_gray_beside_what_a_fast_pass_changed_does_not_keep_it_from_being_quick() {
    let root = fresh_root("quickbeside");
    let both = Rect { x: 100, y: 100, w: 960, h: 860 };
    let of = |mode: RefreshMode, quick: bool| Some((both, mode, quick));
    let id = "test.ki.quick.beside";
    let module = squares_about_a_caption(5, 8).bytes();
    let manifest = app_manifest(id, "Quick", &[], false, &module) + "  quick_refresh: true\n";
    let mut a = asked_open_as(id, &manifest, &module, 10_000);
    assert_eq!(quick_tick(&mut a, 10_100), of(RefreshMode::Ui, false), "after a rest");
    assert_eq!(quick_tick(&mut a, 10_200), of(RefreshMode::Fast, true), "the grays between stay as they are");
    assert_eq!(a.screen.px[(400 * a.screen.stride + 400) as usize], 144, "and are there");
    assert_eq!(quick_tick(&mut a, 10_300), of(RefreshMode::Fast, true));
    assert_eq!(quick_tick(&mut a, 10_400), of(RefreshMode::Fast, false), "a gray that changes");
    assert_eq!(quick_tick(&mut a, 10_500), of(RefreshMode::Fast, false), "and changes back");
    assert_eq!(quick_tick(&mut a, 10_600), of(RefreshMode::Fast, true));
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The square of ASKED_SQUARE black or white by `count`, a number the module makes of the passes it has drawn, a pass
/// asked for 100 ms after each while it has drawn fewer than `until`; its manifest sets `spec.quick_refresh` or not.
#[cfg(feature = "sim")]
fn quick_open_as(id: &str, count: Vec<u8>, until: Option<i32>, quick: bool, t: u32) -> App {
    quick_open_on(SCREEN, id, count, until, quick, t)
}

/// quick_open_as, on a screen of `size`.
#[cfg(feature = "sim")]
fn quick_open_on(size: (i32, i32), id: &str, count: Vec<u8>, until: Option<i32>, quick: bool, t: u32) -> App {
    let module = square(Host::App, 200, black_or_white(count), Some((100, until))).bytes();
    let manifest = app_manifest(id, "Quick", &[], false, &module) + if quick { "  quick_refresh: true\n" } else { "" };
    asked_open_on(size, id, &manifest, &module, t)
}

/// The code that leaves the passes drawn, no more than three of them, and one more for each `every` drawn (0: no more).
#[cfg(feature = "sim")]
fn three_and_every(every: i32) -> Vec<u8> {
    let v = || load(value(V_PASSES));
    let over = seq(&[v(), i(3), vec![GE_U]]);
    let three = seq(&[v(), over, v(), i(3), vec![SUB], vec![MUL], vec![SUB]]);
    if every == 0 {
        return three;
    }
    seq(&[three, v(), i(every), vec![DIV_U], vec![ADD]])
}

/// An app that asks for quick refreshes holds the clean by asking for its next pass within the pause, whether its passes
/// change anything or not (metric HOLDS_CLEAN, #651): the clean comes the pause after its last pass. A key's pass in
/// between that changes something is fast. Any other app is cleaned the pause after the last pass back to back.
#[cfg(feature = "sim")]
#[test]
fn an_app_that_asks_for_quick_refreshes_holds_the_clean_while_it_goes_on() {
    use RefreshMode::{Clean, Fast, Ui};
    let root = fresh_root("quickhold");
    // black, white and black, then the same picture to its thirtieth pass
    let id = "test.ki.quickhold";
    let mut a = quick_open_as(id, three_and_every(0), Some(30), true, 10_000);
    assert_eq!(asked_run(&mut a, 10_000, 10, 4_000, 10, ASKED_SQUARE), [(100, Ui), (200, Fast), (3_050, Clean)], "the 30th pass is at 2,900");
    assert!(a.app_view.status().starts_with("p030 "), "{}", a.app_view.status());
    app_done(a, id);
    let mut a = quick_open_as(id, three_and_every(0), Some(30), false, 10_000);
    assert_eq!(asked_run(&mut a, 10_000, 10, 4_000, 10, ASKED_SQUARE), [(100, Ui), (200, Fast), (450, Clean)], "one that does not ask for them");
    app_done(a, id);
    // (a change after a second in which nothing changed is a frame of the same animation, and holds the same clean)
    let mut a = quick_open_as(id, three_and_every(12), Some(30), true, 10_000);
    let got = asked_run(&mut a, 10_000, 10, 4_000, 10, ASKED_SQUARE);
    assert_eq!(got, [(100, Ui), (200, Fast), (1_100, Fast), (2_300, Fast), (3_050, Clean)]);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// An app that asks for quick refreshes and for its next pass a second ahead is not going on: its clean comes the pause
/// after its last fast pass, and each change after a rest is at full depth, as any other app's (a timer's, APPS.md).
#[cfg(feature = "sim")]
#[test]
fn a_quick_app_that_asks_for_a_later_pass_is_cleaned_and_shown_at_full_depth() {
    use RefreshMode::{Clean, Fast, Ui};
    let root = fresh_root("quicklater");
    let id = "test.ki.quicklater";
    // (100 ms ahead in its first three passes, then 1,000)
    let mut k = Kit::new(Host::App, Vec::new());
    k.imports.push(("grimoire", "request_redraw", "i", 'v'));
    let mut draw = bump(R_AT, i(1));
    draw.extend(seq(&[i(100), i(100), i(200), i(200), black_or_white(load(R_AT)), invoke("fill")]));
    draw.extend(when(seq(&[load(R_AT), i(4), vec![LT_U]]), extra(&k, 0, &[100])));
    draw.extend(when(seq(&[load(R_AT), i(4), vec![GE_U]]), extra(&k, 0, &[1_000])));
    k.code[0] = draw;
    let module = k.bytes();
    let manifest = app_manifest(id, "Later", &[], false, &module) + "  quick_refresh: true\n";
    let mut a = asked_open_as(id, &manifest, &module, 10_000);
    let got = asked_run(&mut a, 10_000, 10, 4_000, 10, ASKED_SQUARE);
    assert_eq!(got, [(100, Ui), (200, Fast), (300, Fast), (450, Clean), (1_300, Ui), (2_300, Ui), (3_300, Ui)]);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// An app that asks for its next pass 100 ms ahead in every pass goes on whatever its passes take: one that asks late in
/// a long tick, 60 ms after it began, does not let the clean out in play. It comes the pause after the app's last pass,
/// a long one too.
#[cfg(feature = "sim")]
#[test]
fn a_long_tick_does_not_let_the_clean_out_in_play() {
    use RefreshMode::{Clean, Fast, Ui};
    let root = fresh_root("quicklong");
    let id = "test.ki.quicklong";
    for late in [0, 30, 49, 50, 60, 99] {
        // black, white and black, then the same picture to its thirtieth pass; from the first second on each tick takes
        // `late` ms before the module asks
        let mut a = quick_open_as(id, three_and_every(0), Some(30), true, 10_000);
        let (mut got, mut last, mut k) = (Vec::new(), 0, 10);
        while k <= 9_000 {
            let long = if k >= 1_000 { late } else { 0 };
            let drawn = a.app_view.last_draw_at();
            sim_clock_set(Some(10_000 + k + long));
            a.dirty = RECT_EMPTY;
            grimoire::apphost::apphost_tick(&mut a, 10_000 + k);
            if a.app_view.last_draw_at() != drawn {
                last = k;
            }
            if !rect_is_empty(a.dirty) {
                got.push((k, a.dirty_mode));
            }
            k += long.max(10);
        }
        assert!(a.app_view.status().starts_with("p030 "), "{}", a.app_view.status());
        assert_eq!(got.len(), 3, "asked {late} ms after the tick began, the last pass at {last}: {got:?}");
        assert_eq!(got[..2], [(100, Ui), (200, Fast)]);
        assert!(got[2].1 == Clean && (last + 150..last + 150 + late.max(10)).contains(&got[2].0), "asked {late} ms after the tick began, the last pass at {last}: {got:?}");
        app_done(a, id);
    }
    sim_clock_set(None);
    let _ = std::fs::remove_dir_all(root);
}

/// An app that asks for ever and changes nothing does not hold the clean for ever: it goes once nothing has changed for
/// ten seconds, and none comes after it while nothing does. The app goes on after it: a change is refreshed fast as
/// before, and what it covers is held, and bounded, anew. The same across the clock's wrap.
#[cfg(feature = "sim")]
#[test]
fn an_app_that_asks_for_ever_and_changes_nothing_is_still_cleaned() {
    use RefreshMode::{Clean, Fast, Ui};
    let root = fresh_root("quickbound");
    // three pictures, then the same one, another only at each 390th pass (the first at 38.9 s)
    let id = "test.ki.quickbound";
    for base in [10_000, u32::MAX - 6_000] {
        let mut a = quick_open_as(id, three_and_every(390), None, true, base);
        let got = asked_run(&mut a, base, 10, 60_000, 10, ASKED_SQUARE);
        assert_eq!(got, [(100, Ui), (200, Fast), (10_250, Clean), (38_900, Fast), (48_950, Clean)], "from {base}");
        app_done(a, id);
    }
    sim_clock_set(None);
    let _ = std::fs::remove_dir_all(root);
}

/// However long an app that asks for quick refreshes plays, no clean comes in the middle: here thirty minutes with 0.3,
/// 0.7 and 1 s between one change and the next, each change after the first fast. Its one clean comes the pause after its
/// last pass.
#[cfg(feature = "sim")]
#[test]
fn thirty_minutes_of_play_have_no_clean_in_them() {
    use RefreshMode::{Clean, Fast, Ui};
    let root = fresh_root("quickplay");
    let id = "test.ki.quickplay";
    let passes = 18_000;
    // (three pictures to begin with, then another at the 10th, 13th, 20th, 30th, 33rd pass, and so on)
    let and_between = seq(&[three_and_every(10), load(value(V_PASSES)), i(7), vec![ADD], i(20), vec![DIV_U], vec![ADD]]);
    // (a small screen: a debug build compares all of it in every pass)
    let mut a = quick_open_on((400, 400), id, and_between, Some(passes), true, 10_000);
    let last = 100 * (passes as u32 - 1);
    let got = asked_run(&mut a, 10_000, 50, last + 5_000, 50, ASKED_SQUARE);
    let changes: Vec<u32> = got.iter().filter(|g| g.1 != Clean).map(|g| g.0).collect();
    let gaps: std::collections::BTreeSet<u32> = changes[2..].windows(2).map(|w| w[1] - w[0]).collect();
    assert_eq!(gaps.into_iter().collect::<Vec<_>>(), [300, 700, 1_000]);
    assert_eq!((changes.len(), changes.last()), (2 + 1_800 + 900, Some(&last)));
    assert_eq!(got[..2], [(100, Ui), (200, Fast)]);
    let slow: Vec<_> = got[2..].iter().filter(|g| g.1 != Fast).collect();
    assert_eq!(slow, [&(last + 150, Clean)], "in thirty minutes of play");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The metric HOLDS_CLEAN (53) is 1 in an app whose manifest asks for quick refreshes, 0 in one whose does not, and -1 in
/// a widget, whose host has no clean of its own. The probe says the metric plus one.
#[test]
fn the_holds_clean_metric_says_whether_the_app_asks_for_quick_refreshes() {
    let root = fresh_root("holdsclean");
    assert_eq!(grimoire::apphost::M_HOLDS_CLEAN, 53);
    let probe = |host: Host| {
        let mut k = Kit::new(host, seq(&[i(grimoire::apphost::M_HOLDS_CLEAN), invoke("metric"), i(1), vec![ADD], digits_of(SAID_AT + 1, 1), host_status(SAID_AT, 2)]));
        k.data = vec![(SAID_AT as u32, b"h0".to_vec())];
        k
    };
    let mut rt = loaded("test.ki.holdsclean.widget", &probe(Host::Widget));
    rt.draw();
    assert_eq!(rt.status(), "h0", "a widget: -1");
    #[cfg(feature = "sim")]
    for (quick, says) in [(true, "h2"), (false, "h1")] {
        let id = "test.ki.holdsclean";
        let module = probe(Host::App).bytes();
        let manifest = app_manifest(id, "Holds", &[], false, &module) + if quick { "  quick_refresh: true\n" } else { "" };
        let a = asked_open_as(id, &manifest, &module, 10_000);
        assert_eq!(a.app_view.status(), says, "quick_refresh {quick}");
        sim_clock_set(None);
        app_done(a, id);
    }
    let _ = std::fs::remove_dir_all(root);
}

// ---- a pass drawn in parts (#651) ----

/// Where the module below keeps its caption: the words, and the place of its three digits.
#[cfg(feature = "sim")]
const CAPTION: (i32, &str, i32) = (2100, "Lines 000", 2106);

/// An app like a small game: a gray board, a black square that goes round eight places in it as the passes are counted,
/// a caption that says every fourth pass's number (the kit's text, of a role), and one that never changes; and, on each
/// pass whose number divides by `button_every` (0: none), a button, which no tile can be told by. A pass asked for
/// 100 ms after each.
#[cfg(feature = "sim")]
fn small_game(button_every: i32) -> Kit {
    let mut k = Kit::new(Host::App, Vec::new());
    k.imports.push(("grimoire", "request_redraw", "i", 'v'));
    k.data = vec![(CAPTION.0 as u32, CAPTION.1.as_bytes().to_vec()), (2300, b"Next".to_vec())];
    let mut draw = bump(R_AT, i(1));
    draw.extend(call("fill", &[400, 300, 700, 1400, 200]));
    let eighth = seq(&[load(R_AT), i(7), vec![AND]]);
    draw.extend(seq(&[i(420), eighth, i(150), vec![MUL], i(320), vec![ADD], i(130), i(130), i(0), invoke("fill")]));
    draw.extend(seq(&[load(R_AT), i(4), vec![DIV_U], digits_of(CAPTION.2, 3)]));
    draw.extend(call("text", &[1200, 400, 500, 90, CAPTION.0, CAPTION.1.len() as i32, ROLE_TITLE, 0]));
    draw.extend(call("text", &[1200, 300, 500, 90, 2300, 4, ROLE_BODY, 1]));
    if button_every > 0 {
        let rest = seq(&[load(R_AT), load(R_AT), i(button_every), vec![DIV_U], i(button_every), vec![MUL], vec![SUB], i(0), vec![EQ]]);
        draw.extend(when(rest, call("button", &[1200, 1200, 400, 120, 2300, 4, 0, 0, 0, 7])));
    }
    draw.extend(extra(&k, 0, &[100]));
    k.code[0] = draw;
    k
}

/// The main loop's rounds as mainloop makes them (its tick, then its flush), 30 ms of the app's clock apart, and what
/// the panel was sent: after every round the pixels sent are the screen's, so nothing an app drew waits unsent.
#[cfg(feature = "sim")]
struct Rounds {
    a: App,
    t: u32,
    panel: Canvas,
    /// the refreshes of the last round
    sent: Vec<(RefreshMode, Rect)>,
}

#[cfg(feature = "sim")]
impl Rounds {
    fn new(a: App, t: u32) -> Rounds {
        let panel = a.screen.clone();
        Rounds { a, t, panel, sent: Vec::new() }
    }

    fn round(&mut self) {
        self.t += 30;
        sim_clock_set(Some(self.t));
        let _ = grimoire::sim_sdl::sim_present_log(true);
        grimoire::app::app_tick(&mut self.a, self.t);
        app_flush(&mut self.a);
        let a = &self.a;
        self.sent = grimoire::sim_sdl::sim_present_log(false).into_iter().map(|(_, mode, r)| (mode, r)).collect();
        if a.asleep {
            return;
        }
        if (self.panel.w, self.panel.h) != (a.w, a.h) {
            assert_eq!(canvas_init(&mut self.panel, a.w, a.h), 0);
        }
        // (what is laid over the screen for a present is put back before it ends: the app's own pixels are there)
        for &(_, r) in &self.sent {
            canvas_blit(&mut self.panel, &a.screen, r, r.x, r.y);
        }
        let all = Rect { x: 0, y: 0, w: a.w, h: a.h };
        assert_eq!(canvas_changed_rect(&self.panel, &a.screen, all), RECT_EMPTY, "drawn on the screen and not sent");
        if let Some(n) = grimoire::live::live_frame_differs(&a.screen, RECT_EMPTY) {
            assert_eq!(n, 0, "pixels Live view does not show");
        }
    }

    /// Rounds until the app has drawn `n` more passes; the parts each was drawn in (PassWork::parts).
    fn go(&mut self, n: usize) -> Vec<Option<usize>> {
        let mut out = Vec::new();
        for _ in 0..n * 12 {
            let before = self.a.app_view.last_draw_at();
            self.round();
            if self.a.app_view.last_draw_at() != before {
                out.push(self.a.app_view.pass_work().parts);
                if out.len() == n {
                    return out;
                }
            }
        }
        panic!("the app stopped asking: {out:?}");
    }
}

/// Whether a pass was drawn in parts, for each of `passes`.
#[cfg(feature = "sim")]
fn in_parts(passes: &[Option<usize>]) -> Vec<bool> {
    passes.iter().map(|p| p.is_some()).collect()
}

/// An app's passes are drawn in the parts they change, and every other thing that draws on the screen, or is laid over
/// it, leaves no stale pixel: the toast, the quick panel, a sheet of Link's, sleep and wake, a turn of the screen, the
/// theme and the font, Live view. Every pass drawn in parts is compared with the whole picture here
/// (apphost_check_every), and after every round what the panel was sent is the screen. The pass after a redraw is a
/// whole one, and those after it are in parts again.
#[cfg(feature = "sim")]
#[test]
fn passes_drawn_in_parts_leave_no_stale_pixel_whatever_is_drawn_over_the_app() {
    let root = fresh_root("parts");
    apart_panel();
    grimoire::apphost::apphost_check_every(1);
    ui_set_theme(UiTheme::Classic);
    let id = "test.ki.parts";
    let a = asked_open(id, &small_game(0).bytes(), 100_000);
    let mut r = Rounds::new(a, 100_000);
    r.a.scr = ScreenId::Library;
    r.a.settings.follow_rotation = true;
    let told = |r: &mut Rounds, what: &str| {
        let passes = r.go(12);
        assert!(passes.iter().all(|p| p.is_some()), "{what}: {passes:?}");
        passes
    };
    assert_eq!(in_parts(&r.go(3)), [false, true, true], "the first pass after the launch has nothing to go by");
    told(&mut r, "a run of passes");
    // a toast comes, and goes by its time
    app_toast(&mut r.a, "A toast over the board", 700);
    told(&mut r, "under a toast");
    assert!(!r.a.toast_visible, "it went while the app drew");
    // the quick panel, opened and closed over the app
    grimoire::quick::quick_open(&mut r.a);
    assert_eq!(in_parts(&r.go(2)), [false, true], "the panel asked for a refresh");
    told(&mut r, "under the quick panel");
    grimoire::quick::quick_close(&mut r.a);
    assert_eq!(in_parts(&r.go(2)), [false, true]);
    // a sheet of Link's, and its Esc
    grimoire::linkui::peers_open(&mut r.a);
    assert_eq!(in_parts(&r.go(2)), [false, true], "and so did the sheet");
    told(&mut r, "under a sheet");
    assert!(!rect_is_empty(grimoire::linkui::linkui_rect(&r.a)), "the sheet is up");
    let esc = InEvent { type_: InType::Key, value: 1, t_ms: r.t, ..Default::default() };
    assert!(grimoire::linkui::linkui_key(&mut r.a, &esc));
    assert!(rect_is_empty(grimoire::linkui::linkui_rect(&r.a)), "and gone");
    r.go(1);
    told(&mut r, "after the sheet");
    // asleep the sleep screen is drawn over the app's, and at the wake all of it is drawn again
    grimoire::app::app_event(&mut r.a, &InEvent { type_: InType::Sleep, t_ms: r.t, ..Default::default() });
    assert!(r.a.asleep);
    for _ in 0..10 {
        r.round();
    }
    grimoire::app::app_event(&mut r.a, &InEvent { type_: InType::Wake, t_ms: r.t, ..Default::default() });
    assert!(!r.a.asleep && r.a.app_view.open);
    r.round();
    assert_eq!(in_parts(&r.go(2)), [false, true], "after the wake");
    // (which draws the whole screen a second time 1.5 s later: app_wake)
    assert_eq!(r.go(18).iter().filter(|p| p.is_none()).count(), 1, "and its second redraw");
    told(&mut r, "after the wake");
    // a turn of the screen, both ways: another canvas
    for quarter in [1, 0, 2] {
        grimoire::app::app_event(&mut r.a, &InEvent { type_: InType::Orientation, value: quarter, t_ms: r.t, ..Default::default() });
        r.round();
        assert_eq!(r.a.rotation, quarter);
        assert_eq!((r.a.w, r.a.h), if quarter & 1 != 0 { (SCREEN.1, SCREEN.0) } else { SCREEN });
        assert_eq!(in_parts(&r.go(2)), [false, true], "after a turn");
        told(&mut r, "after a turn");
    }
    // the theme and the font change what the captions look like, with no word of theirs changed and no refresh asked for:
    // they are drawn again where they are
    let shown = |r: &Rounds| r.a.screen.px.clone();
    for change in [|| ui_set_theme(UiTheme::Gothic), || ui_set_theme(UiTheme::Classic), || font_set_family(2), || font_set_family(0)] {
        let before = shown(&r);
        change();
        let passes = r.go(1);
        assert!(passes[0].is_some(), "{passes:?}");
        let words = Rect { x: 1200, y: 280, w: 500, h: 100 };
        let row = |px: &[u8], y: i32| px[(y * r.a.screen.stride + words.x) as usize..][..words.w as usize].to_vec();
        assert!((words.y..words.y + words.h).any(|y| row(&before, y) != row(&r.a.screen.px, y)), "the caption in its new look");
        told(&mut r, "in another look");
    }
    // Live view, with its chip on the screen
    assert_eq!(grimoire::live::live_start(r.a.w, r.a.h), 0);
    app_invalidate_all(&mut r.a, RefreshMode::Ui);
    r.go(1);
    told(&mut r, "in Live view");
    assert_eq!(grimoire::live::live_frame_differs(&r.a.screen, RECT_EMPTY), Some(0));
    grimoire::live::live_stop();
    r.go(1);
    told(&mut r, "after Live view");
    grimoire::apphost::apphost_check_every(8);
    sim_clock_set(None);
    app_done(r.a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A pass that changes nothing but some digits of a caption draws them, whichever digits they are and wherever the
/// caption stands: here a score between "Score 14,0NN" and "Score 18,0NN", another in every pass. (The check of the
/// whole screen is put off, as in a release build, which has none.)
#[cfg(feature = "sim")]
#[test]
fn a_score_that_changes_is_drawn_whichever_its_digits() {
    let root = fresh_root("score");
    grimoire::apphost::apphost_check_every(u32::MAX);
    let words = |n: i32| format!("Score {}", if n % 2 == 1 { format!("14,0{:02}", n * 7 % 100) } else { format!("18,0{:02}", n * 13 / 2 % 100) });
    let all: String = (0..1_000).map(words).collect();
    let len = words(0).len() as i32;
    for (x, role) in [(300, ROLE_BODY), (640, ROLE_TITLE)] {
        let mut k = Kit::new(Host::App, Vec::new());
        k.imports.push(("grimoire", "request_redraw", "i", 'v'));
        k.data = vec![(8192, all.clone().into_bytes())];
        let mut draw = bump(R_AT, i(1));
        let at = seq(&[load(R_AT), i(len), vec![MUL], i(8192), vec![ADD]]);
        draw.extend(seq(&[i(x), i(60), i(400), i(80), at, i(len), i(role), i(0), invoke("text"), vec![0x1a]]));
        draw.extend(extra(&k, 0, &[100]));
        k.code[0] = draw;
        let id = "test.ki.score";
        let mut a = asked_open(id, &k.bytes(), 10_000);
        for n in 2..1_000 {
            let drawn = asked_tick(&mut a, 10_000 + 100 * n as u32).is_some();
            assert!(drawn, "at {x} in role {role}: {:?} stayed where {:?} is drawn", words(n - 1), words(n));
        }
        sim_clock_set(None);
        app_done(a, id);
    }
    grimoire::apphost::apphost_check_every(8);
    let _ = std::fs::remove_dir_all(root);
}

/// What a pass costs beside the module (#651): the module is called before anything of the screen is touched; a pass
/// that is drawn whole makes the page white once (the app's body was made white twice); a pass drawn in
/// parts copies what the last one changed, and makes white and compares the tiles that changed alone. A pass with an
/// element that is not told by its room is a whole one, and so is the pass after it.
#[cfg(feature = "sim")]
#[test]
fn a_pass_calls_the_module_first_and_touches_only_what_it_changes() {
    let root = fresh_root("passwork");
    grimoire::apphost::apphost_check_every(1);
    let id = "test.ki.passwork";
    let screen = SCREEN.0 as i64 * SCREEN.1 as i64;
    let mut a = asked_open(id, &small_game(8).bytes(), 10_000);
    let (mut t, mut whole, mut parts) = (10_000, 0, 0);
    let mut last: Option<(i32, i64)> = None;
    for pass in 2..=40 {
        t += 100;
        let (changed, _) = asked_tick(&mut a, t).expect("the square moved");
        let w = a.app_view.pass_work();
        assert_eq!(w.before_call, 0, "pass {pass}: the module waited for {w:?}");
        // (its button is on passes 8, 16...: that pass and the one after it are whole, as is the launch's next)
        if pass == 2 || pass % 8 <= 1 {
            assert_eq!((w.parts, w.white, w.compared), (None, screen, screen), "pass {pass}");
            whole += 1;
        } else {
            assert!(w.parts.is_some(), "pass {pass}");
            // (two places of the square, 130 px, and the caption's box, each to its 64 px tiles)
            assert!(w.white == w.compared && w.white < screen / 6, "pass {pass}: {w:?}");
            parts += 1;
        }
        // (after the first, only what the pass before it changed is copied, at most the box of it)
        match last {
            None => assert_eq!(w.copied, screen),
            Some((_, area)) => assert!(w.copied <= area, "pass {pass}: {} copied, the last one changed {area}", w.copied),
        }
        last = Some((pass, changed.w as i64 * changed.h as i64));
    }
    assert_eq!((whole, parts), (10, 29));
    app_done(a, id);
    // (with the status bar on every pass is whole, and draws the app's picture under it)
    let id = "test.ki.passwork.bar";
    let module = small_game(0).bytes();
    let mut a = asked_open_as(id, &app_manifest(id, "Bar", &[], true, &module), &module, 10_000);
    for pass in 2..=9 {
        asked_tick(&mut a, 10_000 + 100 * (pass - 1)).expect("the square moved");
        let w = a.app_view.pass_work();
        assert_eq!((w.parts, w.white, w.before_call), (None, screen, 0), "pass {pass}");
        let black = (0..a.h).filter(|y| a.screen.px[(y * a.screen.stride + 480) as usize] == 0).count();
        assert_eq!(black, 130, "pass {pass}: its square is there");
    }
    grimoire::apphost::apphost_check_every(8);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A pixel changed on the screen behind the host's back, with no refresh asked for, ends a debug or test build at the
/// next pass that is looked at, whether it lies where the pass draws or not; asked for with a refresh, the next pass is
/// a whole one and draws over it.
#[cfg(feature = "sim")]
#[test]
fn a_stale_pixel_on_the_screen_ends_a_debug_build() {
    let root = fresh_root("stale");
    let id = "test.ki.stale";
    let module = small_game(0).bytes();
    let spoiled = |at: (i32, i32), asked: bool| {
        grimoire::apphost::apphost_check_every(1);
        let mut a = asked_open(id, &module, 10_000);
        asked_tick(&mut a, 10_100);
        asked_tick(&mut a, 10_200);
        assert!(a.app_view.pass_work().parts.is_some());
        let k = (at.1 * a.screen.stride + at.0) as usize;
        a.screen.px[k] ^= 0x55;
        if asked {
            app_invalidate(&mut a, Rect { x: at.0, y: at.1, w: 1, h: 1 }, RefreshMode::Ui);
        }
        let ends = ends_at(&mut a, 10_300);
        if ends.is_none() {
            assert_eq!(a.app_view.pass_work().parts, None);
            assert_eq!(a.screen.px[k], 255, "drawn over");
        }
        sim_clock_set(None);
        app_done(a, id);
        ends
    };
    let not_the_copy = |ends: Option<String>| ends.is_some_and(|e| e.contains("the copy of the screen is not the screen"));
    assert!(not_the_copy(spoiled((1700, 2400), false)), "far from all the pass draws");
    assert!(not_the_copy(spoiled((1500, 420), false)), "in the caption's box");
    assert_eq!(spoiled((1700, 2400), true), None, "with a refresh asked for");
    grimoire::apphost::apphost_check_every(8);
    let _ = std::fs::remove_dir_all(root);
}

/// What the program ended with in the app's tick at `t`; None when it went on.
#[cfg(feature = "sim")]
fn ends_at(a: &mut App, t: u32) -> Option<String> {
    let end = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| asked_tick(a, t))).err()?;
    Some(end.downcast_ref::<String>().cloned().or_else(|| end.downcast_ref::<&str>().map(|e| e.to_string())).unwrap_or_default())
}

/// A tile taken for unchanged that was not leaves an old pixel on the screen and in the host's copy of it alike, which
/// comparing the two does not tell. In a debug or test build one in eight of the passes drawn in parts is compared with
/// the whole picture, which does: the program ends at the next of those, and says where the pixel is.
#[cfg(feature = "sim")]
#[test]
fn a_tile_wrongly_taken_for_unchanged_ends_a_debug_build_within_eight_passes() {
    let root = fresh_root("wrongtile");
    let id = "test.ki.wrongtile";
    let module = small_game(0).bytes();
    // (the first pass drawn in parts, the launch's second after it, is one that is looked at)
    // (one place on the bare page, one on the board, both far from what changes)
    for (at, every, n) in [((1700, 2400), 8, 8), ((1000, 1600), 8, 8), ((1700, 2400), 1, 1)] {
        grimoire::apphost::apphost_check_every(every);
        let mut a = asked_open(id, &module, 10_000);
        asked_tick(&mut a, 10_100);
        assert_eq!(a.app_view.pass_work().parts, None);
        asked_tick(&mut a, 10_200);
        assert!(a.app_view.pass_work().parts.is_some());
        grimoire::apphost::apphost_spoil_pixel(&mut a, at.0, at.1);
        for pass in 1..n {
            assert_eq!(ends_at(&mut a, 10_200 + 100 * pass), None, "pass {pass} after it");
        }
        let end = ends_at(&mut a, 10_200 + 100 * n).expect("the pass that is looked at");
        assert!(end.contains("left a stale pixel") && end.contains(&format!("x: {}, y: {}, w: 1, h: 1", at.0, at.1)), "{end}");
        sim_clock_set(None);
        app_done(a, id);
    }
    grimoire::apphost::apphost_check_every(8);
    let _ = std::fs::remove_dir_all(root);
}

/// A pass an app asks for waits, its time come, while the panel's last fast refresh still shows, and is drawn at the
/// first tick after it ends (#567): a frame sent over one still showing left parts of both on the Kindle's panel.
/// While it waits, the clean the fast passes owe waits too: the animation has not stopped.
#[cfg(feature = "sim")]
#[test]
fn a_pass_an_app_asks_for_waits_while_the_last_fast_refresh_shows() {
    let root = fresh_root("askedbusy");
    let (ui, fast, clean) = (Some((ASKED_SQUARE, RefreshMode::Ui)), Some((ASKED_SQUARE, RefreshMode::Fast)), Some((ASKED_SQUARE, RefreshMode::Clean)));
    let id = "test.ki.askedbusy";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(4)).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_100), ui);
    assert_eq!(asked_tick(&mut a, 10_200), fast);
    sim_fast_busy_set(true);
    assert_eq!(asked_tick(&mut a, 10_300), None, "due, and the last fast refresh still shows");
    assert_eq!(asked_tick(&mut a, 10_390), None, "no clean either, though the pause has passed: a frame waits");
    assert!(a.app_view.status().starts_with("p003 "), "{}", a.app_view.status());
    sim_fast_busy_set(false);
    assert_eq!(asked_tick(&mut a, 10_400), fast, "the first tick after it ended");
    assert!(a.app_view.status().starts_with("p004 "), "{}", a.app_view.status());
    assert_eq!(asked_tick(&mut a, 10_549), None);
    assert_eq!(asked_tick(&mut a, 10_550), clean, "the clean the pause after that pass");
    sim_fast_busy_set(false);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The rest before a pass an app asks for, and the pause before its clean, are durations on the u32 clock: the same
/// across its wrap at 2^32 ms, a rest, a pass back to back and a clean each across it.
#[cfg(feature = "sim")]
#[test]
fn the_rest_before_a_pass_an_app_asks_for_and_its_clean_hold_across_the_clocks_wrap() {
    let root = fresh_root("askedwrap");
    let (ui, fast, clean) = (Some((ASKED_SQUARE, RefreshMode::Ui)), Some((ASKED_SQUARE, RefreshMode::Fast)), Some((ASKED_SQUARE, RefreshMode::Clean)));
    // a pass a second, its second one past the wrap: still a second after the first, a rest
    let id = "test.ki.askedwrap.second";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 1000, None).bytes(), u32::MAX - 1500);
    assert_eq!(asked_tick(&mut a, u32::MAX - 500), ui);
    assert_eq!(asked_tick(&mut a, 499), ui, "1,000 ms later across the wrap: after a rest");
    app_done(a, id);
    // passes 100 ms apart across the wrap: back to back, and the clean 150 ms after the last
    let id = "test.ki.askedwrap.run";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(4)).bytes(), u32::MAX - 150);
    assert_eq!(asked_tick(&mut a, u32::MAX - 50), ui);
    assert_eq!(asked_tick(&mut a, 49), fast, "100 ms later across the wrap: back to back");
    assert_eq!(asked_tick(&mut a, 149), fast);
    assert_eq!(asked_tick(&mut a, 298), None);
    assert_eq!(asked_tick(&mut a, 299), clean);
    app_done(a, id);
    // passes 100 ms apart, the last before the wrap: the clean's pause crosses it
    let id = "test.ki.askedwrap.clean";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(4)).bytes(), u32::MAX - 350);
    assert_eq!(asked_tick(&mut a, u32::MAX - 250), ui);
    assert_eq!(asked_tick(&mut a, u32::MAX - 150), fast);
    assert_eq!(asked_tick(&mut a, u32::MAX - 50), fast);
    assert_eq!(asked_tick(&mut a, 98), None, "149 ms after the last pass, across the wrap: no clean yet");
    assert_eq!(asked_tick(&mut a, 99), clean, "150 ms after it, across the wrap: the clean");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// `request_redraw`'s shortest delay is the platform's floor (display.rs app_redraw_min_ms) held to 4..=100 ms
/// (apphost.rs app_redraw_floor_ms): 100 where the platform says nothing shorter, as the Kindle and the simulator do;
/// a panel's 50, or a computer screen's frame (8 ms at 120 Hz, #591). A delay under the floor, 0 and a negative one
/// among them, is taken as the floor; one from it up is kept.
#[cfg(feature = "sim")]
#[test]
fn request_redraw_is_given_the_platforms_floor_held_to_4_to_100_ms() {
    let root = fresh_root("floor");
    let cases: [(Option<i32>, i32, &[(i32, i32)]); 8] = [
        (None, 100, &[(i32::MIN, 100), (-5, 100), (0, 100), (30, 100), (99, 100), (100, 100), (101, 101)]),
        (Some(50), 50, &[(i32::MIN, 50), (-5, 50), (0, 50), (30, 50), (49, 50), (50, 50), (51, 51), (75, 75), (99, 99), (100, 100), (5000, 5000)]),
        (Some(70), 70, &[(30, 70), (69, 70), (70, 70), (71, 71)]),
        (Some(10), 10, &[(0, 10), (9, 10), (10, 10), (30, 30), (51, 51)]),
        (Some(8), 8, &[(i32::MIN, 8), (0, 8), (7, 8), (8, 8), (9, 9), (16, 16)]),
        (Some(4), 4, &[(0, 4), (3, 4), (4, 4), (5, 5)]),
        (Some(1), 4, &[(0, 4), (2, 4), (4, 4), (8, 8)]),
        (Some(250), 100, &[(30, 100), (99, 100), (150, 150)]),
    ];
    assert_eq!((APP_REDRAW_FLOOR_MS, APP_REDRAW_MIN_MS), (4, 100));
    for (k, (platform, floor, pairs)) in cases.into_iter().enumerate() {
        sim_redraw_min_set(platform);
        assert_eq!(app_redraw_floor_ms(), floor, "{platform:?}");
        for (n, &(asked, given)) in pairs.iter().enumerate() {
            let mut kit = Kit::new(Host::App, Vec::new());
            kit.imports.push(("grimoire", "request_redraw", "i", 'v'));
            kit.code[0] = extra(&kit, 0, &[asked]);
            let mut rt = loaded(&format!("test.ki.floor.{k}.{n}"), &kit);
            sim_clock_set(Some(50_000));
            rt.draw();
            let Rt::A(r) = &rt else { unreachable!("an app") };
            assert!(!r.redraw_due(50_000 + given as u32 - 1), "{platform:?}: request_redraw({asked}) is not due before {given} ms");
            assert!(r.redraw_due(50_000 + given as u32), "{platform:?}: request_redraw({asked}) is due after {given} ms");
        }
    }
    sim_redraw_min_set(None);
    sim_clock_set(None);
    let _ = std::fs::remove_dir_all(root);
}

/// The main loop's wait for input with an app open (apphost.rs app_loop_wait_ms, #591): on a platform whose floor is
/// under the wait, a screen that shows each frame as it is presented, the loop wakes when the app's asked-for pass is
/// due; on a panel, whose floor is the wait or more, and with no request standing, the wait is the loop's own.
#[test]
fn the_loop_wakes_for_an_apps_pass_only_where_the_floor_is_under_its_wait() {
    for (left, floor, wait, want) in [
        (Some(5), 8, 30, 5),
        (Some(0), 8, 30, 0),
        (Some(8), 8, 30, 8),
        (Some(100), 8, 30, 30),
        (None, 8, 30, 30),
        (Some(5), 29, 30, 5),
        (Some(5), 30, 30, 30),
        (Some(5), 50, 30, 30),
        (Some(5), 100, 30, 30),
        (None, 100, 30, 30),
    ] {
        assert_eq!(app_loop_wait_ms(left, floor, wait), want, "{left:?} left, floor {floor}");
    }
}

/// What is left of an app's asked-for pass, by the app's clock (AppRuntime::redraw_left): what the main loop waits on a
/// screen whose floor is under its wait. None before a request and once it is taken.
#[cfg(feature = "sim")]
#[test]
fn an_apps_asked_for_pass_says_how_long_it_has_left() {
    let root = fresh_root("left");
    sim_redraw_min_set(Some(8));
    let mut kit = Kit::new(Host::App, Vec::new());
    kit.imports.push(("grimoire", "request_redraw", "i", 'v'));
    kit.code[0] = extra(&kit, 0, &[8]);
    let mut rt = loaded("test.ki.left", &kit);
    sim_clock_set(Some(50_000));
    {
        let Rt::A(r) = &rt else { unreachable!("an app") };
        assert_eq!(r.redraw_left(50_000), None, "no request before the first pass");
    }
    rt.draw();
    let Rt::A(r) = &mut rt else { unreachable!("an app") };
    assert_eq!((r.redraw_left(50_000), r.redraw_left(50_005), r.redraw_left(50_008), r.redraw_left(50_020)), (Some(8), Some(3), Some(0), Some(0)));
    assert!(r.redraw_taken(50_008));
    assert_eq!(r.redraw_left(50_008), None, "taken");
    sim_redraw_min_set(None);
    sim_clock_set(None);
    let _ = std::fs::remove_dir_all(root);
}

/// The kit's metric REDRAW_MIN (52) is the app host's floor for `request_redraw` (app_redraw_floor_ms): 100 where the
/// platform says nothing shorter, the platform's own held to 4..=100 ms where it does. A widget, whose host has a
/// floor of its own that no metric says, answers -1, as for a metric it does not know. The probe says the metric plus
/// one.
#[test]
fn the_redraw_min_metric_says_the_apps_floor_and_a_widget_does_not_know_it() {
    let root = fresh_root("redrawmin");
    let probe = |host: Host| {
        let mut k = Kit::new(host, seq(&[i(M_REDRAW_MIN), invoke("metric"), i(1), vec![ADD], digits_of(SAID_AT + 1, 3), host_status(SAID_AT, 4)]));
        k.data = vec![(SAID_AT as u32, b"r000".to_vec())];
        k
    };
    let answer = |host: Host, n: usize| {
        let mut rt = loaded(&format!("test.ki.redrawmin.{}.{n}", tag(host)), &probe(host));
        rt.draw();
        rt.status()
    };
    assert_eq!(M_REDRAW_MIN, 52);
    assert_eq!(answer(Host::App, 0), "r101", "the app host's floor: 100");
    assert_eq!(answer(Host::Widget, 0), "r000", "a widget's: -1");
    #[cfg(feature = "sim")]
    {
        for (k, (platform, says)) in [(Some(50), "r051"), (Some(75), "r076"), (Some(10), "r011"), (Some(8), "r009"), (Some(2), "r005"), (Some(500), "r101")].into_iter().enumerate() {
            sim_redraw_min_set(platform);
            assert_eq!(answer(Host::App, k + 1), says, "{platform:?}");
            assert_eq!(answer(Host::Widget, k + 1), "r000", "{platform:?}");
        }
        sim_redraw_min_set(None);
    }
    let _ = std::fs::remove_dir_all(root);
}

/// The refreshes an app's tick sends, with the flush the main loop makes after it, each its mode and its part of the
/// screen, in the order they went out (the clock set to `t` first).
#[cfg(feature = "sim")]
fn presents_of_tick(a: &mut App, t: u32) -> Vec<(RefreshMode, Rect)> {
    presents_of_tick_after(a, t, &[])
}

/// `presents_of_tick` with `waits` (parts of the screen, each with its mode) invalidated before the tick, as what was
/// drawn before it and waits for a flush.
#[cfg(feature = "sim")]
fn presents_of_tick_after(a: &mut App, t: u32, waits: &[(Rect, RefreshMode)]) -> Vec<(RefreshMode, Rect)> {
    sim_clock_set(Some(t));
    a.dirty = RECT_EMPTY;
    for &(r, mode) in waits {
        app_invalidate(a, r, mode);
    }
    let _ = grimoire::sim_sdl::sim_present_log(true);
    grimoire::apphost::apphost_tick(a, t);
    app_flush(a);
    grimoire::sim_sdl::sim_present_log(false).into_iter().map(|(_, mode, r)| (mode, r)).collect()
}

/// The simulator's panel opened, as mainloop opens it (test_sheets_probe.rs's way), so that app_flush presents; and
/// an eighth of it, the area display_fast_apart_area is set to by these tests.
#[cfg(feature = "sim")]
fn apart_panel() -> i64 {
    std::env::set_var("GRIMOIRE_SCRIPT", "/dev/null");
    let (mut pw, mut ph, mut dpi) = (0, 0, 0.0f32);
    assert_eq!(display_open(&mut pw, &mut ph, &mut dpi), 0);
    assert_eq!((pw, ph), SCREEN);
    SCREEN.0 as i64 * SCREEN.1 as i64 / 8
}

/// An app whose every pass fills each of `squares` (x, y and side, in the body) with one gray, 160 on its odd passes
/// and 96 on its even ones, so that each pass changes them all, and asks for a pass 100 ms after each while it has
/// drawn fewer than `until` (so `until` passes in all).
#[cfg(feature = "sim")]
fn changing_squares(squares: &[(i32, i32, i32)], until: i32) -> Kit {
    let mut k = Kit::new(Host::App, Vec::new());
    k.imports.push(("grimoire", "request_redraw", "i", 'v'));
    let mut draw = bump(R_AT, i(1));
    for &(x, y, side) in squares {
        draw.extend(seq(&[i(x), i(y), i(side), i(side), gray_of(load(R_AT)), invoke("fill")]));
    }
    draw.extend(when(seq(&[load(R_AT), i(until), vec![LT_U]]), extra(&k, 0, &[100])));
    k.code[0] = draw;
    k
}

/// A fast pass of an app whose changes lie far apart, on a platform whose small fast refreshes are quicker than its
/// large ones (display_fast_apart_area: here an eighth of the panel), is refreshed in parts, each its own present, top
/// to bottom; what all the parts covered is cleaned once, as a pass refreshed whole is. Changes close together are one
/// part while their box is under that area. A pass at full depth is refreshed whole; so is a fast one with one part,
/// or with two parts each as large as that area, and every pass where the platform answers 0 (the Kindle).
#[cfg(feature = "sim")]
#[test]
fn a_fast_pass_whose_changes_lie_far_apart_is_refreshed_apart_where_small_refreshes_are_quicker() {
    let root = fresh_root("apart");
    let eighth = apart_panel();
    let (ui, fast) = (RefreshMode::Ui, RefreshMode::Fast);
    let sq = |x: i32, y: i32, side: i32| Rect { x, y, w: side, h: side };
    let (top, bottom) = (sq(100, 100, 40), sq(1700, 2300, 40));
    let both = rect_union(top, bottom);
    let corners = changing_squares(&[(100, 100, 40), (1700, 2300, 40)], 4).bytes();
    sim_fast_apart_set(Some(eighth));
    assert_eq!(display_fast_apart_area(), eighth);
    let id = "test.ki.apart";
    let mut a = asked_open(id, &corners, 10_000);
    assert_eq!(presents_of_tick(&mut a, 10_100), vec![(ui, both)], "after a rest, at full depth: whole");
    let apart = vec![(fast, top), (fast, bottom)];
    assert_eq!(presents_of_tick(&mut a, 10_200), apart, "back to back, fast: each corner its own refresh");
    assert_eq!(presents_of_tick(&mut a, 10_300), apart);
    assert_eq!(presents_of_tick(&mut a, 10_449), vec![]);
    assert_eq!(presents_of_tick(&mut a, 10_450), vec![(RefreshMode::Clean, both)], "one clean of all they covered");
    app_done(a, id);
    // three: the two near the top one part (their box of 240 x 240 is under the area), the far one another
    let id = "test.ki.apart.three";
    let mut a = asked_open(id, &changing_squares(&[(100, 100, 40), (300, 300, 40), (1700, 2300, 40)], 3).bytes(), 10_000);
    assert_eq!(presents_of_tick(&mut a, 10_100), vec![(ui, rect_union(top, bottom))]);
    assert_eq!(presents_of_tick(&mut a, 10_200), vec![(fast, Rect { x: 100, y: 100, w: 240, h: 240 }), (fast, bottom)]);
    app_done(a, id);
    // one large part and a small one far from it: apart, the large one first
    let id = "test.ki.apart.large";
    let mut a = asked_open(id, &changing_squares(&[(0, 0, 800), (1700, 2300, 40)], 3).bytes(), 10_000);
    assert_eq!(presents_of_tick(&mut a, 10_100), vec![(ui, rect_union(sq(0, 0, 800), bottom))]);
    assert_eq!(presents_of_tick(&mut a, 10_200), vec![(fast, sq(0, 0, 800)), (fast, bottom)]);
    app_done(a, id);
    // whole: one change, small or as large as the area; two far apart each as large as it; a pass at full depth
    for (k, squares) in [vec![(100, 100, 40)], vec![(0, 0, 800)], vec![(0, 0, 800), (1000, 1600, 800)]].into_iter().enumerate() {
        let id = format!("test.ki.apart.whole.{k}");
        let mut a = asked_open(&id, &changing_squares(&squares, 3).bytes(), 10_000);
        let whole = squares.iter().fold(RECT_EMPTY, |r, &(x, y, side)| rect_union(r, sq(x, y, side)));
        assert_eq!(presents_of_tick(&mut a, 10_100), vec![(ui, whole)], "{squares:?}");
        assert_eq!(presents_of_tick(&mut a, 10_200), vec![(fast, whole)], "{squares:?}");
        app_done(a, &id);
    }
    // where the platform answers 0, as the Kindle and the simulator do: whole
    sim_fast_apart_set(None);
    assert_eq!(display_fast_apart_area(), 0);
    let id = "test.ki.apart.none";
    let mut a = asked_open(id, &corners, 10_000);
    assert_eq!(presents_of_tick(&mut a, 10_100), vec![(ui, both)]);
    assert_eq!(presents_of_tick(&mut a, 10_200), vec![(fast, both)], "back to back, fast: whole");
    assert_eq!(presents_of_tick(&mut a, 10_300), vec![(fast, both)]);
    assert_eq!(presents_of_tick(&mut a, 10_450), vec![(RefreshMode::Clean, both)]);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// What waits to be refreshed from before a pass refreshed apart goes out alone before the pass's first part where the
/// two together would be a box of the area or more, so that each refresh stays of the quick kind: here the last part of
/// the pass before, drawn with no flush between, as two passes in one tick would be. The first part joins what waits
/// where their box stays under the area, or where what waits holds it already (a Full of the screen), as a pass
/// refreshed whole joins what waits.
#[cfg(feature = "sim")]
#[test]
fn what_waits_before_a_pass_refreshed_apart_goes_out_alone_where_its_first_part_would_make_it_large() {
    let root = fresh_root("apartwaits");
    sim_fast_apart_set(Some(apart_panel()));
    let (fast, full) = (RefreshMode::Fast, RefreshMode::Full);
    let sq = |x: i32, y: i32, side: i32| Rect { x, y, w: side, h: side };
    let (top, bottom) = (sq(100, 100, 40), sq(1700, 2300, 40));
    let id = "test.ki.apart.waits";
    let mut a = asked_open(id, &changing_squares(&[(100, 100, 40), (1700, 2300, 40)], 6).bytes(), 10_000);
    assert_eq!(presents_of_tick(&mut a, 10_100), vec![(RefreshMode::Ui, rect_union(top, bottom))]);
    // two passes back to back, fast, and one flush after both: the second's top part does not join the bottom part the
    // first left waiting, whose box with it is most of the screen
    sim_clock_set(Some(10_200));
    a.dirty = RECT_EMPTY;
    let _ = grimoire::sim_sdl::sim_present_log(true);
    grimoire::apphost::apphost_tick(&mut a, 10_200);
    assert_eq!((a.dirty, a.dirty_mode), (bottom, fast), "the first pass's last part waits for the flush");
    sim_clock_set(Some(10_300));
    grimoire::apphost::apphost_tick(&mut a, 10_300);
    app_flush(&mut a);
    let sent: Vec<(RefreshMode, Rect)> = grimoire::sim_sdl::sim_present_log(false).into_iter().map(|(_, mode, r)| (mode, r)).collect();
    assert_eq!(sent, vec![(fast, top), (fast, bottom), (fast, top), (fast, bottom)]);
    // what waits near the top part: their box is under the area, so the part joins it
    let near = sq(200, 200, 40);
    assert_eq!(presents_of_tick_after(&mut a, 10_400, &[(near, fast)]), vec![(fast, rect_union(near, top)), (fast, bottom)]);
    // a Full of the screen waits: it holds the top part, which joins it
    let screen = Rect::new(0, 0, SCREEN.0, SCREEN.1);
    assert_eq!(presents_of_tick_after(&mut a, 10_500, &[(screen, full)]), vec![(full, screen), (fast, bottom)]);
    assert_eq!(presents_of_tick(&mut a, 10_649), vec![]);
    assert_eq!(presents_of_tick(&mut a, 10_650), vec![(RefreshMode::Clean, rect_union(top, bottom))], "one clean of all they covered");
    sim_fast_apart_set(None);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// wasm's `unreachable`: a trap, which stops the module.
#[cfg(feature = "sim")]
const UNREACHABLE: u8 = 0x00;

/// A fast pass that stops the module (a trap here; a budget used up is the same) is refreshed whole, never apart, as on
/// a platform that answers 0: what it left (the body white, where the module drew nothing) waits for the flush that
/// follows the tick. A press's pass closes the app in its own tick, so the Library's Full refresh is all that goes
/// out; a pass the app asked for goes out as the one box, and the next tick closes the app.
#[cfg(feature = "sim")]
#[test]
fn a_fast_pass_that_stops_the_module_is_refreshed_whole() {
    let root = fresh_root("apartstop");
    let eighth = apart_panel();
    let sq = |x: i32, y: i32, side: i32| Rect { x, y, w: side, h: side };
    let both = rect_union(sq(100, 100, 40), sq(1700, 2300, 40));
    let screen = Rect::new(0, 0, SCREEN.0, SCREEN.1);
    // (the squares at opposite corners; every event owes a pass, and the pass `stop` stops the module)
    let stopping = |until: i32, stop: i32| {
        let mut k = changing_squares(&[(100, 100, 40), (1700, 2300, 40)], until);
        k.event = Some(i(1));
        k.code[0].extend(when(seq(&[load(R_AT), i(stop), vec![EQ]]), vec![UNREACHABLE]));
        k.bytes()
    };
    for (n, area) in [Some(eighth), None].into_iter().enumerate() {
        sim_fast_apart_set(area);
        // a press's pass, fast, the second: it stops the module, and the app closes in that tick
        let id = format!("test.ki.apart.stop.{n}");
        let mut a = asked_open(&id, &stopping(1, 2), 10_000);
        sim_clock_set(Some(10_100));
        assert!(grimoire::apphost::apphost_event(&mut a, &InEvent { type_: InType::TouchDown, x: 900.0, y: 1200.0, t_ms: 10_100, ..Default::default() }));
        assert_eq!(presents_of_tick(&mut a, 10_100), vec![], "{area:?}: no pass while the contact may be a tap");
        assert_eq!(presents_of_tick(&mut a, 10_100 + HOLD_MS), vec![(RefreshMode::Full, screen)], "{area:?}: the Library's refresh alone, none of the white");
        assert!(!grimoire::apphost::apphost_open(&a), "{area:?}: closed");
        assert!(a.toast.as_str().starts_with("The app stopped"), "{area:?}: {}", a.toast.as_str());
        app_done(a, &id);
        // a pass the app asked for, back to back (fast), the third: the one box; the next tick closes the app
        let id = format!("test.ki.apart.stopasked.{n}");
        let mut a = asked_open(&id, &stopping(3, 3), 10_000);
        assert_eq!(presents_of_tick(&mut a, 10_100), vec![(RefreshMode::Ui, both)], "{area:?}");
        assert_eq!(presents_of_tick(&mut a, 10_200), vec![(RefreshMode::Fast, both)], "{area:?}: whole");
        assert!(grimoire::apphost::apphost_open(&a), "{area:?}: open until the next tick");
        assert_eq!(presents_of_tick(&mut a, 10_300), vec![(RefreshMode::Full, screen)], "{area:?}");
        assert!(!grimoire::apphost::apphost_open(&a), "{area:?}: closed");
        app_done(a, &id);
    }
    sim_fast_apart_set(None);
    sim_clock_set(None);
    let _ = std::fs::remove_dir_all(root);
}

/// A pass an app asks for while what fast refreshes covered still waits for its clean is refreshed fast, however long
/// since the last: here a held contact's paced pass refreshed fast, and the request comes 300 ms later with the finger
/// still down. Once the clean has gone out, the next request after a rest is at full depth again.
#[cfg(feature = "sim")]
#[test]
fn a_pass_an_app_asks_for_while_fast_refreshes_wait_for_their_clean_is_fast() {
    let root = fresh_root("askedheld");
    let id = "test.ki.askedheld";
    // (a pass a second; its square follows the touch)
    let mut a = asked_open(id, &changing_square(Host::App, 200, 1000, None).bytes(), 10_000);
    let touch = |a: &mut App, type_: InType, t: u32| {
        sim_clock_set(Some(t));
        assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x: 900.0, y: 1200.0, t_ms: t, ..Default::default() }));
    };
    let held = Rect::new(800, 1100, 200, 200);
    assert_eq!(asked_tick(&mut a, 11_000), Some((ASKED_SQUARE, RefreshMode::Ui)));
    touch(&mut a, InType::TouchDown, 11_100);
    assert_eq!(asked_tick(&mut a, 11_100), None, "no pass while the contact may be a tap");
    assert_eq!(asked_tick(&mut a, 11_100 + HOLD_MS), Some((Rect::new(100, 100, 900, 1200), RefreshMode::Fast)), "the press's pass: the square moved, fast");
    assert_eq!(asked_tick(&mut a, 12_000), Some((held, RefreshMode::Fast)), "the request with the press's fast refresh owed its clean: fast");
    touch(&mut a, InType::TouchUp, 12_100);
    assert_eq!(asked_tick(&mut a, 12_100), Some((held, RefreshMode::Fast)), "the lift's pass, fast: the press's fast refreshes wait for their clean (#515)");
    assert_eq!(asked_tick(&mut a, 12_249), None);
    assert_eq!(asked_tick(&mut a, 12_250), Some((Rect::new(100, 100, 900, 1200), RefreshMode::Clean)), "the clean of both fast refreshes");
    assert_eq!(asked_tick(&mut a, 13_000), Some((held, RefreshMode::Ui)), "the next request after a rest: full depth");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The rest before a pass an app asks for counts from its last fast refresh too, an input pass's among them: with the
/// pen near (a pause of 1.5 s), a request 400 ms after a press's fast refresh is back to back, though its clean has
/// gone out and the app's last request was 2 s before.
#[cfg(feature = "sim")]
#[test]
fn a_pass_an_app_asks_for_within_the_pause_of_an_input_passs_fast_refresh_is_fast() {
    let root = fresh_root("askedinput");
    let id = "test.ki.askedinput";
    // (a pass every 2 s; its square follows the touch)
    let mut a = asked_open(id, &changing_square(Host::App, 200, 2000, None).bytes(), 10_000);
    let touch = |a: &mut App, type_: InType, t: u32| {
        sim_clock_set(Some(t));
        assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x: 900.0, y: 1200.0, t_ms: t, ..Default::default() }));
    };
    let held = Rect::new(800, 1100, 200, 200);
    assert_eq!(asked_tick(&mut a, 12_000), Some((ASKED_SQUARE, RefreshMode::Ui)));
    touch(&mut a, InType::TouchDown, 13_000);
    assert_eq!(asked_tick(&mut a, 13_000), None);
    assert_eq!(asked_tick(&mut a, 13_000 + HOLD_MS), Some((Rect::new(100, 100, 900, 1200), RefreshMode::Fast)), "the press's pass, fast");
    touch(&mut a, InType::TouchUp, 13_700);
    assert_eq!(asked_tick(&mut a, 13_700), Some((held, RefreshMode::Fast)), "the lift's pass, fast: the press's fast refresh waits for its clean (#515)");
    assert_eq!(asked_tick(&mut a, 13_850), Some((Rect::new(100, 100, 900, 1200), RefreshMode::Clean)), "its clean, the pen away");
    grimoire::status::status_pen(&InEvent { type_: InType::PenHover, x: 300.0, y: 300.0, ..Default::default() });
    assert_eq!(asked_tick(&mut a, 14_000), Some((held, RefreshMode::Fast)), "400 ms after the fast refresh, the pen near: fast");
    grimoire::status::status_pen(&InEvent { type_: InType::PenLeave, ..Default::default() });
    assert_eq!(asked_tick(&mut a, 14_150), Some((held, RefreshMode::Clean)), "cleaned once the pen has left");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// Ticks every `step` ms from `base + from` to `base + to` (on the wrapping clock), and the refreshes they sent, each
/// at its time after `base`; each refresh's rect is checked to be `rect`.
#[cfg(feature = "sim")]
fn asked_run(a: &mut App, base: u32, from: u32, to: u32, step: u32, rect: Rect) -> Vec<(u32, RefreshMode)> {
    let mut out = Vec::new();
    let mut k = from;
    while k <= to {
        if let Some((r, m)) = asked_tick(a, base.wrapping_add(k)) {
            assert_eq!(r, rect, "the refresh at +{k}");
            out.push((k, m));
        }
        k += step;
    }
    out
}

/// A pass an app asks for that changes nothing neither refreshes nor counts toward "back to back": an app whose passes
/// come every 100 ms and change its square on every other one changes it every 200 ms, more than the pause, so each
/// change is after a rest, at full depth, and nothing is ever cleaned (the review's probe r1).
#[cfg(feature = "sim")]
#[test]
fn a_pass_an_app_asks_for_that_changes_nothing_does_not_count_toward_back_to_back() {
    let root = fresh_root("askedother");
    let id = "test.ki.askedother";
    let module = square(Host::App, 200, gray_of(seq(&[load(value(V_PASSES)), i(2), vec![DIV_U]])), Some((100, Some(12))));
    let mut a = asked_open(id, &module.bytes(), 10_000);
    let got = asked_run(&mut a, 10_000, 10, 2_500, 10, ASKED_SQUARE);
    let ui = RefreshMode::Ui;
    assert_eq!(got, vec![(100, ui), (300, ui), (500, ui), (700, ui), (900, ui), (1_100, ui)], "one full-depth refresh a change, no fast one, no clean");
    assert!(a.app_view.status().starts_with("p012 "), "{}", a.app_view.status());
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// An animation (a pass every 100 ms) with one frame in the middle that changes nothing: that frame, back to back,
/// holds the owed clean back, so the animation is cleaned exactly once, the pause after its last frame.
#[cfg(feature = "sim")]
#[test]
fn an_animation_with_a_frame_that_changes_nothing_is_cleaned_once_after_it_stops() {
    let root = fresh_root("askedheldframe");
    let id = "test.ki.askedheldframe";
    // (its fifth pass draws the fourth's gray again: the count less one from the fifth on)
    let count = seq(&[load(value(V_PASSES)), load(value(V_PASSES)), i(5), vec![GE_U], vec![SUB]]);
    let mut a = asked_open(id, &square(Host::App, 200, gray_of(count), Some((100, Some(9)))).bytes(), 10_000);
    let got = asked_run(&mut a, 10_000, 10, 2_000, 10, ASKED_SQUARE);
    let (ui, fast, clean) = (RefreshMode::Ui, RefreshMode::Fast, RefreshMode::Clean);
    assert_eq!(
        got,
        vec![(100, ui), (200, fast), (300, fast), (500, fast), (600, fast), (700, fast), (800, fast), (950, clean)],
        "the frame at +400 changed nothing, and no clean came at +450"
    );
    assert!(a.app_view.status().starts_with("p009 "), "{}", a.app_view.status());
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// An app that asks for a pass every 100 ms and changes its square once a second (a poll): with the pen away each
/// change is after a rest, one full-depth refresh and no clean. With the pen near (a pause of 1.5 s) each change is
/// back to back, fast, and the polls back to back hold the clean back; once the pen has left, the clean comes 150 ms
/// after the last poll back to back, and each change is at full depth again (the review's probe r2).
#[cfg(feature = "sim")]
#[test]
fn an_app_that_polls_every_100_ms_and_changes_once_a_second_gets_one_full_depth_refresh_a_change() {
    let root = fresh_root("askedpoll");
    let id = "test.ki.askedpoll";
    let module = square(Host::App, 200, gray_of(seq(&[load(value(V_PASSES)), i(10), vec![DIV_U]])), Some((100, None)));
    let mut a = asked_open(id, &module.bytes(), 10_000);
    let (ui, fast, clean) = (RefreshMode::Ui, RefreshMode::Fast, RefreshMode::Clean);
    let away = asked_run(&mut a, 10_000, 10, 3_500, 10, ASKED_SQUARE);
    assert_eq!(away, vec![(900, ui), (1_900, ui), (2_900, ui)], "the pen away");
    grimoire::status::status_pen(&InEvent { type_: InType::PenHover, x: 900.0, y: 1200.0, ..Default::default() });
    let near = asked_run(&mut a, 10_000, 3_510, 7_000, 10, ASKED_SQUARE);
    grimoire::status::status_pen(&InEvent { type_: InType::PenLeave, ..Default::default() });
    assert_eq!(near, vec![(3_900, fast), (4_900, fast), (5_900, fast), (6_900, fast)], "the pen near");
    let gone = asked_run(&mut a, 10_000, 7_010, 9_000, 10, ASKED_SQUARE);
    assert_eq!(gone, vec![(7_150, clean), (7_900, ui), (8_900, ui)], "the pen gone");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A pass an app asks for between a lift and the clean it owes is fast, though the last fast refresh was more than the
/// pause before it: something is owed a clean (the review's probe r9). The clean then comes the pause after it.
#[cfg(feature = "sim")]
#[test]
fn a_pass_an_app_asks_for_between_a_lift_and_its_clean_is_fast() {
    let root = fresh_root("askedlift");
    let id = "test.ki.askedlift";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 1000, None).bytes(), 10_000);
    let touch = |a: &mut App, type_: InType, t: u32| {
        sim_clock_set(Some(t));
        assert!(grimoire::apphost::apphost_event(a, &InEvent { type_, x: 900.0, y: 1200.0, t_ms: t, ..Default::default() }));
    };
    let held = Rect::new(800, 1100, 200, 200);
    assert_eq!(asked_tick(&mut a, 11_000), Some((ASKED_SQUARE, RefreshMode::Ui)));
    touch(&mut a, InType::TouchDown, 11_010);
    let pressed = asked_run(&mut a, 10_000, 1_010, 1_890, 10, Rect::new(100, 100, 900, 1200));
    assert_eq!(pressed, vec![(1_010 + HOLD_MS, RefreshMode::Fast)], "the press's pass, fast");
    touch(&mut a, InType::TouchUp, 11_900);
    assert_eq!(asked_tick(&mut a, 11_900), Some((held, RefreshMode::Fast)), "the lift's pass, fast: the press's fast refresh waits for its clean (#515)");
    assert_eq!(asked_tick(&mut a, 12_000), Some((held, RefreshMode::Fast)), "390 ms after the press's fast refresh, 100 ms into the lift's pause: fast");
    let after = asked_run(&mut a, 10_000, 2_010, 2_500, 10, Rect::new(100, 100, 900, 1200));
    assert_eq!(after, vec![(2_150, RefreshMode::Clean)], "one clean, the pause after the request's fast refresh");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A key pressed for an open app at `t` by the app's clock (`app_key` and KEY, which the modules here answer 1).
#[cfg(feature = "sim")]
fn key_at(a: &mut App, code: i32, t: u32) {
    sim_clock_set(Some(t));
    grimoire::apphost::apphost_key(a, code, 0, true, 0);
}

/// The pass a key owes an app that animates (its passes back to back, 100 ms apart) is refreshed fast, as its frames
/// are, and cleaned once with them after the last; it moves the app's last fast refresh as a frame does. In an app
/// that is not animating (a pass a second, each after a rest) it is refreshed at full depth, as before, and owes
/// nothing (#515).
#[cfg(feature = "sim")]
#[test]
fn a_keys_pass_is_fast_while_an_app_animates_and_at_full_depth_after_a_rest() {
    let root = fresh_root("keyfast");
    let (ui, fast, clean) = (RefreshMode::Ui, RefreshMode::Fast, RefreshMode::Clean);
    // (passes 100 ms apart while it has drawn fewer than seven, each changing the square: the launch's, 10_100,
    // 10_200, the key's, 10_300, 10_400 and 10_500, the last asking for none)
    let id = "test.ki.keyfast";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(7)).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_100), Some((ASKED_SQUARE, ui)));
    assert_eq!(asked_tick(&mut a, 10_200), Some((ASKED_SQUARE, fast)));
    key_at(&mut a, 30, 10_240);
    assert_eq!(asked_tick(&mut a, 10_240), Some((ASKED_SQUARE, fast)), "the key's pass, 40 ms after a frame: fast");
    let got = asked_run(&mut a, 10_000, 250, 1_000, 10, ASKED_SQUARE);
    assert_eq!(got, vec![(300, fast), (400, fast), (500, fast), (650, clean)], "the frames go on; one clean after the last");
    assert!(a.app_view.status().starts_with("p007 "), "{}", a.app_view.status());
    // after a rest: the key's pass at full depth, and no clean
    key_at(&mut a, 30, 11_000);
    assert_eq!(asked_tick(&mut a, 11_000), Some((ASKED_SQUARE, ui)), "not animating: full depth");
    assert_eq!(asked_run(&mut a, 10_000, 1_010, 2_000, 10, ASKED_SQUARE), vec![], "nothing owed a clean");
    app_done(a, id);
    // a key 140 ms after the last frame of an animation that stopped, before its clean: fast (a clean is owed), and
    // the clean waits the pause after it
    let id = "test.ki.keyfast.end";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(3)).bytes(), 10_000);
    assert_eq!(asked_run(&mut a, 10_000, 10, 200, 10, ASKED_SQUARE), vec![(100, ui), (200, fast)]);
    key_at(&mut a, 30, 10_340);
    assert_eq!(asked_tick(&mut a, 10_340), Some((ASKED_SQUARE, fast)));
    assert_eq!(asked_run(&mut a, 10_000, 350, 1_000, 10, ASKED_SQUARE), vec![(490, clean)]);
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The fast pass a key owes an app that animates waits while the panel's last fast refresh still shows, as every pass
/// input owes does, and is drawn once it has ended (#515).
#[cfg(feature = "sim")]
#[test]
fn a_keys_fast_pass_while_an_app_animates_waits_while_the_last_fast_refresh_shows() {
    let root = fresh_root("keybusy");
    let id = "test.ki.keybusy";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, None).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_100), Some((ASKED_SQUARE, RefreshMode::Ui)));
    assert_eq!(asked_tick(&mut a, 10_200), Some((ASKED_SQUARE, RefreshMode::Fast)));
    sim_fast_busy_set(true);
    key_at(&mut a, 30, 10_220);
    assert_eq!(asked_tick(&mut a, 10_220), None, "the last fast refresh still shows");
    assert_eq!(asked_tick(&mut a, 10_260), None);
    sim_fast_busy_set(false);
    assert_eq!(asked_tick(&mut a, 10_270), Some((ASKED_SQUARE, RefreshMode::Fast)), "once it has ended: fast");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// The fast passes keys owe an app that animates are not counted toward the whole-screen Full that every 30th
/// full-depth refresh becomes (app.rs app_flush); a key's pass after a rest is, as before (#515).
#[cfg(feature = "sim")]
#[test]
fn a_keys_fast_pass_while_an_app_animates_is_not_counted_toward_the_cleaning_full() {
    let root = fresh_root("keyfull");
    let (mut w, mut h) = SCREEN;
    grimoire::sim_sdl::display_set_orientation(0, &mut w, &mut h);
    let id = "test.ki.keyfull";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 100, Some(13)).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_100), Some((ASKED_SQUARE, RefreshMode::Ui)));
    grimoire::app::app_flush(&mut a);
    a.ui_refreshes_since_full = 29;
    // (keys 50 ms after each frame; each frame and each key's pass refreshed fast and flushed)
    for n in 1..=5u32 {
        let t = 10_100 + n * 100;
        assert_eq!(asked_tick(&mut a, t), Some((ASKED_SQUARE, RefreshMode::Fast)), "frame {n}");
        grimoire::app::app_flush(&mut a);
        key_at(&mut a, 30, t + 50);
        assert_eq!(asked_tick(&mut a, t + 50), Some((ASKED_SQUARE, RefreshMode::Fast)), "key {n}");
        grimoire::app::app_flush(&mut a);
    }
    assert_eq!(a.ui_refreshes_since_full, 29, "no fast pass counted");
    app_done(a, id);
    // after a rest a key's pass is a full-depth refresh, counted: the 30th is the Full
    let id = "test.ki.keyfull.rest";
    let mut a = asked_open(id, &changing_square(Host::App, 200, 1000, Some(2)).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 11_000), Some((ASKED_SQUARE, RefreshMode::Ui)));
    grimoire::app::app_flush(&mut a);
    a.ui_refreshes_since_full = 29;
    key_at(&mut a, 30, 12_000);
    assert_eq!(asked_tick(&mut a, 12_000), Some((ASKED_SQUARE, RefreshMode::Ui)));
    grimoire::app::app_flush(&mut a);
    assert_eq!(a.ui_refreshes_since_full, 0, "counted, and the 30th became the Full");
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}

/// A request an app makes in the pass a key owes is due its delay after the call that asked, not in the tick that drew
/// that pass: the tick reads the clock at its start, and the pass runs later (#515). Here the tick is given a time 5 ms
/// before the clock the module reads.
#[cfg(feature = "sim")]
#[test]
fn a_request_made_in_a_keys_pass_is_not_due_in_the_same_tick() {
    let root = fresh_root("keyask");
    let id = "test.ki.keyask";
    // (a square that changes with each pass, asking for one 300 ms after each)
    let mut a = asked_open(id, &changing_square(Host::App, 200, 300, None).bytes(), 10_000);
    assert_eq!(asked_tick(&mut a, 10_300), Some((ASKED_SQUARE, RefreshMode::Ui)));
    key_at(&mut a, 30, 11_000);
    sim_clock_set(Some(11_005));
    a.dirty = RECT_EMPTY;
    grimoire::apphost::apphost_tick(&mut a, 11_000);
    assert_eq!((a.dirty, a.dirty_mode), (ASKED_SQUARE, RefreshMode::Ui), "the key's pass, once");
    assert!(a.app_view.status().starts_with("p003 "), "{}: one pass for the key, none more in its tick", a.app_view.status());
    assert_eq!(asked_tick(&mut a, 11_304), None, "not before 300 ms after the call that asked");
    assert_eq!(asked_tick(&mut a, 11_305), Some((ASKED_SQUARE, RefreshMode::Ui)));
    sim_clock_set(None);
    app_done(a, id);
    let _ = std::fs::remove_dir_all(root);
}
