//! The editor's node picker, Link to... > Note... (Rust only, Grimacs, issue #492). Owned by lane L4.
//!
//! It finds the note of Grimacs's a new link goes to, or makes it. It takes the Find sheet's place (findsheet.rs):
//! the editor's FindSheet in pick mode, its keyboard ("Link to a note"), card, hits and press. Above the keyboard (or
//! under it when Link to... was docked at the top) are up to five rows (three sideways). They are the notes whose
//! titles the text finds (roam_candidates, best first; nothing typed lists them all, newest first), and once
//! something is typed that no title is, a last row "[Create] %s" that makes a note of that title from the page
//! (Template::FromPage).
//!
//! A tap on a row, or the keyboard's Done on the first row, asks for it (FsResult::Go with the row's index, then
//! nodepick_row). Cancel asks to close. Typing refreshes the text line, then the card, then the key, as in the Find
//! sheet. Its functions never reach back into the editor's state (PORTING.md, Sheets and keyboards).

use crate::prelude::*;
use crate::roam::{roam_candidates, CandidateKind};

const NP_ROW: i32 = 1;

/// A row of the picker: a note (its id and title), or Create with the title typed.
#[derive(Clone, Debug, PartialEq)]
pub enum NpRow {
    Node { id: String, title: String },
    Create(String),
    /// a file of the notes, by its path there: the list File... opens for a link of typed text (issue #405)
    File(String),
}

/// The picker's own state beside the FindSheet it is drawn in.
#[derive(Clone, Debug, Default)]
pub struct NodePick {
    pub open: bool,
    /// it lists the notes' files, not the notes
    files: bool,
    pub rows: Vec<NpRow>,
    /// the contact in progress is the keyboard's
    on_keys: bool,
    /// the most rows there is room for
    max_rows: usize,
}

fn u(v: f32) -> i32 {
    ui_px(v)
}

fn cap_of(a: &App) -> usize {
    if a.w > a.h { 3 } else { FS_ROWS }
}

/// Opens the picker with an empty field in sheet `f`, its keyboard docked with its top at top_y (0: at the bottom),
/// every note listed. The editor draws it (nodepick_draw) and refreshes it.
pub fn nodepick_open(np: &mut NodePick, f: &mut FindSheet, a: &App, top_y: i32) {
    findsheet_open_pick(f, a, top_y);
    // TRANSLATORS: the title of the keyboard of the list of notes that Link to...'s Note... opens, in its text line
    // (about 560 px at 44 px in bold): pick or make the note of Grimacs's a new link goes to.
    f.kb.title.set_cut(tr("Link to a note"));
    *np = NodePick { open: true, max_rows: cap_of(a), ..Default::default() };
    nodepick_update(np, f);
}

/// The same for File...: the files of the notes, newest first, those whose path has what is typed.
pub fn nodepick_open_files(np: &mut NodePick, f: &mut FindSheet, a: &App, top_y: i32) {
    findsheet_open_pick(f, a, top_y);
    // TRANSLATORS: the title of the keyboard of the list of files that Link to...'s File... opens, in its text line
    // (about 560 px at 44 px in bold): pick the file of the notes a link typed on a page goes to.
    f.kb.title.set_cut(tr("Link to a file"));
    *np = NodePick { open: true, files: true, max_rows: cap_of(a), ..Default::default() };
    nodepick_update(np, f);
}

fn file_rows(text: &str, max: usize) -> Vec<NpRow> {
    let typed = text.trim().to_lowercase();
    crate::roam::roam_files().into_iter().map(|(rel, _)| rel).filter(|rel| rel.to_lowercase().contains(&typed)).take(max).map(NpRow::File).collect()
}

/// The picker is gone (the sheet itself is the editor's to drop).
pub fn nodepick_close(np: &mut NodePick) {
    *np = NodePick::default();
}

/// Row i (from 0) as it is now.
pub fn nodepick_row(np: &NodePick, i: i32) -> Option<&NpRow> {
    np.rows.get(usize::try_from(i).ok()?)
}

fn row_label(r: &NpRow) -> String {
    match r {
        NpRow::Node { title, .. } => title.clone(),
        // TRANSLATORS: the last row of a list of notes (Grimacs's own, and the list Link to...'s Note... opens):
        // make a note with the title typed, %s (about 1300 px at 44 px).
        NpRow::Create(t) => cformat!(tr("[Create] %s"), t.as_str()),
        NpRow::File(rel) => rel.clone(),
    }
}

/// The rows for what the field holds, from the notes now: candidates first, Create last when the text is no
/// title. At most `max` rows.
pub fn nodepick_rows(text: &str, max: usize) -> Vec<NpRow> {
    let text = text.trim();
    let max = max.max(1);
    let cands = roam_candidates(text, false);
    let exact = cands.iter().any(|c| c.text.trim().to_lowercase() == text.to_lowercase());
    let create = !text.is_empty() && !exact;
    let mut rows: Vec<NpRow> = cands
        .into_iter()
        .filter_map(|c| match c.kind {
            CandidateKind::Node { id, .. } => Some(NpRow::Node { id, title: c.text }),
            CandidateKind::Page { .. } => None,
        })
        .take(if create { max - 1 } else { max })
        .collect();
    if create {
        rows.push(NpRow::Create(text.to_string()));
    }
    rows
}

// The card as the Find sheet lays it: rows 124 px tall with 16 px between and 16 px of padding, above the keyboard
// (its bottom 12 px above, its top no higher than 8 px) or 16 px under a keyboard docked at the top.
fn layout(f: &mut FindSheet) {
    hits_clear(&mut f.hits);
    if f.n == 0 {
        f.rect = RECT_EMPTY;
        return;
    }
    let (rh, gap, pad) = (u(124.0), u(16.0), u(16.0));
    let h = 2 * pad + f.n as i32 * rh + (f.n as i32 - 1) * gap;
    if f.kb.dock_y > 0 {
        f.rect = Rect { x: f.kb.area.x, y: f.kb.area.y + f.kb.area.h + u(16.0), w: f.kb.area.w, h };
    } else {
        let bottom = f.kb.area.y - u(12.0);
        let top = (bottom - h).max(u(8.0));
        f.rect = Rect { x: f.kb.area.x, y: top, w: f.kb.area.w, h: bottom - top };
    }
    for i in 0..f.n {
        let r = row_rect(f, i);
        hits_add(&mut f.hits, r, NP_ROW, i as i32);
    }
}

fn row_rect(f: &FindSheet, i: usize) -> Rect {
    let (rh, gap, pad) = (u(124.0), u(16.0), u(16.0));
    let y = f.rect.y + f.rect.h - pad - (f.n - i) as i32 * rh - (f.n - 1 - i) as i32 * gap;
    Rect { x: f.rect.x + pad, y, w: f.rect.w - 2 * pad, h: rh }
}

/// The rows for what the field holds now, made again (the card moved by the layout); `f.rows_dirty` is the old and
/// the new card when they changed. Returns whether they did.
pub fn nodepick_update(np: &mut NodePick, f: &mut FindSheet) -> bool {
    let before = (np.rows.clone(), f.rect);
    let max = np.max_rows.min(FS_ROWS);
    np.rows = if np.files { file_rows(f.kb.text.as_str(), max) } else { nodepick_rows(f.kb.text.as_str(), max) };
    f.n = np.rows.len();
    for (i, r) in np.rows.iter().enumerate() {
        f.rows[i] = FindRow { page: i as i32, named: matches!(r, NpRow::Node { .. }), label: FixedStr::default(), ..Default::default() };
        f.rows[i].label.set_cut(&row_label(r));
    }
    layout(f);
    let changed = before.0 != np.rows || before.1 != f.rect;
    f.rows_dirty = if changed { rect_union(before.1, f.rect) } else { RECT_EMPTY };
    changed
}

// A row each: a note's title in bold, Create in the regular face.
fn draw_rows(np: &NodePick, f: &FindSheet, a: &mut App) {
    if f.n == 0 {
        return;
    }
    let c = &mut a.screen;
    ui_panel(c, f.rect, u(24.0), u(6.0));
    let ts = ui_text_size();
    for (i, row) in np.rows.iter().enumerate().take(f.n) {
        let r = row_rect(f, i);
        ui_row_end_box(c, r, u(16.0), u(3.0), i + 1 == f.n);
        let r = ui_room(r);
        let text = Rect { x: r.x + u(30.0), y: r.y, w: r.w - u(60.0), h: r.h };
        match row {
            NpRow::Node { title, .. } => font_draw_left_name(c, FontFace::Bold, ts, text, title, 0),
            NpRow::Create(_) => font_draw_left(c, FontFace::Regular, ts, text, &row_label(row), 0),
            NpRow::File(rel) => font_draw_left_name(c, FontFace::Regular, ts, text, rel, 0),
        }
    }
}

/// Draws the picker where it meets `r`: the card and the keyboard, each only if r reaches it. Returns both (what a
/// refresh of the sheet covers). The toast keeps above the keyboard.
pub fn nodepick_draw(np: &mut NodePick, f: &mut FindSheet, a: &mut App, r: Rect) -> Rect {
    let screen = Rect { x: 0, y: 0, w: a.w, h: a.h };
    let kb_area = keyboard_modal_rect_docked(screen, f.kb.dock_y);
    // (a turn changes how many rows there is room for: the rows are made again for it)
    let cap = cap_of(a);
    if cap != np.max_rows {
        np.max_rows = cap;
        f.kb.area = kb_area;
        nodepick_update(np, f);
    }
    if rect_overlaps(r, kb_area) {
        keyboard_draw(&mut f.kb, &mut a.screen, screen);
    } else {
        f.kb.area = kb_area;
    }
    layout(f);
    if rect_overlaps(r, f.rect) {
        draw_rows(np, f, a);
    }
    if f.kb.dock_y == 0 {
        a.toast_floor = f.kb.area.y;
    }
    rect_union(f.rect, f.kb.area)
}

/// Draws the card alone, where typing changed it (the editor draws the page under it again first).
pub fn nodepick_draw_rows(np: &NodePick, f: &mut FindSheet, a: &mut App) -> Rect {
    layout(f);
    draw_rows(np, f, a);
    f.rect
}

/// A pen or finger on the picker (phase 0 down, 1 move, 2 up), as findsheet_pointer: the keyboard's contacts through
/// the split host (`rows_dirty` then says what to draw again before the key in `dirty`), a row's inverted at once and
/// asked for at a tap's lift (FsResult::Go with its index).
pub fn nodepick_pointer(np: &mut NodePick, f: &mut FindSheet, a: &mut App, ph: i32, ev: &InEvent, dirty: &mut Rect) -> FsResult {
    *dirty = RECT_EMPTY;
    f.rows_dirty = RECT_EMPTY;
    if ph == 0 {
        np.on_keys = rect_contains(f.kb.area, ev.x as i32, ev.y as i32);
        f.has_pressed = false;
        if !np.on_keys {
            press_begin(&mut f.press, ev.x, ev.y, ev.t_ms);
            if let Some(h) = hits_find(&f.hits, ev.x, ev.y).copied() {
                f.pressed = h;
                f.has_pressed = true;
                app_press_feedback(a, h.r);
            }
            return FsResult::None;
        }
    } else if !np.on_keys {
        if !f.has_pressed {
            return FsResult::None;
        }
        press_move(&mut f.press, ev.x, ev.y);
        if ph == 1 {
            return FsResult::None;
        }
        f.has_pressed = false;
        let h = f.pressed;
        canvas_invert(&mut a.screen, h.r);
        app_invalidate(a, h.r, if touch_cancelled(ev) { RefreshMode::Fast } else { RefreshMode::Ui });
        if press_is_tap(&f.press, h.r) && h.arg >= 0 && (h.arg as usize) < f.n.min(np.rows.len()) {
            return FsResult::Go(h.arg);
        }
        return FsResult::None;
    }
    let (r, d) = app_keyboard_pointer_split(a, &mut f.kb, ph, ev);
    match r {
        KbResult::Cancel => FsResult::Close,
        KbResult::Done => {
            // The first row; with none (no notes, nothing typed) the field stays as it was.
            if !np.rows.is_empty() {
                return FsResult::Go(0);
            }
            f.kb.open = true;
            keyboard_draw(&mut f.kb, &mut a.screen, Rect { x: 0, y: 0, w: a.w, h: a.h });
            app_invalidate(a, f.kb.area, RefreshMode::Fast);
            FsResult::None
        }
        KbResult::Changed => {
            if !rect_is_empty(f.kb.field_dirty) {
                nodepick_update(np, f);
            }
            *dirty = d;
            FsResult::Changed
        }
        KbResult::None | KbResult::Moved => {
            *dirty = d;
            FsResult::None
        }
    }
}

/// The finger that pressed a row is a pinch now: the row is drawn as it was. The rect to refresh (empty if none).
pub fn nodepick_cancel_press(np: &mut NodePick, f: &mut FindSheet, a: &mut App) -> Rect {
    let was = f.has_pressed;
    f.has_pressed = false;
    np.on_keys = false;
    if !was {
        return RECT_EMPTY;
    }
    canvas_invert(&mut a.screen, f.pressed.r);
    f.pressed.r
}

/// From the editor's tick while the picker is open, as findsheet_tick: a held delete's repeat makes the rows again
/// (FsResult::Changed); once typing pauses, the keyboard's grayscale refresh with the card in it.
pub fn nodepick_tick(np: &mut NodePick, f: &mut FindSheet, a: &mut App, now: u32) -> FsResult {
    if !np.open || !f.open || !f.kb.open {
        return FsResult::None;
    }
    let due = f.kb.settle_at != 0 && (now.wrapping_sub(f.kb.settle_at) as i32) >= 0 && f.kb.pressed_key < 0;
    if app_keyboard_tick(a, &mut f.kb, now) == KbResult::Changed {
        nodepick_update(np, f);
        return FsResult::Changed;
    }
    if due {
        app_invalidate(a, f.rect, RefreshMode::Ui);
    }
    FsResult::None
}

/// The runner's keys for the picker, without "editor.nodepick.": "rows" (how many it shows), "N" (row N from 1 as
/// drawn: a title, or "[Create] Tides"; empty past the last) and "id.N" (row N's note id; empty for Create).
pub fn nodepick_probe(np: &NodePick, key: &str, out: &mut String, cap: usize) -> bool {
    let row = |k: &str| k.parse::<usize>().ok().filter(|&i| np.open && i >= 1).and_then(|i| np.rows.get(i - 1));
    if key == "rows" {
        csnprintf!(out, cap, "%d", if np.open { np.rows.len() as i32 } else { 0 });
    } else if let Some(k) = key.strip_prefix("id.") {
        let v = match row(k) {
            Some(NpRow::Node { id, .. }) => id.as_str(),
            _ => "",
        };
        csnprintf!(out, cap, "%s", v);
    } else if !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()) {
        csnprintf!(out, cap, "%s", row(key).map_or(String::new(), row_label).as_str());
    } else {
        return false;
    }
    true
}

/// Where the runner's `tap panel nodepick.row.N` taps: the middle of row N (from 1).
pub fn nodepick_point(np: &NodePick, f: &FindSheet, name: &str) -> Option<(f32, f32)> {
    let i = name.strip_prefix("row.")?.parse::<usize>().ok()?.checked_sub(1)?;
    if !np.open || i >= f.n {
        return None;
    }
    let r = row_rect(f, i);
    Some(((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_is_last_and_rows_keep_the_cap() {
        let root = std::env::temp_dir().join(format!("grimoire-nodepick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes")).unwrap();
        assert_eq!(store_init(root.to_str().unwrap()), 0);
        for (i, t) in ["Waves", "Wavelets", "Tides", "Sand", "Shore", "Wind"].iter().enumerate() {
            let text = format!(":PROPERTIES:\n:ID:       AAAAAAAA-BBBB-4CCC-8DDD-00000000000{i}\n:END:\n#+title: {t}\n");
            std::fs::write(root.join("notes").join(format!("2026120{i}120000-n.org")), text).unwrap();
        }
        // nothing typed: every note, no Create, at most five
        let rows = nodepick_rows("", 5);
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|r| matches!(r, NpRow::Node { .. })));
        // a title typed exactly: no Create
        let rows = nodepick_rows("waves", 5);
        assert!(matches!(&rows[0], NpRow::Node { title, .. } if title == "Waves"));
        assert!(!rows.iter().any(|r| matches!(r, NpRow::Create(_))));
        // a beginning typed: the notes it finds, then Create last, within three
        let rows = nodepick_rows(" Wav ", 3);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2], NpRow::Create("Wav".into()));
        let rows = nodepick_rows("Wav", 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], NpRow::Create("Wav".into()));
        // nothing found: Create alone
        assert_eq!(nodepick_rows("Moon", 5), vec![NpRow::Create("Moon".into())]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
