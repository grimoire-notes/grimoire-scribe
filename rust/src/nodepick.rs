//! The list a link's place is picked in (Rust only, issues #492 and #405): the notes of Link to... > Note..., the files of
//! its File..., and what `[[` offers in typed text, on a page and in a text note. The editor and the text note's screen
//! (textnote.rs) host it, each with a FindSheet of its own for it.
//!
//! It takes the Find sheet's place (findsheet.rs): a FindSheet in pick mode, its keyboard, card, hits and press. Above the
//! keyboard (or under it when Link to... was docked at the top) are up to five rows (three sideways). They are the notes
//! whose titles the text finds (roam_candidates, best first; nothing typed lists them all, newest first), and once
//! something is typed that no title is, a last row "[Create] %s" that makes a note of that title. For `[[` (NpList::All)
//! also the notes with no ID, by their files, and the named pages of every notebook, as the library's index has them
//! already (libindex.rs: no notebook is read for it), and what is typed itself when it is a web address.
//!
//! A tap on a row, or the keyboard's Done on the first row, asks for it (FsResult::Go with the row's index, then
//! nodepick_row). Cancel asks to close. Typing refreshes the text line, then the card, then the key, as in the Find
//! sheet (findsheet_typed). The rows change only as something is typed, so none moves under a finger. Its functions never
//! reach back into the host's state (PORTING.md, Sheets and keyboards).

use crate::notelink::LinkTo;
use crate::prelude::*;
use crate::roam::{roam_candidates, roam_node, roam_unnamed, CandidateKind};
use crate::findsheet::{layout, row_rect};
use crate::roamfile::fallback_title;
use crate::textkeys::Dialect;

/// A row of the picker: a note (its id and title), or Create with the title typed.
#[derive(Clone, Debug, PartialEq)]
pub enum NpRow {
    Node { id: String, title: String },
    Create(String),
    /// a file of the notes, by its path there: the list File... opens for a link of typed text (issue #405)
    File(String),
    /// a named page of a notebook, "Notebook / Page"
    Page { nb: String, pid: u32, label: String },
    /// what is typed is a web address: that
    Web(String),
}

impl NpRow {
    /// Where a link to it goes and what the link is called with no words of its own; None for Create, whose note is not
    /// there yet. A file is by its path in the notes.
    pub fn link(&self) -> Option<(LinkTo, String)> {
        Some(match self {
            NpRow::Node { id, title } => (LinkTo::Node(id.clone()), title.clone()),
            NpRow::File(rel) => (LinkTo::File(rel.clone(), None), file_title(rel)),
            NpRow::Page { nb, pid, label } => (LinkTo::Page(nb.clone(), *pid), label.clone()),
            NpRow::Web(u) => (LinkTo::Web(u.clone()), u.clone()),
            NpRow::Create(_) => return None,
        })
    }
}

/// What a file of the notes is called: its name, with no ending.
pub fn file_title(rel: &str) -> String {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    fallback_title(name, Dialect::Md)
}

/// What the picker lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum NpList {
    /// the notes
    #[default]
    Notes,
    /// the notes' files
    Files,
    /// everything a link in text can go to; `here`: the note the link is in, not offered to itself, and `files`: whether
    /// a link to a note by its file is followed from there
    All { here: String, files: bool },
}

/// The picker's own state beside the FindSheet it is drawn in.
#[derive(Clone, Debug, Default)]
pub struct NodePick {
    pub open: bool,
    list: NpList,
    pub rows: Vec<NpRow>,
    /// the contact in progress is the keyboard's
    on_keys: bool,
    /// the most rows there is room for (sheet_cap)
    max_rows: usize,
    /// what the card of rows keeps under, where the screen has the room
    top: i32,
}

fn u(v: f32) -> i32 {
    ui_px(v)
}

/// Opens the picker on `list` with an empty field in sheet `f`, its keyboard docked with its top at top_y (0: at the
/// bottom), the card of rows no higher than `top`, everything listed. The host draws it (nodepick_draw) and refreshes it.
pub fn nodepick_open(np: &mut NodePick, f: &mut FindSheet, a: &App, list: NpList, top_y: i32, top: i32) {
    findsheet_open_pick(f, a, top_y);
    f.kb.title.set_cut(match list {
        // TRANSLATORS: the title of the keyboard of the list of notes that Link to...'s Note... opens, in its text line
        // (about 560 px at 44 px in bold): pick or make the note of Grimacs's a new link goes to.
        NpList::Notes => tr("Link to a note"),
        // TRANSLATORS: the title of the keyboard of the list of files that Link to...'s File... opens, in its text line
        // (about 560 px at 44 px in bold): pick the file of the notes a link typed on a page goes to.
        NpList::Files => tr("Link to a file"),
        // TRANSLATORS: also the title of the keyboard of the list that `[[` opens in typed text, in its text line (about
        // 560 px at 44 px in bold): pick the note or the notebook page the link goes to.
        NpList::All { .. } => tr("Add a link"),
    });
    *np = NodePick { open: true, list, max_rows: sheet_cap(a, top_y, top), top, ..Default::default() };
    nodepick_update(np, f);
}

/// Whether `[[` has anything to offer: a note, a file of one or a named page.
pub fn nodepick_any(list: &NpList) -> bool {
    !rows_of(list, "", 1).is_empty()
}

fn file_rows(text: &str, max: usize) -> Vec<NpRow> {
    let typed = text.trim().to_lowercase();
    crate::roam::roam_files().into_iter().map(|(rel, _)| rel).filter(|rel| rel.to_lowercase().contains(&typed)).take(max).map(NpRow::File).collect()
}

/// What `text` finds, at most `max` rows: the notes; with `all` (a note's path and `files`, NpList::All) also the notes with
/// no ID by their files and the named pages, the best first and in that order where they are as good, and the address
/// `text` is; and last, when the text is no title, Create.
fn found_rows(text: &str, all: Option<(&str, bool)>, max: usize) -> Vec<NpRow> {
    let text = text.trim();
    let blank = text.is_empty();
    let typed = text.to_lowercase();
    let mut found: Vec<(i32, u8, NpRow)> = Vec::new();
    let mut exact = false;
    for c in roam_candidates(text, all.is_some()) {
        exact |= c.text.trim().to_lowercase() == typed;
        found.push(match c.kind {
            CandidateKind::Node { id, .. } => (c.score, 0, NpRow::Node { id, title: c.text }),
            CandidateKind::Page { nb, pid } => (c.score, 2, NpRow::Page { nb, pid, label: c.text }),
        });
    }
    let here = all.map_or("", |(here, _)| here);
    if all.is_some_and(|(_, files)| files) {
        for rel in roam_unnamed().into_iter().filter(|rel| rel != here) {
            let name = file_title(&rel);
            let score = if blank { 0 } else { i18n_name_match(&name, text).max(i18n_name_match(&rel, text)) };
            if blank || score > 0 {
                exact |= name.to_lowercase() == typed;
                found.push((score, 1, NpRow::File(rel)));
            }
        }
    }
    found.sort_by_key(|&(score, kind, _)| (-score, kind));
    let web = all.and_then(|_| weblinks_typed(text));
    // (an address written out is no note's title)
    let create = !blank && !exact && !(web.is_some() && text.contains("://"));
    // (where there is room for one row only, it is what was found)
    let max = max.max(1);
    let room = max.saturating_sub(web.is_some() as usize + create as usize).max(1);
    // (a note is not offered to itself)
    let own = |r: &NpRow| matches!(r, NpRow::Node { id, .. } if !here.is_empty() && roam_node(id).is_some_and(|n| n.file == here));
    let mut rows: Vec<NpRow> = found.into_iter().map(|(_, _, r)| r).filter(|r| !own(r)).take(room).collect();
    rows.extend(web.map(NpRow::Web));
    if create {
        rows.push(NpRow::Create(text.to_string()));
    }
    rows.truncate(max);
    rows
}

fn rows_of(list: &NpList, text: &str, max: usize) -> Vec<NpRow> {
    match list {
        NpList::Notes => found_rows(text, None, max),
        NpList::Files => file_rows(text, max),
        NpList::All { here, files } => found_rows(text, Some((here, *files)), max),
    }
}

/// The picker is gone (the sheet itself is the host's to drop).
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
        NpRow::Page { label, .. } => label.clone(),
        NpRow::Web(u) => u.clone(),
    }
}

/// The rows for what the field holds now, made again (the card moved by the layout); `f.rows_dirty` is the old and
/// the new card when they changed. Returns whether they did.
pub fn nodepick_update(np: &mut NodePick, f: &mut FindSheet) -> bool {
    let before = (np.rows.clone(), f.rect);
    let max = np.max_rows.min(FS_ROWS);
    np.rows = rows_of(&np.list, f.kb.text.as_str(), max);
    f.n = np.rows.len();
    for (i, r) in np.rows.iter().enumerate() {
        f.rows[i] = FindRow { page: i as i32, named: matches!(r, NpRow::Node { .. } | NpRow::Page { .. }), label: FixedStr::default(), ..Default::default() };
        f.rows[i].label.set_cut(&row_label(r));
    }
    layout(f);
    let changed = before.0 != np.rows || before.1 != f.rect;
    f.rows_dirty = if changed { rect_union(before.1, f.rect) } else { RECT_EMPTY };
    changed
}

/// The top of the tallest card the picker can have over its keyboard now (`a` as it is turned): what a host keeps its own
/// text above.
pub fn nodepick_top(np: &NodePick, f: &FindSheet, a: &App) -> i32 {
    let (rh, gap, pad) = (u(124.0), u(16.0), u(16.0));
    let n = sheet_cap(a, f.kb.dock_y, np.top) as i32;
    let kb = keyboard_modal_rect_docked(Rect { x: 0, y: 0, w: a.w, h: a.h }, f.kb.dock_y);
    kb.y - u(12.0) - (2 * pad + n * rh + (n - 1) * gap)
}

// A row each: a note's title and a page's name in bold, a file, an address and Create in the regular face.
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
            NpRow::Node { title: name, .. } | NpRow::Page { label: name, .. } => font_draw_left_name(c, FontFace::Bold, ts, text, name, 0),
            NpRow::Create(_) => font_draw_left(c, FontFace::Regular, ts, text, &row_label(row), 0),
            NpRow::File(name) | NpRow::Web(name) => font_draw_left_name(c, FontFace::Regular, ts, text, name, 0),
        }
    }
}

/// Draws the picker where it meets `r`: the card and the keyboard, each only if r reaches it. Returns both (what a
/// refresh of the sheet covers). The toast keeps above the keyboard.
pub fn nodepick_draw(np: &mut NodePick, f: &mut FindSheet, a: &mut App, r: Rect) -> Rect {
    let screen = Rect { x: 0, y: 0, w: a.w, h: a.h };
    let kb_area = keyboard_modal_rect_docked(screen, f.kb.dock_y);
    // (a turn changes how many rows there is room for: the rows are made again for it)
    let cap = sheet_cap(a, f.kb.dock_y, np.top);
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

/// From the host's tick while the picker is open, as findsheet_tick: a held delete's repeat makes the rows again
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
        let rows = found_rows("", None, 5);
        assert_eq!(rows.len(), 5);
        assert!(rows.iter().all(|r| matches!(r, NpRow::Node { .. })));
        // a title typed exactly: no Create
        let rows = found_rows("waves", None, 5);
        assert!(matches!(&rows[0], NpRow::Node { title, .. } if title == "Waves"));
        assert!(!rows.iter().any(|r| matches!(r, NpRow::Create(_))));
        // a beginning typed: the notes it finds, then Create last, within three
        let rows = found_rows(" Wav ", None, 3);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2], NpRow::Create("Wav".into()));
        let rows = found_rows("Wav", None, 2);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], NpRow::Create("Wav".into()));
        assert!(matches!(found_rows("Wav", None, 1)[..], [NpRow::Node { .. }]), "one row: a note found, not Create");
        // nothing found: Create alone
        assert_eq!(found_rows("Moon", None, 5), vec![NpRow::Create("Moon".into())]);
        let _ = std::fs::remove_dir_all(&root);
    }

    // What `[[` lists: the notes, those with no ID by their files, the named pages; the note itself is not among them, and an
    // address and Create have room kept.
    #[test]
    fn everything_a_link_can_go_to() {
        let root = std::env::temp_dir().join(format!("grimoire-nodepick-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes/trips")).unwrap();
        assert_eq!(store_init(root.to_str().unwrap()), 0);
        let mut nb = NotebookInfo::default();
        assert_eq!(store_create("Shore", "", PAPER_BLANK, &mut nb), 0);
        std::fs::write(root.join(format!("notebooks/{}/nav.ini", nb.id.as_str())), format!("name.{}=Wave heights\n", nb.page_ids[0])).unwrap();
        for (rel, text) in [
            ("a.org", ":PROPERTIES:\n:ID:       AAAAAAAA-BBBB-4CCC-8DDD-000000000001\n:END:\n#+title: Waves\n"),
            ("Log.md", "Nothing yet.\n"),
            ("trips/Wave cave.md", "Mind the tide.\n"),
            ("Waves.txt", "No note of the index.\n"),
        ] {
            std::fs::write(root.join("notes").join(rel), text).unwrap();
        }
        let page = NpRow::Page { nb: nb.id.as_str().to_string(), pid: nb.page_ids[0], label: "Shore / Wave heights".into() };
        let node = NpRow::Node { id: "AAAAAAAA-BBBB-4CCC-8DDD-000000000001".into(), title: "Waves".into() };
        let all = |here: &str, text: &str, max| rows_of(&NpList::All { here: here.into(), files: true }, text, max);
        while libindex_step() {}
        assert!(crate::roam::roam_sync_now(5000));
        let rows = all("Log.md", "", 5);
        assert_eq!(rows, [node.clone(), NpRow::File("trips/Wave cave.md".into()), page.clone()], "all but the note itself");
        assert_eq!(all("a.org", "", 5).len(), 3, "a note with an ID is not offered to itself either");
        assert!(!all("a.org", "", 5).contains(&node));
        assert_eq!(rows_of(&NpList::All { here: String::new(), files: false }, "", 5), [node.clone(), page.clone()], "files only where they are followed");
        let rows = all("Log.md", "wave", 5);
        assert_eq!(rows.len(), 4);
        assert!(rows[..3].contains(&node) && rows[..3].contains(&page) && rows[3] == NpRow::Create("wave".into()));
        assert!(!all("Log.md", "wave cave", 5).contains(&NpRow::Create("wave cave".into())), "a file of that name is there");
        // an address: a row of its own before Create, which an address written out does not get
        assert_eq!(all("", "tides.example/wave", 5), [NpRow::Web("https://tides.example/wave".into()), NpRow::Create("tides.example/wave".into())]);
        assert_eq!(all("", "http://tides.example", 5), [NpRow::Web("http://tides.example".into())]);
        assert_eq!(rows_of(&NpList::Notes, "tides.example", 5), [NpRow::Create("tides.example".into())], "a drawn link goes to notes");
        let _ = std::fs::remove_dir_all(&root);
    }

    // The first letter in a library of many notebooks costs no notebook read: the names come from the library's index, and
    // what that has not read yet is simply not among the rows.
    #[test]
    fn a_large_library_is_not_read_for_the_first_letter() {
        let root = std::env::temp_dir().join(format!("grimoire-nodepick-many-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("notes")).unwrap();
        assert_eq!(store_init(root.to_str().unwrap()), 0);
        const BOOKS: usize = 400;
        for k in 0..BOOKS {
            let dir = root.join(format!("notebooks/{k:04}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("notebook.ini"), format!("name=Book {k}\nfolder=\npaper=4\ncreated=1\nmodified=1\nlast_page=0\nnext_page_id=6\npage_w=1860\npage_h=2480\npages=1,2,3,4,5\n")).unwrap();
            std::fs::write(dir.join("nav.ini"), "name.1=Tides\nname.2=Wind\nname.3=Shells\nname.4=Boats\nname.5=Birds\n").unwrap();
        }
        let list = NpList::All { here: String::new(), files: true };
        let from = std::time::Instant::now();
        let cold = rows_of(&list, "t", 5);
        let cold_ms = from.elapsed().as_secs_f32() * 1000.0;
        assert_eq!((libindex_reads(), cold), (0, vec![NpRow::Create("t".into())]), "no notebook read for the rows");
        while libindex_step() {}
        assert_eq!(libindex_reads() as usize, BOOKS);
        let from = std::time::Instant::now();
        let warm = rows_of(&list, "t", 5);
        println!("nodepick: {BOOKS} notebooks, {} named pages: the first letter {cold_ms:.1} ms before they are read, {:.1} ms after", BOOKS * 5, from.elapsed().as_secs_f32() * 1000.0);
        assert_eq!(libindex_reads() as usize, BOOKS);
        assert_eq!(warm.iter().filter(|r| matches!(r, NpRow::Page { label, .. } if label.ends_with("/ Tides"))).count(), 4);
        let _ = std::fs::remove_dir_all(&root);
    }
}
