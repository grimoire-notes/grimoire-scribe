//! The text note screen (Rust only, issue #405, Phase 0; Org and links, #492): a plain `.md`, `.txt` or `.org` file
//! typed and read on the Kindle.
//! Files opens one (a text file's row), and its header's New text note makes one in Grimoire's own `notes` folder
//! (never the Kindle's documents folder, which the Kindle's own reader lists). The file stays plain text: the screen
//! styles each line as basic markdown as it is typed (notemd.rs), headings larger in the bold face, list items with
//! a hanging indent, tasks with a box a tap checks, `**bold**` in the bold face, `code` and code fences in the fixed
//! face (nothing in a fence read as markdown), a rule (`---`, `* * *`) drawn as a line, the markers kept on screen in
//! a lighter gray so what the caret edits is what is seen. The text and its layout are textedit.rs's. An `.org` file
//! is read as Org instead (orgline.rs: headings, `#+title:`, blocks, drawers, tables, TODO keywords, Org's
//! emphasis), and opens read only when a save would change its bytes (textview.rs's textdoc_open: not UTF-8, a
//! control character such as a form feed, mixed line endings), saying so.
//! - Links (notelink.rs, docs/GRIMACS.md section 3): what a link shows is drawn underlined, its target collapsed
//!   while the caret is away from its paragraph. A finger's tap on one follows it (a pen's places the caret): a
//!   notebook's page (`grimoire:n:..`) opens in the notebook; a note (`id:`, `roam:`, `[[Title]]`) opens in Grimacs;
//!   a file (`file:`, a Markdown relative link) opens in Grimacs only from a note inside Grimoire's `notes` folder
//!   and only to a note inside it; a web link opens on a computer, and on the Kindle shows its card, the address and
//!   its code. The note is saved first, and Back from what opened is the note again, its caret and its first line where
//!   they were (wayback.rs). A finger or the pen held on a link brings its card.
//! - Links made (textnote/link.rs): `[[` typed, or Ctrl+K, brings the list typed text on a page has (nodepick.rs).
//!
//! - Typing: a paired keyboard types straight into the note (its key hook in app.rs comes before every keyboard and
//!   shortcut): the characters, Enter a line break (carrying a list's marker on, outside a code fence), Tab four
//!   spaces (on a list item, or with lines selected, the lines indented a level; Shift+Tab takes a level away),
//!   Backspace and Delete, the arrows by character and visual line, Home and End (the visual line's ends), Page Up and
//!   Page Down, with Shift selecting. Ctrl or Alt (Option) with Left and Right moves by word, with Backspace and Delete deletes
//!   a word; Meta (Cmd, or a PC's Windows key) with Left and Right goes to the visual line's ends as Home and End do,
//!   with Up and Down to the note's ends as Ctrl with Home and End do. Ctrl (or Cmd) with A, C, X, V and S; with Z
//!   undoes, with Shift and Z or with Y redoes; with B and I puts the selection's `**` or `*` on or takes it off (a
//!   pair at the caret with nothing selected). A held key repeats as the on-screen keyboard's delete does (hidkeys
//!   drops the kernel's own repeat): the key's press starts it, its release ends it. On the Kindle a paired keyboard
//!   is read only while Settings > Shortcuts is on; the note reads it while it is open whatever that says, and gives
//!   the setting back on leaving.
//! - Find (Ctrl+F): the on-screen keyboard up as the find line, holding the selection (or what was found last). What
//!   is typed there (by either keyboard) is found as it is typed, case ignored, the match selected and kept on screen;
//!   Enter, F3, Ctrl+G and the keyboard's Done go to the next match, with Shift to the one before, round past either
//!   end; Esc (or Cancel) closes it, the match left selected. "No matches" is told when there are none.
//! - Undo (textedit.rs's History): every edit, by key, pen, finger or the on-screen keyboard, is an undo step, a run
//!   of typing one step a word (a pause of UNDO_PAUSE_MS, a caret move or a word begun after a space starts the
//!   next), a run of Backspace or of Delete one step, Tab or Shift+Tab over lines, Ctrl+B and Ctrl+I one step each.
//!   Undo puts back the text, the caret and the selection; a new edit drops what redo could make again; undo back to
//!   the text last written reads as saved. The history is dropped as the note closes, and keeps at most
//!   UNDO_MAX_BYTES (1 MiB) while it is open. A read-only note has none.
//! - The on-screen keyboard is the one every name is typed on, as a line to compose: its Done puts the line in at the
//!   caret and starts a new line (the keyboard stays up for the next), its Cancel closes it, putting in first what
//!   is still on its line, so nothing typed is lost. The header's keyboard button opens and closes it.
//! - Pen or finger: a tap puts the caret there (on a task's box, checks or unchecks it); the pen dragged selects; a
//!   finger swiped up or down turns a screen of the note.
//! - Refresh: a key redraws only the visual lines it changed, each run of them one fast refresh, and once typing
//!   pauses one grayscale refresh cleans what the fast ones left, as every keyboard does.
//! - Saving: atomic (a temporary file, fsync, rename), a moment after the last edit, and on leaving, at sleep, at the
//!   power key and when Grimoire leaves. A file outside Grimoire's folders for the user's files, or one that is not
//!   UTF-8, is opened read only (Files writes nowhere else).
//! - The text's view and edit core (its layout, drawing, keys, edits and find) is textview.rs's `TextDoc`, which
//!   Grimacs's buffers share; this screen holds one, with its file, its header, its keyboard and its saving.

use crate::fsview::StoragePath;
use crate::globalui::gui_ground;
use crate::notelink::{link_at, link_target, LinkTo};
use crate::prelude::*;
use crate::textedit::{EditKind, History, Sel, TextBuf, TEXT_MAX};
use crate::textkeys::lines_key_of;
use crate::textview::{
    dialect_of, edit_key_of, textdoc_apply, textdoc_bytes, textdoc_line_done, textdoc_lines, textdoc_open, textdoc_seek, textdoc_toggle_box, textview_boxes,
    textview_caret_line, textview_forget, textview_hit, textview_line, textview_line_looks, textview_line_parts, textview_line_shown, textview_lines,
    textview_links, textview_page, textview_paint, textview_place, textview_settle_arm, textview_settle_due, textview_show_from, textview_shown, textview_sync,
    textview_top, Dialect, Did, EditKey, ReadOnlyWhy, Seek, TextDoc, ViewHit,
};
use crate::nodepick::{nodepick_point, nodepick_probe, NodePick};
use crate::wayback::NotePlace;

mod link;

// Hit ids.
const H_BACK: i32 = 1;
const H_KEYS: i32 = 2;

/// Typing paused this long: the note is written.
const SAVE_IDLE_MS: u32 = 2000;
/// A save that failed is tried again this long after.
const SAVE_RETRY_MS: u32 = 10000;
/// Typing paused this long: one grayscale refresh of what the fast ones drew (the keyboard's KB_SETTLE_MS).
const SETTLE_MS: u32 = 900;

/// A held key: its code (its release ends it), what it does, and when it acts next.
#[derive(Clone, Copy, Debug)]
struct Hold {
    code: i32,
    key: EditKey,
    at: u32,
}

/// What a contact in progress is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Drag {
    #[default]
    None,
    /// on a header button (its id), pressed
    Header(i32),
    /// the pen selecting from where it came down
    Select,
    /// a finger: a tap or a swipe, decided at its lift
    Finger,
    /// on a task's box: its paragraph's start
    Box(usize),
    /// on the on-screen keyboard
    Keys,
    /// on the list a link's place is picked in, on a link's card, or outside the one that is up
    List,
    Card,
    Outside,
}

/// The screen's state, which textnote_init makes (a.tn).
#[derive(Default)]
pub struct TextNoteState {
    pub open: bool,
    /// the file (an absolute path), the folder Files listed it in (opened again on Back), and its name
    path: String,
    folder: Option<StoragePath>,
    name: String,
    /// whether Files writes where it is
    writable: bool,
    /// made by New text note in this visit: still empty on leaving, it is removed
    fresh: bool,
    /// the text, its undo and redo (dropped as the note closes; a read-only note has none), whether it is read
    /// only and whether its line breaks were CR LF (written back so), and its view: the layout, the first visual line
    /// shown, where the lines are drawn (its body), the rows as last drawn, the task boxes on screen, the grayscale
    /// refresh due once typing pauses
    doc: TextDoc,
    /// edits not written yet, and when the last was made (a failed save moves it on)
    dirty: bool,
    edited_at: u32,
    save_told: bool,
    /// Back once found the note could not be saved: a second within a minute leaves anyway
    leave_warned_at: u32,
    /// the on-screen keyboard, as a line to compose
    kb: Keyboard,
    hits: HitList,
    pressed: Option<Rect>,
    press: Press,
    drag: Drag,
    hold: Option<Hold>,
    /// the paired keyboard is read because the note asked (Settings > Shortcuts is off)
    keys_forced: bool,
    /// written so far in this visit (the runner's)
    saves: u32,
    /// the on-screen keyboard is the find line (Ctrl+F), not the composer; what it last found (Ctrl+F's line again),
    /// the match selected (its number from 1, how many: the runner's), and "No matches" told for what is on the line
    /// now
    find: bool,
    find_query: String,
    find_count: (usize, usize),
    find_none: bool,
    /// the list a link's place is picked in, while `pick` says for which link (textnote/link.rs)
    np: NodePick,
    sheet: FindSheet,
    pick: Option<link::LinkPick>,
    /// the card of a link, and where that link starts
    card: LinkCard,
    card_at: usize,
    /// the link the contact in progress came down on: held there, its card
    held: Option<usize>,
    /// where the text is shown from as the screen is drawn next, and whether that then follows the caret: a note come back to
    /// (NotePlace.top) is as it was left, wherever its caret is
    show_from: Option<(usize, bool)>,
}

fn st(a: &mut App) -> &mut TextNoteState {
    a.tn.as_deref_mut().unwrap()
}

// ---- opening, saving, leaving ----

/// Opens the note on `bytes`, the file at `path` (absolute) as Files read it, from Files' folder `folder` (opened
/// again on Back). `writable`: inside Grimoire's folders for the user's files, where Files writes; anything else,
/// and a file that is not UTF-8, opens read only. `fresh`: New text note made it just now (empty). False, with a
/// toast, for a file larger than a note may be.
pub fn textnote_open(a: &mut App, path: &str, folder: Option<StoragePath>, bytes: &[u8], writable: bool, fresh: bool) -> bool {
    open_at(a, path, folder, bytes, writable, fresh, None)
}

/// The same, at the place it was left (`at`; its text may have changed since).
fn open_at(a: &mut App, path: &str, folder: Option<StoragePath>, bytes: &[u8], writable: bool, fresh: bool, at: Option<&NotePlace>) -> bool {
    if bytes.len() > TEXT_MAX {
        // TRANSLATORS: a toast when a text file tapped in Files is larger than a text note may be (256 KB). One line
        // of about 1500 px at 44 px.
        app_toast(a, tr("File too large to open."), 3000);
        return false;
    }
    let name = path.rsplit('/').next().unwrap_or(path).to_string();
    let dialect = dialect_of(&name);
    let (doc, why) = if dialect == Dialect::Org {
        // (an Org file: writable only when a save would write its bytes back as they are)
        let Some(opened) = textdoc_open(bytes, dialect, writable) else { return false };
        opened
    } else {
        let (text, utf8) = match std::str::from_utf8(bytes) {
            Ok(t) => (t.to_string(), true),
            Err(_) => (String::from_utf8_lossy(bytes).into_owned(), false),
        };
        let crlf = text.contains("\r\n");
        let text = if crlf { text.replace("\r\n", "\n") } else { text };
        let readonly = !writable || !utf8;
        let mut buf = TextBuf::new(&text);
        buf.set_journal(!readonly);
        (TextDoc { buf, dialect, readonly, crlf, ..Default::default() }, ReadOnlyWhy::No)
    };
    let s = st(a);
    *s = TextNoteState { open: true, path: path.to_string(), folder, name, writable, fresh, doc, ..Default::default() };
    qlog!("text note: opened (%d bytes%s%s)", bytes.len() as i32, if s.doc.readonly { ", read only" } else { "" }, if s.doc.crlf { ", CR LF" } else { "" });
    if let Some(p) = at {
        let text = s.doc.buf.text();
        let in_text = |mut k: usize| {
            k = k.min(text.len());
            while !text.is_char_boundary(k) {
                k -= 1;
            }
            k
        };
        let (caret, anchor, top) = (in_text(p.caret), in_text(p.anchor), in_text(p.top));
        s.doc.buf.set_sel(Sel { caret, anchor, at_end: false });
        s.show_from = Some((top, false));
    }
    let told = matches!(why, ReadOnlyWhy::NotUtf8 | ReadOnlyWhy::Controls | ReadOnlyWhy::MixedEndings).then(|| s.name.clone());
    app_switch(a, ScreenId::Text);
    if let Some(name) = told {
        // TRANSLATORS: a toast when an Org file (.org) tapped in Files opens read only because saving it would change
        // its bytes (it is not UTF-8, holds a control character such as a form feed, or mixes line endings): %s is the
        // file's name. One line of about 1500 px at 44 px, or two.
        let msg = cformat!(tr("%s opened read only: saving would change it."), name.as_str());
        app_toast(a, &msg, 4000);
    }
    true
}

/// The note as a link in it leaves it.
fn place_here(s: &TextNoteState) -> NotePlace {
    let buf = &s.doc.buf;
    NotePlace { path: s.path.clone(), folder: s.folder.clone(), writable: s.writable, caret: buf.caret(), anchor: buf.anchor(), top: textview_top(&s.doc) }
}

/// Back from what a link in the note at `p` opened (wayback.rs): the note read again, with the caret and its first line
/// where they were. A note gone by then is passed over: Files at its folder, where the note's own Back goes.
pub(crate) fn textnote_return(a: &mut App, p: &NotePlace) {
    let Some(bytes) = crate::browser::text_again(&p.path, TEXT_MAX) else {
        qlog!("text note: the note a link was followed from is gone");
        crate::library::library_files_return(a, p.folder.clone());
        app_switch(a, ScreenId::Library);
        return;
    };
    open_at(a, &p.path, p.folder.clone(), &bytes, p.writable, false, Some(p));
}

/// The name a new note takes in `dir`: "Note" and the date, then " 2" up to " 99" while that is taken.
fn new_name(dir: &str) -> Option<String> {
    let tm = local_tm(sys_wall_clock());
    let base = cformat!("Note %04d-%02d-%02d", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday);
    (1..100).map(|n| if n == 1 { format!("{base}.md") } else { format!("{base} {n}.md") }).find(|n| std::fs::symlink_metadata(format!("{dir}/{n}")).is_err())
}

/// New text note (Files' header): an empty `.md` made in Grimoire's `notes` folder (made first when it is not
/// there), never over a file that is (the name is taken with O_EXCL), and opened. `folder`: that folder as Files
/// names it (opened again on Back). False, with a toast, when it could not be made.
pub fn textnote_new(a: &mut App, folder: Option<StoragePath>) -> bool {
    let dir = format!("{}/notes", store_root().trim_end_matches('/'));
    // (a real folder only: a link put there is not followed, as Files' walk follows none)
    let _ = std::fs::create_dir(&dir);
    let made = std::fs::symlink_metadata(&dir)
        .is_ok_and(|m| m.is_dir())
        .then(|| new_name(&dir))
        .flatten()
        .and_then(|n| {
            let p = format!("{dir}/{n}");
            std::fs::OpenOptions::new().write(true).create_new(true).open(&p).ok().map(|_| p)
        });
    let Some(path) = made else {
        qlog!("text note: a new note could not be made");
        // TRANSLATORS: a toast when Files' New text note could not make the file (a full storage). One line of about
        // 1000 px at 44 px.
        app_toast(a, tr("Couldn't make note."), 3000);
        return false;
    };
    textnote_open(a, &path, folder, b"", true, true)
}

/// The note written now if it has edits not written yet. True when nothing is left unwritten.
pub fn textnote_save_now(a: &mut App) -> bool {
    let Some(s) = a.tn.as_deref_mut() else { return true };
    if !s.open || !s.dirty || s.doc.readonly {
        return true;
    }
    let data = textdoc_bytes(&s.doc);
    if write_file_atomic(&s.path, &data) != 0 {
        qlog!("text note: could not be saved (%d bytes)", data.len() as i32);
        s.edited_at = now_ms().wrapping_add(SAVE_RETRY_MS - SAVE_IDLE_MS);
        return false;
    }
    s.dirty = false;
    s.save_told = false;
    s.saves += 1;
    s.doc.hist.mark_saved();
    // (what the notes' index has of it, its links among them, is told now, as Grimacs tells it)
    if let Some(rel) = note_indexed(&s.path) {
        crate::roam::roam_note_saved(&rel, s.doc.buf.text());
    }
    true
}

/// The path in the notes folder of a note the notes' index reads (`.org`, `.md`).
fn note_indexed(path: &str) -> Option<String> {
    note_rel(path, &crate::roam::roam_dir()).filter(|r| crate::roam::roam_rel_ok(r, true)).map(str::to_string)
}

/// At sleep, a wake Grimoire did not see the sleep of, and the power key: the note written, and a held key let go
/// (its release may never come).
pub fn textnote_suspend(a: &mut App) -> bool {
    if let Some(s) = a.tn.as_deref_mut() {
        s.hold = None;
    }
    textnote_save_now(a)
}

/// Back (and Esc): the note written, then back to Files at its folder. A note that cannot be written stays, with a
/// toast, once; Back again within a minute leaves without it.
pub fn textnote_back(a: &mut App) {
    // (a controller's Back, or a shortcut's: the list or the card over the note goes first)
    if st(a).pick.is_some() || st(a).card.open {
        link::outside(a);
        return;
    }
    if !textnote_save_now(a) {
        let now = now_ms();
        let s = st(a);
        if s.leave_warned_at == 0 || now.wrapping_sub(s.leave_warned_at) > 60000 {
            s.leave_warned_at = now | 1;
            // TRANSLATORS: a toast when Back on a text note could not write it (a full storage): Back again leaves
            // without the latest changes. One line of about 1700 px at 44 px, or two.
            app_toast(a, tr("Couldn't save note. Back again to leave anyway."), 6000);
            return;
        }
        qlog!("text note: left without its last changes");
        st(a).dirty = false;
    }
    let folder = st(a).folder.clone();
    crate::library::library_files_return(a, folder);
    app_switch(a, ScreenId::Library);
}

pub fn textnote_init(a: &mut App) {
    a.tn = Some(Box::default());
}

pub fn textnote_free(a: &mut App) {
    a.tn = None;
}

pub fn textnote_enter(a: &mut App) {
    if !app_shortcuts_on(a) && !st(a).keys_forced {
        // (the paired keyboard is read while a note is open, Shortcuts on or off: given back on leaving)
        input_shortcuts_enable(true);
        st(a).keys_forced = true;
    }
    if !a.relayout {
        crate::roam::roam_revalidate();
    }
    touch_context(a);
    draw_all(a);
}

pub fn textnote_leave(a: &mut App) {
    if a.relayout {
        return;
    }
    link::list_drop(a);
    st(a).card = LinkCard::default();
    textnote_save_now(a);
    let s = st(a);
    s.hold = None;
    if s.fresh && s.doc.buf.is_empty() && !s.doc.readonly {
        // (New text note left with nothing typed: the empty file it made goes)
        let _ = std::fs::remove_file(&s.path);
        if let Some(rel) = note_indexed(&s.path) {
            crate::roam::roam_note_gone(&rel);
        }
        qlog!("text note: an empty new note was removed");
    }
    if std::mem::take(&mut s.keys_forced) {
        let on = app_shortcuts_on(a);
        input_shortcuts_enable(on);
    }
    let s = st(a);
    keyboard_close(&mut s.kb);
    s.find = false;
    s.open = false;
    textview_forget(&mut s.doc);
    // (the history goes with the visit: a note opened again starts with none)
    s.doc.hist = History::default();
}

/// The on-screen keyboard's area while it is up (app_keyboard_area): None when it is closed.
pub fn textnote_keyboard_area(a: &App) -> Option<Rect> {
    a.tn.as_deref().filter(|s| s.open).and_then(keys_up).map(|kb| kb.area)
}

/// The on-screen keyboard that is up: the list's, or the note's own.
fn keys_up(s: &TextNoteState) -> Option<&Keyboard> {
    [&s.sheet.kb, &s.kb].into_iter().find(|kb| kb.open)
}

/// What touchgest needs of the screen: no gestures (a finger's swipe turns a screen of the note, as one finger),
/// and the keyboard's keys while it is up (typing rolls over).
fn touch_context(a: &mut App) {
    let keys = keys_up(st(a)).map(|kb| kb.area);
    input_touch_context(TgView { keyboard_open: keys.is_some(), keys: keys.unwrap_or(RECT_EMPTY), ..TgView::default() });
}

// ---- drawing ----

/// The whole screen drawn into a.screen (the caller refreshes it): the header with the file's name, Back and the
/// keyboard button, the note's lines, and the keyboard while it is up.
fn draw_all(a: &mut App) {
    let (aw, ah) = (a.w, a.h);
    let full = Rect::new(0, 0, aw, ah);
    gui_ground(&mut a.screen, aw, ah, full);
    let (readonly, name) = (st(a).doc.readonly, st(a).name.clone());
    let title = if readonly {
        // TRANSLATORS: a text note's title (the header, about 1200 px at 56 px) for a file it cannot change (outside
        // Grimoire's folders, or not UTF-8 text): %s is the file's name.
        cformat!(tr("%s (read only)"), name.as_str())
    } else {
        name
    };
    let actions: &[(IconKind, i32)] = if readonly { &[] } else { &[(IconKind::Keyboard, H_KEYS)] };
    let (head, acts) = crate::globalui::gui_header(&mut a.screen, aw, &title, true, actions);
    let m = crate::globalui::gui_margin();
    let list_top = link::list_top(a);
    let s = st(a);
    hits_clear(&mut s.hits);
    hits_add(&mut s.hits, head.back, H_BACK, 0);
    for (r, id) in acts {
        hits_add(&mut s.hits, r, id, 0);
    }
    let kb_top = if s.kb.open { keyboard_area(&s.kb, full).y } else { ah };
    let top = head.foot + ui_px(20.0);
    let bottom = if let Some(y) = list_top { y - ui_px(16.0) } else if s.kb.open { kb_top - ui_px(16.0) } else { ah - m };
    s.doc.view.body = Rect::new(m, top, aw - 2 * m, (bottom - top).max(ui_px(60.0)));
    textview_forget(&mut s.doc);
    let from = s.show_from.take();
    if let Some((at, _)) = from {
        textview_show_from(&mut s.doc, at);
    }
    paint(a, true, from.is_none_or(|(_, follow)| follow));
    let App { screen, tn, .. } = a;
    let s = tn.as_deref_mut().unwrap();
    let floor = if s.kb.open {
        keyboard_draw(&mut s.kb, screen, full);
        s.kb.area.y
    } else {
        0
    };
    a.toast_floor = floor;
    link::draw(a);
}

/// The note's lines drawn as they are now (textview_paint): the layout follows the text, the caret is kept on screen
/// (`follow`), and each line whose pixels would change is drawn again. `full`: every line drawn (the caller
/// refreshes the screen); otherwise each run of changed lines is refreshed on the fast waveform, on its own, and the
/// grayscale refresh that cleans them is due once typing pauses.
fn paint(a: &mut App, full: bool, follow: bool) {
    let App { screen, tn, .. } = a;
    let s = tn.as_deref_mut().unwrap();
    let rects = textview_paint(screen, &mut s.doc, full, follow);
    if full {
        return;
    }
    for r in rects {
        app_invalidate(a, r, RefreshMode::Fast);
        app_flush(a);
    }
    // (the pause counts from the last fast refresh)
    textview_settle_arm(&mut st(a).doc);
}

// ---- editing ----

/// A key applied to the note at `t` (ms, the key's own time) through textdoc_apply, the note answering its asks: a
/// save (Ctrl+S) written now, and the find line (Ctrl+F) up.
fn apply(a: &mut App, key: EditKey, t: u32) -> Did {
    match textdoc_apply(&mut st(a).doc, key, t) {
        Did::Save => {
            if textnote_save_now(a) && !st(a).doc.readonly {
                // TRANSLATORS: a toast when Ctrl+S saved a text note. One line of about 600 px at 44 px.
                app_toast(a, tr("Saved."), 1500);
            }
            Did::Nothing
        }
        Did::Find => {
            find_open(a);
            Did::Nothing
        }
        did => did,
    }
}

/// After a key: the edit noted for the save (an undo or a redo back to the text last written needs none), and the
/// lines drawn again (the caret kept on screen).
fn after(a: &mut App, did: Did) {
    match did {
        Did::Nothing | Did::Esc | Did::Save | Did::Find => return,
        Did::Edited => {
            let s = st(a);
            s.dirty = true;
            s.edited_at = now_ms();
        }
        Did::Undone => {
            let s = st(a);
            s.dirty = !s.doc.hist.is_saved();
            s.edited_at = now_ms();
        }
        Did::Moved => {}
    }
    paint(a, false, true);
}

/// A paired keyboard's key on the note (app.rs calls it before every keyboard and shortcut while the note is in
/// front): true when the note took it. Esc closes the on-screen keyboard when it is up, else leaves the note.
pub fn textnote_key(a: &mut App, ev: &InEvent) -> bool {
    if a.scr != ScreenId::Text || !st(a).open {
        return false;
    }
    if st(a).find {
        find_key(a, ev);
        return true;
    }
    if link::key(a, ev) {
        return true;
    }
    if link::link_key_of(ev) {
        link::link_key(a);
        return true;
    }
    let t = if ev.t_ms != 0 { ev.t_ms } else { now_ms() };
    if let Some(kind) = lines_key_of(ev.value, ev.key_mods).filter(|_| st(a).doc.dialect == Dialect::Md) {
        st(a).hold = None;
        let did = textdoc_lines(&mut st(a).doc, kind, t);
        after(a, did);
        return true;
    }
    let Some(key) = edit_key_of(ev.value, ev.key_mods) else { return false };
    // (a new key ends a hold, and a key that repeats starts its own)
    st(a).hold = key.repeats().then(|| Hold { code: ev.value, key, at: now_ms().wrapping_add(KB_HOLD_MS).max(1) });
    let did = apply(a, key, t);
    if did == Did::Esc {
        st(a).hold = None;
        if st(a).kb.open {
            composer_close(a);
        } else {
            textnote_back(a);
        }
        return true;
    }
    after(a, did);
    if did == Did::Edited && matches!(key, EditKey::Kb(k) if k.typed_last('[')) {
        link::begun(a);
    }
    true
}

/// Whether what a keyboard types goes into the note (app_text_typed): it is in front, and neither its find line nor the
/// list of places for a link is up, which take it themselves. The line to compose on the on-screen keyboard does not: a
/// keyboard's own keys go into the note then too (textnote_key).
pub fn textnote_typed(a: &App) -> bool {
    a.scr == ScreenId::Text && a.tn.as_deref().is_some_and(|s| s.open && !s.find && s.pick.is_none())
}

/// What a keyboard typed since its last event, in its own layout, into the note at the caret.
pub fn textnote_type_text(a: &mut App, input: KbInput) {
    st(a).hold = None;
    link::card_away(a);
    let did = apply(a, EditKey::Kb(input), now_ms());
    after(a, did);
    if did == Did::Edited && input.typed_last('[') {
        link::begun(a);
    }
}

/// A key let go: the hold it started ends.
pub fn textnote_key_up(a: &mut App, ev: &InEvent) {
    if let Some(s) = a.tn.as_deref_mut() {
        if s.hold.is_some_and(|h| h.code == ev.value) {
            s.hold = None;
        }
    }
}

// ---- the on-screen keyboard as a composer ----

/// The header's keyboard button: the keyboard up (empty, on its letters page) or, while it is up, closed as its
/// Cancel closes it.
fn composer_toggle(a: &mut App) {
    if st(a).find {
        find_close(a);
        return;
    }
    if st(a).kb.open {
        composer_close(a);
        return;
    }
    // TRANSLATORS: the label at the left of the on-screen keyboard's text line on a text note: the line typed there
    // goes into the note at the caret when Done is tapped (keep it short: about 200 px at 44 px in bold).
    let title = c_("keyboard", "Line");
    keyboard_open(&mut st(a).kb, title, b"");
    draw_all(a);
    touch_context(a);
    app_invalidate_all(a, RefreshMode::Ui);
}

/// The keyboard's Done: its line put in at the caret with a line break after it (Enter's, a list's marker carried
/// on), the line emptied for the next, the keyboard kept up on the page it was on.
fn composer_done(a: &mut App) {
    let s = st(a);
    let line = s.kb.text.as_str().to_string();
    // (the line and its break one undo step)
    if textdoc_line_done(&mut s.doc, &line, now_ms()) {
        s.dirty = true;
        s.edited_at = now_ms();
    }
    s.kb.open = true;
    line_emptied(&mut s.kb);
    paint(a, false, true);
    let full = Rect::new(0, 0, a.w, a.h);
    let App { screen, tn, .. } = a;
    let s = tn.as_deref_mut().unwrap();
    keyboard_draw(&mut s.kb, screen, full);
    let field = keyboard_field_rect(s.kb.area);
    s.kb.settle_at = now_ms().wrapping_add(SETTLE_MS).max(1);
    app_invalidate(a, field, RefreshMode::Fast);
    app_flush(a);
}

fn line_emptied(kb: &mut Keyboard) {
    kb.text.clear();
    kb.caret = 0;
    kb.anchor = 0;
    kb.scroll = 0;
}

/// What is on the on-screen keyboard's line put in at the caret (no line break), one undo step, when the note can
/// take it.
fn put_line(s: &mut TextNoteState, line: &str) {
    if !line.is_empty() && !s.doc.readonly {
        let before = s.doc.buf.sel();
        s.doc.buf.replace_selection(line);
        s.doc.hist.record(&mut s.doc.buf, before, EditKind::Other, now_ms());
        s.dirty = true;
        s.edited_at = now_ms();
    }
}

/// The keyboard closed (its Cancel, Esc, the header's button): what is still on its line is put in at the caret
/// first (no line break), and the note's lines take the room it leaves.
fn composer_close(a: &mut App) {
    let s = st(a);
    keyboard_close(&mut s.kb);
    let line = s.kb.text.as_str().to_string();
    s.kb.text.clear();
    put_line(s, &line);
    draw_all(a);
    touch_context(a);
    app_invalidate_all(a, RefreshMode::Ui);
}

// ---- find ----

/// Ctrl+F: the on-screen keyboard up as the find line (the composer's line, when it was up, put in at the caret
/// first, as its Cancel puts it), holding the selection when that is text on one line, else what was found last, all
/// of it selected so a key typed replaces it. A read-only note is found in too.
fn find_open(a: &mut App) {
    let s = st(a);
    if s.kb.open {
        let line = s.kb.text.as_str().to_string();
        put_line(s, &line);
    }
    let sel = s.doc.buf.selected();
    let seed = if !sel.is_empty() && !sel.contains('\n') && sel.len() <= KB_TEXT_MAX { sel.to_string() } else { s.find_query.clone() };
    // TRANSLATORS: the label at the left of the on-screen keyboard's text line while it finds text in a text note
    // (Ctrl+F): what is typed there is found in the note, Done (or Enter) goes to the next match (keep it short:
    // about 200 px at 44 px in bold).
    let title = c_("keyboard", "Find");
    keyboard_open(&mut s.kb, title, seed.as_bytes());
    keyboard_select_all(&mut s.kb);
    s.find = true;
    s.find_none = false;
    s.find_count = (0, 0);
    s.hold = None;
    draw_all(a);
    touch_context(a);
    app_invalidate_all(a, RefreshMode::Ui);
}

/// The find line closed (Esc, its Cancel, the header's keyboard button): what it held kept for Ctrl+F again, the match
/// left selected, and the note's lines take the room it leaves.
fn find_close(a: &mut App) {
    let s = st(a);
    s.find_query = s.kb.text.as_str().to_string();
    s.kb.text.clear();
    keyboard_close(&mut s.kb);
    s.find = false;
    draw_all(a);
    touch_context(a);
    app_invalidate_all(a, RefreshMode::Ui);
}

/// The find line's Done key: the next match, the keyboard kept up (its Done closes it).
fn find_done(a: &mut App) {
    st(a).kb.open = true;
    find_seek(a, Seek::Next);
    let full = Rect::new(0, 0, a.w, a.h);
    let App { screen, tn, .. } = a;
    let s = tn.as_deref_mut().unwrap();
    keyboard_draw(&mut s.kb, screen, full);
    let field = keyboard_field_rect(s.kb.area);
    s.kb.settle_at = now_ms().wrapping_add(SETTLE_MS).max(1);
    app_invalidate(a, field, RefreshMode::Fast);
    app_flush(a);
}

/// What the find line holds found in the note, from the selection as `seek` says: the match selected (the caret at
/// its end, kept on screen; a caret moved, so the undo step typing was making ends), or, with none, the selection
/// left as it was and "No matches" told once for what the line holds (again at each next or previous).
fn find_seek(a: &mut App, seek: Seek) {
    let s = st(a);
    let q = s.kb.text.as_str().to_string();
    let (s0, s1) = s.doc.buf.selection();
    match textdoc_seek(&mut s.doc, &q, s0, s1, seek) {
        Some((m, k, n)) => {
            s.find_count = (k, n);
            s.find_none = false;
            let before = s.doc.buf.sel();
            s.doc.buf.set_sel(Sel { caret: m + q.len(), anchor: m, at_end: false });
            if before != s.doc.buf.sel() {
                s.doc.hist.seal();
            }
            paint(a, false, true);
        }
        None => {
            s.find_count = (0, 0);
            let tell = !q.is_empty() && (seek != Seek::Typed || !s.find_none);
            s.find_none = !q.is_empty();
            if tell {
                // TRANSLATORS: (also) a toast when a text note's find line (Ctrl+F) finds nothing in the note.
                app_toast(a, tr("No matches"), 1500);
            }
        }
    }
}

/// A paired keyboard's key while the find line is up: what types and edits text goes to the line (keyboard_key_input:
/// the characters, Backspace, the arrows, Home, End, Ctrl with A, C, X and V), as every keyboard of Grimoire's takes
/// it (app_type_text); Enter, F3 (61) and Ctrl+G (34) go to the next match, with Shift to the one before; Esc closes
/// the line; Ctrl+F (33) selects what it holds; Ctrl+S saves and Page Up and Page Down turn the note. No other key
/// does anything, so nothing typed for the line edits the note.
fn find_key(a: &mut App, ev: &InEvent) {
    let mods = ev.key_mods;
    let has = |m: i32| mods & m as u32 != 0;
    let (shift, ctrl, alt, meta) = (has(KEYMOD_SHIFT), has(KEYMOD_CTRL), has(KEYMOD_ALT), has(KEYMOD_META));
    let plain = !ctrl && !alt && !meta;
    let cmd = (ctrl || meta) && !alt;
    let step = if shift { Seek::Prev } else { Seek::Next };
    st(a).hold = None;
    match ev.value {
        1 if plain => find_close(a),
        28 | 96 | 61 if plain => find_seek(a, step),
        34 if cmd => find_seek(a, step),
        33 if cmd && !shift => {
            app_type_text(a, KbInput::SelectAll);
        }
        31 if cmd => {
            apply(a, EditKey::Save, now_ms());
        }
        104 | 109 if plain => {
            if textview_page(&mut st(a).doc, ev.value == 109, false) {
                paint(a, false, false);
            }
        }
        code => {
            if let Some(input) = keyboard_key_input(code, mods) {
                app_type_text(a, input);
            }
        }
    }
}

// ---- pen and finger ----

/// A tap on a task's box (the paragraph that starts at `ps`): `[ ]` becomes `[x]` and back, an edit of one byte
/// that leaves the caret where it was.
fn toggle_box(a: &mut App, ps: usize) {
    let s = st(a);
    if !textdoc_toggle_box(&mut s.doc, ps, now_ms()) {
        return;
    }
    s.dirty = true;
    s.edited_at = now_ms();
    paint(a, false, false);
}

/// The path in the folder `notes` of the note at `path`; None for one that is not in it.
fn note_rel<'a>(path: &'a str, notes: &str) -> Option<&'a str> {
    path.strip_prefix(notes.trim_end_matches('/'))?.strip_prefix('/').filter(|r| !r.is_empty() && !r.ends_with('/'))
}

/// Where a `file:` link (or a Markdown relative link) in the note at `note_path` goes, as grimacs_open_target takes
/// it (`file:<path relative to notes>[::search]`): only from a note inside `notes` (Grimoire's notes folder,
/// roam_dir()), its path read from the note's own folder there (roam_resolve_rel: never out of `notes`, never an
/// absolute path or `~`). None for anything else.
pub(crate) fn note_file_target(note_path: &str, notes: &str, path: &str, search: Option<&str>) -> Option<String> {
    let rel = note_rel(note_path, notes)?;
    let dir = rel.rsplit_once('/').map_or("", |(d, _)| d);
    let r = crate::roam::roam_resolve_rel(dir, path)?;
    Some(match search {
        Some(s) => format!("file:{r}::{s}"),
        None => format!("file:{r}"),
    })
}

/// A finger's tap on the link that starts at byte `at`, or its card's Open: followed, the note saved first (one that could
/// not be saved stays, saying so), and Back from there comes back to it as it is now. A notebook's page opens in the
/// notebook; a note (id:, roam:, a title) and a file inside the notes folder open in Grimacs; a web link opens where
/// Grimoire can open one (a computer), and elsewhere shows its card, as on a page. A link that goes nowhere is told.
fn follow_link(a: &mut App, at: usize) {
    let s = st(a);
    let Some(l) = link_at(s.doc.buf.text(), at, s.doc.dialect) else { return };
    let path = s.path.clone();
    app_toast_dismiss(a); // (what was told of another link)
    // (where it goes, decided before anything is saved: a link that goes nowhere saves nothing)
    enum Go {
        Page(String, u32),
        Grimacs(String),
        Web(String),
        Card(String),
        Nowhere,
        Computer,
    }
    let go = match &l.to {
        LinkTo::Page(nb, pid) => {
            let here = crate::nav::nav_target_state(&format!("n:{nb}:p{pid}")).is_some_and(|t| matches!(t, crate::nav::NavTarget::Here(..)));
            if here {
                Go::Page(nb.clone(), *pid)
            } else {
                // TRANSLATORS: a toast when a link in a text note goes to a notebook's page that is gone (deleted). One
                // line of about 1500 px at 44 px.
                app_toast(a, tr("Notebook or page no longer exists."), 3000);
                return;
            }
        }
        LinkTo::Node(_) | LinkTo::Title(_) => Go::Grimacs(link_target(&l.to)),
        LinkTo::File(p, search) => match note_file_target(&path, &crate::roam::roam_dir(), p, search.as_deref()) {
            Some(t) if crate::roam::roam_there(t["file:".len()..].split("::").next().unwrap_or("")) => Go::Grimacs(t),
            _ => Go::Nowhere,
        },
        LinkTo::Web(u) => {
            let lower = u.to_ascii_lowercase();
            if !["http://", "https://", "mailto:"].iter().any(|p| lower.starts_with(p)) {
                Go::Nowhere
            } else if sys_opens_links() {
                Go::Web(u.clone())
            } else if weblinks_address_ok(u.as_bytes()) {
                Go::Card(u.clone())
            } else if lower.starts_with("mailto:") {
                Go::Computer
            } else {
                Go::Nowhere
            }
        }
    };
    match go {
        Go::Nowhere => {
            qlog!("text note: a link goes nowhere");
            // TRANSLATORS: a toast when a link tapped in a text note goes to no note Grimoire can open (another
            // folder, a note that is not there). One line of about 1000 px at 44 px.
            app_toast(a, tr("Couldn't open that note."), 3000);
        }
        Go::Computer => {
            // TRANSLATORS: a toast when a web link is tapped in a text note on the Kindle, which opens no web pages:
            // Grimoire on a computer opens them. One line of about 1300 px at 44 px.
            app_toast(a, tr("Web links open on your computer."), 3000);
        }
        Go::Web(u) => {
            if !sys_open_link(&u) {
                qlog!("text note: a web link did not open");
            }
        }
        Go::Card(u) => link::card_web(a, l.start, &u),
        Go::Page(nb, pid) => {
            if save_first(a) {
                let from = place_here(st(a));
                crate::editor::editor_open_from_note(a, &nb, pid, from);
            }
        }
        Go::Grimacs(target) => {
            let from = crate::grimacs::GrimacsFrom::Note(Box::new(place_here(st(a))));
            if save_first(a) && !crate::grimacs::grimacs_open_target(a, &target, from) {
                // TRANSLATORS: a toast when a link tapped in a text note goes to no note Grimoire can open (another
                // folder, a note that is not there). One line of about 1000 px at 44 px.
                app_toast(a, tr("Couldn't open that note."), 3000);
            }
        }
    }
}

/// The note written before a link takes Grimoire elsewhere: true when nothing is left unwritten; false, with a
/// toast, when it could not be.
fn save_first(a: &mut App) -> bool {
    if textnote_save_now(a) {
        return true;
    }
    // TRANSLATORS: a toast when a text note could not be written (a full storage); it is tried again. One line of
    // about 1000 px at 44 px.
    app_toast(a, tr("Couldn't save note."), 4000);
    false
}

pub fn textnote_event(a: &mut App, ev: &InEvent) {
    let phase = app_pointer_phase(ev);
    if phase < 0 || !st(a).open {
        return;
    }
    let pen = matches!(ev.type_, InType::PenDown | InType::PenMove | InType::PenUp);
    let (x, y) = (ev.x, ev.y);
    if phase == 0 {
        let s = st(a);
        s.drag = Drag::None;
        press_begin(&mut s.press, x, y, ev.t_ms);
        s.held = match textview_hit(&s.doc, x as i32, y as i32) {
            ViewHit::Link(at) => Some(at),
            _ => None,
        };
        if let Some(drag) = link::contact(a, ev, pen) {
            st(a).drag = drag;
            return;
        }
        let s = st(a);
        if s.kb.open && rect_contains(s.kb.area, x as i32, y as i32) {
            s.drag = Drag::Keys;
        } else if let Some(h) = hits_find(&s.hits, x, y).copied() {
            s.drag = Drag::Header(h.id);
            s.pressed = Some(h.r);
            app_press_feedback(a, h.r);
            return;
        } else if let Some(&(_, ps)) = textview_boxes(&s.doc).iter().find(|(r, _)| rect_contains(*r, x as i32, y as i32)) {
            s.drag = Drag::Box(ps);
            return;
        } else if rect_contains(rect_inflate(s.doc.view.body, ui_px(20.0)), x as i32, y as i32) {
            if pen {
                s.drag = Drag::Select;
                let shift = ev.key_mods & KEYMOD_SHIFT as u32 != 0;
                if textview_place(&mut s.doc, x, y, shift) {
                    paint(a, false, false);
                }
            } else {
                s.drag = Drag::Finger;
            }
            return;
        }
    }
    let drag = st(a).drag;
    if matches!(drag, Drag::List | Drag::Card) {
        if phase == 2 {
            st(a).drag = Drag::None;
        }
        if drag == Drag::List {
            link::list_contact(a, phase, ev);
        } else {
            link::card_contact(a, phase, ev);
        }
        return;
    }
    if drag == Drag::Keys {
        let mut kb = std::mem::take(&mut st(a).kb);
        // (the key's own refresh after the note's lines a find moved, never one span with them)
        let (r, key) = app_keyboard_pointer_split(a, &mut kb, phase, ev);
        st(a).kb = kb;
        if phase == 2 {
            st(a).drag = Drag::None;
        }
        let find = st(a).find;
        match r {
            KbResult::Done if find => find_done(a),
            KbResult::Done => composer_done(a),
            KbResult::Cancel if find => find_close(a),
            KbResult::Cancel => composer_close(a),
            KbResult::Changed if find => find_seek(a, Seek::Typed),
            KbResult::Changed if link::begun_on_line(a) => {
                st(a).drag = Drag::None; // (the key's keyboard is gone: its lift is no one's)
                return;
            }
            _ => {}
        }
        if !rect_is_empty(key) {
            app_invalidate(a, key, RefreshMode::Fast);
        }
        return;
    }
    press_move(&mut st(a).press, x, y);
    match drag {
        Drag::Select if phase == 1 => {
            if textview_place(&mut st(a).doc, x, y, true) {
                paint(a, false, false);
            }
        }
        _ if phase != 2 => {}
        Drag::Header(id) => {
            let mut p = st(a).pressed.take();
            let r = app_press_release(a, &mut p);
            if !rect_is_empty(r) {
                app_invalidate(a, r, RefreshMode::Ui);
            }
            let hit = hits_find(&st(a).hits, x, y).is_some_and(|h| h.id == id);
            st(a).drag = Drag::None;
            if hit {
                match id {
                    H_BACK => textnote_back(a),
                    H_KEYS => composer_toggle(a),
                    _ => {}
                }
            }
        }
        Drag::Outside => {
            st(a).drag = Drag::None;
            if !pen && !st(a).press.moved && !touch_cancelled(ev) {
                link::outside(a);
            }
        }
        Drag::Box(ps) => {
            st(a).drag = Drag::None;
            let s = st(a);
            if !s.press.moved && textview_boxes(&s.doc).iter().any(|(r, b)| *b == ps && rect_contains(*r, x as i32, y as i32)) {
                toggle_box(a, ps);
            }
        }
        Drag::Finger => {
            st(a).drag = Drag::None;
            let p = st(a).press;
            let (dx, dy) = (p.x - p.x0, p.y - p.y0);
            if dy.abs() > ui_px(150.0) as f32 && dy.abs() > dx.abs() {
                // (up: on through the note, as a page is turned forward; down: back)
                if textview_page(&mut st(a).doc, dy < 0.0, false) {
                    paint(a, false, false);
                }
            } else if !p.moved {
                // (a finger's tap on a link follows it; a pen's, as anywhere, puts the caret there)
                if let ViewHit::Link(at) = textview_hit(&st(a).doc, p.x0 as i32, p.y0 as i32) {
                    follow_link(a, at);
                } else if textview_place(&mut st(a).doc, p.x0, p.y0, false) {
                    paint(a, false, false);
                }
            }
        }
        _ => st(a).drag = Drag::None,
    }
}

pub fn textnote_tick(a: &mut App, now: u32) {
    if !st(a).open {
        return;
    }
    // (what a link can go to, read a part at a time while nothing is typed or touched)
    if a.input_drained && now.wrapping_sub(a.last_input) > 250 && !libindex_step() {
        crate::roam::roam_step();
    }
    link::tick(a, now);
    // a held key: again when due, as many as came due up to the keyboard's batch, never while the panel is still
    // busy with the last fast refresh (the text shown is never more than one refresh behind)
    if let Some(h) = st(a).hold {
        let late = now.wrapping_sub(h.at);
        if (late as i32) >= 0 && !display_fast_busy() {
            let due = 1 + late / KB_REPEAT_MS;
            let mut did = Did::Nothing;
            for _ in 0..due.min(KB_REPEAT_BATCH) {
                match apply(a, h.key, now) {
                    d @ (Did::Edited | Did::Undone) => did = d,
                    Did::Moved if did == Did::Nothing => did = Did::Moved,
                    _ => {}
                }
            }
            if let Some(hh) = st(a).hold.as_mut() {
                hh.at = h.at.wrapping_add(due * KB_REPEAT_MS).max(1);
            }
            if did == Did::Nothing {
                st(a).hold = None; // (nothing more to do: the start, the end, the cap)
            }
            after(a, did);
        }
    }
    // the on-screen keyboard's own: its held delete, and its grayscale refresh once typing pauses
    if st(a).kb.open {
        let mut kb = std::mem::take(&mut st(a).kb);
        let r = app_keyboard_tick(a, &mut kb, now);
        st(a).kb = kb;
        if r == KbResult::Changed && st(a).find {
            find_seek(a, Seek::Typed);
        }
    }
    if st(a).hold.is_none() {
        if let Some(r) = textview_settle_due(&mut st(a).doc, now) {
            app_invalidate(a, r, RefreshMode::Ui);
        }
    }
    let s = st(a);
    if s.dirty && now.wrapping_sub(s.edited_at) >= SAVE_IDLE_MS && (now.wrapping_sub(s.edited_at) as i32) >= 0 && !textnote_save_now(a) && !st(a).save_told {
        st(a).save_told = true;
        // TRANSLATORS: a toast when a text note could not be written (a full storage); it is tried again. One line of
        // about 1000 px at 44 px.
        app_toast(a, tr("Couldn't save note."), 4000);
    }
}

// ---- the runner's ----

/// What the runner's `textnote.*` checks read (docs/SIM.md): open, name, readonly, dirty, saves, keys (the paired
/// keyboard read because the note asked), keyboard and keyboard.text (the on-screen keyboard's line), text and file
/// (the note as typed, and the file as it is on the storage; a line break as `\n`, a tab as `\t`), caret, anchor,
/// selection, line (the caret's visual line), lines, first (the first line shown), rows (lines shown), body (where
/// the lines are drawn, `x y w h`), hold (the code of the key held down that repeats, 0 for none), undo and redo
/// (the steps each can take now), find (the find line up) and find.count (the match selected, its number and how
/// many: `2/5`, `0/0` for none), links (the links' parts on screen: a wrapped link counts once for each line),
/// line.N.text, line.N.shown (as drawn: a collapsed link target as its scheme and an ellipsis) and line.N.style
/// (`plain`, `h1` to `h8`, `item`, `task`, `done`, `partial`, `rule`, `fence`, `code`, `title`, `keyword`, `drawer`,
/// `comment`, `table`: textview.rs's ViewLine.style), line.N.bold, line.N.code, line.N.links (what its paragraph's
/// links show), line.N.todo (its TODO and DONE keywords), line.N.underline and line.N.strike (each its parts joined
/// by `|`). The layout's values are textview.rs's accessors.
pub fn textnote_probe(a: &mut App, key: &str, out: &mut String, cap: usize) -> i32 {
    let Some(s) = a.tn.as_deref_mut() else { return -1 };
    let esc = |t: &str| t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
    if s.open && s.doc.view.body.w > 0 {
        textview_sync(&mut s.doc);
    }
    let d = &s.doc;
    let text = d.buf.text();
    let v: String = match key {
        "open" => (s.open as i32).to_string(),
        "name" => s.name.clone(),
        "readonly" => (d.readonly as i32).to_string(),
        "dirty" => (s.dirty as i32).to_string(),
        "saves" => s.saves.to_string(),
        "keys" => (s.keys_forced as i32).to_string(),
        "keyboard" => (keys_up(s).is_some() as i32).to_string(),
        "keyboard.text" => keys_up(s).unwrap_or(&s.kb).text.as_str().to_string(),
        "keyboard.title" => keys_up(s).map_or(String::new(), |kb| kb.title.as_str().to_string()),
        "nodepick" => (s.pick.is_some() as i32).to_string(),
        "link_card" => (s.card.open as i32).to_string(),
        "text" => esc(text),
        "file" => std::fs::read(&s.path).map_or("-".to_string(), |b| esc(&String::from_utf8_lossy(&b))),
        "caret" => d.buf.caret().to_string(),
        "anchor" => d.buf.anchor().to_string(),
        "selection" => esc(d.buf.selected()),
        "line" => textview_caret_line(d).to_string(),
        "lines" => textview_lines(d).to_string(),
        "first" => textview_shown(d).0.to_string(),
        "rows" => textview_shown(d).1.to_string(),
        "hold" => s.hold.map_or(0, |h| h.code).to_string(),
        "undo" => d.hist.steps().0.to_string(),
        "redo" => d.hist.steps().1.to_string(),
        "find" => (s.find as i32).to_string(),
        "find.count" => format!("{}/{}", s.find_count.0, s.find_count.1),
        "body" => format!("{} {} {} {}", d.view.body.x, d.view.body.y, d.view.body.w, d.view.body.h),
        "links" => textview_links(d).len().to_string(),
        _ => {
            if let Some(k) = key.strip_prefix("nodepick.") {
                return if nodepick_probe(&s.np, k, out, cap) { 0 } else { -1 };
            }
            if let Some(k) = key.strip_prefix("link_card.") {
                return if linkcard_probe(&s.card, k, out, cap) { 0 } else { -1 };
            }
            let Some(rest) = key.strip_prefix("line.") else { return -1 };
            let (n, what) = rest.split_once('.').unwrap_or((rest, ""));
            let Ok(g) = n.parse::<usize>() else { return -1 };
            match textview_line(d, g) {
                None => String::new(),
                Some(l) => match what {
                    "text" => esc(&text[l.start..l.end]),
                    "shown" => esc(&textview_line_shown(d, g).unwrap_or_default()),
                    "style" => l.style.to_string(),
                    "bold" | "code" => textview_line_parts(d, g, what == "code").iter().map(|&(a, b)| &text[a..b]).collect::<Vec<_>>().join("|"),
                    "links" | "todo" | "underline" | "strike" => {
                        let look = if what == "links" { "link" } else { what };
                        esc(&textview_line_looks(d, g, look).iter().map(|&(a, b)| &text[a..b]).collect::<Vec<_>>().join("|"))
                    }
                    _ => return -1,
                },
            }
        }
    };
    csnprintf!(out, cap, "%s", &v);
    0
}

/// Where the runner's `tap text NAME` taps (docs/SIM.md): `back`, `keyboard` (the header's), `line.N` (visual line
/// N's start, while shown) and `line.N.end` (past its end), `box.N` (the Nth task box shown, from 1), `link.N` (the
/// Nth link's part shown, from 1: a wrapped link has one for each line). None for a control not on the screen now.
pub fn textnote_control_point(a: &App, name: &str) -> Option<(f32, f32)> {
    let s = a.tn.as_deref().filter(|s| s.open)?;
    let mid = |r: Rect| ((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
    let id = match name {
        "back" => Some(H_BACK),
        "keyboard" => Some(H_KEYS),
        _ => None,
    };
    if let Some(id) = id {
        return s.hits.h.iter().find(|h| h.id == id).map(|h| mid(h.r));
    }
    if let Some(k) = name.strip_prefix("box.") {
        let k: usize = k.parse().ok()?;
        return textview_boxes(&s.doc).get(k.checked_sub(1)?).map(|(r, _)| mid(*r));
    }
    if let Some(k) = name.strip_prefix("link.") {
        let k: usize = k.parse().ok()?;
        return textview_links(&s.doc).get(k.checked_sub(1)?).map(|(r, _)| mid(*r));
    }
    if let Some(k) = name.strip_prefix("nodepick.") {
        return nodepick_point(&s.np, &s.sheet, k);
    }
    if let Some(k) = name.strip_prefix("card.") {
        return linkcard_point(&s.card, k);
    }
    let rest = name.strip_prefix("line.")?;
    let (n, end) = match rest.strip_suffix(".end") {
        Some(n) => (n, true),
        None => (rest, false),
    };
    let g: usize = n.parse().ok()?;
    let row = textview_line(&s.doc, g)?.row?;
    let y = (row.y + row.h / 2) as f32;
    Some((if end { (row.x + row.w - ui_px(4.0)) as f32 } else { row.x as f32 }, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    // A `file:` link (or a Markdown relative link) goes to a note only from a note inside the notes folder, read from
    // that note's own folder there, never out of it, never to an absolute path or a home folder's.
    #[test]
    fn a_file_link_goes_only_from_and_to_the_notes_folder() {
        let notes = "/mnt/us/grimoire/notes";
        let t = |note: &str, path: &str, search: Option<&str>| note_file_target(note, notes, path, search);
        // inside: from the top and from a folder, `..` folded, a search kept
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "b.org", None).as_deref(), Some("file:b.org"));
        assert_eq!(t("/mnt/us/grimoire/notes/physics/waves.org", "sound.org", Some("*Pitch")).as_deref(), Some("file:physics/sound.org::*Pitch"));
        assert_eq!(t("/mnt/us/grimoire/notes/physics/waves.org", "../todo.md", None).as_deref(), Some("file:todo.md"));
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "./sub/c.org", None).as_deref(), Some("file:sub/c.org"));
        assert_eq!(t("/mnt/us/grimoire/notes/", "b.org", None), None);
        // the notes folder named with its slash
        assert_eq!(note_file_target("/n/notes/a.md", "/n/notes/", "b.md", None).as_deref(), Some("file:b.md"));
        // a note outside the notes folder: nowhere, whatever the link
        assert_eq!(t("/mnt/us/documents/a.org", "b.org", None), None);
        assert_eq!(t("/mnt/us/grimoire/notes-old/a.org", "b.org", None), None);
        assert_eq!(t("/mnt/us/grimoire/a.org", "notes/b.org", None), None);
        // `..` leaving the notes folder
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "../secret.org", None), None);
        assert_eq!(t("/mnt/us/grimoire/notes/x/a.org", "../../b.org", None), None);
        // absolute, a home folder's, a scheme, a backslash
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "/etc/passwd", None), None);
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "/mnt/us/grimoire/notes/b.org", None), None);
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "~/b.org", None), None);
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "C:/b.org", None), None);
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "sub\\b.org", None), None);
        // not a note: no
        assert_eq!(t("/mnt/us/grimoire/notes/a.org", "picture.png", None), None);
    }
}
