//! Settings > Gestures > Fingers and pen (issue #535): what the pen does while fingers are held still on the
//! page (touchgest.rs's chords), each slot's pick sheet, and the writing hand. A child of library.rs (its
//! `#[path]` module), so it draws with the Settings pages' own rows and cards; it sits at the top of rust/src
//! for `make l10n`'s xgettext glob.

use super::*;

/// The Gestures page's row (`gestures.chords`), which opens the Fingers and pen sheet.
pub(super) const H_GESTURES_CHORDS: i32 = 535;
/// A slot's row (`chords.page`, `chords.edge`, `chords.one`; arg: CHORD_PAGE, CHORD_EDGE, CHORD_ONE).
pub(super) const H_CHORDS_SLOT: i32 = 536;
/// The writing hand's row (`chords.hand`).
pub(super) const H_CHORDS_HAND: i32 = 537;
/// A pick sheet's card (`chord-pick.N`, N from 0 in the list's order).
pub(super) const H_CHORD_PICK: i32 = 538;
/// A pick sheet's Back (`chord-pick.back`), to the Fingers and pen sheet.
pub(super) const H_CHORD_PICK_BACK: i32 = 539;

/// The pick sheet's subject (LibraryState.chord_pick): the writing hand, else the slot (CHORD_*).
pub(super) const CHORD_PICK_HAND: i32 = 0;

/// A choice's name on a row and a card: "Off", or the action's label.
fn choice_label(action: i32) -> &'static str {
    if action == 0 {
        // TRANSLATORS: Settings > Gestures > Fingers and pen: a place for the fingers that does nothing (a card
        // about 640 px wide at 44 px, and after "Two fingers on the page: ").
        c_("chord", "Off")
    } else {
        action_label(action)
    }
}

fn hand_label(right: bool) -> &'static str {
    if right {
        // TRANSLATORS: Settings > Gestures > Fingers and pen: the writing hand is the left one, so the fingers rest on the
        // right (a card about 640 px wide at 44 px, and after "Writing hand: ").
        c_("hand", "Left")
    } else {
        // TRANSLATORS: Settings > Gestures > Fingers and pen: the writing hand is the right one (the built-in).
        c_("hand", "Right")
    }
}

/// A slot's title: the pick sheet's, and its row's start.
fn slot_title(slot: i32, right: bool) -> &'static str {
    match slot {
        // TRANSLATORS: Settings > Gestures > Fingers and pen: a pick sheet's title (the header, about 1000 px at 44 px
        // bold): what the pen does while two fingers are held still on the page.
        CHORD_PAGE => tr("Two fingers on the page"),
        // TRANSLATORS: a pick sheet's title (the header): two fingers held still at the right edge of the screen,
        // for a left-handed writer.
        CHORD_EDGE if right => tr("Two fingers at the right edge"),
        // TRANSLATORS: a pick sheet's title (the header): two fingers held still at the left edge of the screen.
        CHORD_EDGE => tr("Two fingers at the left edge"),
        // TRANSLATORS: a pick sheet's title (the header): one finger held still on the page.
        CHORD_ONE => tr("One finger"),
        // TRANSLATORS: a pick sheet's title (the header): which hand holds the pen (Right or Left).
        _ => tr("Writing hand"),
    }
}

/// A slot's row on the Fingers and pen sheet: "Two fingers on the page: Select (lasso)".
fn slot_row(slot: i32, right: bool, action: i32) -> String {
    let fmt = match slot {
        // TRANSLATORS: Settings > Gestures > Fingers and pen, a row (about 1300 px at 44 px bold): %s is what the pen
        // does while two fingers are held still on the page (an action's name, or Off).
        CHORD_PAGE => tr("Two fingers on the page: %s"),
        // TRANSLATORS: a row of the same sheet: two fingers held still at the right edge (a left-handed writer).
        CHORD_EDGE if right => tr("Two fingers at the right edge: %s"),
        // TRANSLATORS: a row of the same sheet: two fingers held still at the left edge (a right-handed writer).
        CHORD_EDGE => tr("Two fingers at the left edge: %s"),
        // TRANSLATORS: a row of the same sheet: one finger held still on the page, then one stroke of the pen.
        _ => tr("One finger: %s"),
    };
    cformat!(fmt, choice_label(action))
}

/// The Gestures page's row for the sheet.
pub(super) fn chords_menu_row() -> MenuRow {
    // TRANSLATORS: Settings > Gestures, a row (about 1300 px at 44 px bold), and the sheet it opens's title: what the
    // pen does while fingers are held still on the page.
    menu_row(IconKind::Gestures, tr("Fingers and pen"), H_GESTURES_CHORDS, 0, ButtonStyle::Plain)
}

/// The Fingers and pen sheet's rows: the three slots, the writing hand, then the hints (not rows: greyed out).
fn sheet_rows(a: &App) -> Vec<MenuRow> {
    let right = gesturemap_chord_right(&a.gestures);
    let mut rows = Vec::with_capacity(7);
    for slot in [CHORD_PAGE, CHORD_EDGE, CHORD_ONE] {
        let action = gesturemap_chord(&a.gestures, slot);
        rows.push(menu_row(IconKind::Gestures, &slot_row(slot, right, action), H_CHORDS_SLOT, slot, ButtonStyle::Plain));
    }
    // TRANSLATORS: Settings > Gestures > Fingers and pen, a row (about 1300 px at 44 px bold): %s is Right or Left,
    // the hand that holds the pen (the fingers rest on the other side).
    let hand = cformat!(tr("Writing hand: %s"), hand_label(right));
    rows.push(menu_row(IconKind::Pencil, &hand, H_CHORDS_HAND, 0, ButtonStyle::Plain));
    // TRANSLATORS: the hint below the Fingers and pen sheet's rows (about 1300 px at 44 px bold, or two lines at 34 px).
    let hint = tr("Hold the fingers still until rings show around them, then use the pen. Lift them and the pen goes back to its tool.");
    rows.push(menu_row(IconKind::None, hint, H_NONE, 0, ButtonStyle::Disabled));
    // TRANSLATORS: a second hint on the same sheet (about 1300 px at 44 px bold, or two lines at 34 px): one finger
    // held still gives the pen one stroke, and the pen must start far from the finger.
    let one = tr("One finger works for one stroke, with the pen started well away from it.");
    rows.push(menu_row(IconKind::None, one, H_NONE, 0, ButtonStyle::Disabled));
    if !a.settings.gestures {
        // TRANSLATORS: a hint on the same sheet while Settings > Gestures' switch is off (about 1300 px at 44 px bold,
        // or two lines at 34 px).
        let off = tr("Gestures are off: these wait until they are on.");
        rows.push(menu_row(IconKind::None, off, H_NONE, 0, ButtonStyle::Disabled));
    }
    rows
}

pub(super) fn draw_chords_sheet(a: &mut App) {
    let rows = sheet_rows(a);
    draw_settings_menu(a, tr("Fingers and pen"), &rows);
}

/// A pick sheet's cards: the twelve choices for a slot (a value from the file that is not one of them marks no
/// card), or Right and Left for the writing hand.
fn pick_rows(a: &App, pick: i32) -> Vec<(String, i32, bool)> {
    if pick == CHORD_PICK_HAND {
        let right = gesturemap_chord_right(&a.gestures);
        return vec![(hand_label(false).to_string(), 0, !right), (hand_label(true).to_string(), 1, right)];
    }
    let cur = gesturemap_chord(&a.gestures, pick);
    CHORD_CHOICES.iter().enumerate().map(|(i, &act)| (choice_label(act).to_string(), i as i32, act == cur)).collect()
}

pub(super) fn draw_chord_pick(a: &mut App) {
    let pick = lib(a).chord_pick;
    let rows = pick_rows(a, pick);
    let title = slot_title(pick, gesturemap_chord_right(&a.gestures));
    draw_pick_sheet(a, title, &rows, H_CHORD_PICK, H_CHORD_PICK_BACK);
}

/// The sheet's taps: true when `id` was one of its hits.
pub(super) fn chords_tap(a: &mut App, id: i32, arg: i32) -> bool {
    match id {
        H_GESTURES_CHORDS => open_modal(a, Modal::FingersPen),
        H_CHORDS_SLOT => {
            lib(a).chord_pick = clampi(arg, CHORD_PAGE, CHORD_ONE);
            open_modal(a, Modal::ChordPick);
        }
        H_CHORDS_HAND => {
            lib(a).chord_pick = CHORD_PICK_HAND;
            open_modal(a, Modal::ChordPick);
        }
        H_CHORD_PICK => {
            let pick = lib(a).chord_pick;
            let mut next = a.gestures.clone();
            let r = if pick == CHORD_PICK_HAND {
                gesturemap_chord_set_side(&mut next, arg == 1)
            } else {
                CHORD_CHOICES.get(arg as usize).map_or(-1, |&act| gesturemap_chord_set(&mut next, pick, act))
            };
            if r < 0 {
                app_toast(a, tr("Couldn't save gestures."), 3000);
            } else {
                save_gesture_map(a, next);
            }
            open_modal(a, Modal::FingersPen);
        }
        H_CHORD_PICK_BACK => open_modal(a, Modal::FingersPen),
        _ => return false,
    }
    true
}

/// The hits' names for `ui_at` (library.rs's table): "" for none of the sheet's.
pub(super) fn chords_hit_name(id: i32, arg: i32, out: &mut String) {
    match id {
        H_GESTURES_CHORDS => out.push_str("gestures.chords"),
        H_CHORDS_SLOT => {
            out.push_str("chords.");
            out.push_str(touchgest_chord_slot_name(arg));
        }
        H_CHORDS_HAND => out.push_str("chords.hand"),
        H_CHORD_PICK => {
            out.push_str("chord-pick.");
            out.push_str(&arg.to_string());
        }
        H_CHORD_PICK_BACK => out.push_str("chord-pick.back"),
        _ => {}
    }
}

/// `library.sheet` on the sheets: "fingers-pen", or "fingers-pen.page|edge|one|hand" on a pick sheet.
pub(super) fn chords_sheet_name(s: &LibraryState, out: &mut String) -> bool {
    match s.modal {
        Modal::FingersPen => out.push_str("fingers-pen"),
        Modal::ChordPick if s.chord_pick == CHORD_PICK_HAND => out.push_str("fingers-pen.hand"),
        Modal::ChordPick => {
            out.push_str("fingers-pen.");
            out.push_str(touchgest_chord_slot_name(s.chord_pick));
        }
        _ => return false,
    }
    true
}

/// `library.chords.page|edge|one`: the slot's action by its file name, `nothing` when off; `library.chords.hand`:
/// `right` or `left`, the writing hand. False for another key.
pub(super) fn chords_probe(a: &App, key: &str, out: &mut String) -> bool {
    let slot = match key {
        "hand" => {
            out.push_str(if gesturemap_chord_right(&a.gestures) { "left" } else { "right" });
            return true;
        }
        "page" => CHORD_PAGE,
        "edge" => CHORD_EDGE,
        "one" => CHORD_ONE,
        _ => return false,
    };
    let action = gesturemap_chord(&a.gestures, slot);
    out.push_str(if action == 0 { "nothing" } else { shortcut_action_name(action).unwrap_or("?") });
    true
}
