//! Grimacs (Rust only, issue #492): an editor of the notes in Grimoire's `notes` folder whose screen and keys are
//! modelled on a terminal Emacs with org-roam (docs/GRIMACS.md, section 2). This file is the screen: its buffers
//! (each a textview.rs TextDoc), its frame, its events and ticks, the runner's probes and taps, and the entry points
//! the other screens call. The keymap is grimacskeys.rs's, the minibuffer grimacsmini.rs's, the start screen
//! grimacsdash.rs's and the commands grimacscmd.rs's.
//!
//! - The frame: the header (Back, the buffer's name, Keyboard, Search, LinkPlus and Link; a capture buffer shows
//!   Check and Close in place of Search and LinkPlus, the dashboard Search only), the body (the buffer through
//!   textview_paint), the mode line (inverse, the fixed face) and the echo row (the chips C-x, C-c, M-x and C-g,
//!   then the echo text, or the minibuffer's line).
//! - Refresh: what textview_paint returns is refreshed fast run by run and settled in grayscale once typing pauses
//!   (the mode line with it). The paired keyboard's minibuffer and which-key's sheet show and hide with a grayscale
//!   refresh of what they cover and covered, the mode line, the echo row and the body's rows that changed (#606,
//!   redraw_over: the old overlay's area cleared, the rows under it drawn again); an overlay that changes the frame
//!   (the on-screen keyboard's minibuffer, the composer) and a buffer switch redraw the whole screen in grays; C-l and
//!   the butterfly clean the whole screen. The status bar is drawn again at a new minute, refreshed alone
//!   (status_minute). Only entering and leaving are full refreshes.
//! - Files: every buffer of a file is read through roam_abs_of and textdoc_open; a save writes textdoc_bytes
//!   atomically. A file changed on disk behind a buffer is read again when the buffer is clean, and is never written
//!   over a buffer's edits without a yes (grimacscmd.rs).

use crate::fsview::StoragePath;
use crate::grimacscmd as cmd;
use crate::grimacsdash::{dash_draw, dash_draw_item, dash_layout, DASH_ITEMS};
use crate::grimacsinit::Found;
use crate::grimacskeys::{chord_held, chord_of, Cmd, WkRow};
use crate::grimacsmini::*;
use crate::prelude::*;
use crate::textview::*;

/// The most buffers of files open at once: opening another kills the one shown least recently that is saved.
pub const GRIMACS_BUFFERS_MAX: usize = 8;
/// Typing paused this long: the buffers are written.
pub(crate) const SAVE_IDLE_MS: u32 = 2000;
/// A save that failed is tried again this long after.
pub(crate) const SAVE_RETRY_MS: u32 = 10000;
/// A prefix typed and no key for this long: which-key's sheet (which-key-idle-delay's default; the init file's
/// value is GrimacsState.config's).
#[cfg(test)]
const WK_DELAY_MS: u32 = 1000;
/// Typing paused this long: the grayscale refresh of what the fast ones drew.
const SETTLE_MS: u32 = 900;

// Hit ids (the chips, which-key's rows, the minibuffer's rows and the dashboard's items carry their number).
const H_BACK: i32 = 1;
const H_KEYS: i32 = 2;
const H_FIND: i32 = 3;
const H_INSERT: i32 = 4;
const H_LINKS: i32 = 5;
const H_FINISH: i32 = 6;
const H_ABORT: i32 = 7;
const H_CHIP: i32 = 8;
const H_WK: i32 = 9;
const H_MINI: i32 = 10;
const H_DASH: i32 = 11;
const H_FOOTER: i32 = 12;
/// corfu's popup's rows (grimacscapf.rs, #610): the visible row
pub(crate) const H_CORFU: i32 = 13;
/// the capture's card: the template menu's rows, the calendar's days (grimacscapture.rs; 14: #610's corfu popup has 13)
const H_CAP: i32 = 14;

/// The chips of the echo row.
pub(crate) const CHIPS: [&str; 4] = ["C-x", "C-c", "M-x", "C-g"];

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

/// What a buffer is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Kind {
    #[default]
    File,
    Dashboard,
    Scratch,
    Messages,
    OrgRoam,
    BufferList,
    /// dread's directory listing (dread.rs)
    Dread,
    /// the init file's errors and notes (grimacsrun.rs)
    Warnings,
    /// occur's list of a buffer's matching lines (grimacsedit.rs)
    Occur,
    /// the agenda: the week or the TODO list (grimacsagenda.rs)
    Agenda,
    /// an export to a buffer (grimacsexport.rs)
    Export,
    /// the guide and quickstart, read-only Org (grimacsguide.rs, #592)
    Guide,
}

/// A file as read or last written: its size, modification time (ns) and inode; all zero for none.
pub(crate) type Stamp = (u64, i128, u64);

/// A capture buffer's node, and what C-c C-c does after the save: nothing more (node-find), or the link put in
/// another buffer over `from..to` (node-insert) with its description.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Capture {
    pub id: String,
    pub title: String,
    pub insert: Option<(String, usize, usize, String)>,
    /// a capture template's (grimacscapture.rs): what C-c C-c and C-c C-k do then
    pub tpl: Option<Box<crate::grimacscapture::CapDone>>,
}

/// Where a buffer's file is (docs/GRIMACS.md 2.11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loc {
    /// A note: its path relative to Notes (today's `rel`), under roam.rs's rules.
    Note(String),
    /// On a machine without a files reach: an init-folder file, its name in the data root's `grimacs` folder.
    Config(String),
    /// On a computer: a file outside Notes, as shown (`~/...`) and as it really is (links resolved).
    File { shown: String, real: String },
}

impl Default for Loc {
    fn default() -> Self {
        Loc::Note(String::new())
    }
}

impl Loc {
    /// A note's path relative to Notes; None for any other file.
    pub fn rel(&self) -> Option<&str> {
        match self {
            Loc::Note(r) => Some(r),
            _ => None,
        }
    }
}

/// One buffer.
#[derive(Default)]
pub(crate) struct Buffer {
    pub name: String,
    /// where its file is (a generated buffer's: Loc::Note(""), no file)
    pub loc: Loc,
    /// a note's folder relative to Notes ("" at the top; a computer file's: "")
    pub folder: String,
    pub doc: TextDoc,
    pub stamp: Stamp,
    /// the file changed on disk while the buffer had edits; `asked`: C-g answered the question (the autosave leaves
    /// it until the next enter, resume or show)
    pub conflict: bool,
    pub asked: bool,
    pub dirty: bool,
    pub edited_at: u32,
    pub saves: u32,
    pub capture: Option<Capture>,
    pub kind: Kind,
    pub why: ReadOnlyWhy,
    /// when it was last shown (a count)
    pub shown: u64,
    /// a buffer grimacs.ini named, its file not read yet, and the caret to put once it is
    pub lazy: bool,
    pub caret0: usize,
    /// a generated buffer's: the buffer it was opened from (q goes back there)
    pub back: String,
    /// dread's folder and entries (Kind::Dread)
    pub dread: Option<Box<crate::dread::Dread>>,
    /// the *org-roam* buffer's sections (Kind::OrgRoam, grimacsroambuf.rs)
    pub roam: Option<Box<crate::grimacsroambuf::RoamBuf>>,
    /// a new note whose folders are not there yet: the 2 s write leaves it, and a save asks to make them
    pub dirs_missing: bool,
    /// a computer file's major mode by its name (Emacs's auto-mode-alist): "" for a note (its dialect says)
    pub mode: &'static str,
    /// a computer file whose backup (`name~`) this run has made, or was let go without one
    pub backed_up: bool,
    /// where the caret was last drawn (grimacsorg::caret_shown: a move into a fold goes on past it)
    pub shown_at: usize,
    /// org-indent in it: None until it is first drawn with its text read (indent_of), then M-x org-indent-mode's
    pub indent: Option<bool>,
}

impl Buffer {
    /// A note's path relative to Notes, "" for any other buffer (generated ones, computer files).
    pub fn rel(&self) -> &str {
        self.loc.rel().unwrap_or("")
    }
}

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
    /// on a control (its id and number), pressed
    Hit(i32, i32),
    Select,
    Finger,
    Box(usize),
    /// on an on-screen keyboard (the composer's or the minibuffer's)
    Keys,
    /// outside an overlay: it closes at the lift
    Outside,
}

/// What the minibuffer asks for (grimacscmd.rs answers it).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Ask {
    #[default]
    None,
    Mx,
    FindFile,
    SwitchBuffer,
    KillBuffer,
    /// node-find (also org-roam-capture), and the Markdown capture
    NodeFind(bool),
    /// node-insert: the selection replaced, its text the description
    NodeInsert(usize, usize),
    BookmarkSet,
    BookmarkJump,
    Recent,
    Project,
    /// a tag, alias or ref added or taken away
    Value(crate::roam::RoamKey, bool),
    Song,
    Artist(String),
    Transcriber(String, String),
    /// C-c C-l: the target, then the description; the link at point replaced
    Link(Option<(usize, usize)>),
    LinkDesc(String, Option<(usize, usize)>),
    /// capture-note from a page: its notebook, page and the link's description
    CaptureNote(String, u32, String),
    /// y-or-n: a file changed on disk (the buffer's name), and what comes after the answer
    Conflict(String, Then),
    /// y-or-n: a new file's folders made (the buffer's name), and what comes after the answer
    MakeDirs(String, Then),
    /// C-x C-c's y-or-n for a buffer with unsaved edits (its name), then its yes-or-no for those left unsaved
    SaveKill(String),
    KillAnyway,
    /// y-or-n: a title link to no node
    CreateTitle(String),
    Butterfly,
    /// isearch: backwards, and where it started
    Isearch(bool, usize),
    /// evil mode's `:` line, and its `/` and `?` search (backwards, and where it started)
    Ex,
    EvilSearch(bool, usize),
    /// dread's questions (dread.rs)
    Dread(crate::dread::DreadAsk),
    /// y-or-n: a computer file saved without its backup (the buffer's name), and what comes after the answer
    Backup(String, Then),
    /// C-x s's y-or-n for a computer file with unsaved edits (the buffer's name)
    SaveSome(String),
    /// the app quitting with computer files modified (grimacs_quit_veto): yes-or-no
    QuitAnyway,
    /// C-x k on a computer file with unsaved edits (the buffer's name): yes-or-no
    KillModified(String),
    /// M-x make-directory
    MakeDirectory,
    /// M-: (eval-expression)
    Eval,
    /// query-replace's, occur's and string-rectangle's questions (grimacsedit.rs)
    Edit(crate::grimacsedit::EditAsk),
    /// a date for a timestamp, SCHEDULED or DEADLINE (grimacsagenda.rs)
    Date(crate::grimacsagenda::DateAsk),
    /// a capture's questions: its node, the template menu, a template's fields, prompts and dates (grimacscapture.rs)
    Cap(crate::grimacscapture::CapAsk),
    /// C-c |'s table size (grimacstable.rs)
    Table,
    /// C-c C-w's target (grimacsrefile.rs): true for C-c M-w, a copy
    Refile(bool),
    /// C-h v (describe-variable)
    DescribeVar,
    /// C-c C-o on a heading of several links (org-offer-links-in-entry): them, in order, and the buffer's name
    OpenLinks(Vec<crate::notelink::LinkTo>, String),
    /// org-roam-extract-subtree's path, org-roam-refile's node, org-roam-ref-find's ref (grimacsroamedit.rs)
    Roam(crate::grimacsroamedit::RoamAsk),
}

/// Emacs's make-backup-files and backup-directory-alist (`(("." . "DIR"))`): whether a computer file's bytes from
/// before its first save in a run are kept, and where (None: `name~` beside it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Backups {
    pub on: bool,
    pub dir: Option<String>,
}

impl Default for Backups {
    fn default() -> Self {
        Backups { on: true, dir: None }
    }
}

/// What comes after a save that had to ask (a changed file's question answered).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Then {
    #[default]
    Nothing,
    /// C-x s: every buffer
    SaveAll,
    /// Back: every buffer, then leave
    Leave,
    /// C-x C-c: the next buffer with unsaved edits asked about, then leave
    Kill,
    /// a capture's C-c C-c
    Finish,
}

/// which-key's sheet: the prefix, its rows, and where they are.
#[derive(Clone, Debug, Default)]
pub(crate) struct Wk {
    pub prefix: String,
    pub rows: Vec<WkRow>,
    pub rects: Vec<Rect>,
    pub area: Rect,
}

/// What node-find's rows were made from: the index's and the notebooks' index's generations, the notes folder, and
/// the word a page's row is marked with (the language).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NodeRowsKey {
    pub roam: u32,
    pub books: u32,
    pub dir: String,
    pub page: String,
    /// org-roam-node-display-template and the rows' columns (#610)
    pub tmpl: crate::roamdisplay::NodeTemplate,
    pub cols: usize,
}

/// node-find's rows as last made (GrimacsState.cands their candidates), kept while what they were made from stays.
pub(crate) struct NodeRows {
    pub key: NodeRowsKey,
    pub cands: Vec<Cand>,
    pub keys: std::rc::Rc<FoldKeys>,
    /// the nodes' rows as a display template draws them (None: `${title}`)
    pub looks: Option<std::rc::Rc<Vec<crate::grimacsmini::Look>>>,
}

/// What the whole screen was drawn for: while it is the same, an overlay shown or hidden changes only what it
/// covered, the mode line, the echo row and the body's rows (redraw_over).
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    size: (i32, i32),
    frame: GrimacsFrame,
    cur: usize,
    title: String,
    kind: Kind,
    capture: bool,
    ro: bool,
    osk: bool,
    look: u64,
}

/// Where the frame's parts are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GrimacsFrame {
    pub body: Rect,
    pub mode: Rect,
    pub echo: Rect,
    /// the header drawn: false only while an on-screen keyboard leaves too little room for it and a row (a small
    /// screen sideways), the keyboard's own keys closing it
    pub head: bool,
}

/// The screen's state, which grimacs_init makes (a.gm).
#[derive(Default)]
pub struct GrimacsState {
    pub open: bool,
    pub(crate) from: GrimacsFrom,
    pub(crate) bufs: Vec<Buffer>,
    pub(crate) cur: usize,
    pub(crate) shown: u64,
    /// org-mark-ring: (buffer, offset), the last pushed last
    pub(crate) marks: Vec<(String, usize)>,
    /// the mark is active: moves select
    pub(crate) mark: bool,
    pub(crate) echo: String,
    pub(crate) messages: Vec<String>,
    /// a prefix typed (`C-c n`), and when
    pub(crate) prefix: String,
    pub(crate) prefix_at: u32,
    /// describe-key waits for keys
    pub(crate) describe: bool,
    pub(crate) wk: Option<Wk>,
    pub(crate) mini: Mini,
    pub(crate) ask: Ask,
    /// the last input was a tap (a minibuffer it opens is the on-screen keyboard's)
    pub(crate) touch: bool,
    /// the composer (the header's keyboard)
    kb: Keyboard,
    hits: HitList,
    pressed: Option<Rect>,
    press: Press,
    drag: Drag,
    hold: Option<Hold>,
    /// evil mode's held key: its code, the command it runs again, and when
    evil_hold: Option<(i32, crate::grimacsevil::Command, u32)>,
    /// the paired keyboard is read because Grimacs asked (Settings > Shortcuts is off)
    keys_forced: bool,
    pub(crate) frame: GrimacsFrame,
    /// the dashboard's selected item, and its rows' settle
    pub(crate) dash_sel: Option<usize>,
    settle_at: u32,
    settle_rect: Rect,
    /// the echo row and the mode line as drawn
    echo_drawn: String,
    mode_drawn: String,
    /// the start, until the first dashboard is drawn; then the seconds it took
    pub(crate) started: Option<std::time::Instant>,
    pub(crate) start_secs: f64,
    pub(crate) ini: cmd::Ini,
    pub(crate) ini_read: bool,
    /// the butterfly's flash, when due
    pub(crate) butterfly_at: u32,
    /// the minibuffer's rows as drawn (a paired keyboard's), and their settle
    pub(crate) mini_rect: Rect,
    mini_settle: u32,
    /// how many times the screen was drawn again for a buffer, a frame or an overlay (redraw, redraw_over: a step
    /// that may redraw tells whether it did)
    pub(crate) redraws: u32,
    /// what the whole screen was last drawn for, the header's hits, and what the overlays cover as last drawn
    /// (redraw_over draws again only what an overlay changed while the rest stays)
    drawn: Option<Drawn>,
    head_hits: Vec<(Rect, i32)>,
    over: Rect,
    /// the minute the status bar shows (sys_wall_clock / 60), so a new one is drawn when it comes (#606)
    status_min: i64,
    /// node-find's candidates as roam_candidates gave them, and the index's generation they are of
    pub(crate) cands: Vec<crate::roam::RoamCandidate>,
    pub(crate) roam_gen: u32,
    /// node-find's rows made from `cands`, with their folded texts, and what they were made from (#606)
    pub(crate) node_rows: Option<NodeRows>,
    /// what a minibuffer's rows stand for (recent entries, notebook ids)
    pub(crate) picks: Vec<String>,
    /// the buffers C-x C-c was told not to save (their names), until it ends
    pub(crate) kill_skip: Vec<String>,
    /// the buffers C-x s has written so far while it asks about computer files
    pub(crate) saved_some: usize,
    /// what Grimacs last put on the system's clipboard (a yank takes the clipboard first when it differs)
    pub(crate) clip_last: String,
    /// computer files' backups (docs/GRIMACS.md 2.11)
    pub(crate) backups: Backups,
    /// evil mode (grimacsevil.rs), and the echo row's chips as drawn
    pub(crate) evil: crate::grimacsevil::Evil,
    pub(crate) chips: Vec<String>,
    /// the init file's config in effect (grimacsinit.rs), put in place whole; read at the first open
    pub(crate) config: std::rc::Rc<crate::grimacsinit::Config>,
    pub(crate) config_read: bool,
    /// org-pretty off this session (grimacs.ini's toggle, or the init file's)
    pub(crate) plain: bool,
    /// a text-scale key was the last one: `+`, `=`, `-` or `0` alone adjusts again (text-scale-adjust's repeat)
    pub(crate) scale_more: bool,
    /// the steps, macros and hooks running or waiting (grimacsrun.rs)
    pub(crate) run: crate::grimacsrun::Runner,
    /// keys of a prefix in the user's evil maps, typed so far
    pub(crate) user_keys: Vec<String>,
    /// query-replace, registers, rectangles and keyboard macros (grimacsedit.rs)
    pub(crate) edit: crate::grimacsedit::EditState,
    /// the agenda's view and lines, and C-c a's pending key (grimacsagenda.rs)
    pub(crate) agenda: crate::grimacsagenda::AgendaState,
    /// a template capture under way, the template menu, the calendar, a prefix argument (grimacscapture.rs)
    pub(crate) cap: crate::grimacscapture::CapState,
    /// the refile targets offered (grimacsrefile.rs)
    pub(crate) refile: crate::grimacsrefile::RefileState,
    /// C-c C-e's keys so far (grimacsexport.rs)
    pub(crate) export: crate::grimacsexport::ExportState,
    /// completion-at-point's popup and corfu-auto's timer (grimacscapf.rs, #610)
    pub(crate) capf: crate::grimacscapf::Capf,
}

pub(crate) fn st(a: &mut App) -> &mut GrimacsState {
    a.gm.as_deref_mut().unwrap()
}

/// The buffer in front.
pub(crate) fn cur(a: &mut App) -> &mut Buffer {
    let s = st(a);
    let i = s.cur.min(s.bufs.len().saturating_sub(1));
    &mut s.bufs[i]
}

/// The frame laid out for a screen `aw` x `ah` whose bottom (above an on-screen keyboard, or the screen's) is
/// `bottom`.
pub fn grimacs_frame(aw: i32, ah: i32, bottom: i32) -> GrimacsFrame {
    let _ = ah;
    let m = crate::globalui::gui_margin();
    let foot = crate::globalui::gui_status_h() + crate::globalui::gui_head_h();
    let mh = (ui_text_size() * 1.5) as i32;
    let eh = crate::globalui::gui_chip_h() + ui_px(16.0);
    let echo = Rect::new(m, bottom - ui_px(12.0) - eh, aw - 2 * m, eh);
    let mode = Rect::new(m, echo.y - ui_px(6.0) - mh, aw - 2 * m, mh);
    let top = foot + ui_px(20.0);
    let head = mode.y - ui_px(12.0) - top >= ui_px(140.0);
    let top = if head { top } else { ui_px(20.0) };
    let body = Rect::new(m, top, aw - 2 * m, (mode.y - ui_px(12.0) - top).max(ui_px(60.0)));
    GrimacsFrame { body, mode, echo, head }
}

// ---- buffers ----

/// The buffers' first three: the dashboard, *scratch* and *Messages*, made at init.
fn base_buffers() -> Vec<Buffer> {
    // TRANSLATORS: Grimacs's *scratch* buffer's first line (Emacs's words, made Grimacs's), a comment: keep the
    // `;; ` before it. About 1500 px at 44 px; it wraps.
    let first = tr(";; This buffer is for notes you don't want to keep. Grimacs has no Lisp; it has ink.");
    // TRANSLATORS: the *scratch* buffer's second line, a comment: keep the `;; `; C-c n f is a key (keep it).
    let second = tr(";; To make a note, use C-c n f and type a title.");
    let scratch = format!("{first}\n{second}");
    let mut sd = TextDoc::new(&format!("{scratch}\n\n"), Dialect::Md, false);
    let n = sd.buf.len();
    sd.buf.set_caret(n, false);
    vec![
        Buffer { name: "*dashboard*".into(), kind: Kind::Dashboard, ..Default::default() },
        Buffer { name: "*scratch*".into(), kind: Kind::Scratch, doc: sd, ..Default::default() },
        Buffer { name: "*Messages*".into(), kind: Kind::Messages, doc: TextDoc::new("", Dialect::Md, true), ..Default::default() },
    ]
}

/// The index of the buffer named `name`.
pub(crate) fn buf_index(a: &mut App, name: &str) -> Option<usize> {
    st(a).bufs.iter().position(|b| b.name == name)
}

/// The mode line of the buffer in front, with evil's tag, Def while a keyboard macro is recorded and Narrow while
/// the buffer is narrowed.
fn mode_now(a: &mut App) -> String {
    let tag = crate::grimacsevil::evil_tag(&st(a).evil);
    let line = mode_line(cur(a), tag);
    let narrow = cur(a).doc.buf.narrow().is_some();
    with_minor(line, st(a).edit.defining(), narrow)
}

/// Emacs's `Def` (a keyboard macro being recorded) and `Narrow` after the mode's name, inside its parentheses.
fn with_minor(mut line: String, def: bool, narrow: bool) -> String {
    for (on, w) in [(def, " Def"), (narrow, " Narrow")] {
        if on && line.ends_with(')') {
            line.insert_str(line.len() - 1, w);
        }
    }
    line
}

/// The mode's name the mode line shows in parentheses.
pub(crate) fn mode_name(b: &Buffer) -> &'static str {
    match b.kind {
        Kind::File if !b.mode.is_empty() => b.mode,
        Kind::File if b.doc.dialect == Dialect::Org => "Org",
        Kind::File => "Markdown",
        Kind::Dashboard => "Dashboard",
        Kind::OrgRoam => "Org-Roam",
        Kind::BufferList => "Buffer Menu",
        Kind::Scratch | Kind::Messages => "Fundamental",
        Kind::Dread => "dread",
        Kind::Warnings => "Special",
        Kind::Occur => "Occur",
        Kind::Agenda => "Org-Agenda",
        Kind::Export => "Export",
        Kind::Guide => "Org",
    }
}

/// The logical line (from 1) the caret is on.
fn caret_line(d: &TextDoc) -> usize {
    d.buf.text()[..d.buf.caret()].bytes().filter(|&b| b == b'\n').count() + 1
}

/// The mode line's text: `-:**-  name  Top  L12  (Org)` (`--` saved, `**` modified, `%%` read only), evil mode's
/// state `tag` (`<N> `) before the name.
pub(crate) fn mode_line(b: &Buffer, tag: &str) -> String {
    let ro = b.kind == Kind::Dashboard || b.doc.readonly;
    let flag = if ro {
        "%%"
    } else if b.dirty {
        "**"
    } else {
        "--"
    };
    let (pos, line) = if b.kind == Kind::Dashboard {
        ("All".to_string(), 1)
    } else {
        let (first, rows) = textview_shown(&b.doc);
        let total = textview_lines(&b.doc).max(1);
        let pos = if first == 0 && first + rows >= total {
            "All".to_string()
        } else if first == 0 {
            "Top".to_string()
        } else if first + rows >= total {
            "Bot".to_string()
        } else {
            format!("{}%", first * 100 / total)
        };
        (pos, caret_line(&b.doc))
    };
    format!("-:{flag}-  {tag}{:<w$} {pos:<5} L{line:<6} ({})", b.name, mode_name(b), w = 18 - tag.len().min(18))
}

// ---- drawing ----

/// The rect an on-screen keyboard docked at the bottom takes, when one is up (the composer's or the minibuffer's).
fn kb_area(a: &mut App) -> Option<Rect> {
    let full = Rect::new(0, 0, a.w, a.h);
    let s = st(a);
    if s.mini.open && s.mini.touch {
        Some(keyboard_area(&s.mini.kb, full))
    } else if s.kb.open {
        Some(keyboard_area(&s.kb, full))
    } else {
        None
    }
}

/// The whole screen drawn into a.screen (the caller refreshes it): the header, the body, the mode line, the echo
/// row, and what is over them.
pub(crate) fn draw_all(a: &mut App) {
    if a.scr != ScreenId::Grimacs {
        return;
    }
    let (aw, ah) = (a.w, a.h);
    canvas_fill(&mut a.screen, Rect::new(0, 0, aw, ah), 255);
    let drawn = drawn_now(a);
    let frame = drawn.frame;
    let (title, kind, capture, ro) = (drawn.title.clone(), drawn.kind, drawn.capture, drawn.ro);
    let mut actions: Vec<(IconKind, i32)> = if kind == Kind::Dashboard {
        vec![(IconKind::Search, H_FIND)]
    } else if capture {
        vec![(IconKind::Keyboard, H_KEYS), (IconKind::Check, H_FINISH), (IconKind::Close, H_ABORT), (IconKind::Link, H_LINKS)]
    } else if ro {
        vec![(IconKind::Search, H_FIND), (IconKind::Link, H_LINKS)]
    } else {
        vec![(IconKind::Keyboard, H_KEYS), (IconKind::Search, H_FIND), (IconKind::LinkPlus, H_INSERT), (IconKind::Link, H_LINKS)]
    };
    // (the keyboard button only with Settings' On-screen keyboard in Grimacs, #563)
    if !osk_on(a) {
        actions.retain(|&(_, id)| id != H_KEYS);
    }
    let header = frame.head.then(|| crate::globalui::gui_header(&mut a.screen, aw, &title, true, &actions));
    let s = st(a);
    s.frame = frame;
    s.drawn = Some(drawn);
    s.status_min = crate::light::sys_wall_clock() / 60;
    hits_clear(&mut s.hits);
    s.head_hits.clear();
    if let Some((head, acts)) = header {
        s.head_hits.push((head.back, H_BACK));
        s.head_hits.extend(acts);
    }
    for &(r, id) in &s.head_hits {
        hits_add(&mut s.hits, r, id, 0);
    }
    if let Some(b) = s.bufs.get_mut(s.cur) {
        textview_forget(&mut b.doc);
    }
    paint_body(a, true, true);
    draw_mode(a);
    draw_echo(a);
    draw_overlays(a);
}

/// What the whole screen would be drawn for now.
fn drawn_now(a: &mut App) -> Drawn {
    let (aw, ah) = (a.w, a.h);
    let bottom = kb_area(a).map_or(ah, |r| r.y - ui_px(8.0));
    let osk = osk_on(a);
    let i = st(a).cur;
    let b = cur(a);
    Drawn {
        size: (aw, ah),
        frame: grimacs_frame(aw, ah, bottom),
        cur: i,
        title: b.name.clone(),
        kind: b.kind,
        capture: b.capture.is_some(),
        ro: b.doc.readonly,
        osk,
        look: textview_generation(),
    }
}

/// The body's rect for the buffer in front: below the capture header line in a capture buffer.
fn body_of(a: &mut App) -> Rect {
    let f = st(a).frame.body;
    if cur(a).capture.is_some() {
        let h = (ui_text_size() * 1.5) as i32;
        Rect::new(f.x, f.y + h, f.w, f.h - h)
    } else {
        f
    }
}

/// The buffer's lines drawn as they are now (textview_paint; the dashboard's own), the caret kept on screen with
/// `follow`. `full`: everything drawn (the caller refreshes it); otherwise each run of changed lines refreshed
/// fast, on its own, and the grayscale settle armed.
pub(crate) fn paint_body(a: &mut App, full: bool, follow: bool) {
    if a.scr != ScreenId::Grimacs {
        return;
    }
    let body = body_of(a);
    let kind = cur(a).kind;
    if kind == Kind::Dashboard {
        if full {
            let sel = st(a).dash_sel;
            let info = dash_info_line(a);
            let area = st(a).frame.body;
            let l = dash_draw(&mut a.screen, area, sel, &info);
            let s = st(a);
            for (i, r) in l.items.iter().enumerate() {
                hits_add(&mut s.hits, *r, H_DASH, i as i32);
            }
            hits_add(&mut s.hits, l.footer, H_FOOTER, 0);
            if let Some(t) = s.started.take() {
                s.start_secs = t.elapsed().as_secs_f64();
            }
        }
        return;
    }
    if full && cur(a).capture.is_some() {
        let f = st(a).frame.body;
        let r = Rect::new(f.x, f.y, f.w, body.y - f.y - ui_px(6.0));
        canvas_fill(&mut a.screen, r, 255);
        // TRANSLATORS: the line over a capture buffer in Grimacs (org-capture's own words): C-c C-c and C-c C-k are
        // keys (keep them). One line of about 1700 px at 44 px in the fixed face.
        let msg = tr("Capture buffer. Finish ‘C-c C-c’, abort ‘C-c C-k’.");
        font_draw_left(&mut a.screen, FontFace::Fixed, ui_text_size() * 0.85, r, msg, 0x50);
    }
    let rects = paint_doc(a, full, follow, false);
    if full {
        return;
    }
    // (corfu's popup over lines drawn again: drawn again over them, in their refresh)
    crate::grimacscapf::pop_over(a, &rects);
    for r in rects {
        app_invalidate(a, r, RefreshMode::Fast);
        app_flush(a);
    }
    textview_settle_arm(&mut cur(a).doc);
}

/// A text buffer's lines drawn (textview_paint): every one (`full`), or the runs that changed, returned for the
/// caller to refresh; `settled`: the grayscale settle left as it was (redraw_over refreshes them in grays itself).
fn paint_doc(a: &mut App, full: bool, follow: bool, settled: bool) -> Vec<Rect> {
    let body = body_of(a);
    // (the caret out of a fold or past the narrowing before it is drawn)
    crate::grimacsorg::caret_shown(a);
    let App { screen, gm, .. } = a;
    let s = gm.as_deref_mut().unwrap();
    let i = s.cur;
    let pretty = !s.plain;
    let look = look_of(s);
    let indent = indent_of(s, i);
    let b = &mut s.bufs[i];
    b.doc.view.body = body;
    b.doc.pretty = pretty;
    b.doc.look = look;
    b.doc.indent = indent;
    if settled && !full {
        textview_paint_settled(screen, &mut b.doc, follow)
    } else {
        textview_paint(screen, &mut b.doc, full, follow)
    }
}

/// The dashboard's line under its items: the packages installed and the start's seconds.
fn dash_info_line(a: &mut App) -> String {
    let n = crate::apppkg::app_package_list().len() + crate::widgetpkg::widget_package_installed_manifests().len();
    let secs = st(a).started.map_or(st(a).start_secs, |t| t.elapsed().as_secs_f64());
    crate::grimacsdash::dash_info(n, secs)
}

/// The mode line drawn as the buffer is now (inverse, the fixed face). Returns its rect.
pub(crate) fn draw_mode(a: &mut App) -> Rect {
    let r = st(a).frame.mode;
    let text = mode_now(a);
    canvas_fill(&mut a.screen, r, 0);
    let px = ui_text_size();
    font_draw_left_name(&mut a.screen, FontFace::Fixed, px, Rect::new(r.x + ui_px(12.0), r.y, r.w - ui_px(24.0), r.h), &text, 255);
    st(a).mode_drawn = text;
    r
}

/// The echo row drawn: the chips, then the echo text; or the minibuffer's line while a paired keyboard's
/// minibuffer is up. Returns its rect.
pub(crate) fn draw_echo(a: &mut App) -> Rect {
    let r = st(a).frame.echo;
    canvas_fill(&mut a.screen, r, 255);
    // (the chips' hits as drawn now, never one more set of them each time the row is drawn again)
    hits_drop(st(a), H_CHIP);
    if st(a).mini.open && !st(a).mini.touch {
        let App { screen, gm, .. } = a;
        mini_draw_line(screen, r, &gm.as_deref().unwrap().mini);
        st(a).echo_drawn = String::from("\u{1}mini");
        return r;
    }
    let ch = crate::globalui::gui_chip_h();
    let mut x = r.x;
    let y = r.y + (r.h - ch) / 2;
    let mut chips = Vec::new();
    let labels = chip_labels(st(a), r.w);
    for (i, label) in labels.iter().enumerate() {
        let w = crate::globalui::gui_chip_w(label);
        let cr = Rect::new(x, y, w, ch);
        crate::globalui::gui_chip(&mut a.screen, cr, label, false);
        chips.push((cr, i as i32));
        x += w + ui_px(12.0);
    }
    st(a).chips = labels;
    let echo = st(a).echo.clone();
    let line = echo.lines().next().unwrap_or("");
    font_draw_left_name(&mut a.screen, FontFace::Fixed, ui_text_size(), Rect::new(x + ui_px(12.0), r.y, (r.x + r.w - x - ui_px(12.0)).max(0), r.h), line, 0);
    let s = st(a);
    for (cr, i) in chips {
        hits_add(&mut s.hits, cr, H_CHIP, i);
    }
    s.echo_drawn = echo;
    r
}

/// The echo row's chips for a row `w` wide: C-x, C-c, M-x and C-g; with evil mode on the leader key (when the init
/// file's evil-set-leader set one for evil's state) and the state (`<N>`, a tap goes in and out of insert state)
/// after them, C-x dropped (M-x still has every command) when they would leave the echo text under 400 px.
pub(crate) fn chip_labels(s: &GrimacsState, w: i32) -> Vec<String> {
    let mut v: Vec<String> = CHIPS.iter().map(|c| c.to_string()).collect();
    if s.evil.on {
        if let Some(k) = crate::grimacsevil::leader_chip(s).filter(|k| !v.contains(k)) {
            v.push(k);
        }
        v.push(crate::grimacsevil::evil_tag(&s.evil).trim_end().to_string());
        let used: i32 = v.iter().map(|l| crate::globalui::gui_chip_w(l) + ui_px(12.0)).sum();
        if w - used - ui_px(12.0) < ui_px(400.0) {
            v.remove(0);
        }
    }
    v
}

/// What is over the body: the minibuffer's rows (a paired keyboard's) or its card and keyboard (touch),
/// which-key's sheet, the composer's keyboard.
fn draw_overlays(a: &mut App) {
    let full = Rect::new(0, 0, a.w, a.h);
    st(a).mini_rect = RECT_EMPTY;
    let mut over = RECT_EMPTY;
    // (corfu's popup at the caret, under the rest; it refreshes on its own, so it is not in `over`)
    crate::grimacscapf::pop_draw(a);
    if st(a).mini.open {
        draw_mini_rows(a);
        if st(a).mini.touch {
            let App { screen, gm, .. } = a;
            let s = gm.as_deref_mut().unwrap();
            keyboard_draw(&mut s.mini.kb, screen, full);
            a.toast_floor = st(a).mini.kb.area.y;
            over = rect_union(over, st(a).mini.kb.area);
        }
        over = rect_union(over, st(a).mini_rect);
        over = rect_union(over, crate::grimacscapture::draw_card(a));
    }
    if st(a).kb.open {
        let App { screen, gm, .. } = a;
        let s = gm.as_deref_mut().unwrap();
        keyboard_draw(&mut s.kb, screen, full);
        a.toast_floor = st(a).kb.area.y;
        over = rect_union(over, st(a).kb.area);
    }
    if st(a).wk.is_some() {
        draw_wk(a);
        over = rect_union(over, st(a).wk.as_ref().map_or(RECT_EMPTY, |w| w.area));
    }
    st(a).over = rect_intersect(over, full);
}

/// The minibuffer's rows above the mode line: a paired keyboard's (at most MINI_ROWS), or the touch card's taller
/// rows (MINI_TOUCH_ROWS, fewer sideways) above the on-screen keyboard, the mode line and the chips. Returns their
/// rect (empty for none).
fn draw_mini_rows(a: &mut App) -> Rect {
    hits_drop(st(a), H_MINI);
    let touch = st(a).mini.touch;
    let row_h = mini_row_h(touch);
    let max = mini_rows_max(a);
    let s = st(a);
    let n = mini_rows(&s.mini).saturating_sub(s.mini.top).min(max);
    if n == 0 {
        s.mini_rect = RECT_EMPTY;
        return RECT_EMPTY;
    }
    let h = n as i32 * row_h + ui_px(16.0);
    let inset = if touch { ui_px(16.0) } else { 0 };
    let r = Rect::new(s.frame.body.x + inset, s.frame.mode.y - ui_px(14.0) - h, s.frame.body.w - 2 * inset, h);
    let App { screen, gm, .. } = a;
    let s = gm.as_deref_mut().unwrap();
    let rows = mini_draw_rows(screen, r, &s.mini, max, row_h);
    if touch {
        ui_frame(screen, rect_inflate(r, ui_px(6.0)), ui_px(16.0), 0, false, ui_px(4.0));
    }
    for (k, rr) in rows.iter().enumerate() {
        hits_add(&mut s.hits, *rr, H_MINI, (s.mini.top + k) as i32);
    }
    s.mini_rect = rect_inflate(r, ui_px(8.0));
    s.mini_rect
}

/// A kind of hits put in place: the ones of `id` let go, `rows` (a rect and its arg) added.
pub(crate) fn hits_set(a: &mut App, id: i32, rows: &[(Rect, i32)]) {
    let s = st(a);
    hits_drop(s, id);
    for &(r, k) in rows {
        hits_add(&mut s.hits, r, id, k);
    }
}

/// What a popup over the body covered given back (#610, corfu's popup closed or moved): cleared and the lines under
/// it drawn again as they are, the grays left for the caller's refresh of `r`.
pub(crate) fn body_under(a: &mut App, r: Rect) {
    if a.scr != ScreenId::Grimacs || rect_is_empty(r) {
        return;
    }
    canvas_fill(&mut a.screen, r, 255);
    if cur(a).kind == Kind::Dashboard {
        return;
    }
    let i = st(a).cur;
    textview_forget_in(&mut st(a).bufs[i].doc, r);
    paint_doc(a, false, false, true);
}

/// `r` refreshed fast now and in grays once typing pauses (the settle).
pub(crate) fn refresh_settled(a: &mut App, r: Rect) {
    if rect_is_empty(r) {
        return;
    }
    app_invalidate(a, r, RefreshMode::Fast);
    app_flush(a);
    let s = st(a);
    s.settle_rect = rect_union(s.settle_rect, r);
    s.settle_at = now_ms().wrapping_add(SETTLE_MS) | 1;
}

/// The columns of a minibuffer row's text (the count's room on the first row left out): org-roam's window-width,
/// for a display template's `${field:*}` (#610).
pub(crate) fn mini_cols(a: &mut App) -> usize {
    let px = ui_text_size();
    let inset = if st(a).mini.touch { ui_px(16.0) } else { 0 };
    let w = st(a).frame.body.w - 2 * inset - 2 * ui_px(16.0) - font_measure(FontFace::Fixed, px, "9999/9999 ");
    (w.max(0) / font_measure(FontFace::Fixed, px, "M").max(1)) as usize
}

/// The capture card's rows and days as drawn (grimacscapture.rs): their taps.
pub(crate) fn cap_hits(a: &mut App, rows: &[(Rect, i32)]) {
    let s = st(a);
    hits_drop(s, H_CAP);
    for &(r, k) in rows {
        hits_add(&mut s.hits, r, H_CAP, k);
    }
}

/// The hits of one kind let go (a part of the screen drawn again adds its own).
fn hits_drop(s: &mut GrimacsState, id: i32) {
    s.hits.h.retain(|h| h.id != id);
}

/// A minibuffer row's height: a finger's on touch.
fn mini_row_h(touch: bool) -> i32 {
    if touch {
        ui_px(100.0)
    } else {
        (ui_text_size() * 1.45) as i32
    }
}

/// How many minibuffer rows show: ten with a paired keyboard, the touch card's eight (five sideways), and never
/// more than fit between the header and the mode line.
pub(crate) fn mini_rows_max(a: &mut App) -> usize {
    let touch = st(a).mini.touch;
    let want = if !touch {
        MINI_ROWS
    } else if a.w > a.h {
        MINI_TOUCH_ROWS_SIDEWAYS
    } else {
        MINI_TOUCH_ROWS
    };
    let f = st(a).frame;
    let room = f.mode.y - ui_px(14.0) - ui_px(16.0) - f.body.y;
    if f.body.h <= 0 {
        return want;
    }
    want.min((room / mini_row_h(touch)).max(1) as usize)
}

/// which-key's sheet at the foot of the screen: the prefix its title, `key → command` rows in columns.
fn draw_wk(a: &mut App) {
    hits_drop(st(a), H_WK);
    let (aw, ah) = (a.w, a.h);
    let Some(wk) = st(a).wk.clone() else { return };
    let cols = if aw > ah { 3 } else { 2 };
    let rh = ui_px(84.0);
    let nrows = wk.rows.len().div_ceil(cols).max(1) as i32;
    let h = ui_px(28.0) + ui_px(104.0) + nrows * rh + ui_px(40.0);
    let title = format!("{}-", wk.prefix);
    let content = crate::globalui::gui_slide_up(&mut a.screen, aw, ah, h, &title);
    let cw = content.w / cols as i32;
    let px = ui_text_size();
    let mut rects = Vec::new();
    for (i, row) in wk.rows.iter().enumerate() {
        let (cx, cy) = ((i / nrows as usize) as i32, (i % nrows as usize) as i32);
        let r = Rect::new(content.x + cx * cw, content.y + cy * rh, cw - ui_px(12.0), rh);
        let kw = font_measure(FontFace::FixedBold, px, &row.key);
        font_draw_left_name(&mut a.screen, FontFace::FixedBold, px, Rect::new(r.x, r.y, kw, r.h), &row.key, 0);
        let rest = format!(" → {}", row.desc);
        font_draw_left_name(&mut a.screen, FontFace::Fixed, px, Rect::new(r.x + kw, r.y, (r.w - kw).max(0), r.h), &rest, if row.group { 0x50 } else { 0 });
        rects.push(r);
    }
    let area = Rect::new(content.x - ui_px(40.0), ah - h - ui_px(40.0), content.w + ui_px(80.0), h + ui_px(40.0));
    let s = st(a);
    for (i, r) in rects.iter().enumerate() {
        hits_add(&mut s.hits, *r, H_WK, i as i32);
    }
    if let Some(w) = s.wk.as_mut() {
        w.rects = rects;
        w.area = area;
    }
}

/// The whole screen drawn again and refreshed in grayscale (a buffer switched, the frame changed; an on-screen
/// keyboard's minibuffer shown or hidden).
pub(crate) fn redraw(a: &mut App) {
    if a.scr != ScreenId::Grimacs || !st(a).open {
        return;
    }
    st(a).redraws += 1;
    draw_all(a);
    touch_context(a);
    app_invalidate_all(a, RefreshMode::Ui);
}

/// An overlay shown or hidden (the minibuffer's rows and line with a paired keyboard, which-key's sheet; #606): the
/// screen drawn again where it changed, refreshed in grayscale only there: what the overlays cover and covered,
/// the mode line, the echo row and the body's rows that changed (the Manta's log had 63 whole-screen gray
/// refreshes in 6.5 minutes of minibuffers). What the old overlay covered is cleared and drawn again, so no pixel
/// of it stays (the dashboard drawn again inside it only). When anything else of the frame changed (another
/// buffer, its name, the frame, an on-screen keyboard, an overlay that reached the header or a capture buffer's
/// line) it is redraw's whole screen. `fast`: refreshed fast and settled in grays once typing pauses (rows a narrowing input took away).
pub(crate) fn redraw_over(a: &mut App, fast: bool) {
    if a.scr != ScreenId::Grimacs || !st(a).open {
        return;
    }
    let now = drawn_now(a);
    let old = st(a).over;
    let top = body_of(a).y;
    let s = st(a);
    let whole = s.drawn.as_ref() != Some(&now) || (s.mini.open && s.mini.touch) || s.kb.open || (!rect_is_empty(old) && old.y < top);
    if whole {
        redraw(a);
        return;
    }
    s.redraws += 1;
    canvas_fill(&mut a.screen, old, 255);
    let s = st(a);
    hits_clear(&mut s.hits);
    for &(r, id) in &s.head_hits {
        hits_add(&mut s.hits, r, id, 0);
    }
    let rows = if now.kind == Kind::Dashboard {
        // (the dashboard drawn again inside what the overlay covered only, its hits all made again)
        let clip = rect_intersect(old, st(a).frame.body);
        canvas_set_clip(&mut a.screen, clip);
        paint_body(a, true, false);
        canvas_reset_clip(&mut a.screen);
        Vec::new()
    } else {
        let i = s.cur;
        textview_forget_in(&mut s.bufs[i].doc, old);
        paint_doc(a, false, true, true)
    };
    let mut u = rect_union(draw_mode(a), draw_echo(a));
    draw_overlays(a);
    u = rect_union(u, rect_union(old, st(a).over));
    for r in rows {
        u = rect_union(u, r);
    }
    if fast {
        app_invalidate(a, u, RefreshMode::Fast);
        let s = st(a);
        s.settle_rect = rect_union(s.settle_rect, u);
        s.settle_at = now_ms().wrapping_add(SETTLE_MS) | 1;
    } else {
        app_invalidate(a, u, RefreshMode::Ui);
    }
}

/// The echo row drawn again (fast) when it is not what it shows.
pub(crate) fn sync_echo(a: &mut App) {
    let s = st(a);
    if !s.open || (s.echo_drawn == s.echo && !(s.mini.open && !s.mini.touch)) {
        return;
    }
    let r = draw_echo(a);
    app_invalidate(a, r, RefreshMode::Fast);
}

/// The mode line drawn again at once (fast) when its modified flag is not what it shows (a save, an undo).
pub(crate) fn sync_mode_now(a: &mut App) {
    if a.scr != ScreenId::Grimacs || !st(a).open {
        return;
    }
    if let Some(r) = sync_mode(a, false) {
        app_invalidate(a, r, RefreshMode::Fast);
    }
}

/// The mode line drawn again when its modified flag is not what it shows (at once, fast), or with `any` when
/// anything of it changed (the settle's grayscale).
fn sync_mode(a: &mut App, any: bool) -> Option<Rect> {
    if a.scr != ScreenId::Grimacs {
        return None;
    }
    let now = mode_now(a);
    let was = std::mem::take(&mut st(a).mode_drawn);
    st(a).mode_drawn = was.clone();
    if now == was || (!any && now.get(..5) == was.get(..5)) {
        return None;
    }
    Some(draw_mode(a))
}

/// A message in the echo area (and in *Messages*).
pub(crate) fn echo(a: &mut App, msg: &str) {
    let s = st(a);
    s.echo = msg.to_string();
    if !msg.is_empty() {
        s.messages.push(msg.to_string());
        if s.messages.len() > 200 {
            s.messages.remove(0);
        }
        qlog!("grimacs: %s", msg);
    }
    if a.scr == ScreenId::Grimacs {
        sync_echo(a);
    } else if !st(a).open && !msg.is_empty() {
        // (Grimacs not on its way to the front: a toast; on its way, the echo row shows it at enter)
        app_toast(a, msg, 3000);
    }
}

/// What touchgest needs: no gestures (a finger's swipe turns a screen of the buffer), and an on-screen keyboard's
/// keys while one is up.
fn touch_context(a: &mut App) {
    let k = kb_area(a);
    input_touch_context(TgView { keyboard_open: k.is_some(), keys: k.unwrap_or(RECT_EMPTY), ..TgView::default() });
}

// ---- the screen ----

pub fn grimacs_init(a: &mut App) {
    a.gm = Some(Box::new(GrimacsState { bufs: base_buffers(), ..Default::default() }));
}

pub fn grimacs_free(a: &mut App) {
    a.gm = None;
}

/// Whether Grimacs has the keys (in front): the desktop's key translation, which has no App, reads it to send
/// Command as Meta (`s-`) to Grimacs only.
static HAS_KEYS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether Grimacs has the keys: set by grimacs_enter, cleared by grimacs_leave (docs/GRIMACS.md 2.11).
pub fn grimacs_has_keys() -> bool {
    HAS_KEYS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn grimacs_enter(a: &mut App) {
    HAS_KEYS.store(true, std::sync::atomic::Ordering::Relaxed);
    if !a.relayout {
        // (Notes made when it is not there, so the first C-x C-f on a new data folder has somewhere to go)
        let notes = crate::roam::roam_dir_ensure();
        crate::roam::roam_revalidate();
        if !st(a).ini_read {
            cmd::ini_load(a);
        }
        if notes.is_err() {
            cmd::notes_unusable(a);
        }
        // (the init file at the first open, after grimacs.ini; at a later one, when a file of it changed)
        crate::grimacsrun::config_enter(a);
    }
    if !app_shortcuts_on(a) && !st(a).keys_forced {
        // (the paired keyboard is read while Grimacs is in front, Shortcuts on or off: given back on leaving)
        input_shortcuts_enable(true);
        st(a).keys_forced = true;
    }
    if cur(a).kind == Kind::Dashboard && st(a).start_secs == 0.0 && st(a).started.is_none() {
        st(a).started = Some(std::time::Instant::now());
    }
    touch_context(a);
    draw_all(a);
    // (a file changed behind the buffer in front: read again, or asked about; a wake's redraw comes here too)
    let i = st(a).cur;
    cmd::check_disk(a, i, true);
}

/// Returns at once on a.relayout, as textnote_leave does.
pub fn grimacs_leave(a: &mut App) {
    if a.relayout {
        return;
    }
    HAS_KEYS.store(false, std::sync::atomic::Ordering::Relaxed);
    grimacs_save_all(a);
    cmd::ini_save(a);
    let s = st(a);
    s.open = false;
    s.drag = Drag::None;
    s.pressed = None;
    s.hold = None;
    s.evil_hold = None;
    s.prefix.clear();
    s.wk = None;
    s.describe = false;
    if s.mini.open {
        s.mini.open = false;
        keyboard_close(&mut s.mini.kb);
        s.ask = Ask::None;
    }
    keyboard_close(&mut s.kb);
    if std::mem::take(&mut s.keys_forced) {
        let on = app_shortcuts_on(a);
        input_shortcuts_enable(on);
    }
}

// ---- keys ----

/// Whether an EditKey changes the text (a first edit of a clean buffer looks at its file first).
fn edits(k: EditKey) -> bool {
    match k {
        EditKey::Kb(i) => matches!(i, KbInput::Char(_) | KbInput::Backspace | KbInput::Done | KbInput::Cut | KbInput::Paste),
        EditKey::Tab | EditKey::Delete | EditKey::DeleteWordBack | EditKey::DeleteWordForward | EditKey::Undo | EditKey::Redo => true,
        EditKey::Outdent | EditKey::Bold | EditKey::Italic => true,
        _ => false,
    }
}

/// A move made a selecting one while the mark is active.
fn with_mark(k: EditKey, mark: bool) -> EditKey {
    if !mark {
        return k;
    }
    match k {
        EditKey::Kb(KbInput::Left(_)) => EditKey::Kb(KbInput::Left(true)),
        EditKey::Kb(KbInput::Right(_)) => EditKey::Kb(KbInput::Right(true)),
        EditKey::Kb(KbInput::Home(_)) => EditKey::Kb(KbInput::Home(true)),
        EditKey::Kb(KbInput::End(_)) => EditKey::Kb(KbInput::End(true)),
        EditKey::Up(_) => EditKey::Up(true),
        EditKey::Down(_) => EditKey::Down(true),
        EditKey::WordLeft(_) => EditKey::WordLeft(true),
        EditKey::WordRight(_) => EditKey::WordRight(true),
        EditKey::DocStart(_) => EditKey::DocStart(true),
        EditKey::DocEnd(_) => EditKey::DocEnd(true),
        k => k,
    }
}

/// Whether the buffer in front may take an edit now: writable, and its file looked at first when it is clean (a
/// file changed behind it is read again, or asked about, and the key that found it dropped).
pub(crate) fn may_edit(a: &mut App) -> bool {
    let b = cur(a);
    if b.kind == Kind::Dashboard || b.doc.readonly {
        return false;
    }
    if b.kind != Kind::File || b.dirty || b.lazy {
        return true;
    }
    let i = st(a).cur;
    cmd::check_disk(a, i, true)
}

/// An edit key applied to the buffer in front at `t` (the mark making moves select), its asks answered: a save
/// (Cmd+S), and Find (Cmd+F: isearch).
pub(crate) fn edit(a: &mut App, key: EditKey, t: u32) -> Did {
    if edits(key) && !may_edit(a) {
        return Did::Nothing;
    }
    let mark = st(a).mark;
    let did = textdoc_apply(&mut cur(a).doc, with_mark(key, mark), t);
    match did {
        Did::Save => {
            cmd::run(a, Cmd::Save);
            Did::Nothing
        }
        Did::Find => {
            cmd::run(a, Cmd::SearchFwd);
            Did::Nothing
        }
        d => {
            after(a, d);
            d
        }
    }
}

/// After an edit or a move: the edit noted for the save, the mark let go after an edit, the lines drawn again (the
/// caret kept on screen), and the mode line at once when its modified flag flipped.
pub(crate) fn after(a: &mut App, did: Did) {
    match did {
        Did::Edited => {
            let b = cur(a);
            let first = !b.dirty && matches!(b.loc, Loc::File { .. });
            b.dirty = b.kind == Kind::File;
            b.edited_at = now_ms() | 1;
            st(a).mark = false;
            if first {
                // (Emacs's lock looked for before the first edit: docs/GRIMACS.md 2.11)
                let i = st(a).cur;
                cmd::lock_warning(a, i);
            }
        }
        Did::Undone => {
            let b = cur(a);
            b.dirty = b.kind == Kind::File && !b.doc.hist.is_saved();
            b.edited_at = now_ms() | 1;
        }
        Did::Moved => {}
        _ => return,
    }
    paint_body(a, false, true);
    if let Some(r) = sync_mode(a, false) {
        app_invalidate(a, r, RefreshMode::Fast);
    }
}

/// A paired keyboard's key while Grimacs is in front (app.rs calls it before every keyboard and shortcut): true when
/// Grimacs took it. False unless Grimacs is in front.
pub fn grimacs_key(a: &mut App, ev: &InEvent) -> bool {
    if a.scr != ScreenId::Grimacs || !a.gm.as_deref().is_some_and(|s| s.open) {
        return false;
    }
    let (code, mods) = (ev.value, ev.key_mods);
    st(a).touch = false;
    st(a).hold = None;
    st(a).evil_hold = None;
    // an on-screen keyboard up takes the keys that type (as every keyboard of Grimoire's does)
    if (st(a).mini.open && st(a).mini.touch) || st(a).kb.open {
        let chord = chord_of(code, mods);
        if matches!(chord.as_deref(), Some("C-g") | Some("ESC")) {
            if st(a).mini.open {
                cmd::mini_finish(a, MiniEnd::Quit);
            } else {
                composer_close(a);
            }
        } else if st(a).mini.open && st(a).mini.yn && matches!(chord.as_deref(), Some("y") | Some("n")) {
            let yes = chord.as_deref() == Some("y");
            cmd::mini_finish(a, MiniEnd::Pick(yes as usize, if yes { "y" } else { "n" }.into()));
        } else if let Some(input) = keyboard_key_input(code, mods) {
            app_type_text(a, input);
        }
        sync_echo(a);
        return true;
    }
    let mods_ctrl_alt = mods & (KEYMOD_CTRL | KEYMOD_ALT) as u32 == (KEYMOD_CTRL | KEYMOD_ALT) as u32;
    if mods_ctrl_alt {
        // (AltGr: never a binding)
        return false;
    }
    // (mac-command-modifier: Command as Ctrl or Meta, on a Mac)
    let mods = crate::grimacsrun::command_mods(a, mods);
    if mods & (KEYMOD_CTRL | KEYMOD_ALT) as u32 == (KEYMOD_CTRL | KEYMOD_ALT) as u32 {
        return true;
    }
    let chord = chord_of(code, mods);
    let t = if ev.t_ms != 0 { ev.t_ms } else { now_ms() };
    // (a keyboard macro being recorded keeps the key as typed)
    crate::grimacsedit::record(a, chord.as_deref(), code, mods);
    key_chord(a, chord, code, mods, t);
    true
}

/// A chord through Grimacs's keys, as a paired keyboard's key goes (a keyboard macro's keys come here too, `code` 0
/// for a character no key types): the minibuffer, describe-key, the user's evil keys, evil, *Warnings* and dread's
/// own keys, the keymaps, then typing.
pub(crate) fn key_chord(a: &mut App, chord: Option<String>, code: i32, mods: u32, t: u32) {
    // (the *org-roam* buffer's build finished first: what the key does sees all of it)
    crate::grimacsroambuf::finish(a);
    // (corfu's popup takes its own keys; another key closes it first, or does its own and the popup's field is
    // found again after it)
    if crate::grimacscapf::capf_key(a, chord.as_deref()) {
        sync_echo(a);
        return;
    }
    key_chord_in(a, chord.clone(), code, mods, t);
    crate::grimacscapf::capf_after(a, chord.as_deref());
}

fn key_chord_in(a: &mut App, chord: Option<String>, code: i32, mods: u32, t: u32) {
    if st(a).mini.open {
        mini_hw_key(a, chord.as_deref(), code, mods);
        sync_echo(a);
        return;
    }
    if !st(a).echo.is_empty() && st(a).prefix.is_empty() && st(a).user_keys.is_empty() {
        st(a).echo.clear();
    }
    // (right after C-x C-+, C-x C-- or C-x C-0: `+`, `=`, `-` or `0` alone adjusts again; any other key ends that)
    if std::mem::take(&mut st(a).scale_more) && st(a).prefix.is_empty() {
        let step = match chord.as_deref() {
            Some("+") | Some("=") => Some(1),
            Some("-") => Some(-1),
            Some("0") => Some(0),
            _ => None,
        };
        if let Some(step) = step {
            cmd::text_scale(a, step);
            sync_echo(a);
            return;
        }
    }
    // (query-replace's answers, a register's name, `e` again after C-x e, the key after C-c a)
    if let Some(ch) = chord.as_deref() {
        if crate::grimacsedit::edit_key(a, ch) || crate::grimacsagenda::pending_key(a, ch) || crate::grimacsexport::pending_key(a, ch) || crate::grimacscapture::count_key(a, ch) {
            sync_echo(a);
            return;
        }
    }
    let chord = crate::grimacsevil::evil_chord(&st(a).evil, chord);
    if let Some(ch) = chord.as_deref() {
        if st(a).describe {
            describe_key(a, ch);
            sync_echo(a);
            return;
        }
        // (the *org-roam* buffer's keys in evil mode: the keymap its section at point puts on the text, and
        // evil-collection's when the init file turns them on, before the init file's evil keys and evil's own)
        if cur(a).kind == Kind::OrgRoam && crate::grimacsroambuf::roam_evil_key(a, ch) {
            sync_echo(a);
            return;
        }
        if crate::grimacsrun::user_evil_key(a, ch, t) {
            sync_echo(a);
            return;
        }
        // (and org-roam-mode-map's keys that evil leaves free)
        if cur(a).kind == Kind::OrgRoam && crate::grimacsroambuf::roam_evil_free_key(a, ch) {
            sync_echo(a);
            return;
        }
        if crate::grimacsevil::evil_key(a, ch, t) {
            if let Some(c) = st(a).evil.repeat.take() {
                st(a).evil_hold = Some((code, c, now_ms().wrapping_add(KB_HOLD_MS).max(1)));
            }
            sync_echo(a);
            return;
        }
        let idle = st(a).prefix.is_empty() && st(a).wk.is_none();
        // (*Warnings*' own keys, with nothing pending: RET, g, n, p)
        if cur(a).kind == Kind::Warnings && idle && crate::grimacsrun::warnings_key(a, ch) {
            sync_echo(a);
            return;
        }
        // (*Occur*'s own keys, with nothing pending: RET, o, n, p)
        if cur(a).kind == Kind::Occur && idle && crate::grimacsedit::occur_key(a, ch) {
            sync_echo(a);
            return;
        }
        // (the *org-roam* buffer's own keys: magit-section's and org-roam's, and C-c TAB)
        if cur(a).kind == Kind::OrgRoam && ((idle && crate::grimacsroambuf::roam_key(a, ch)) || crate::grimacsroambuf::roam_prefix_key(a, ch)) {
            sync_echo(a);
            return;
        }
        // (the agenda's own keys, with nothing pending: RET, o, n, p, f, b, ., g)
        if cur(a).kind == Kind::Agenda && idle && crate::grimacsagenda::agenda_key(a, ch) {
            sync_echo(a);
            return;
        }
        // (dread's own keys, with nothing pending: n, p, RET, d, x...; the rest go on to the keymap)
        if cur(a).kind == Kind::Dread && idle && crate::dread::dread_key(a, ch) {
            sync_echo(a);
            return;
        }
        if seq_key(a, ch) {
            sync_echo(a);
            return;
        }
    }
    plain_key(a, chord.as_deref(), code, mods, t);
    sync_echo(a);
}

/// A chord as part of a key sequence: a command run, a prefix held (which-key due after a pause, or at once while
/// its sheet is up), or undefined. False for a plain key with nothing pending (it types, or does the buffer's own).
fn seq_key(a: &mut App, ch: &str) -> bool {
    let pending = !st(a).prefix.is_empty();
    if ch == "ESC" || ch == "C-g" {
        if pending || st(a).wk.is_some() || st(a).mark || ch == "C-g" {
            cmd::run(a, Cmd::Quit);
            return true;
        }
        return false;
    }
    // (a plain key with nothing pending types, unless the init file binds it; a function key goes to the keymap, and
    // types nothing when it is unbound)
    if !pending && !chord_held(ch) && !ch.starts_with("<f") && !crate::grimacsrun::user_plain(a, ch) {
        return false;
    }
    let seq = if pending { format!("{} {ch}", st(a).prefix) } else { ch.to_string() };
    match crate::grimacsrun::lookup(a, &seq) {
        Found::Prefix => {
            let s = st(a);
            s.prefix = seq.clone();
            s.prefix_at = now_ms() | 1;
            if s.wk.is_some() {
                show_wk(a, &seq);
            }
        }
        Found::Undefined => {
            // (Ctrl or Alt with an arrow, Home, End or a delete key: the text note's, as Emacs binds them too; an
            // `s-` key the tables leave out: the text note's Command keys; a plain key the init file unbound: it types)
            if !pending && (special_held(ch) || ch.starts_with("s-") || !chord_held(ch)) {
                return false;
            }
            end_prefix(a);
            st(a).run.failed = true;
            let text = describe_text(a, &seq);
            echo(a, &text);
        }
        f => {
            end_prefix(a);
            crate::grimacsrun::run_found(a, f);
        }
    }
    true
}

/// describe-key's text for `seq` through the six levels, with `(init.el:LINE)` for the user's bindings.
fn describe_text(a: &mut App, seq: &str) -> String {
    let ctx = crate::grimacsrun::ctx_of(a);
    crate::grimacsinit::describe_key_text(&st(a).config, ctx, seq)
}

/// A held chord of a key Emacs binds to a move or a delete the text note has (C-<left>, M-<up>, C-DEL...).
fn special_held(ch: &str) -> bool {
    let k = ch.get(2..).unwrap_or("");
    k.starts_with('<') || k == "DEL" || k.starts_with("S-<")
}

/// The prefix let go, and which-key's sheet hidden.
pub(crate) fn end_prefix(a: &mut App) {
    let s = st(a);
    s.prefix.clear();
    s.prefix_at = 0;
    if s.wk.take().is_some() {
        redraw_over(a, false);
    }
}

/// which-key's sheet shown for `prefix` (from a pause, or a chip at once).
pub(crate) fn show_wk(a: &mut App, prefix: &str) {
    let ctx = crate::grimacsrun::ctx_of(a);
    let rows = crate::grimacsinit::which_key_rows(&st(a).config, ctx, prefix);
    let s = st(a);
    s.prefix = prefix.to_string();
    s.prefix_at = 0;
    s.wk = Some(Wk { prefix: prefix.to_string(), rows, ..Default::default() });
    s.echo = format!("{prefix}-");
    redraw_over(a, false);
}

/// describe-key: the keys typed after C-h k, until they name a command or nothing, said in the echo area (no
/// *Help* buffer: DESIGN 8's first cut, for the zip).
fn describe_key(a: &mut App, ch: &str) {
    let seq = if st(a).prefix.is_empty() { ch.to_string() } else { format!("{} {ch}", st(a).prefix) };
    if crate::grimacsrun::lookup(a, &seq) == Found::Prefix {
        st(a).prefix = seq;
        return;
    }
    st(a).describe = false;
    st(a).prefix.clear();
    let text = describe_text(a, &seq);
    echo(a, &text);
}

/// A key with nothing pending that no binding took: the dashboard's and the generated buffers' own keys, RET on a
/// link, TAB on an Org heading, then typing and the text note's keys.
fn plain_key(a: &mut App, chord: Option<&str>, code: i32, mods: u32, t: u32) {
    let kind = cur(a).kind;
    if chord == Some("ESC") {
        // (Esc with nothing pending quits, as C-g does: C-x C-c leaves Grimacs, as in Emacs, and Back stays the
        // header's; #524)
        cmd::run(a, Cmd::Quit);
        return;
    }
    if kind == Kind::Dashboard {
        dash_key(a, chord.unwrap_or(""));
        return;
    }
    let ro_special = matches!(kind, Kind::OrgRoam | Kind::BufferList | Kind::Messages | Kind::Dread | Kind::Warnings | Kind::Occur | Kind::Agenda | Kind::Export | Kind::Guide);
    if ro_special && chord == Some("q") {
        cmd::quit_window(a);
        return;
    }
    if chord == Some("RET") && cmd::link_here(a).is_some() {
        cmd::run(a, Cmd::OpenAtPoint);
        return;
    }
    // (TAB on a heading and S-TAB fold; the shifted arrows on an Org heading step its priority and TODO keyword)
    if crate::grimacsorg::org_key(a, chord.unwrap_or("")) {
        return;
    }
    // (a keyboard macro's character that no key types here: typed as text)
    let typed = || chord.filter(|c| code == 0 && c.chars().count() == 1).and_then(|c| c.chars().next()).map(|c| EditKey::Kb(KbInput::Char(c as u32)));
    let Some(key) = edit_key_of(code, mods).or_else(typed) else { return };
    if key == EditKey::Kb(KbInput::Cancel) {
        return;
    }
    st(a).hold = key.repeats().then(|| Hold { code, key, at: now_ms().wrapping_add(KB_HOLD_MS).max(1) });
    crate::grimacsevil::evil_noted(&mut st(a).evil, key);
    edit(a, key, t);
}

/// The dashboard's keys: the arrows, C-n and C-p, Tab and S-Tab, j and k move the selection; RET (or the item's
/// tap) does it; g draws it again; q shows the last buffer.
fn dash_key(a: &mut App, ch: &str) {
    match ch {
        "<down>" | "<right>" | "TAB" | "j" => dash_move(a, 1),
        "<up>" | "<left>" | "<backtab>" | "k" => dash_move(a, -1),
        "RET" => {
            if let Some(i) = st(a).dash_sel {
                cmd::dash_item(a, i);
            }
        }
        "g" => {
            draw_all(a);
            app_invalidate_all(a, RefreshMode::Ui);
        }
        "q" => cmd::quit_window(a),
        _ => {}
    }
}

/// The dashboard's selection moved (none yet: the first or the last), its two rows drawn again fast and settled.
pub(crate) fn dash_move(a: &mut App, d: i32) {
    let s = st(a);
    let was = s.dash_sel;
    let to = match was {
        None if d > 0 => 0,
        None => DASH_ITEMS - 1,
        Some(i) => ((i as i32 + d).rem_euclid(DASH_ITEMS as i32)) as usize,
    };
    s.dash_sel = Some(to);
    if a.scr != ScreenId::Grimacs {
        return;
    }
    let l = dash_layout(st(a).frame.body);
    for i in [was, Some(to)].into_iter().flatten() {
        dash_draw_item(&mut a.screen, l.items[i], i, i == to);
        app_invalidate(a, l.items[i], RefreshMode::Fast);
        app_flush(a);
        let s = st(a);
        s.settle_rect = rect_union(s.settle_rect, l.items[i]);
    }
    st(a).settle_at = now_ms().wrapping_add(SETTLE_MS) | 1;
}

/// A paired keyboard's key on the minibuffer: its edit keys, the rows' moves, RET, M-RET, Tab and C-g; in isearch
/// C-s and C-r go to the next and the previous match.
fn mini_hw_key(a: &mut App, chord: Option<&str>, code: i32, mods: u32) {
    if chord.is_none() {
        return;
    }
    // (Command's keys: s-v pastes as C-y does; the rest are none of the minibuffer's)
    let chord = match chord {
        Some("s-v") => Some("C-y"),
        Some(c) if c.starts_with("s-") => return,
        c => c,
    };
    if chord == Some("C-y") {
        cmd::interprogram_paste(a);
    }
    if let Ask::Isearch(_, _) = st(a).ask {
        if matches!(chord, Some("C-s") | Some("C-r")) {
            cmd::isearch_step(a, chord == Some("C-r"));
            return;
        }
    }
    // (the capture's template menu and calendar take their keys first)
    if crate::grimacscapture::mini_key(a, chord.unwrap_or("")) {
        return;
    }
    let rows = mini_rows_max(a);
    let s = st(a);
    match mini_key(&mut s.mini, chord, code, mods, rows) {
        MiniDid::Nothing => {}
        MiniDid::Edited => {
            cmd::mini_changed(a);
            mini_refresh(a);
        }
        MiniDid::Moved => mini_refresh(a),
        MiniDid::End(e) => cmd::mini_finish(a, e),
    }
}

/// The minibuffer's line and rows drawn again and refreshed fast (the rows a run of their own), settled once
/// typing pauses; rows that shrank give the body back its lines.
pub(crate) fn mini_refresh(a: &mut App) {
    if !st(a).mini.open {
        return;
    }
    if st(a).mini.touch {
        let old = st(a).mini_rect;
        let r = draw_mini_rows(a);
        // (what is over the body now holds the rows, so the overlay's close clears them: redraw_over)
        let s = st(a);
        s.over = rect_union(s.over, r);
        let u = rect_union(old, r);
        if old != r && !rect_is_empty(old) {
            // (the card shrank: what it covered drawn again)
            redraw(a);
            return;
        }
        app_invalidate(a, u, RefreshMode::Fast);
        app_flush(a);
    } else {
        let old = st(a).mini_rect;
        let r = draw_mini_rows(a);
        let s = st(a);
        s.over = rect_union(s.over, r);
        if !rect_is_empty(old) && (r.y > old.y || rect_is_empty(r)) {
            // (rows the input took away: what they covered drawn again, fast, settled with the rest)
            redraw_over(a, true);
            return;
        }
        let line = draw_echo(a);
        app_invalidate(a, line, RefreshMode::Fast);
        app_flush(a);
        if !rect_is_empty(r) {
            app_invalidate(a, r, RefreshMode::Fast);
            app_flush(a);
        }
    }
    st(a).mini_settle = now_ms().wrapping_add(SETTLE_MS) | 1;
}

/// A key let go: the hold it started ends.
pub fn grimacs_key_up(a: &mut App, ev: &InEvent) {
    if let Some(s) = a.gm.as_deref_mut() {
        if s.hold.is_some_and(|h| h.code == ev.value) {
            s.hold = None;
        }
        if s.evil_hold.is_some_and(|h| h.0 == ev.value) {
            s.evil_hold = None;
        }
    }
}

// ---- the composer (the header's keyboard) ----

/// Settings > Controls > On-screen keyboard in Grimacs (#563), off by default on every platform: with it, the header's
/// keyboard button and a tapped or clicked question's on-screen keyboard; without it a question opens the minibuffer
/// in the echo row, its candidate rows tappable, as with a keyboard.
pub(crate) fn osk_on(a: &App) -> bool {
    a.settings.grimacs_keyboard
}

/// The header's keyboard button: the keyboard up as a line to compose (Done puts the line in with a line break, as
/// on a text note), or closed.
fn composer_toggle(a: &mut App) {
    if st(a).kb.open {
        composer_close(a);
        return;
    }
    // TRANSLATORS: (also) the label at the left of the on-screen keyboard's text line on a text note.
    let title = c_("keyboard", "Line");
    keyboard_open(&mut st(a).kb, title, b"");
    redraw(a);
}

/// The composer's Done: its line put in at the caret with a line break after it, the line emptied for the next.
fn composer_done(a: &mut App) {
    let line = st(a).kb.text.as_str().to_string();
    if may_edit(a) && textdoc_line_done(&mut cur(a).doc, &line, now_ms()) {
        let b = cur(a);
        b.dirty = b.kind == Kind::File;
        b.edited_at = now_ms() | 1;
    }
    let s = st(a);
    s.kb.open = true;
    s.kb.text.clear();
    s.kb.caret = 0;
    s.kb.anchor = 0;
    s.kb.scroll = 0;
    paint_body(a, false, true);
    let full = Rect::new(0, 0, a.w, a.h);
    let App { screen, gm, .. } = a;
    let s = gm.as_deref_mut().unwrap();
    keyboard_draw(&mut s.kb, screen, full);
    let field = keyboard_field_rect(s.kb.area);
    s.kb.settle_at = now_ms().wrapping_add(SETTLE_MS).max(1);
    app_invalidate(a, field, RefreshMode::Fast);
    app_flush(a);
}

/// The composer closed: what is still on its line put in at the caret first (no line break).
fn composer_close(a: &mut App) {
    let line = st(a).kb.text.as_str().to_string();
    keyboard_close(&mut st(a).kb);
    st(a).kb.text.clear();
    if !line.is_empty() && may_edit(a) {
        let c = cur(a).doc.buf.selection();
        if textdoc_replace(&mut cur(a).doc, c.0, c.1, &line, now_ms()) {
            after(a, Did::Edited);
        }
    }
    redraw(a);
}

// ---- pen and finger ----

pub fn grimacs_event(a: &mut App, ev: &InEvent) {
    let phase = app_pointer_phase(ev);
    if phase < 0 || !st(a).open {
        return;
    }
    let pen = matches!(ev.type_, InType::PenDown | InType::PenMove | InType::PenUp);
    let (x, y) = (ev.x, ev.y);
    if phase == 0 {
        crate::grimacsroambuf::finish(a);
        let inject = a.kb_inject.is_some();
        // (without Settings' On-screen keyboard in Grimacs a tap or a click keeps the keys: no prompt brings it up)
        st(a).touch = !inject && osk_on(a);
        let s = st(a);
        s.drag = Drag::None;
        press_begin(&mut s.press, x, y, ev.t_ms);
        // (corfu's popup: a press on a row takes it at the lift, anywhere else closes it first)
        if s.capf.pop.is_some() && !hits_find(&s.hits, x, y).is_some_and(|h| h.id == H_CORFU) {
            crate::grimacscapf::pop_close(a);
        }
        let s = st(a);
        let on_kb = |k: &Keyboard| k.open && rect_contains(k.area, x as i32, y as i32);
        if (s.mini.open && s.mini.touch && on_kb(&s.mini.kb)) || (!s.mini.open && on_kb(&s.kb)) || inject {
            s.drag = Drag::Keys;
        } else if let Some(h) = hits_find(&s.hits, x, y).copied() {
            // (with an overlay up, only its own controls and the chips take a tap)
            let overlay = s.mini.open || s.wk.is_some();
            if !overlay || matches!(h.id, H_MINI | H_WK | H_CHIP | H_CORFU | H_CAP) {
                s.drag = Drag::Hit(h.id, h.arg);
                s.pressed = Some(h.r);
                app_press_feedback(a, h.r);
                return;
            }
            s.drag = Drag::Outside;
            return;
        } else if s.mini.open || s.wk.is_some() {
            s.drag = Drag::Outside;
            return;
        } else if cur(a).kind == Kind::Dread {
            // (dread: a pen's tap puts point on the entry, a finger's opens it at the lift)
            if pen {
                crate::dread::dread_tap(a, x, y, false);
            } else {
                st(a).drag = Drag::Finger;
            }
            return;
        } else if cur(a).kind != Kind::Dashboard {
            let b = cur(a);
            match textview_hit(&b.doc, x as i32, y as i32) {
                ViewHit::Box(ps) => st(a).drag = Drag::Box(ps),
                ViewHit::None => {}
                _ if pen => {
                    st(a).drag = Drag::Select;
                    let shift = ev.key_mods & KEYMOD_SHIFT as u32 != 0;
                    if textview_place(&mut cur(a).doc, x, y, shift) {
                        paint_body(a, false, false);
                    }
                }
                _ => st(a).drag = Drag::Finger,
            }
            return;
        }
    }
    let drag = st(a).drag;
    if drag == Drag::Keys {
        keys_contact(a, phase, ev);
        return;
    }
    press_move(&mut st(a).press, x, y);
    match drag {
        Drag::Select if phase == 1 => {
            if textview_place(&mut cur(a).doc, x, y, true) {
                paint_body(a, false, false);
            }
        }
        _ if phase != 2 => {}
        Drag::Hit(id, arg) => {
            let mut p = st(a).pressed.take();
            let r = app_press_release(a, &mut p);
            if !rect_is_empty(r) {
                app_invalidate(a, r, RefreshMode::Ui);
            }
            st(a).drag = Drag::None;
            let hit = hits_find(&st(a).hits, x, y).is_some_and(|h| h.id == id && h.arg == arg);
            if hit {
                tap(a, id, arg);
            }
        }
        Drag::Outside => {
            st(a).drag = Drag::None;
            if st(a).mini.open {
                cmd::mini_finish(a, MiniEnd::Quit);
            } else if st(a).wk.is_some() {
                end_prefix(a);
            }
        }
        Drag::Box(ps) => {
            st(a).drag = Drag::None;
            if !st(a).press.moved && may_edit(a) && textdoc_toggle_box(&mut cur(a).doc, ps, now_ms()) {
                after(a, Did::Edited);
            }
        }
        Drag::Finger => {
            st(a).drag = Drag::None;
            let p = st(a).press;
            let (dx, dy) = (p.x - p.x0, p.y - p.y0);
            if dy.abs() > ui_px(150.0) as f32 && dy.abs() > dx.abs() {
                if textview_page(&mut cur(a).doc, dy < 0.0, false) {
                    paint_body(a, false, false);
                }
            } else if !p.moved && cur(a).kind == Kind::Dread {
                crate::dread::dread_tap(a, p.x0, p.y0, true);
            } else if !p.moved && cur(a).kind == Kind::OrgRoam && crate::grimacsroambuf::tap(a, p.x0, p.y0) {
                // (a heading folded or shown, an entry or its preview visited: grimacsroambuf.rs)
            } else if !p.moved {
                if let ViewHit::Link(at) = textview_hit(&cur(a).doc, p.x0 as i32, p.y0 as i32) {
                    cmd::follow_at(a, at);
                } else if textview_place(&mut cur(a).doc, p.x0, p.y0, false) {
                    paint_body(a, false, false);
                }
            }
        }
        _ => st(a).drag = Drag::None,
    }
    sync_echo(a);
}

/// A contact on an on-screen keyboard (the minibuffer's while it is up, else the composer's): through the split
/// host, the minibuffer's rows found again and drawn before the key's own refresh.
fn keys_contact(a: &mut App, phase: i32, ev: &InEvent) {
    let mini = st(a).mini.open && st(a).mini.touch;
    let mut kb = std::mem::take(if mini { &mut st(a).mini.kb } else { &mut st(a).kb });
    let (r, key) = app_keyboard_pointer_split(a, &mut kb, phase, ev);
    let text = kb.text.as_str().to_string();
    if mini {
        st(a).mini.kb = kb;
    } else {
        st(a).kb = kb;
    }
    if phase == 2 {
        st(a).drag = Drag::None;
    }
    if mini {
        match r {
            KbResult::Done => {
                let e = mini_ret(&st(a).mini);
                cmd::mini_finish(a, e);
            }
            KbResult::Cancel => cmd::mini_finish(a, MiniEnd::Quit),
            KbResult::Changed => {
                if st(a).mini.yn && (text == "y" || text == "n") {
                    let yes = text == "y";
                    cmd::mini_finish(a, MiniEnd::Pick(yes as usize, text));
                    return;
                }
                mini_set_input(&mut st(a).mini, &text);
                cmd::mini_changed(a);
                mini_refresh(a);
            }
            _ => {}
        }
    } else {
        match r {
            KbResult::Done => composer_done(a),
            KbResult::Cancel => composer_close(a),
            _ => {}
        }
    }
    if !rect_is_empty(key) {
        app_invalidate(a, key, RefreshMode::Fast);
    }
}

/// A tap on a control: the header's buttons, a chip, which-key's row, the minibuffer's row, the dashboard's item,
/// the feather.
fn tap(a: &mut App, id: i32, arg: i32) {
    st(a).touch = osk_on(a);
    match id {
        H_BACK => grimacs_back(a),
        H_KEYS => composer_toggle(a),
        H_FIND => cmd::run(a, Cmd::NodeFind),
        H_INSERT => cmd::run(a, Cmd::NodeInsert),
        H_LINKS => cmd::run(a, Cmd::RoamBuffer),
        H_FINISH => cmd::run(a, Cmd::CtrlCCtrlC),
        H_ABORT => cmd::run(a, Cmd::CaptureKill),
        H_CHIP => chip(a, arg as usize),
        H_WK => {
            let Some(wk) = st(a).wk.clone() else { return };
            let Some(row) = wk.rows.get(arg as usize) else { return };
            let seq = format!("{} {}", wk.prefix, row.key);
            match crate::grimacsrun::lookup(a, &seq) {
                Found::Prefix => show_wk(a, &seq),
                Found::Undefined => end_prefix(a),
                f => {
                    end_prefix(a);
                    crate::grimacsrun::run_found(a, f);
                }
            }
        }
        H_MINI => {
            let s = st(a);
            s.mini.sel = arg as usize;
            // (a file prompt's row taken, not its prompt line)
            if let Some(p) = s.mini.path.as_mut() {
                p.prompt_sel = false;
            }
            // (a tap picks the row it lands on, in a yes-or-no question and a one-key choice too, whatever was typed)
            let e = match s.mini.shown.get(s.mini.sel) {
                Some(&k) if s.mini.yes_no || s.mini.pick => MiniEnd::Pick(s.mini.cands[k].arg, s.mini.cands[k].text.clone()),
                _ => mini_ret(&s.mini),
            };
            cmd::mini_finish(a, e);
        }
        H_CORFU => crate::grimacscapf::pop_tap(a, arg as usize),
        H_DASH => {
            st(a).dash_sel = Some(arg as usize);
            cmd::dash_item(a, arg as usize);
        }
        H_CAP => crate::grimacscapture::tap(a, arg),
        H_FOOTER => {
            // (About is the Library's; here the version, as M-x emacs-version answers)
            // TRANSLATORS: (also) Grimoire's name and version.
            echo(a, &cformat!(tr("Grimoire %s"), GRIMOIRE_VERSION));
        }
        _ => {}
    }
}

/// A chord chip: which-key's sheet for C-x or C-c at once, the M-x minibuffer, or C-g.
pub(crate) fn chip(a: &mut App, i: usize) {
    let Some(label) = st(a).chips.get(i).cloned() else { return };
    if st(a).mini.open {
        // (over a question, only C-g: it quits the question)
        if label == "C-g" {
            cmd::mini_finish(a, MiniEnd::Quit);
        }
        return;
    }
    match label.as_str() {
        "M-x" => {
            end_prefix(a);
            cmd::run(a, Cmd::Mx);
        }
        "C-g" => cmd::run(a, Cmd::Quit),
        l if crate::grimacsevil::is_state_tag(l) => {
            end_prefix(a);
            crate::grimacsevil::evil_state_chip(a);
        }
        p => show_wk(a, p),
    }
}

// ---- the tick ----

pub fn grimacs_tick(a: &mut App, now: u32) {
    if a.input_drained && now.wrapping_sub(a.last_input) > 250 && !crate::roam::roam_step() {
        // (the *org-roam* buffer's build and unlinked references, once the index has nothing to do)
        crate::grimacsroambuf::step(a);
    }
    if !st(a).open || a.scr != ScreenId::Grimacs {
        return;
    }
    // a held key: again when due, as many as came due up to the keyboard's batch, never while the panel is busy
    if let Some(h) = st(a).hold {
        let late = now.wrapping_sub(h.at);
        if (late as i32) >= 0 && !display_fast_busy() {
            let due = 1 + late / KB_REPEAT_MS;
            let mut did = Did::Nothing;
            for _ in 0..due.min(KB_REPEAT_BATCH) {
                let mark = st(a).mark;
                // (evil mode's insert state keeps the repeats for `.` as it keeps the first)
                crate::grimacsevil::evil_noted(&mut st(a).evil, h.key);
                match textdoc_apply(&mut cur(a).doc, with_mark(h.key, mark), now) {
                    d @ (Did::Edited | Did::Undone) => did = d,
                    Did::Moved if did == Did::Nothing => did = Did::Moved,
                    _ => {}
                }
            }
            if let Some(hh) = st(a).hold.as_mut() {
                hh.at = h.at.wrapping_add(due * KB_REPEAT_MS).max(1);
            }
            if did == Did::Nothing {
                st(a).hold = None;
            }
            after(a, did);
        }
    }
    // evil mode's held key (j, x, u...): again when due
    if let Some((code, c, at)) = st(a).evil_hold {
        if (now.wrapping_sub(at) as i32) >= 0 && !display_fast_busy() {
            crate::grimacsevil::evil_run(a, c, now);
            let again = st(a).evil.repeat.take().is_some();
            st(a).evil_hold = again.then(|| (code, c, now.wrapping_add(KB_REPEAT_MS).max(1)));
        }
    }
    // the on-screen keyboards' own: a held delete, and their grayscale refresh once typing pauses
    for mini in [true, false] {
        let up = if mini { st(a).mini.open && st(a).mini.touch } else { st(a).kb.open };
        if !up {
            continue;
        }
        let mut kb = std::mem::take(if mini { &mut st(a).mini.kb } else { &mut st(a).kb });
        let r = app_keyboard_tick(a, &mut kb, now);
        let text = kb.text.as_str().to_string();
        if mini {
            st(a).mini.kb = kb;
            if r == KbResult::Changed {
                mini_set_input(&mut st(a).mini, &text);
                cmd::mini_changed(a);
                mini_refresh(a);
            }
        } else {
            st(a).kb = kb;
        }
    }
    // which-key after a pause in a prefix (which-key-mode on: the init file's which-key-idle-delay)
    let s = st(a);
    let (wk_on, delay) = (s.config.vars.which_key, s.config.vars.wk_delay_ms);
    if wk_on && s.prefix_at != 0 && s.wk.is_none() && now.wrapping_sub(s.prefix_at) >= delay && !s.describe {
        let p = s.prefix.clone();
        show_wk(a, &p);
    }
    // the settles: the body's (the mode line with it), the dashboard's rows, the minibuffer's
    if st(a).hold.is_none() && cur(a).kind != Kind::Dashboard {
        if let Some(r) = textview_settle_due(&mut cur(a).doc, now) {
            let m = sync_mode(a, true).unwrap_or(RECT_EMPTY);
            app_invalidate(a, rect_union(r, m), RefreshMode::Ui);
        }
    }
    let s = st(a);
    if s.settle_at != 0 && (now.wrapping_sub(s.settle_at) as i32) >= 0 {
        s.settle_at = 0;
        let r = std::mem::replace(&mut s.settle_rect, RECT_EMPTY);
        app_invalidate(a, r, RefreshMode::Ui);
    }
    let s = st(a);
    if s.mini_settle != 0 && (now.wrapping_sub(s.mini_settle) as i32) >= 0 {
        s.mini_settle = 0;
        let r = if s.mini.open { rect_union(s.mini_rect, s.frame.echo) } else { RECT_EMPTY };
        if !rect_is_empty(r) {
            app_invalidate(a, r, RefreshMode::Ui);
        }
    }
    crate::grimacscapf::tick(a, now);
    status_minute(a);
    cmd::tick(a, now);
    sync_echo(a);
}

/// The status bar's clock kept: a new minute draws the bar again (the whole bar: its battery and connections are
/// read again too) and refreshes it alone, in grays. Nothing else of the screen draws it but a whole drawing, which
/// a buffer switch or C-l makes, and an overlay shown or hidden no longer does (#606).
fn status_minute(a: &mut App) {
    let now = crate::light::sys_wall_clock();
    let s = st(a);
    if s.status_min == now / 60 {
        return;
    }
    s.status_min = now / 60;
    // (with no header, put away sideways under a keyboard, there is no bar)
    if !s.frame.head {
        return;
    }
    let r = Rect::new(0, 0, a.w, crate::globalui::gui_status_h());
    canvas_reset_clip(&mut a.screen);
    crate::globalui::gui_status_bar(&mut a.screen, a.w, now);
    app_invalidate(a, r, RefreshMode::Ui);
}

// ---- app.rs's hooks ----

/// Back (the header's, and the Back action): every buffer written (a changed file asked about first), then back to
/// where Grimacs was opened from: the All apps page, the Library, the page, the Graph, or Files at its folder.
pub fn grimacs_back(a: &mut App) {
    if a.gm.as_deref().is_some_and(|s| s.open) && a.scr == ScreenId::Grimacs && !cmd::save_all_asking(a, Then::Leave) {
        return;
    }
    grimacs_leave_now(a);
}

/// Back's and C-x C-c's leaving, once every buffer is written (or, for C-x C-c, its edits let go).
pub(crate) fn grimacs_leave_now(a: &mut App) {
    st(a).capf.pop = None;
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

/// Shutdown, app_leave, power, sleep: every dirty buffer written, except one in conflict (1.5), whose text goes to
/// its auto-save file instead (the file itself is never overwritten from here). True when nothing is left
/// unwritten somewhere.
pub fn grimacs_save_all(a: &mut App) -> bool {
    let Some(s) = a.gm.as_deref_mut() else { return true };
    s.hold = None;
    let mut ok = true;
    for i in 0..st(a).bufs.len() {
        ok &= cmd::save_quiet(a, i);
    }
    ok
}

/// The app quitting on a computer (the desktop's quit event; docs/GRIMACS.md 2.11): every computer file's edits
/// written to its auto-save copy; while any stays modified, Emacs's question `Modified buffers exist; exit anyway?
/// (yes or no)` is put in Grimacs (brought to the front) and true is returned, holding the quit: `yes` then ends the
/// run (a.running false). False when nothing holds it.
pub fn grimacs_quit_veto(a: &mut App) -> bool {
    if a.gm.is_none() {
        return false;
    }
    let mut held = false;
    for i in 0..st(a).bufs.len() {
        let b = &st(a).bufs[i];
        if b.kind == Kind::File && b.dirty && !b.lazy && matches!(b.loc, Loc::File { .. }) {
            cmd::save_quiet(a, i);
            held = true;
        }
    }
    if !held {
        return false;
    }
    if !st(a).open || a.scr != ScreenId::Grimacs {
        grimacs_resume(a);
    }
    cmd::ask_quit_anyway(a);
    true
}

/// The on-screen keyboard's area while one is up (app_keyboard_area): the minibuffer's or the composer's.
pub fn grimacs_keyboard_area(a: &App) -> Option<Rect> {
    let s = a.gm.as_deref().filter(|s| s.open)?;
    if s.mini.open && s.mini.touch {
        Some(s.mini.kb.area)
    } else if s.kb.open {
        Some(s.kb.area)
    } else {
        None
    }
}

// ---- the keys and a controller (issue #526) ----

/// The focus ring's own targets on Grimacs's body (keynav.rs): a link (arg its start), a task box (arg its paragraph's
/// start), a dread entry (arg its index).
const H_FOCUS_LINK: i32 = 0x4731;
const H_FOCUS_BOX: i32 = 0x4732;
const H_FOCUS_DREAD: i32 = 0x4733;
/// The surface codes of focus_key's sheet: the buffer, which-key's sheet, the minibuffer, the composer's keyboard.
const FOCUS_BUFFER: u32 = 0;
const FOCUS_WK: u32 = 1;
const FOCUS_MINI: u32 = 2;
const FOCUS_COMPOSER: u32 = 3;

/// dread's entries on screen: each entry's first row and its index (line 0 is the folder's).
fn dread_rows(b: &Buffer) -> Vec<(Rect, usize)> {
    let Some(d) = b.dread.as_deref() else { return Vec::new() };
    let (first, n) = textview_shown(&b.doc);
    let text = b.doc.buf.text();
    let mut out: Vec<(Rect, usize)> = Vec::new();
    for k in first..first + n {
        let Some(line) = textview_line(&b.doc, k) else { break };
        let Some(row) = line.row else { continue };
        let at = text.get(..line.start).map_or(0, |t| t.matches('\n').count());
        if at == 0 || at > d.entries.len() || out.last().is_some_and(|l| l.1 == at - 1) {
            continue;
        }
        out.push((row, at - 1));
    }
    out
}

/// Grimacs for the keys and a controller (keynav.rs, issue #526). A keyboard's keys are Grimacs's own (grimacs_key):
/// Text. For a controller's, a menu: with which-key's sheet or the minibuffer up, their rows, the capture card's
/// (the template menu's rows, the calendar's days, #611) and the chips (what a finger can tap then), the minibuffer's
/// on-screen keyboard's keys too, the ring starting on the row selected or the calendar's chosen day; with
/// the composer's keyboard up, its keys, the header and the chips; else the header, the chips and the buffer's own
/// rows: the dashboard's items, dread's entries, a note's links and task boxes, Down past the last row shown and Up
/// past the first scrolling the buffer.
pub fn grimacs_focus_front(a: &App, pad: bool) -> crate::keynav::FocusFront {
    use crate::keynav::{focus_key, FocusFront, FrontKind};
    let Some(s) = a.gm.as_deref().filter(|s| s.open && a.scr == ScreenId::Grimacs) else { return FocusFront::of(FrontKind::Off) };
    if !pad {
        return FocusFront::of(FrontKind::Text);
    }
    let Some(b) = s.bufs.get(s.cur) else { return FocusFront::of(FrontKind::Off) };
    let overlay = s.mini.open || s.wk.is_some();
    let kb = if s.mini.open { Some(&s.mini.kb).filter(|k| s.mini.touch && k.open) } else { Some(&s.kb).filter(|k| k.open) };
    let sheet = if s.wk.is_some() {
        FOCUS_WK
    } else if s.mini.open {
        FOCUS_MINI
    } else if kb.is_some() {
        FOCUS_COMPOSER
    } else {
        FOCUS_BUFFER
    };
    let mut hits = HitList::default();
    if let Some(kb) = kb {
        for (r, code) in keyboard_key_targets(kb) {
            hits_add(&mut hits, r, KB_FOCUS_ID, code as i32);
        }
        if !s.mini.open {
            hits_mark(&mut hits, 0, HitRole::Primary);
        }
    }
    let day = s.cap.cal.as_ref().map(|c| crate::calendar::civil_days(c.sel) as i32);
    for h in &s.hits.h {
        if overlay && !matches!(h.id, H_MINI | H_WK | H_CHIP | H_CORFU | H_CAP) {
            continue;
        }
        // (the chips which-key's sheet covers: its rows are the keys then, B its C-g)
        if h.id == H_CHIP && s.wk.as_ref().is_some_and(|w| !rect_is_empty(rect_intersect(h.r, w.area))) {
            continue;
        }
        let role = match h.id {
            H_BACK => HitRole::Back,
            H_MINI if h.arg as usize == s.mini.sel => HitRole::Current,
            H_CAP if Some(h.arg) == day => HitRole::Current,
            H_DASH if h.arg as usize == s.dash_sel.unwrap_or(0) => HitRole::Primary,
            _ => HitRole::Button,
        };
        hits_add_as(&mut hits, h.r, h.id, h.arg, role);
    }
    let mut scroll = false;
    if sheet == FOCUS_BUFFER && b.kind != Kind::Dashboard {
        if b.kind == Kind::Dread {
            let sel = b.dread.as_deref().map_or(0, |d| d.sel);
            for (r, i) in dread_rows(b) {
                hits_add_as(&mut hits, r, H_FOCUS_DREAD, i as i32, if i == sel { HitRole::Primary } else { HitRole::Button });
            }
        } else {
            for (r, at) in textview_links(&b.doc) {
                hits_add(&mut hits, r, H_FOCUS_LINK, at as i32);
            }
            for (r, at) in textview_boxes(&b.doc) {
                hits_add(&mut hits, r, H_FOCUS_BOX, at as i32);
            }
        }
        scroll = true;
    }
    let dread = scroll && b.kind == Kind::Dread;
    // (the calendar and the template menu keep a place each: from another's the ring would come to the row nearest it,
    // the menu's Abort)
    let card = match hits.h.iter().any(|h| h.id == H_CAP) {
        true if sheet == FOCUS_MINI => 1 + day.is_none() as u32,
        _ => 0,
    };
    let sub = if sheet == FOCUS_BUFFER { s.cur as u32 } else { card };
    let name = match sheet {
        FOCUS_WK => "grimacs.which-key",
        FOCUS_MINI => "grimacs.minibuffer",
        FOCUS_COMPOSER => "grimacs.keyboard",
        _ => "grimacs",
    };
    let mut f = FocusFront::menu(focus_key(ScreenId::Grimacs, sheet, sub), name, &hits, RECT_EMPTY);
    if scroll {
        f.scroll = Some(grimacs_focus_scroll);
    }
    if dread {
        f.follow = Some(grimacs_focus_follow);
    }
    f
}

/// dread's point follows the ring onto an entry (FocusFront.follow), so its highlight is where the ring is.
fn grimacs_focus_follow(a: &mut App, h: &Hit) {
    if h.id == H_FOCUS_DREAD && h.arg >= 0 && a.scr == ScreenId::Grimacs && a.gm.as_deref().is_some_and(|s| s.open) {
        crate::dread::dread_focus_select(a, h.arg as usize);
    }
}

/// The buffer's scroll for the ring (keynav.rs FocusFront.scroll), at the last row shown going down (`dir` 1) or the
/// first going up (-1): dread's listing a row on (dread_focus_scroll), a note's view a screen on. True when it moved.
fn grimacs_focus_scroll(a: &mut App, r: Rect, dir: i32) -> bool {
    if dir == 0 || a.scr != ScreenId::Grimacs || a.gm.as_deref().is_none_or(|s| !s.open || s.mini.open || s.wk.is_some()) {
        return false;
    }
    match cur(a).kind {
        Kind::Dashboard => false,
        Kind::Dread => {
            let k = dread_rows(cur(a)).into_iter().find(|(row, _)| row.y == r.y).map(|(_, k)| k);
            k.is_some_and(|k| crate::dread::dread_focus_scroll(a, k, dir))
        }
        _ => {
            if textview_page(&mut cur(a).doc, dir > 0, false) {
                paint_body(a, false, false);
                true
            } else {
                false
            }
        }
    }
}

/// Back while which-key's sheet or the minibuffer is up (a controller's B, a device's Back): it goes, as a tap outside
/// it does, and Grimacs stays. False with neither up.
pub fn grimacs_overlay_back(a: &mut App) -> bool {
    if a.scr != ScreenId::Grimacs || a.gm.as_deref().is_none_or(|s| !s.open) {
        return false;
    }
    if st(a).mini.open {
        cmd::mini_finish(a, MiniEnd::Quit);
    } else if st(a).wk.is_some() {
        end_prefix(a);
    } else {
        return false;
    }
    sync_echo(a);
    true
}

/// org-indent in buffer i (#560): decided the first time it is drawn with its text read (Org's `#+STARTUP:` indent or
/// noindent, the last one saying; else the init file's org-startup-indented, on unless it says nil), then what M-x
/// org-indent-mode or the init file's code leaves it. Only an Org buffer is drawn so (textview.rs).
pub(crate) fn indent_of(s: &mut GrimacsState, i: usize) -> bool {
    let default = s.config.vars.startup_indented;
    let b = &mut s.bufs[i];
    if b.indent.is_none() && !b.lazy {
        b.indent = Some(crate::grimacsorg::startup_indented(b.doc.buf.text(), default));
    }
    b.indent.unwrap_or(default)
}

/// Grimacs's look for its buffers: the text's size (C-x C-+ and C-x C--, grimacs.ini's `zoom=`) and headings subtler
/// than a text note's (textview.rs's scale_of, #550).
fn look_of(s: &GrimacsState) -> Option<f32> {
    Some(cmd::text_scale_pct(&s.ini) as f32 / 100.0)
}

// ---- the runner's ----

/// What the runner's `grimacs.*` checks read (docs/SIM.md, docs/GRIMACS.md section 2). -1 for any other.
pub fn grimacs_probe(a: &mut App, key: &str, out: &mut String, cap: usize) -> i32 {
    // (the *org-roam* buffer as a key would find it: built whole)
    crate::grimacsroambuf::finish(a);
    let osk = osk_on(a);
    let Some(s) = a.gm.as_deref_mut() else { return -1 };
    let esc = |t: &str| t.replace('\\', "\\\\").replace('\n', "\\n").replace('\t', "\\t");
    let i = s.cur.min(s.bufs.len().saturating_sub(1));
    s.bufs[i].doc.pretty = !s.plain;
    s.bufs[i].doc.look = look_of(s);
    s.bufs[i].doc.indent = indent_of(s, i);
    if s.open && s.bufs[i].doc.view.body.w > 0 {
        textview_sync(&mut s.bufs[i].doc);
    }
    let b = &s.bufs[i];
    let d = &b.doc;
    let text = d.buf.text();
    let rows = |n: usize| -> Option<String> {
        if !s.mini.open {
            return None;
        }
        mini_row_text(&s.mini, n.checked_sub(1)?)
    };
    let v: String = match key {
        "open" => (s.open as i32).to_string(),
        "from" => match s.from {
            GrimacsFrom::Library => "library",
            GrimacsFrom::Apps => "apps",
            GrimacsFrom::Page { .. } => "page",
            GrimacsFrom::Graph => "graph",
            GrimacsFrom::Files(_) => "files",
        }
        .to_string(),
        "buffer" => b.name.clone(),
        "buffers" => s.bufs.iter().filter(|b| b.kind == Kind::File).count().to_string(),
        "buffer.list" => s.bufs.iter().map(|b| b.name.as_str()).collect::<Vec<_>>().join("|"),
        "file" => b.rel().to_string(),
        "caret" => d.buf.caret().to_string(),
        "selection" => esc(d.buf.selected()),
        "mark" => (s.mark as i32).to_string(),
        "text" => esc(text),
        "disk" | "disk.bytes" => {
            let bytes = match &b.loc {
                Loc::File { real, .. } => std::fs::read(real).ok(),
                Loc::Config(n) => crate::roam::config_abs_of(n).and_then(|p| std::fs::read(p).ok()),
                _ => crate::roam::roam_abs_of(b.rel()).and_then(|p| std::fs::read(p).ok()),
            };
            match (key, bytes) {
                (_, None) => "-".to_string(),
                ("disk", Some(v)) => esc(&String::from_utf8_lossy(&v)),
                (_, Some(v)) => v.len().to_string(),
            }
        }
        "lines" => textview_lines(d).to_string(),
        "dirty" => (b.dirty as i32).to_string(),
        "saves" => b.saves.to_string(),
        "echo" => s.echo.clone(),
        "modeline" => with_minor(mode_line(b, crate::grimacsevil::evil_tag(&s.evil)), s.edit.defining(), b.doc.buf.narrow().is_some()),
        "evil" => crate::grimacsevil::evil_probe(&s.evil, ""),
        "evil.keys" | "evil.reg" => crate::grimacsevil::evil_probe(&s.evil, key),
        "chips" => s.chips.join(" "),
        "mini" => if s.mini.open { s.mini.prompt.clone() } else { String::new() },
        "mini.input" => if s.mini.open { s.mini.input.text().to_string() } else { String::new() },
        "mini.count" => if s.mini.open { mini_count(&s.mini) } else { String::new() },
        "mini.touch" => ((s.mini.open && s.mini.touch) as i32).to_string(),
        "whichkey" => s.wk.as_ref().map_or(String::new(), |w| w.prefix.clone()),
        "capture" => (b.capture.is_some() as i32).to_string(),
        "readonly" => match (b.why, d.readonly) {
            (ReadOnlyWhy::No, false) => "0",
            (ReadOnlyWhy::NotUtf8, _) => "utf8",
            (ReadOnlyWhy::Controls, _) => "controls",
            (ReadOnlyWhy::MixedEndings, _) => "endings",
            (ReadOnlyWhy::Grimoire, _) => "grimoire",
            (ReadOnlyWhy::NotANote, _) => "notanote",
            (ReadOnlyWhy::HardLinks, _) => "hardlinks",
            (ReadOnlyWhy::OtherOwner, _) => "owner",
            (ReadOnlyWhy::WriteProtected, _) => "protected",
            _ => "asked",
        }
        .to_string(),
        // (where the buffer's file is: `note:<path in Notes>`, `file:<path shown>`, or empty)
        "loc" => match &b.loc {
            Loc::Note(r) if b.kind == Kind::File => format!("note:{r}"),
            Loc::Config(r) => format!("config:{r}"),
            Loc::File { shown, .. } => format!("file:{shown}"),
            _ => String::new(),
        },
        "conflict" => (b.conflict as i32).to_string(),
        // (a computer file's backup `name~` from before its first save this run: its bytes, or "-" when none)
        "backup" => match &b.loc {
            Loc::File { real, .. } => std::fs::read(crate::gfile::backup_path(real, s.backups.dir.as_deref())).map_or("-".to_string(), |v| esc(&String::from_utf8_lossy(&v))),
            _ => "-".to_string(),
        },
        "autosave" => match &b.loc {
            Loc::File { real, .. } => std::fs::symlink_metadata(crate::gfile::autosave_path(real)).is_ok(),
            Loc::Config(n) => crate::roam::config_autosave_of(n).is_some_and(|p| std::fs::symlink_metadata(p).is_ok()),
            _ => crate::roam::roam_autosave_of(b.rel()).is_some_and(|p| std::fs::symlink_metadata(p).is_ok()),
        }
        .then_some("1")
        .unwrap_or("0")
        .to_string(),
        "keys" => (s.keys_forced as i32).to_string(),
        "keyboard" => (s.kb.open as i32).to_string(),
        "osk" => (osk as i32).to_string(),
        "dash.sel" => s.dash_sel.map_or(0, |i| i + 1).to_string(),
        "prefix" => s.prefix.clone(),
        "pretty" => (!s.plain as i32).to_string(),
        "indent" => (b.doc.indent as i32).to_string(),
        "zoom" => cmd::text_scale_pct(&s.ini).to_string(),
        "mode" => mode_name(b).to_string(),
        // (the init file: its errors and notes counted, its bindings, the files it read, and the echo's lines so far)
        "init.errors" => s.config.errors().to_string(),
        "init.notes" => (s.config.warnings.len() - s.config.errors()).to_string(),
        "init.binds" => s.config.binds.len().to_string(),
        "init.files" => s.config.files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(" "),
        "messages" => s.messages.iter().rev().take(8).rev().cloned().collect::<Vec<_>>().join(" | "),
        _ => {
            if let Some(v) = crate::grimacscapf::capf_probe(&s.capf, key) {
                v
            } else if let Some(n) = key.strip_prefix("mini.row.") {
                rows(n.parse().unwrap_or(0)).unwrap_or_default()
            } else if let Some(n) = key.strip_prefix("whichkey.row.") {
                let k = n.parse::<usize>().unwrap_or(0);
                s.wk.as_ref().and_then(|w| w.rows.get(k.checked_sub(1)?)).map_or(String::new(), |r| format!("{} → {}", r.key, r.desc))
            } else if let Some(n) = key.strip_prefix("dash.row.") {
                let k = n.parse::<usize>().unwrap_or(0);
                if (1..=DASH_ITEMS).contains(&k) {
                    crate::grimacsdash::dash_item(k - 1).0.to_string()
                } else {
                    String::new()
                }
            } else if let Some(k) = key.strip_prefix("cap.") {
                let Some(v) = crate::grimacscapture::probe(s, k) else { return -1 };
                v
            } else if let Some(k) = key.strip_prefix("dread.") {
                let Some(v) = crate::dread::dread_probe(b, k) else { return -1 };
                v
            } else if let Some(rest) = key.strip_prefix("line.") {
                let (n, what) = rest.split_once('.').unwrap_or((rest, ""));
                let Ok(g) = n.parse::<usize>() else { return -1 };
                match textview_line(d, g) {
                    None => String::new(),
                    Some(l) => match what {
                        "" => esc(&text[l.start..l.end]),
                        "style" => l.style.to_string(),
                        "seen" => esc(&textview_line_seen(d, g)),
                        "x" => textview_line_x(d, g).unwrap_or(0).to_string(),
                        _ => return -1,
                    },
                }
            } else {
                return -1;
            }
        }
    };
    csnprintf!(out, cap, "%s", &v);
    0
}

/// Where the runner's `tap grimacs NAME` taps (docs/SIM.md, docs/GRIMACS.md section 2): `back`, `keys`, `find`,
/// `insert`, `links`, `finish`, `abort`, `chip.C-x` (C-c, M-x, C-g), `wk.N`, `mini.row.N`, `dash.N` (each from 1),
/// `footer`, `link.N` (the Nth link fragment on screen, from 1), `line.N` (visual line N's start). None for a
/// control not on the screen now.
pub fn grimacs_control_point(a: &App, name: &str) -> Option<(f32, f32)> {
    let s = a.gm.as_deref().filter(|s| s.open)?;
    let mid = |r: Rect| ((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
    let find = |id: i32, arg: i32| s.hits.h.iter().find(|h| h.id == id && h.arg == arg).map(|h| mid(h.r));
    let num = |p: &str| name.strip_prefix(p).and_then(|n| n.parse::<i32>().ok()).filter(|&n| n >= 1).map(|n| n - 1);
    match name {
        "back" => return find(H_BACK, 0),
        "keys" => return find(H_KEYS, 0),
        "find" => return find(H_FIND, 0),
        "insert" => return find(H_INSERT, 0),
        "links" => return find(H_LINKS, 0),
        "finish" => return find(H_FINISH, 0),
        "abort" => return find(H_ABORT, 0),
        "footer" => return find(H_FOOTER, 0),
        _ => {}
    }
    if let Some(c) = name.strip_prefix("chip.") {
        let at = s.chips.iter().position(|x| x == c || (c == "state" && crate::grimacsevil::is_state_tag(x)))?;
        return find(H_CHIP, at as i32);
    }
    if let Some(k) = num("wk.") {
        return find(H_WK, k);
    }
    if let Some(k) = num("mini.row.") {
        return find(H_MINI, k);
    }
    if let Some(k) = num("corfu.row.") {
        return find(H_CORFU, k);
    }
    if let Some(k) = num("dash.") {
        return find(H_DASH, k);
    }
    if let Some(k) = name.strip_prefix("cap.").and_then(|n| n.parse::<i32>().ok()) {
        return find(H_CAP, k);
    }
    let b = s.bufs.get(s.cur)?;
    if let Some(k) = num("link.") {
        return textview_links(&b.doc).get(k as usize).map(|(r, _)| mid(*r));
    }
    let g: usize = name.strip_prefix("line.")?.parse().ok()?;
    let row = textview_line(&b.doc, g)?.row?;
    Some((row.x as f32, (row.y + row.h / 2) as f32))
}

// ---- entry points ----

/// Grimacs opened at its start screen, from `from` (where its Back returns).
pub fn grimacs_open(a: &mut App, from: GrimacsFrom) {
    // (the All apps page's tile sets it again after: library.rs home_app)
    crate::library::library_take_apps_return(a);
    let s = st(a);
    s.from = from;
    s.open = true;
    s.cur = 0;
    s.shown += 1;
    s.bufs[0].shown = s.shown;
    s.evil.shown();
    if a.scr == ScreenId::Grimacs {
        redraw(a);
    } else {
        app_switch(a, ScreenId::Grimacs);
    }
}

/// Visits a target: "id:X" (roam_node, at its heading), "roam:<Title>" (roam_resolve_title; none: the Create
/// question), or "file:<path relative to notes>[::search]" (roam_rel_ok + roam_abs_of; never resolved against any
/// other folder). Anything else, or a refused path: false with the echo or toast saying so.
pub fn grimacs_open_target(a: &mut App, target: &str, from: GrimacsFrom) -> bool {
    cmd::open_target(a, target, Some(from))
}

/// A notebook's page captured as a new note that links back to it: Grimacs opened from the page, asking "Capture
/// note: " (the page's Index name offered), the node made from the page's template.
pub fn grimacs_capture_page(a: &mut App, nb: &str, pid: u32) -> bool {
    cmd::capture_page(a, nb, pid)
}

/// Back from a page or the Graph Grimacs opened: Grimacs again, as it was left (its buffer's file looked at).
pub fn grimacs_resume(a: &mut App) {
    let s = st(a);
    s.open = true;
    if a.scr != ScreenId::Grimacs {
        app_switch(a, ScreenId::Grimacs);
    } else {
        let i = st(a).cur;
        cmd::check_disk(a, i, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The mode line: the flag (saved, modified, read only), the name, where the window is, the line, the mode.
    #[test]
    fn the_mode_line() {
        let mut b = Buffer { name: "Waves.org".into(), doc: TextDoc::new("a\nb\nc", Dialect::Org, false), ..Default::default() };
        b.doc.buf.set_caret(4, false);
        assert!(mode_line(&b, "").starts_with("-:---  Waves.org "));
        assert!(mode_line(&b, "").contains(" L3 ") && mode_line(&b, "").ends_with("(Org)"));
        b.dirty = true;
        assert!(mode_line(&b, "").starts_with("-:**-"));
        b.doc.readonly = true;
        assert!(mode_line(&b, "").starts_with("-:%%-"));
        let d = Buffer { name: "*dashboard*".into(), kind: Kind::Dashboard, ..Default::default() };
        assert!(mode_line(&d, "").starts_with("-:%%-  *dashboard*") && mode_line(&d, "").ends_with("(Dashboard)"));
        let s = Buffer { name: "*scratch*".into(), kind: Kind::Scratch, ..Default::default() };
        assert!(mode_line(&s, "").ends_with("(Fundamental)"));
        let m = Buffer { name: "x.md".into(), doc: TextDoc::new("", Dialect::Md, false), ..Default::default() };
        assert!(mode_line(&m, "").ends_with("(Markdown)"));
    }

    // Edits and moves: what changes the text looks at the file first; the mark makes moves select.
    #[test]
    fn edits_and_the_mark() {
        assert!(edits(EditKey::Kb(KbInput::Char('a' as u32))) && edits(EditKey::Delete) && edits(EditKey::Undo));
        assert!(!edits(EditKey::Up(false)) && !edits(EditKey::Kb(KbInput::Left(false))) && !edits(EditKey::PageDown));
        assert_eq!(with_mark(EditKey::Kb(KbInput::Right(false)), true), EditKey::Kb(KbInput::Right(true)));
        assert_eq!(with_mark(EditKey::Down(false), true), EditKey::Down(true));
        assert_eq!(with_mark(EditKey::Down(false), false), EditKey::Down(false));
        assert_eq!(with_mark(EditKey::Delete, true), EditKey::Delete);
        assert!(special_held("C-<left>") && special_held("M-DEL") && special_held("C-S-<right>") && !special_held("C-q"));
    }

    // ---- the screen, driven as the runner drives it: a paired keyboard's keys, taps, ticks ----

    /// Grimacs in front of the smallest screen Grimoire draws (1404x1872), over a store of the test's own with
    /// `files` in its notes folder.
    fn front(tag: &str, files: &[(&str, &str)]) -> (App, std::path::PathBuf) {
        let r = std::env::temp_dir().join(format!("grimoire-grimacs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        front_in(&r, files)
    }

    /// Grimacs in front over the data folder `r` (made), `files` in its notes folder.
    fn front_in(r: &std::path::Path, files: &[(&str, &str)]) -> (App, std::path::PathBuf) {
        let r = r.to_path_buf();
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        std::fs::create_dir_all(r.join("notes")).unwrap();
        for (rel, text) in files {
            std::fs::write(r.join("notes").join(rel), text).unwrap();
        }
        #[cfg(feature = "sim")]
        {
            // (the simulator's panel, which a typed key's present goes to, without a window or a script: as
            // editor.rs's tests)
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
        }
        assert_eq!(font_init(), 0);
        let mut a = App { w: 1404, h: 1872, dpi: 300.0, scr: ScreenId::Grimacs, ..Default::default() };
        assert_eq!(canvas_init(&mut a.screen, 1404, 1872), 0);
        settings_default(&mut a.settings);
        // (the tests that tap were written with the on-screen keyboard; a_tap_keeps_the_keys_without_the_setting
        // checks it off, as it is by default)
        a.settings.grimacs_keyboard = true;
        grimacs_init(&mut a);
        st(&mut a).open = true;
        grimacs_enter(&mut a);
        (a, r)
    }

    /// A key pressed and let go.
    fn key(a: &mut App, code: i32, mods: i32) {
        let ev = InEvent { value: code, key_mods: mods as u32, ..Default::default() };
        grimacs_key(a, &ev);
        grimacs_key_up(a, &ev);
    }

    /// Text typed (lower case letters, digits, '.', '_', '-', '/', '*', ':', '+', '|' and spaces; upper case with
    /// Shift).
    fn typ(a: &mut App, text: &str) {
        const LETTERS: [i32; 26] = [30, 48, 46, 32, 18, 33, 34, 35, 23, 36, 37, 38, 50, 49, 24, 25, 16, 19, 31, 20, 22, 47, 17, 45, 21, 44];
        for c in text.chars() {
            let (code, mods) = match c {
                'a'..='z' => (LETTERS[(c as u8 - b'a') as usize], 0),
                'A'..='Z' => (LETTERS[(c as u8 - b'A') as usize], KEYMOD_SHIFT),
                '1'..='9' => (c as i32 - '1' as i32 + 2, 0),
                '0' => (11, 0),
                '.' => (52, 0),
                '/' => (53, 0),
                '-' => (12, 0),
                '_' => (12, KEYMOD_SHIFT),
                '*' => (9, KEYMOD_SHIFT),
                ':' => (39, KEYMOD_SHIFT),
                '+' => (13, KEYMOD_SHIFT),
                '|' => (43, KEYMOD_SHIFT),
                '@' => (3, KEYMOD_SHIFT),
                '%' => (6, KEYMOD_SHIFT),
                ' ' => (57, 0),
                '[' => (26, 0),
                ']' => (27, 0),
                _ => panic!("{c}"),
            };
            key(a, code, mods);
        }
    }

    fn probe(a: &mut App, k: &str) -> String {
        let mut o = String::new();
        assert_eq!(grimacs_probe(a, k, &mut o, 1 << 16), 0, "{k}");
        o
    }

    const C: i32 = KEYMOD_CTRL;
    const M: i32 = KEYMOD_ALT;
    const S: i32 = KEYMOD_SHIFT;
    const RET: i32 = 28;

    /// C-x C-f with `name` typed and RET.
    fn find_file(a: &mut App, name: &str) {
        key(a, 45, C);
        key(a, 33, C);
        typ(a, name);
        key(a, RET, 0);
        assert_eq!(probe(a, "mini"), "", "{name}");
    }

    /// The screen opens on the dashboard with every part inside 1404x1872: the header, the body, the mode line,
    /// the echo row with its chips.
    #[test]
    fn the_screen_fits_the_smallest_display() {
        let (mut a, _r) = front("fit", &[]);
        assert_eq!(probe(&mut a, "buffer"), "*dashboard*");
        let f = st(&mut a).frame;
        let screen = Rect::new(0, 0, 1404, 1872);
        for r in [f.body, f.mode, f.echo] {
            assert!(r.w > 0 && r.h > 0 && rect_contains_rect(screen, r), "{r:?}");
        }
        assert!(f.body.y + f.body.h <= f.mode.y && f.mode.y + f.mode.h <= f.echo.y, "{f:?}");
        for c in CHIPS {
            let p = grimacs_control_point(&a, &format!("chip.{c}")).unwrap();
            assert!(p.0 > 0.0 && p.0 < 1404.0 && p.1 > f.echo.y as f32 && p.1 < 1872.0, "{c} {p:?}");
        }
        for n in 1..=DASH_ITEMS {
            let p = grimacs_control_point(&a, &format!("dash.{n}")).unwrap();
            assert!(p.1 > f.body.y as f32 && p.1 < f.mode.y as f32, "dash.{n} {p:?}");
        }
    }

    /// Grimacs for the keys and a controller (issue #526): a keyboard's keys are Grimacs's own (Text); for a
    /// controller, dread's entries on screen with point's where the ring starts, point following the ring (the follow
    /// hook), the listing a row on past the last row shown with point kept on the ring's entry; with the minibuffer
    /// up, its rows, and Back closing it before it would leave.
    #[test]
    fn a_controller_walks_dread_and_the_minibuffer() {
        use crate::keynav::FrontKind;
        let files: Vec<(String, String)> = (0..60).map(|i| (format!("n{i:02}.md"), format!("# {i}\n"))).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
        let (mut a, _r) = front("focus", &refs);
        assert_eq!(grimacs_focus_front(&a, false).kind, FrontKind::Text);
        let f = grimacs_focus_front(&a, true);
        assert_eq!((f.kind, f.name), (FrontKind::Menu, "grimacs"));
        assert!(f.hits.h.iter().any(|h| h.id == H_DASH) && f.hits.h.iter().any(|h| h.id == H_CHIP), "the dashboard's items and the chips");
        key(&mut a, 45, C);
        key(&mut a, 32, 0);
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mode"), "dread");
        assert_eq!(probe(&mut a, "dread.sel"), "n00.md");
        let rows = |a: &App| -> Vec<(Hit, HitRole)> {
            let f = grimacs_focus_front(a, true);
            (0..f.hits.h.len()).filter(|&i| f.hits.h[i].id == H_FOCUS_DREAD).map(|i| (f.hits.h[i], hits_meta(&f.hits, i).role)).collect()
        };
        let r = rows(&a);
        assert!(r.len() > 10 && r.len() < 61, "{}", r.len());
        assert_eq!(r[0].0.arg, 0, "..");
        assert_eq!(r.iter().filter(|(_, role)| *role == HitRole::Primary).map(|(h, _)| h.arg).collect::<Vec<_>>(), vec![1]);
        let f = grimacs_focus_front(&a, true);
        (f.follow.expect("dread's follow"))(&mut a, &r[3].0);
        assert_eq!(probe(&mut a, "dread.sel"), "n02.md");
        let (last, _) = *r.last().unwrap();
        let k = last.arg as usize;
        assert!((f.scroll.expect("the scroll"))(&mut a, last.r, 1));
        let r2 = rows(&a);
        assert!(r2.iter().any(|(h, _)| h.arg as usize == k) && r2.iter().any(|(h, _)| h.arg as usize == k + 1), "{k}");
        assert_eq!(probe(&mut a, "dread.sel"), format!("n{:02}.md", k - 1));
        key(&mut a, 45, M);
        assert!(!probe(&mut a, "mini").is_empty());
        let f = grimacs_focus_front(&a, true);
        assert_eq!(f.name, "grimacs.minibuffer");
        assert!(f.hits.h.iter().all(|h| matches!(h.id, H_MINI | H_CHIP)), "only the minibuffer's rows and the chips");
        assert!(grimacs_overlay_back(&mut a));
        assert_eq!(probe(&mut a, "mini"), "");
        assert!(st(&mut a).open && a.scr == ScreenId::Grimacs);
        assert!(!grimacs_overlay_back(&mut a));
    }

    /// Issue #607, Evil's keys as evil-maps.el has them, through the screen: C-g is keyboard-quit (insert state stays,
    /// a pending command and an Emacs prefix are dropped, visual state is left); SPC moves right in normal state and
    /// types a space in insert state; Y yanks the line; C-u is a count of 4; Esc in normal state says nothing; the
    /// leader only after the init file's evil-set-leader, then Doom's keys under it; evil-want-C-u-scroll makes C-u
    /// scroll; insert state's C-w; q and @; `:%s`; a held key Evil leaves alone goes on to Emacs.
    #[test]
    fn evil_standard_keys() {
        let (mut a, _r) = front("evil607", &[("e.md", "one two\nthree\nfour five\nsix\nseven\neight\n")]);
        key(&mut a, 45, M);
        typ(&mut a, "evil-mode");
        key(&mut a, RET, 0);
        find_file(&mut a, "e.md");
        assert_eq!(probe(&mut a, "evil"), "normal");
        // SPC: evil-forward-char, no leader
        key(&mut a, 57, 0);
        assert_eq!((probe(&mut a, "caret"), probe(&mut a, "prefix")), ("1".to_string(), String::new()));
        // Esc in normal state: nothing said
        key(&mut a, 1, 0);
        assert_eq!((probe(&mut a, "evil"), probe(&mut a, "echo")), ("normal".to_string(), String::new()));
        // a pending command: C-g drops it, normal state stays
        typ(&mut a, "d");
        assert_eq!(probe(&mut a, "evil.keys"), "d");
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "evil.keys"), probe(&mut a, "evil"), probe(&mut a, "echo")), (String::new(), "normal".to_string(), "Quit".to_string()));
        // insert state: SPC types a space; C-g quits and insert state stays; C-x then C-g drops the prefix
        typ(&mut a, "i");
        key(&mut a, 57, 0);
        assert_eq!(probe(&mut a, "text"), "o ne two\\nthree\\nfour five\\nsix\\nseven\\neight\\n");
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "evil"), probe(&mut a, "echo")), ("insert".to_string(), "Quit".to_string()));
        key(&mut a, 45, C);
        assert_eq!(probe(&mut a, "prefix"), "C-x");
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "prefix"), probe(&mut a, "evil")), (String::new(), "insert".to_string()));
        // C-w in insert state: the word before, not kill-region
        typ(&mut a, "xy");
        key(&mut a, 17, C);
        assert_eq!(probe(&mut a, "text"), "o ne two\\nthree\\nfour five\\nsix\\nseven\\neight\\n");
        key(&mut a, 1, 0);
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "text"), "one two\\nthree\\nfour five\\nsix\\nseven\\neight\\n");
        // visual state: C-g leaves it
        typ(&mut a, "v");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "evil"), "normal");
        // Y: the line; C-u: a count of 4
        typ(&mut a, "Y");
        assert_eq!(probe(&mut a, "evil.reg"), "one two\\n");
        key(&mut a, 22, C);
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "text"), "owo\\nthree\\nfour five\\nsix\\nseven\\neight\\n", "four characters");
        // a held key Evil does not bind goes on to Emacs: C-x C-s saves
        assert_eq!(probe(&mut a, "dirty"), "1");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "dirty"), "0");
        // q and @: a macro by register
        typ(&mut a, "qaxq");
        assert_eq!(probe(&mut a, "text"), "oo\\nthree\\nfour five\\nsix\\nseven\\neight\\n");
        typ(&mut a, "@a");
        assert_eq!(probe(&mut a, "text"), "o\\nthree\\nfour five\\nsix\\nseven\\neight\\n");
        // :%s (literal) on every line
        key(&mut a, 39, KEYMOD_SHIFT);
        typ(&mut a, "%s/e/E/g");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "o\\nthrEE\\nfour fivE\\nsix\\nsEvEn\\nEight\\n");
        // the leader: none until set; then SPC is its key in normal state, and Doom's keys are under it
        typ(&mut a, "gg");
        let (cfg, w) = crate::grimacsinit::load_on_top(&st(&mut a).config, "*test*", "(evil-set-leader 'normal (kbd \"SPC\"))\n(evil-define-key 'normal 'global (kbd \"<leader>x\") #'evil-mode)");
        assert!(w.is_empty(), "{w:?}");
        st(&mut a).config = std::rc::Rc::new(cfg);
        key(&mut a, 57, 0);
        assert_eq!((probe(&mut a, "prefix"), probe(&mut a, "echo")), ("SPC".to_string(), "SPC-".to_string()));
        typ(&mut a, "f");
        assert_eq!(probe(&mut a, "prefix"), "SPC f");
        typ(&mut a, "f");
        assert!(probe(&mut a, "mini").starts_with("Find file"), "{}", probe(&mut a, "mini"));
        key(&mut a, 34, C);
        // (SPC in insert state still types: the leader was set for normal state)
        typ(&mut a, "i");
        key(&mut a, 57, 0);
        assert_eq!(probe(&mut a, "prefix"), "");
        key(&mut a, 1, 0);
        // evil-want-C-u-scroll: C-u scrolls up (the cursor up half the screen at most)
        typ(&mut a, "G");
        let before = probe(&mut a, "caret");
        let (cfg, _) = crate::grimacsinit::load_on_top(&st(&mut a).config, "*test*", "(setq evil-want-C-u-scroll t)");
        st(&mut a).config = std::rc::Rc::new(cfg);
        key(&mut a, 22, C);
        assert_eq!(probe(&mut a, "text"), " o\\nthrEE\\nfour fivE\\nsix\\nsEvEn\\nEight\\n", "the space typed, no count: nothing deleted");
        assert!(probe(&mut a, "caret").parse::<usize>().unwrap() < before.parse::<usize>().unwrap());
        // the leader's own key bound in the init file
        key(&mut a, 57, 0);
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "evil"), "off");
    }

    /// Issue #607, the states' own keys: C-z from insert state to Emacs state and back to insert (Evil's previous
    /// state), from normal state back to normal; `<insert>` in insert state is replace state, in replace state insert
    /// state a character on (evil-append); `\` one Emacs command.
    #[test]
    fn evil_states_c_z_and_insert() {
        let (mut a, _r) = front("evil607s", &[("s.md", "abcd\n"), ("t.md", "one\ntwo\n"), ("u.md", "one t.md:2\n")]);
        key(&mut a, 45, M);
        typ(&mut a, "evil-mode");
        key(&mut a, RET, 0);
        find_file(&mut a, "s.md");
        typ(&mut a, "i");
        key(&mut a, 44, C);
        assert_eq!(probe(&mut a, "evil"), "emacs");
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "text"), "xabcd\\n", "Emacs state types");
        key(&mut a, 44, C);
        assert_eq!(probe(&mut a, "evil"), "insert");
        key(&mut a, 1, 0);
        key(&mut a, 44, C);
        assert_eq!(probe(&mut a, "evil"), "emacs");
        key(&mut a, 44, C);
        assert_eq!(probe(&mut a, "evil"), "normal");
        typ(&mut a, "0R");
        assert_eq!(probe(&mut a, "evil"), "replace");
        typ(&mut a, "y");
        key(&mut a, 110, 0);
        assert_eq!(probe(&mut a, "evil"), "insert");
        typ(&mut a, "z");
        assert_eq!(probe(&mut a, "text"), "yazbcd\\n");
        key(&mut a, 110, 0);
        assert_eq!(probe(&mut a, "evil"), "replace");
        key(&mut a, 1, 0);
        assert_eq!(probe(&mut a, "evil"), "normal");
        // gF: the file named at the cursor, at the line after its colon; C-^ the buffer before
        find_file(&mut a, "u.md");
        typ(&mut a, "wgF");
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "caret")), ("t.md".to_string(), "4".to_string()));
        key(&mut a, 7, C);
        assert_eq!(probe(&mut a, "buffer"), "u.md");
    }

    /// Evil mode on the screen: M-x evil-mode (kept in grimacs.ini), the state on the mode line and its chips (SPC
    /// taking C-x's place upright at 1404x1872, not sideways), Emacs's keys in normal state, a change and insert
    /// state, Esc, a read-only buffer, the leader on the start screen, and off again.
    #[test]
    fn evil_mode_on_the_screen() {
        let (mut a, r) = front("evil", &[("e.md", "one two\nthree\n")]);
        key(&mut a, 45, M);
        typ(&mut a, "evil-mode");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Evil mode enabled");
        assert_eq!(probe(&mut a, "evil"), "normal");
        let ini = std::fs::read_to_string(r.join("grimacs.ini")).unwrap();
        assert!(ini.lines().any(|l| l == "evil=1"), "{ini}");
        // (no leader until the init file sets one, as in Evil: no SPC chip; issue #607)
        assert_eq!(probe(&mut a, "chips"), "C-c M-x C-g <N>");
        assert!(grimacs_control_point(&a, "chip.SPC").is_none());
        (a.w, a.h) = (1872, 1404);
        assert_eq!(canvas_init(&mut a.screen, 1872, 1404), 0);
        draw_all(&mut a);
        assert_eq!(probe(&mut a, "chips"), "C-x C-c M-x C-g <N>");
        (a.w, a.h) = (1404, 1872);
        assert_eq!(canvas_init(&mut a.screen, 1404, 1872), 0);
        // (evil-set-leader 'normal (kbd "SPC")): its chip, after C-g
        let (cfg, w) = crate::grimacsinit::load_on_top(&st(&mut a).config, "*test*", "(evil-set-leader 'normal (kbd \"SPC\"))");
        assert!(w.is_empty(), "{w:?}");
        st(&mut a).config = std::rc::Rc::new(cfg);
        draw_all(&mut a);
        assert_eq!(probe(&mut a, "chips"), "C-c M-x C-g SPC <N>");
        for c in ["SPC", "state", "C-g"] {
            let p = grimacs_control_point(&a, &format!("chip.{c}")).unwrap();
            assert!(p.0 > 0.0 && p.0 < 1404.0, "{c} {p:?}");
        }
        assert!(grimacs_control_point(&a, "chip.C-x").is_none());
        // the start screen: j moves, SPC is the leader's prefix
        typ(&mut a, "j");
        assert_eq!(probe(&mut a, "dash.sel"), "1");
        key(&mut a, 57, 0);
        assert_eq!(probe(&mut a, "prefix"), "SPC");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "prefix"), "");
        // C-x C-f in normal state; d w; i, typing, Esc
        find_file(&mut a, "e.md");
        assert!(probe(&mut a, "modeline").starts_with("-:---  <N> e.md"), "{}", probe(&mut a, "modeline"));
        typ(&mut a, "dw");
        assert_eq!(probe(&mut a, "text"), "two\\nthree\\n");
        assert_eq!(probe(&mut a, "dirty"), "1");
        assert_eq!(probe(&mut a, "evil.reg"), "one ");
        typ(&mut a, "i");
        assert_eq!(probe(&mut a, "evil"), "insert");
        assert!(probe(&mut a, "modeline").contains("<I> e.md"));
        // (the leader was set for normal state: none in insert state)
        assert_eq!(probe(&mut a, "chips"), "C-c M-x C-g <I>");
        typ(&mut a, "x");
        key(&mut a, 1, 0);
        assert_eq!(probe(&mut a, "evil"), "normal");
        assert_eq!(probe(&mut a, "text"), "xtwo\\nthree\\n");
        typ(&mut a, "u");
        assert_eq!(probe(&mut a, "text"), "two\\nthree\\n");
        // the state chip, then C-g (keyboard-quit: insert state stays, as in Evil), then Esc
        tap(&mut a, H_CHIP, 4);
        assert_eq!(probe(&mut a, "evil"), "insert");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "evil"), "insert");
        assert_eq!(probe(&mut a, "echo"), "Quit");
        key(&mut a, 1, 0);
        assert_eq!(probe(&mut a, "evil"), "normal");
        // v and C-[ (Esc while evil is on)
        typ(&mut a, "v");
        assert_eq!(probe(&mut a, "evil"), "visual");
        key(&mut a, 26, C);
        assert_eq!(probe(&mut a, "evil"), "normal");
        // a read-only buffer: x refused
        key(&mut a, 35, C);
        typ(&mut a, "e");
        assert_eq!(probe(&mut a, "buffer"), "*Messages*");
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "echo"), "Buffer is read-only");
        typ(&mut a, "q");
        assert_eq!(probe(&mut a, "buffer"), "e.md");
        // the `:` line
        key(&mut a, 39, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "mini"), ":");
        typ(&mut a, "nope");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Not an editor command: nope");
        key(&mut a, 39, KEYMOD_SHIFT);
        typ(&mut a, "2");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "caret"), "4");
        // off again
        key(&mut a, 45, M);
        typ(&mut a, "evil-mode");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Evil mode disabled");
        assert_eq!(probe(&mut a, "chips"), "C-x C-c M-x C-g");
        assert!(probe(&mut a, "modeline").starts_with("-:**-  e.md"));
        let ini = std::fs::read_to_string(r.join("grimacs.ini")).unwrap();
        assert!(!ini.contains("evil="), "{ini}");
        typ(&mut a, "q");
        assert_eq!(probe(&mut a, "text"), "two\\nqthree\\n");
    }

    /// Evil mode: a key held in insert state is kept for `.` with its repeats; Grimacs left in insert state and
    /// opened again starts in normal state.
    #[test]
    fn evil_held_insert_key_and_reopen() {
        let (mut a, _r) = front("evilhold", &[("h.md", "\n")]);
        key(&mut a, 45, M);
        typ(&mut a, "evil-mode");
        key(&mut a, RET, 0);
        find_file(&mut a, "h.md");
        typ(&mut a, "i");
        let x = InEvent { value: 45, ..Default::default() };
        grimacs_key(&mut a, &x);
        let at = st(&mut a).hold.expect("x held").at;
        grimacs_tick(&mut a, at.wrapping_add(2 * KB_REPEAT_MS));
        grimacs_key_up(&mut a, &x);
        let n = probe(&mut a, "text").matches('x').count();
        assert!(n > 1, "{}", probe(&mut a, "text"));
        key(&mut a, 1, 0);
        assert_eq!(probe(&mut a, "evil"), "normal");
        typ(&mut a, ".");
        assert_eq!(probe(&mut a, "text").matches('x').count(), 2 * n, "{}", probe(&mut a, "text"));
        typ(&mut a, "i");
        assert_eq!(probe(&mut a, "evil"), "insert");
        grimacs_leave(&mut a);
        grimacs_open(&mut a, GrimacsFrom::Library);
        assert_eq!(probe(&mut a, "evil"), "normal");
    }

    /// An action's refreshes (app.rs's present log), and the screen checked: drawn as drawing it whole draws it, and
    /// every pixel that changed inside a rect refreshed (on the simulator's panel: no pixel stale, unless the action's
    /// refresh was fast and its grays wait for the settle). Returns the refreshes.
    fn refreshed(a: &mut App, what: &str, act: impl FnOnce(&mut App)) -> Vec<(Rect, RefreshMode)> {
        let before = a.screen.px.clone();
        crate::app::app_presents_log(true);
        act(a);
        app_flush(a);
        let log = crate::app::app_presents_log(false);
        let after = a.screen.px.clone();
        let stride = a.screen.stride as usize;
        let mut outside = 0;
        for (k, (b, n)) in before.iter().zip(&after).enumerate() {
            let (x, y) = ((k % stride) as i32, (k / stride) as i32);
            if b != n && x < a.w && !log.iter().any(|(r, _)| rect_contains(*r, x, y)) {
                outside += 1;
            }
        }
        assert_eq!(outside, 0, "{what}: pixels changed outside what was refreshed {log:?}");
        // (a settle due later: the grays a fast refresh drew wait for it)
        #[cfg(feature = "sim")]
        if st(a).settle_at == 0 && st(a).mini_settle == 0 && log.iter().all(|(_, m)| *m != RefreshMode::Fast) {
            assert_eq!(crate::sim_sdl::display_stale_read(a, &format!("display.stale.0.0.{}.{}", a.w, a.h)).as_deref(), Some("0"), "{what}: the panel");
        }
        // (what the code itself keeps of the overlays is kept: a whole drawing would make it right when it is not)
        let (over, mini_rect) = (st(a).over, st(a).mini_rect);
        draw_all(a);
        let differ = a.screen.px.iter().zip(&after).filter(|(w, n)| w != n).count();
        assert_eq!(differ, 0, "{what}: pixels unlike the whole screen drawn");
        (st(a).over, st(a).mini_rect) = (over, mini_rect);
        log
    }

    /// The minibuffer (a paired keyboard's) and which-key's sheet shown and hidden refresh what they cover and covered,
    /// the mode line and the echo row, in grays, never the whole screen (#606: the Manta's log had 63 whole-screen
    /// gray refreshes in 6.5 minutes); rows a narrowing input takes away refresh fast and settle in grays. A buffer
    /// switch is still the whole screen.
    #[test]
    fn overlays_refresh_what_they_cover_not_the_whole_screen() {
        let long: String = (0..120).map(|k| format!("Line {k} of a note, with a few more words on it.\n")).collect();
        let node = ":PROPERTIES:\n:ID:       N1\n:END:\n#+title: A node\n";
        // (the status bar's clock held still: a whole drawing compared with what the steps drew shows the same
        // minute, however long the steps take; the minute moved on only where the test moves it)
        let t0 = 1_781_000_000i64 / 60 * 60;
        crate::light::test_wall_clock(Some(t0));
        let (mut a, _r) = front("overlays", &[("long.org", &long), ("b.org", "* B\n"), ("n.org", node)]);
        #[cfg(feature = "sim")]
        {
            // (the screen the simulator's panel's size, so its pixels can be compared)
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
            (a.w, a.h) = (w, h);
            assert_eq!(canvas_init(&mut a.screen, w, h), 0);
            redraw(&mut a);
            app_flush(&mut a);
        }
        // on the dashboard: drawn again inside what the minibuffer covered only
        let body = st(&mut a).frame.body;
        assert_eq!(probe(&mut a, "buffer"), "*dashboard*");
        for (what, k, m) in [("dashboard M-x", 45, M), ("dashboard C-g", 34, C)] {
            let log = refreshed(&mut a, what, |a| key(a, k, m));
            assert!(!log.is_empty() && log.iter().all(|(r, m)| *m == RefreshMode::Ui && r.y >= body.y && r.h < body.h), "{what}: {log:?}");
        }
        // a new minute: the status bar's clock drawn again, the bar alone refreshed
        crate::light::test_wall_clock(Some(t0 + 60));
        let log = refreshed(&mut a, "a minute on", |a| grimacs_tick(a, now_ms()));
        assert_eq!(log, vec![(Rect::new(0, 0, a.w, crate::globalui::gui_status_h()), RefreshMode::Ui)], "a minute on");
        find_file(&mut a, "long.org");
        key(&mut a, 47, C);
        // (the page down's settle done first: what follows refreshes only what it changed)
        grimacs_tick(&mut a, now_ms().wrapping_add(SETTLE_MS + 100));
        app_flush(&mut a);
        let whole = Rect::new(0, 0, a.w, a.h);
        // (never the header: below the body's top)
        let partial = |log: &[(Rect, RefreshMode)], mode: RefreshMode, what: &str| {
            assert!(!log.is_empty(), "{what}: refreshed");
            for (r, m) in log {
                assert!(*m == mode && *r != whole && r.y >= body.y, "{what}: {r:?} {m:?}");
            }
        };
        // which-key: shown after a pause in C-x, hidden by C-g
        let log = refreshed(&mut a, "which-key shown", |a| {
            let ev = InEvent { value: 45, key_mods: C as u32, ..Default::default() };
            grimacs_key(a, &ev);
            grimacs_key_up(a, &ev);
            let at = st(a).prefix_at;
            grimacs_tick(a, at.wrapping_add(WK_DELAY_MS + 50));
        });
        assert!(st(&mut a).wk.is_some());
        partial(&log, RefreshMode::Ui, "which-key shown");
        let log = refreshed(&mut a, "which-key hidden", |a| key(a, 34, C));
        partial(&log, RefreshMode::Ui, "which-key hidden");
        // M-x: the minibuffer's rows and line shown; typing that narrows them; C-g
        let log = refreshed(&mut a, "M-x", |a| key(a, 45, M));
        assert_eq!(probe(&mut a, "mini.touch"), "0");
        partial(&log, RefreshMode::Ui, "M-x");
        let log = refreshed(&mut a, "rows narrowed", |a| typ(a, "zzq"));
        assert!(log.iter().all(|(r, m)| *m == RefreshMode::Fast && r.y >= body.y), "{log:?}");
        let log = refreshed(&mut a, "rows settled", |a| grimacs_tick(a, now_ms().wrapping_add(SETTLE_MS + 100)));
        partial(&log, RefreshMode::Ui, "rows settled");
        let log = refreshed(&mut a, "M-x quit", |a| key(a, 34, C));
        partial(&log, RefreshMode::Ui, "M-x quit");
        // a question answered that switches the buffer: the whole screen, as a switch is
        let log = refreshed(&mut a, "C-x C-f", |a| {
            key(a, 45, C);
            key(a, 33, C);
        });
        partial(&log, RefreshMode::Ui, "C-x C-f");
        let log = refreshed(&mut a, "switched", |a| {
            typ(a, "b.org");
            key(a, RET, 0);
        });
        assert_eq!(probe(&mut a, "buffer"), "b.org");
        assert!(log.iter().any(|(r, m)| *r == whole && *m == RefreshMode::Ui), "{log:?}");
        // C-g right after typing: the settle due still cleans what the typing drew fast
        let log = refreshed(&mut a, "M-x again", |a| key(a, 45, M));
        partial(&log, RefreshMode::Ui, "M-x again");
        refreshed(&mut a, "narrowed again", |a| typ(a, "zzq"));
        let log = refreshed(&mut a, "quit at once", |a| key(a, 34, C));
        partial(&log, RefreshMode::Ui, "quit at once");
        let log = refreshed(&mut a, "settled", |a| grimacs_tick(a, now_ms().wrapping_add(SETTLE_MS + 100)));
        partial(&log, RefreshMode::Ui, "settled");
        // node-find: its rows drawn after it opens (the index asked) go with it too
        refreshed(&mut a, "node-find", |a| {
            key(a, 46, C);
            key(a, 49, 0);
            key(a, 33, 0);
        });
        assert_eq!(probe(&mut a, "mini.count").split('/').nth(1), Some("1"), "the node listed");
        refreshed(&mut a, "node-find settled", |a| grimacs_tick(a, now_ms().wrapping_add(SETTLE_MS + 100)));
        let log = refreshed(&mut a, "node-find quit", |a| key(a, 34, C));
        partial(&log, RefreshMode::Ui, "node-find quit");
        assert!(log.iter().any(|(r, _)| rect_contains_rect(*r, Rect::new(body.x, st(&mut a).frame.mode.y - 1, body.w, 1))), "the rows' place: {log:?}");
        crate::light::test_wall_clock(None);
    }

    /// which-key's longest sheet (C-x) and the touch minibuffer with its on-screen keyboard stay on the screen at
    /// the smallest size, upright and sideways: every row inside, the minibuffer's above the mode line.
    #[test]
    fn the_sheets_fit_the_smallest_display_both_ways() {
        for (w, h) in [(1404, 1872), (1872, 1404)] {
            let (mut a, _r) = front(&format!("sheets{w}"), &[]);
            a.w = w;
            a.h = h;
            assert_eq!(canvas_init(&mut a.screen, w, h), 0);
            draw_all(&mut a);
            let screen = Rect::new(0, 0, w, h);
            tap(&mut a, H_CHIP, 0);
            let wk = st(&mut a).wk.clone().unwrap();
            assert!(wk.rows.len() >= 16 && rect_contains_rect(screen, wk.area), "{w}x{h}: {} rows in {:?}", wk.rows.len(), wk.area);
            for r in &wk.rects {
                assert!(rect_contains_rect(wk.area, *r), "{w}x{h}: {r:?} outside {:?}", wk.area);
            }
            tap(&mut a, H_CHIP, 3);
            tap(&mut a, H_CHIP, 2);
            assert_eq!(probe(&mut a, "mini.touch"), "1");
            let f = st(&mut a).frame;
            let m = st(&mut a).mini_rect;
            let kb = kb_area(&mut a).unwrap();
            assert!(!rect_is_empty(m) && m.y >= f.body.y && m.y + m.h <= f.mode.y + ui_px(8.0), "{w}x{h}: {m:?} {f:?}");
            assert!(f.body.y + f.body.h <= f.mode.y && f.mode.y + f.mode.h <= f.echo.y, "{w}x{h}: {f:?}");
            assert!(f.echo.y + f.echo.h <= kb.y && rect_contains_rect(screen, kb), "{w}x{h}: {f:?} {kb:?}");
            // (upright the header stays, with rows to pick from; sideways on the smallest screen the keyboard leaves
            // room for one row, the header put away while it is up)
            assert_eq!(f.head, h > w, "{w}x{h}");
            assert!(mini_rows_max(&mut a) >= if h > w { 3 } else { 1 }, "{w}x{h}");
            tap(&mut a, H_CHIP, 3);
            assert!(st(&mut a).frame.head, "{w}x{h}: the header back with the keyboard gone");
        }
    }

    /// The file prompt on a computer at the smallest size, upright and sideways: with a paired keyboard its rows
    /// above the mode line and a long path's caret kept on the echo row (the input scrolled past the prompt); after a
    /// tap, on the on-screen keyboard's card as every touch minibuffer is.
    #[test]
    fn the_file_prompt_fits_the_smallest_display_both_ways() {
        for (w, h) in [(1404, 1872), (1872, 1404)] {
            let (mut a, home) = front_computer(&format!("fit{w}"));
            for k in 0..40 {
                std::fs::write(format!("{home}/{}{k:02}.txt", "n".repeat(k * 5)), "x").unwrap();
            }
            a.w = w;
            a.h = h;
            assert_eq!(canvas_init(&mut a.screen, w, h), 0);
            draw_all(&mut a);
            let screen = Rect::new(0, 0, w, h);
            key(&mut a, 45, C);
            key(&mut a, 33, C);
            assert_eq!((probe(&mut a, "mini"), probe(&mut a, "mini.input"), probe(&mut a, "mini.touch")), ("Find file: ".into(), "~/".into(), "0".into()));
            draw_all(&mut a);
            let f = st(&mut a).frame;
            let m = st(&mut a).mini_rect;
            assert!(rect_contains_rect(screen, m) && m.y >= f.body.y && m.y + m.h <= f.mode.y + ui_px(8.0), "{w}x{h}: {m:?} {f:?}");
            assert!(mini_rows_max(&mut a) >= 3, "{w}x{h}");
            for typed in ["", &"d/".repeat(200)] {
                typ(&mut a, typed);
                draw_all(&mut a);
                let (x, left, cx) = crate::grimacsmini::mini_line_layout(f.echo, &st(&mut a).mini);
                assert!(x > f.echo.x && left <= x && cx >= x && cx + ui_px(4.0) <= f.echo.x + f.echo.w, "{w}x{h} {}: {x} {left} {cx} in {:?}", typed.len(), f.echo);
                assert_eq!(left < x, !typed.is_empty(), "{w}x{h}: scrolled only when long");
            }
            assert_eq!(probe(&mut a, "mini.input").len(), 2 + 400);
            key(&mut a, 34, C);
            tap(&mut a, H_CHIP, 0);
            let wk = st(&mut a).wk.clone().unwrap();
            let k = wk.rows.iter().position(|r| r.key == "C-f").unwrap();
            tap(&mut a, H_WK, k as i32);
            assert_eq!((probe(&mut a, "mini"), probe(&mut a, "mini.touch")), ("Find file: ".into(), "1".into()), "{w}x{h}");
            let f = st(&mut a).frame;
            let m = st(&mut a).mini_rect;
            let kb = kb_area(&mut a).unwrap();
            assert!(!rect_is_empty(m) && m.y >= f.body.y && m.y + m.h <= f.mode.y + ui_px(8.0), "{w}x{h}: {m:?} {f:?}");
            assert!(f.echo.y + f.echo.h <= kb.y && rect_contains_rect(screen, kb), "{w}x{h}: {f:?} {kb:?}");
            key(&mut a, 34, C);
            crate::light::test_files_reach(None);
            let _ = std::fs::remove_dir_all(&home);
        }
    }

    /// C-c C-o off a link, as Org 9.8.7's org-open-at-point: on a heading's line the links of its entry (to the next
    /// heading of any level, each once, none in a source block): one followed at once, several offered in the
    /// minibuffer as Org lists them, a digit or a tap picking one, RET every one, q "Abort", another key "Invalid link
    /// selection"; a heading with none "No links"; anywhere else "No link found".
    #[test]
    fn c_c_c_o_off_a_link_does_as_org_does() {
        let note = "* Two\nSee [[file:b.org][Bee]] and https://example.com/x here, [[file:b.org][Bee]] again.\n#+begin_src sh\n[[file:c.org]]\n#+end_src\n** One\nOnly [[file:c.org]].\n* None\nplain words\n";
        let (mut a, _r) = front("cco", &[("links.org", note), ("b.org", "* B\n"), ("c.org", "* C\n")]);
        find_file(&mut a, "links.org");
        let at = |a: &mut App, needle: &str| {
            let p = probe(a, "text").replace("\\n", "\n").find(needle).unwrap();
            cur(a).doc.buf.set_caret(p, false);
        };
        let cco = |a: &mut App| {
            key(a, 46, C);
            key(a, 24, C);
        };
        // anywhere else: Org's user-error
        at(&mut a, "plain words");
        cco(&mut a);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "buffer")), ("No link found".into(), "links.org".into()));
        // a heading with none
        at(&mut a, "* None");
        cco(&mut a);
        assert_eq!(probe(&mut a, "echo"), "No links");
        // one: followed at once (the child's link is its own entry's, not its parent's)
        at(&mut a, "** One");
        cco(&mut a);
        assert_eq!(probe(&mut a, "buffer"), "c.org");
        find_file(&mut a, "links.org");
        // several: offered, each once, the source block's left out
        at(&mut a, "* Two");
        cco(&mut a);
        assert_eq!(probe(&mut a, "mini"), "Select link to open, RET to open all: ");
        assert_eq!((probe(&mut a, "mini.row.1"), probe(&mut a, "mini.row.2"), probe(&mut a, "mini.row.3")), ("[1]  Bee (file:b.org)".into(), "[2]  https://example.com/x".into(), String::new()));
        typ(&mut a, "1");
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "buffer")), (String::new(), "b.org".into()));
        for (k, said) in [("q", "Abort"), ("7", "Invalid link selection"), ("2", "Web links open on your computer.")] {
            find_file(&mut a, "links.org");
            at(&mut a, "* Two");
            cco(&mut a);
            typ(&mut a, k);
            assert_eq!((probe(&mut a, "mini"), probe(&mut a, "echo"), probe(&mut a, "buffer")), (String::new(), said.into(), "links.org".into()), "{k}");
        }
        // RET: every one, each from the heading's buffer (the last one's message said)
        at(&mut a, "* Two");
        cco(&mut a);
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "echo")), (String::new(), "Web links open on your computer.".into()));
        // a tap on a row
        find_file(&mut a, "links.org");
        at(&mut a, "* Two");
        cco(&mut a);
        tap(&mut a, H_MINI, 0);
        assert_eq!(probe(&mut a, "buffer"), "b.org");
    }

    /// C-x C-f visits a note; keys move and edit it; C-x C-s writes it ("Wrote %s"); the mode line's flag follows.
    #[test]
    fn a_note_visited_edited_and_written() {
        let (mut a, r) = front("visit", &[("keys.md", "alpha beta\ngamma\n")]);
        find_file(&mut a, "keys.md");
        assert_eq!(probe(&mut a, "buffer"), "keys.md");
        assert!(probe(&mut a, "modeline").starts_with("-:---  keys.md"));
        key(&mut a, 33, M);
        assert_eq!(probe(&mut a, "caret"), "5");
        typ(&mut a, "X");
        assert_eq!(probe(&mut a, "text"), "alphaX beta\\ngamma\\n");
        assert!(probe(&mut a, "modeline").starts_with("-:**-"));
        assert_eq!(std::fs::read_to_string(r.join("notes/keys.md")).unwrap(), "alpha beta\ngamma\n", "not yet written");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "echo"), "Wrote keys.md");
        assert_eq!(std::fs::read_to_string(r.join("notes/keys.md")).unwrap(), "alphaX beta\ngamma\n");
        assert_eq!((probe(&mut a, "dirty"), probe(&mut a, "saves")), ("0".into(), "1".into()));
        // C-/ undoes the X: the buffer edited again against the file
        key(&mut a, 53, C);
        assert_eq!(probe(&mut a, "text"), "alpha beta\\ngamma\\n");
        assert_eq!(probe(&mut a, "dirty"), "1");
    }

    /// C-k kills to the line's end (the kill on the clipboard), C-k at a line's end kills the line break, C-y yanks.
    #[test]
    fn kill_and_yank() {
        let (mut a, _r) = front("kill", &[("k.md", "one two\nthree\n")]);
        find_file(&mut a, "k.md");
        key(&mut a, 33, M);
        key(&mut a, 37, C);
        assert_eq!(probe(&mut a, "text"), "one\\nthree\\n");
        assert_eq!(keyboard_clipboard().as_str(), " two");
        key(&mut a, 37, C);
        assert_eq!(probe(&mut a, "text"), "onethree\\n");
        key(&mut a, 30, C);
        key(&mut a, 21, C);
        assert!(probe(&mut a, "text").starts_with("\\nonethree") || probe(&mut a, "text").starts_with(" two"), "{}", probe(&mut a, "text"));
    }

    /// The mark: C-SPC sets it ("Mark set"), moves select, M-w copies and lets it go; C-g lets it go too.
    #[test]
    fn the_mark_selects_and_copies() {
        let (mut a, _r) = front("mark", &[("m.md", "red green blue\n")]);
        find_file(&mut a, "m.md");
        key(&mut a, 57, C);
        assert_eq!(probe(&mut a, "echo"), "Mark set");
        key(&mut a, 33, M);
        key(&mut a, 33, M);
        assert_eq!(probe(&mut a, "selection"), "red green");
        key(&mut a, 17, M);
        assert_eq!(keyboard_clipboard().as_str(), "red green");
        assert_eq!((probe(&mut a, "mark"), probe(&mut a, "selection")), ("0".into(), String::new()));
        key(&mut a, 57, C);
        key(&mut a, 33, C);
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "mark"), probe(&mut a, "echo")), ("0".into(), "Quit".into()));
    }

    /// A prefix waits for its next key; which-key's sheet shows after 1 s of nothing; an unbound key is undefined
    /// and types nothing; C-g quits the prefix.
    #[test]
    fn prefixes_which_key_and_undefined_keys() {
        let (mut a, _r) = front("wk", &[("w.md", "x\n")]);
        find_file(&mut a, "w.md");
        key(&mut a, 46, C);
        assert_eq!(probe(&mut a, "prefix"), "C-c");
        let at = st(&mut a).prefix_at;
        grimacs_tick(&mut a, at.wrapping_add(WK_DELAY_MS / 2));
        assert_eq!(probe(&mut a, "whichkey"), "");
        grimacs_tick(&mut a, at.wrapping_add(WK_DELAY_MS + 50));
        assert_eq!(probe(&mut a, "whichkey"), "C-c");
        assert_eq!(probe(&mut a, "whichkey.row.7"), "a → org-agenda");
        assert_eq!(probe(&mut a, "whichkey.row.10"), "n → +roam");
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "whichkey"), probe(&mut a, "prefix")), (String::new(), String::new()));
        key(&mut a, 16, C);
        assert_eq!(probe(&mut a, "echo"), "C-q is undefined");
        key(&mut a, 45, C);
        typ(&mut a, "z");
        assert_eq!(probe(&mut a, "echo"), "C-x z is undefined");
        assert_eq!(probe(&mut a, "text"), "x\\n");
    }

    /// The chips: C-c shows its sheet at once, its rows are tapped through to a command; C-g over a question quits it.
    #[test]
    fn the_chips_reach_every_binding() {
        let (mut a, _r) = front("chips", &[]);
        tap(&mut a, H_CHIP, 1);
        assert_eq!(probe(&mut a, "whichkey"), "C-c");
        let rows = st(&mut a).wk.as_ref().unwrap().rows.clone();
        let n = rows.iter().position(|r| r.key == "n").unwrap();
        tap(&mut a, H_WK, n as i32);
        assert_eq!(probe(&mut a, "whichkey"), "C-c n");
        let rows = st(&mut a).wk.as_ref().unwrap().rows.clone();
        let f = rows.iter().position(|r| r.key == "f").unwrap();
        tap(&mut a, H_WK, f as i32);
        assert_eq!(probe(&mut a, "whichkey"), "");
        assert!(probe(&mut a, "mini").starts_with("Node: "));
        assert_eq!(probe(&mut a, "mini.touch"), "1");
        tap(&mut a, H_CHIP, 3);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "echo")), (String::new(), "Quit".into()));
        tap(&mut a, H_CHIP, 2);
        assert_eq!(probe(&mut a, "mini"), "M-x ");
        assert_eq!(probe(&mut a, "mini.count"), format!("1/{}", crate::grimacskeys::COMMANDS.len()));
    }

    /// M-x: every command with nothing typed; typing filters; RET runs the one selected.
    #[test]
    fn m_x_runs_a_command_by_name() {
        let (mut a, _r) = front("mx", &[]);
        key(&mut a, 45, M);
        assert_eq!(probe(&mut a, "mini.count"), format!("1/{}", crate::grimacskeys::COMMANDS.len()));
        typ(&mut a, "view-echo");
        assert_eq!(probe(&mut a, "mini.row.1"), "view-echo-area-messages");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), "");
        assert_eq!(probe(&mut a, "buffer"), "*Messages*");
        key(&mut a, 45, M);
        typ(&mut a, "no-such-command");
        assert_eq!(probe(&mut a, "mini.count"), "0/0");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "*Messages*", "nothing to run");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "mini"), "");
    }

    /// #592: C-h t, M-x grimacs-guide and the start screen's last item show the guide, read-only Org; S-TAB shows
    /// its outline (every top heading of docs/GRIMACS-GUIDE.org, in order) and SHOW ALL again; q goes back to the
    /// buffer it was opened from.
    #[test]
    fn the_guide_opens_from_c_h_t_m_x_and_the_start_screen() {
        let (mut a, _r) = front("guide", &[("w.org", "* Waves\n")]);
        find_file(&mut a, "w.org");
        key(&mut a, 35, C);
        key(&mut a, 20, 0);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "mode")), ("*Grimacs Guide*".to_string(), "Org".to_string()));
        assert_ne!(probe(&mut a, "readonly"), "0");
        assert_eq!(probe(&mut a, "line.0"), "#+title: Grimacs guide");
        let text = probe(&mut a, "text");
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "text"), text, "nothing typed into the guide");
        key(&mut a, 15, S);
        assert_eq!(probe(&mut a, "echo"), "OVERVIEW");
        let tops: Vec<&str> = crate::grimacsguide::GUIDE.lines().filter(|l| l.starts_with("* ")).collect();
        let shown: Vec<String> = (0..80).map(|n| probe(&mut a, &format!("line.{n}"))).filter(|l| l.starts_with("* ")).collect();
        assert_eq!(shown, tops, "the outline");
        key(&mut a, 15, S);
        key(&mut a, 15, S);
        assert_eq!(probe(&mut a, "echo"), "SHOW ALL");
        key(&mut a, 16, 0);
        assert_eq!(probe(&mut a, "buffer"), "w.org", "q goes back");
        key(&mut a, 45, M);
        typ(&mut a, "grimacs-guide");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "*Grimacs Guide*");
        key(&mut a, 16, 0);
        key(&mut a, 46, C);
        key(&mut a, 32, 0);
        assert_eq!(probe(&mut a, "buffer"), "*dashboard*");
        key(&mut a, 103, 0);
        assert_eq!(probe(&mut a, "dash.sel"), crate::grimacsdash::DASH_ITEMS.to_string(), "up from none: the last item");
        assert_eq!(probe(&mut a, "dash.row.5"), "Guide and quickstart");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "*Grimacs Guide*");
    }

    /// Nine files: the ninth kills the saved one shown least recently, never the one in front, with an echo.
    #[test]
    fn the_ninth_file_kills_the_oldest_saved_one() {
        let files: Vec<(String, String)> = (1..=9).map(|n| (format!("b{n}.md"), format!("buffer {n}\n"))).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let (mut a, _r) = front("nine", &refs);
        for n in 1..=8 {
            assert!(cmd::visit(&mut a, &format!("b{n}.md"), cmd::Place::Keep));
        }
        assert_eq!(probe(&mut a, "buffers"), "8");
        assert!(cmd::visit(&mut a, "b1.md", cmd::Place::Keep));
        assert!(cmd::visit(&mut a, "b9.md", cmd::Place::Keep));
        assert_eq!(probe(&mut a, "buffers"), "8");
        assert_eq!(probe(&mut a, "echo"), "Killed buffer b2.md to make room");
        let list = probe(&mut a, "buffer.list");
        assert!(list.contains("b1.md") && !list.contains("b2.md") && list.contains("b9.md"), "{list}");
    }

    /// With every file buffer edited, the one shown least recently is written before it goes: no edit is lost.
    #[test]
    fn eviction_writes_an_edited_buffer_first() {
        let files: Vec<(String, String)> = (1..=9).map(|n| (format!("e{n}.md"), format!("e{n}\n"))).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        let (mut a, r) = front("evict", &refs);
        for n in 1..=8 {
            assert!(cmd::visit(&mut a, &format!("e{n}.md"), cmd::Place::Keep));
            typ(&mut a, "z");
        }
        assert!(cmd::visit(&mut a, "e9.md", cmd::Place::Keep));
        assert_eq!(std::fs::read_to_string(r.join("notes/e1.md")).unwrap(), "ze1\n");
        assert!(!probe(&mut a, "buffer.list").contains("e1.md"));
        assert_eq!(std::fs::read_to_string(r.join("notes/e2.md")).unwrap(), "e2\n", "the others kept in their buffers");
    }

    /// A file changed behind a buffer with no edits: read again, as one undo step.
    #[test]
    fn a_clean_buffer_reverts() {
        let (mut a, r) = front("revert", &[("c.org", "first\n")]);
        find_file(&mut a, "c.org");
        std::fs::write(r.join("notes/c.org"), "second version\n").unwrap();
        let i = st(&mut a).cur;
        assert!(!cmd::check_disk(&mut a, i, true));
        assert_eq!(probe(&mut a, "text"), "second version\\n");
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "dirty")), ("Reverted buffer from file".into(), "0".into()));
        assert!(cmd::check_disk(&mut a, i, true), "the same now");
        // a file deleted: the buffer kept as it is, the undo still there
        std::fs::remove_file(r.join("notes/c.org")).unwrap();
        assert!(cmd::check_disk(&mut a, i, true));
        assert_eq!(probe(&mut a, "text"), "second version\\n");
        key(&mut a, 53, C);
        assert_eq!(probe(&mut a, "text"), "first\\n");
        assert_eq!(probe(&mut a, "dirty"), "1");
    }

    /// A file changed behind a buffer with edits: C-x C-s asks; n leaves the edits in #name# and reads the file;
    /// recover-this-file brings them back.
    #[test]
    fn a_dirty_buffer_changed_on_disk_asks() {
        let (mut a, r) = front("ask", &[("d.org", "mine\n")]);
        find_file(&mut a, "d.org");
        typ(&mut a, "Q");
        std::fs::write(r.join("notes/d.org"), "theirs, longer\n").unwrap();
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "mini"), "d.org changed on disk; save anyway? (y or n)");
        typ(&mut a, "n");
        assert_eq!(probe(&mut a, "echo"), "Your edits are in #d.org#");
        assert_eq!(std::fs::read_to_string(r.join("notes/#d.org#")).unwrap(), "Qmine\n");
        assert_eq!(probe(&mut a, "text"), "theirs, longer\\n");
        assert_eq!(std::fs::read_to_string(r.join("notes/d.org")).unwrap(), "theirs, longer\n");
        cmd::run(&mut a, Cmd::Recover);
        assert_eq!(probe(&mut a, "text"), "Qmine\\n");
        assert_eq!(probe(&mut a, "dirty"), "1");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(std::fs::read_to_string(r.join("notes/d.org")).unwrap(), "Qmine\n");
        assert!(std::fs::symlink_metadata(r.join("notes/#d.org#")).is_err(), "a save removes the auto-save file");
    }

    /// Saving everything with nobody to ask (sleep, leaving): a file changed behind a buffer with edits is never
    /// written over; the edits go to #name#, and the buffer is in conflict for the question on return.
    #[test]
    fn save_all_never_writes_over_a_changed_file() {
        let (mut a, r) = front("sleep", &[("s.org", "mine\n"), ("t.org", "t\n")]);
        find_file(&mut a, "s.org");
        typ(&mut a, "A");
        find_file(&mut a, "t.org");
        typ(&mut a, "B");
        std::fs::write(r.join("notes/s.org"), "theirs, longer\n").unwrap();
        grimacs_save_all(&mut a);
        assert_eq!(std::fs::read_to_string(r.join("notes/s.org")).unwrap(), "theirs, longer\n");
        assert_eq!(std::fs::read_to_string(r.join("notes/#s.org#")).unwrap(), "Amine\n");
        assert_eq!(std::fs::read_to_string(r.join("notes/t.org")).unwrap(), "Bt\n", "the other written");
        let i = cmd_buffer(&mut a, "s.org");
        assert!(st(&mut a).bufs[i].conflict && st(&mut a).bufs[i].dirty);
        cmd::show(&mut a, i);
        assert_eq!(probe(&mut a, "mini"), "s.org changed on disk; save anyway? (y or n)");
        typ(&mut a, "y");
        assert_eq!(std::fs::read_to_string(r.join("notes/s.org")).unwrap(), "Amine\n");
        assert_eq!((probe(&mut a, "conflict"), probe(&mut a, "autosave")), ("0".into(), "0".into()));
    }

    fn cmd_buffer(a: &mut App, name: &str) -> usize {
        buf_index(a, name).unwrap()
    }

    /// A note with a control character a save could not keep opens read only (%%, the echo saying why); keys change
    /// nothing, and nothing writes it.
    #[test]
    fn a_form_feed_note_is_read_only() {
        let (mut a, r) = front("ro", &[("ff.org", "#+title: Old\n\u{c}\nText\n")]);
        find_file(&mut a, "ff.org");
        assert_eq!(probe(&mut a, "readonly"), "controls");
        assert!(probe(&mut a, "modeline").starts_with("-:%%-"));
        assert_eq!(probe(&mut a, "echo"), "ff.org opened read only: saving would change it.");
        typ(&mut a, "abc");
        key(&mut a, 37, C);
        key(&mut a, 14, 0);
        assert_eq!(probe(&mut a, "dirty"), "0");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        grimacs_save_all(&mut a);
        assert_eq!(std::fs::read(r.join("notes/ff.org")).unwrap(), b"#+title: Old\n\x0c\nText\n");
        assert_eq!(probe(&mut a, "saves"), "0");
    }

    /// Only files in Notes: a path out of it, absolute or with "..", is refused with the echo and opens nothing.
    #[test]
    fn paths_outside_notes_are_refused() {
        let (mut a, _r) = front("out", &[]);
        for rel in ["../x.org", "/etc/hosts", "a/../../x.org", "~/x.org"] {
            assert!(!cmd::visit(&mut a, rel, cmd::Place::Keep), "{rel}");
            assert_eq!(probe(&mut a, "echo"), "Grimacs visits files in Notes only.", "{rel}");
            assert_eq!(probe(&mut a, "buffer"), "*dashboard*", "{rel}");
        }
        assert!(!cmd::open_target(&mut a, "file:../../x.org", None));
    }

    /// A data folder with no notes folder (a new one): Grimacs makes it on enter, and C-x C-f, typing and C-x C-s
    /// write the first note. A file in its place is never replaced, and the echo says so.
    #[test]
    fn notes_is_made_on_enter_and_a_first_note_saved() {
        let (mut a, r) = front("nonotes", &[]);
        std::fs::remove_dir(r.join("notes")).unwrap();
        grimacs_enter(&mut a);
        assert!(r.join("notes").is_dir());
        find_file(&mut a, "foo.org");
        assert_eq!(probe(&mut a, "buffer"), "foo.org");
        assert_eq!(probe(&mut a, "echo"), "(New file)");
        typ(&mut a, "hi");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "echo"), "Wrote foo.org");
        // (a new note starts with a node's header, #550; what was typed after it)
        let foo = std::fs::read_to_string(r.join("notes/foo.org")).unwrap();
        assert!(foo.starts_with(":PROPERTIES:\n:ID:") && foo.contains("#+title: foo\n") && foo.ends_with("\n\nhi"), "{foo}");
        // (a new note's first write makes Notes again when it went)
        find_file(&mut a, "bar.org");
        typ(&mut a, "b");
        std::fs::remove_dir_all(r.join("notes")).unwrap();
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        let t = std::fs::read_to_string(r.join("notes/bar.org")).unwrap();
        assert!(t.starts_with(":PROPERTIES:\n") && t.contains("#+title: bar\n") && t.ends_with("\n\nb"), "{t}");
        std::fs::remove_dir_all(r.join("notes")).unwrap();
        std::fs::write(r.join("notes"), b"x").unwrap();
        let said = format!("Notes ({}) is not a folder Grimacs can use.", crate::roam::roam_dir());
        grimacs_enter(&mut a);
        assert_eq!(probe(&mut a, "echo"), said);
        find_file(&mut a, "baz.org");
        assert_eq!(probe(&mut a, "echo"), said);
        assert_eq!(probe(&mut a, "buffer"), "bar.org");
        assert_eq!(std::fs::read(r.join("notes")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// What Notes reach refuses says why (docs/GRIMACS.md 2.6).
    #[test]
    fn refusals_say_why() {
        let (mut a, r) = front("refuse", &[]);
        let only = "Grimacs visits files in Notes only.";
        let notes = "Notes holds .org and .md notes only.";
        let dot = "A name in Notes can't start with . or #.";
        let deep = "Notes go at most 8 folders deep.";
        for (typed, why) in [
            ("/x.org", only),
            ("~/../x.org", only),
            ("C:\\x.org", only),
            ("../x.org", only),
            ("a/../../x.org", only),
            ("", only),
            ("plan.txt", notes),
            ("init.el", notes),
            ("todo", notes),
            ("a/b/todo", notes),
            (".hidden/x.org", dot),
            ("#x.org", dot),
            ("a/.git/x.org", dot),
            ("a/b/c/d/e/f/g/h/i/x.org", deep),
            ("a/b/c/d/e/f/g/h/x.org", deep),
        ] {
            assert_eq!(cmd::note_refusal(typed), why, "{typed}");
        }
        find_file(&mut a, "plan.txt");
        assert_eq!(probe(&mut a, "echo"), notes);
        find_file(&mut a, "a/b/c/d/e/f/g/h/i/x.org");
        assert_eq!(probe(&mut a, "echo"), deep);
        assert_eq!(probe(&mut a, "buffer"), "*dashboard*");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// A note in folders that are not there opens as a new file; the 2 s write leaves it; C-x C-s asks to make the
    /// folders: n and C-g save nothing ("Canceled"), y makes them and writes. Back asks too, and stays on n.
    #[test]
    fn a_note_in_new_folders_asks_before_they_are_made() {
        let (mut a, r) = front("newdirs", &[]);
        find_file(&mut a, "ideas/2026/x.org");
        assert_eq!(probe(&mut a, "buffer"), "x.org");
        assert_eq!(probe(&mut a, "echo"), "Use M-x make-directory RET RET to create the directory and its parents");
        assert!(st(&mut a).messages.iter().any(|m| m == "(New file)"));
        typ(&mut a, "idea");
        let late = now_ms().wrapping_add(SAVE_IDLE_MS + 500);
        grimacs_tick(&mut a, late);
        assert_eq!((probe(&mut a, "saves"), probe(&mut a, "dirty"), probe(&mut a, "mini")), ("0".into(), "1".into(), String::new()));
        let ask = "Directory ~/ideas/2026/ does not exist; create? (y or n)";
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "mini"), ask);
        key(&mut a, 49, 0);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "dirty")), ("Canceled".into(), "1".into()));
        assert!(!r.join("notes/ideas").exists());
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "mini")), ("Canceled".into(), String::new()));
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        key(&mut a, 21, 0);
        assert_eq!(probe(&mut a, "echo"), "Wrote ideas/2026/x.org");
        let x = std::fs::read_to_string(r.join("notes/ideas/2026/x.org")).unwrap();
        assert!(x.starts_with(":PROPERTIES:\n") && x.contains("#+title: x\n") && x.ends_with("\n\nidea"), "{x}");
        assert_eq!((probe(&mut a, "dirty"), probe(&mut a, "saves")), ("0".into(), "1".into()));
        // Back: asked; n stays in Grimacs with the edits
        find_file(&mut a, "more/y.org");
        typ(&mut a, "y");
        grimacs_back(&mut a);
        assert_eq!(probe(&mut a, "mini"), "Directory ~/more/ does not exist; create? (y or n)");
        key(&mut a, 49, 0);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "open")), ("Canceled".into(), "1".into()));
        assert_eq!(a.scr, ScreenId::Grimacs);
        assert!(!r.join("notes/more").exists());
        // (folders made since by someone else: the save writes without asking)
        std::fs::create_dir(r.join("notes/more")).unwrap();
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "echo"), "Wrote more/y.org");
        let t = std::fs::read_to_string(r.join("notes/more/y.org")).unwrap();
        assert!(t.starts_with(":PROPERTIES:\n") && t.contains("#+title: y\n") && t.ends_with("\n\ny"), "{t}");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// Grimacs on a computer (docs/GRIMACS.md 2.11): a test reach whose home is a scratch folder holding the data
    /// folder (`grimoire`, Notes in it), as a computer's home holds Grimoire's data. The home's path.
    fn front_computer(tag: &str) -> (App, String) {
        let home = crate::gfile::tests::scratch(&format!("grimacs-{tag}"));
        crate::light::test_files_reach(Some(Some(crate::gfile::tests::reach_at(&home, false))));
        let (a, _) = front_in(std::path::Path::new(&format!("{home}/grimoire")), &[]);
        (a, home)
    }

    /// C-x C-f on a computer: `Find file: ` at the folder in front, `~/` typed after it (a restart at home) and a
    /// path from home, RET; the minibuffer closed.
    fn find_path(a: &mut App, typed: &str) {
        key(a, 45, C);
        key(a, 33, C);
        assert_eq!(probe(a, "mini"), "Find file: ");
        assert!(probe(a, "mini.input").ends_with('/'));
        key(a, 41, KEYMOD_SHIFT);
        typ(a, "/");
        typ(a, typed);
        key(a, RET, 0);
        assert_eq!(probe(a, "mini"), "", "{typed}");
    }

    fn save(a: &mut App) {
        key(a, 45, C);
        key(a, 31, C);
    }

    /// A computer file: found from home, edited without a write (its auto-save copy after 30 s idle), saved on C-x
    /// C-s with its backup `name~` made once a run; a clean buffer's C-x C-s says so; a new file in new folders asks
    /// to make them.
    #[test]
    fn a_computer_file_is_written_only_when_saved() {
        let (mut a, home) = front_computer("save");
        std::fs::create_dir(format!("{home}/docs")).unwrap();
        std::fs::write(format!("{home}/docs/plan.txt"), "old\n").unwrap();
        find_path(&mut a, "docs/pl");
        assert_eq!((probe(&mut a, "loc"), probe(&mut a, "buffer"), probe(&mut a, "mode")), ("file:~/docs/plan.txt".into(), "plan.txt".into(), "Text".into()));
        typ(&mut a, "x");
        grimacs_tick(&mut a, now_ms().wrapping_add(SAVE_IDLE_MS + 500));
        assert_eq!((probe(&mut a, "dirty"), probe(&mut a, "autosave")), ("1".into(), "0".into()));
        assert_eq!(std::fs::read(format!("{home}/docs/plan.txt")).unwrap(), b"old\n", "nothing written on a pause");
        grimacs_tick(&mut a, now_ms().wrapping_add(cmd::AUTOSAVE_COPY_MS + 500));
        assert_eq!(probe(&mut a, "autosave"), "1", "the copy after 30 s");
        save(&mut a);
        assert_eq!(probe(&mut a, "echo"), "Wrote ~/docs/plan.txt");
        assert_eq!(std::fs::read(format!("{home}/docs/plan.txt")).unwrap(), b"xold\n");
        assert_eq!(std::fs::read(format!("{home}/docs/plan.txt~")).unwrap(), b"old\n");
        assert_eq!((probe(&mut a, "dirty"), probe(&mut a, "autosave")), ("0".into(), "0".into()));
        typ(&mut a, "y");
        save(&mut a);
        assert_eq!(std::fs::read(format!("{home}/docs/plan.txt~")).unwrap(), b"old\n", "one backup a run");
        save(&mut a);
        assert_eq!(probe(&mut a, "echo"), "(No changes need to be saved)");
        // Back: the copy only; the buffer stays modified
        typ(&mut a, "z");
        grimacs_save_all(&mut a);
        assert_eq!((probe(&mut a, "dirty"), probe(&mut a, "autosave")), ("1".into(), "1".into()));
        assert_eq!(std::fs::read(format!("{home}/docs/plan.txt")).unwrap(), b"xyold\n");
        // a new file in new folders: (New file), then the folders' question on its save
        find_path(&mut a, "new/deep/n.txt");
        assert!(st(&mut a).messages.iter().any(|m| m == "(New file)"));
        typ(&mut a, "n");
        save(&mut a);
        assert_eq!(probe(&mut a, "mini"), "Directory ~/new/deep/ does not exist; create? (y or n)");
        key(&mut a, 21, 0);
        assert_eq!(probe(&mut a, "echo"), "Wrote ~/new/deep/n.txt");
        assert_eq!(std::fs::read(format!("{home}/new/deep/n.txt")).unwrap(), b"n");
        assert!(std::fs::symlink_metadata(format!("{home}/new/deep/n.txt~")).is_err(), "a new file has no backup");
        crate::light::test_files_reach(None);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// On a computer a note is still a note (its 2 s write, no backup); Grimoire's own files open read only; a save
    /// refused leaves the file as it was and the text in the auto-save copy; quitting with a file modified asks.
    #[test]
    fn notes_stay_notes_and_a_refused_save_keeps_the_file() {
        let (mut a, home) = front_computer("refused");
        std::fs::write(format!("{home}/grimoire/notes/a.org"), "* a\n").unwrap();
        find_path(&mut a, "grimoire/notes/a.org");
        assert_eq!(probe(&mut a, "loc"), "note:a.org");
        typ(&mut a, "n");
        grimacs_tick(&mut a, now_ms().wrapping_add(SAVE_IDLE_MS + 500));
        assert_eq!(std::fs::read(format!("{home}/grimoire/notes/a.org")).unwrap(), b"n* a\n");
        assert!(std::fs::symlink_metadata(format!("{home}/grimoire/notes/a.org~")).is_err(), "no backup in Notes");
        std::fs::write(format!("{home}/grimoire/grimacs-own.txt"), "x").unwrap();
        find_path(&mut a, "grimoire/grimacs-own.txt");
        assert_eq!((probe(&mut a, "readonly"), probe(&mut a, "echo")), ("grimoire".into(), "Grimoire's own files open read only.".into()));
        std::fs::write(format!("{home}/grimoire/notes/b.txt"), "x").unwrap();
        find_path(&mut a, "grimoire/notes/b.txt");
        assert_eq!(probe(&mut a, "readonly"), "notanote");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // SAFETY: geteuid has no arguments and cannot fail.
            if unsafe { libc::geteuid() } != 0 {
                std::fs::create_dir(format!("{home}/ro")).unwrap();
                std::fs::write(format!("{home}/ro/x.txt"), "kept\n").unwrap();
                std::fs::set_permissions(format!("{home}/ro"), std::fs::Permissions::from_mode(0o555)).unwrap();
                find_path(&mut a, "ro/x.txt");
                typ(&mut a, "q");
                save(&mut a);
                assert_eq!(probe(&mut a, "mini"), "Couldn't keep a backup of ~/ro/x.txt; save anyway? (y or n)");
                key(&mut a, 21, 0);
                assert_eq!(probe(&mut a, "echo"), "Couldn't save ~/ro/x.txt: permission denied.");
                assert_eq!(std::fs::read(format!("{home}/ro/x.txt")).unwrap(), b"kept\n");
                assert_eq!((probe(&mut a, "dirty"), probe(&mut a, "autosave")), ("1".into(), "1".into()));
                std::fs::set_permissions(format!("{home}/ro"), std::fs::Permissions::from_mode(0o755)).unwrap();
                // quitting: the question, held; no stays; yes ends the run
                a.running = true;
                assert!(grimacs_quit_veto(&mut a));
                assert_eq!(probe(&mut a, "mini"), "Modified buffers exist; exit anyway? (yes or no) ");
                typ(&mut a, "yes");
                key(&mut a, RET, 0);
                assert!(!a.running);
            }
        }
        crate::light::test_files_reach(None);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The system's clipboard (docs/GRIMACS.md 2.11): a kill puts its text there; a yank takes what another program
    /// put there since, else the kill slot; Command's keys are `s-` (s-v yanks).
    #[test]
    fn kills_and_yanks_go_through_the_systems_clipboard() {
        crate::light::test_clipboard(Some(Some(String::new())));
        let (mut a, r) = front("clip", &[("c.org", "")]);
        find_file(&mut a, "c.org");
        typ(&mut a, "red green");
        key(&mut a, 45, C);
        key(&mut a, 35, 0);
        key(&mut a, 17, M);
        assert_eq!(crate::light::sys_clipboard_text().as_deref(), Some("red green"), "M-w");
        key(&mut a, 18, C);
        crate::light::test_clipboard(Some(Some(" from a browser".into())));
        key(&mut a, 21, C);
        assert_eq!(cur(&mut a).doc.buf.text(), "red green from a browser");
        // (nothing new on the clipboard: the kill slot, which holds it now)
        key(&mut a, 47, KEYMOD_META);
        assert_eq!(cur(&mut a).doc.buf.text(), "red green from a browser from a browser");
        // C-k: the line's rest on the clipboard
        key(&mut a, 30, C);
        key(&mut a, 37, C);
        assert_eq!(crate::light::sys_clipboard_text().as_deref(), Some("red green from a browser from a browser"));
        crate::light::test_clipboard(None);
        let _ = std::fs::remove_dir_all(&r);
    }

    /// #563: Settings' On-screen keyboard in Grimacs, off by default on every platform: off, the header has no keyboard
    /// button and a question a tap opens stays in the echo row (its rows tappable); on, the button is back and a tap
    /// or a computer's click brings up the on-screen keyboard. M-x grimacs-on-screen-keyboard turns it on and off.
    #[test]
    fn a_tap_keeps_the_keys_without_the_setting() {
        let (mut a, r) = front("kbfirst", &[("p.org", "* Head\n")]);
        let mut d = Settings::default();
        settings_default(&mut d);
        assert!(!d.grimacs_keyboard, "off by default");
        a.settings.grimacs_keyboard = false;
        find_file(&mut a, "p.org");
        redraw(&mut a);
        assert_eq!((probe(&mut a, "osk"), grimacs_control_point(&a, "keys")), ("0".into(), None));
        tap(&mut a, H_FIND, 0);
        assert_eq!((probe(&mut a, "mini").is_empty(), probe(&mut a, "mini.touch")), (false, "0".to_string()));
        assert_eq!(probe(&mut a, "keyboard"), "0");
        key(&mut a, 34, C);
        mx(&mut a, "grimacs-on-screen-keyboard");
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "osk")), ("On-screen keyboard enabled".into(), "1".into()));
        assert!(a.settings.grimacs_keyboard);
        assert!(grimacs_control_point(&a, "keys").is_some(), "the header's keyboard button");
        for first in [true, false] {
            crate::light::test_keyboard_first(Some(first));
            tap(&mut a, H_FIND, 0);
            assert_eq!(probe(&mut a, "mini.touch"), "1", "a tap or a computer's click: the on-screen keyboard");
            key(&mut a, 34, C);
        }
        crate::light::test_keyboard_first(None);
        mx(&mut a, "grimacs-on-screen-keyboard");
        assert_eq!(probe(&mut a, "echo"), "On-screen keyboard disabled");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// C-c n f with a new title: a capture buffer at once; C-c C-c saves and leaves capture; C-c C-k deletes the file.
    #[test]
    fn a_capture_finished_and_one_aborted() {
        let (mut a, r) = front("cap", &[]);
        key(&mut a, 46, C);
        typ(&mut a, "nf");
        typ(&mut a, "Kept");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "capture"), "1");
        let rel = probe(&mut a, "file");
        let text = std::fs::read_to_string(r.join("notes").join(&rel)).unwrap();
        assert!(text.starts_with(":PROPERTIES:\n:ID:       ") && text.contains("\n:END:\n#+title: Kept\n#+date: "), "{text}");
        assert!(text.ends_with("\n\n"), "{text:?}");
        typ(&mut a, "Body");
        key(&mut a, 46, C);
        key(&mut a, 46, C);
        assert_eq!((probe(&mut a, "capture"), probe(&mut a, "dirty")), ("0".into(), "0".into()));
        assert!(std::fs::read_to_string(r.join("notes").join(&rel)).unwrap().ends_with("\n\nBody"));
        key(&mut a, 46, C);
        typ(&mut a, "nf");
        typ(&mut a, "Gone");
        key(&mut a, RET, 0);
        let gone = probe(&mut a, "file");
        assert!(r.join("notes").join(&gone).exists());
        key(&mut a, 46, C);
        key(&mut a, 37, C);
        assert_eq!(probe(&mut a, "echo"), "Capture aborted");
        assert!(!r.join("notes").join(&gone).exists());
        assert_eq!(probe(&mut a, "file"), rel, "back to the buffer it came from");
    }

    /// C-c n i with a title no node has: a capture buffer for the new node, and at C-c C-c the link to it put in
    /// where C-c n i was typed, its title the description, as org-roam-node-insert does.
    #[test]
    fn node_insert_of_a_new_node_puts_its_link_in_at_c_c_c_c() {
        let (mut a, _r) = front("insnew", &[("orig.org", ":PROPERTIES:\n:ID:       A1\n:END:\n#+title: Orig\n\n, said.\n")]);
        find_file(&mut a, "orig.org");
        key(&mut a, 46, C);
        typ(&mut a, "ni");
        assert!(probe(&mut a, "mini").starts_with("Node: "), "{}", probe(&mut a, "mini"));
        typ(&mut a, "Here");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "capture"), "1");
        typ(&mut a, "A few words.");
        key(&mut a, 46, C);
        key(&mut a, 46, C);
        assert_eq!(probe(&mut a, "capture"), "0");
        assert_eq!(probe(&mut a, "buffer"), "orig.org", "back where C-c n i was typed");
        let text = probe(&mut a, "text");
        assert!(text.contains("[[id:") && text.contains("][Here]]"), "{text}");
    }

    /// C-x C-b asks for a buffer as C-x b does (no *Buffer List*: DESIGN 8's second cut); C-x k kills the buffer
    /// in front (never the three Grimacs starts with).
    #[test]
    fn the_buffer_list_and_killing_buffers() {
        let (mut a, _r) = front("list", &[("l1.md", "1\n"), ("l2.md", "2\n")]);
        find_file(&mut a, "l1.md");
        find_file(&mut a, "l2.md");
        key(&mut a, 45, C);
        key(&mut a, 48, C);
        assert_eq!(probe(&mut a, "mini"), "Switch to buffer (default l1.md): ");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "buffer"), "l2.md");
        key(&mut a, 45, C);
        typ(&mut a, "k");
        assert_eq!(probe(&mut a, "mini"), "Kill buffer (default l2.md): ");
        key(&mut a, RET, 0);
        assert!(!probe(&mut a, "buffer.list").contains("l2.md"));
        for name in ["*dashboard*", "*scratch*", "*Messages*"] {
            let i = cmd_buffer(&mut a, name);
            cmd::show(&mut a, i);
            key(&mut a, 45, C);
            typ(&mut a, "k");
            key(&mut a, RET, 0);
            assert!(probe(&mut a, "buffer.list").contains(name), "{name}");
        }
    }

    /// C-x k on a buffer whose edits cannot be written (a failed write, or its folder gone) keeps the buffer and its
    /// text, with "Not saved"; once the write works, C-x k writes and kills it.
    #[test]
    fn kill_buffer_keeps_edits_it_could_not_write() {
        let (mut a, r) = front("killfail", &[("k.org", "mine\n")]);
        find_file(&mut a, "k.org");
        typ(&mut a, "Q");
        crate::util::FAIL_WRITE_AT.with(|n| n.set(1));
        key(&mut a, 45, C);
        typ(&mut a, "k");
        key(&mut a, RET, 0);
        crate::util::FAIL_WRITE_AT.with(|n| n.set(0));
        assert!(probe(&mut a, "buffer.list").contains("k.org"), "the buffer is kept");
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "text"), probe(&mut a, "dirty")), ("k.org".into(), "Qmine\\n".into(), "1".into()));
        assert_eq!(probe(&mut a, "echo"), "Not saved");
        assert_eq!(std::fs::read_to_string(r.join("notes/k.org")).unwrap(), "mine\n");
        // (the write works again: killed, the edits in the file)
        key(&mut a, 45, C);
        typ(&mut a, "k");
        key(&mut a, RET, 0);
        assert!(!probe(&mut a, "buffer.list").contains("k.org"));
        assert_eq!(std::fs::read_to_string(r.join("notes/k.org")).unwrap(), "Qmine\n");
        // its folder taken away behind it: kept, nothing written anywhere
        std::fs::create_dir_all(r.join("notes/sub")).unwrap();
        std::fs::write(r.join("notes/sub/s.org"), "sub\n").unwrap();
        find_file(&mut a, "sub/s.org");
        typ(&mut a, "Z");
        std::fs::remove_dir_all(r.join("notes/sub")).unwrap();
        key(&mut a, 45, C);
        typ(&mut a, "k");
        key(&mut a, RET, 0);
        assert!(probe(&mut a, "buffer.list").contains("s.org"), "the buffer is kept");
        assert_eq!((probe(&mut a, "text"), probe(&mut a, "echo")), ("Zsub\\n".into(), "Not saved".into()));
    }

    /// A note whose name is too long for a save's `.tmp` and its auto-save file (made by another program) opens read
    /// only, saying why; C-x C-f never makes one.
    #[test]
    fn a_note_with_a_name_too_long_to_save_is_read_only() {
        let long = format!("{}.org", "y".repeat(246));
        let (mut a, r) = front("longname", &[(long.as_str(), "a\n")]);
        find_file(&mut a, &long);
        assert_eq!(probe(&mut a, "readonly"), "asked");
        assert_eq!(probe(&mut a, "echo"), format!("{long} opened read only: its name is too long to save."));
        typ(&mut a, "b");
        assert_eq!(probe(&mut a, "dirty"), "0");
        let new = format!("{}.org", "z".repeat(246));
        find_file(&mut a, &new);
        assert_eq!(probe(&mut a, "echo"), "Couldn't make note.");
        assert!(std::fs::symlink_metadata(r.join("notes").join(&new)).is_err());
    }

    /// grimacs.ini keeps the recent files and the buffers open: a new Grimacs puts them back, read only when shown.
    #[test]
    fn grimacs_ini_puts_the_buffers_back() {
        let (mut a, r) = front("ini", &[("i1.md", "one\n"), ("i2.md", "two\n")]);
        find_file(&mut a, "i1.md");
        key(&mut a, 33, M);
        find_file(&mut a, "i2.md");
        cmd::ini_save(&mut a);
        let ini = std::fs::read_to_string(r.join("grimacs.ini")).unwrap();
        assert!(ini.contains("recent=i2.md\nrecent=i1.md\n") && ini.contains("buffer=3,i1.md\n"), "{ini}");
        grimacs_free(&mut a);
        grimacs_init(&mut a);
        st(&mut a).open = true;
        grimacs_enter(&mut a);
        assert_eq!(probe(&mut a, "buffers"), "2");
        let i = cmd_buffer(&mut a, "i1.md");
        assert!(st(&mut a).bufs[i].lazy);
        cmd::show(&mut a, i);
        assert_eq!((probe(&mut a, "text"), probe(&mut a, "caret")), ("one\\n".into(), "3".into()));
    }

    /// C-s: isearch forward from the caret, again to the next, C-r back; RET leaves the caret at the match.
    #[test]
    fn isearch_moves_to_each_match() {
        let (mut a, _r) = front("isearch", &[("s.md", "cat dog cat dog\n")]);
        find_file(&mut a, "s.md");
        key(&mut a, 31, C);
        typ(&mut a, "dog");
        assert_eq!(probe(&mut a, "caret"), "7");
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "caret"), "15");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "caret")), (String::new(), "15".into()));
    }

    /// A bookmark set on a note (C-x r m, its name offered) is jumped to by name (C-x r b) at its place, and kept in
    /// grimacs.ini.
    #[test]
    fn bookmarks_set_and_jumped_to() {
        let (mut a, r) = front("bm", &[("bk.md", "first line\nsecond line\n")]);
        find_file(&mut a, "bk.md");
        key(&mut a, 49, C);
        key(&mut a, 45, C);
        typ(&mut a, "rm");
        assert_eq!(probe(&mut a, "mini.input"), "bk.md");
        key(&mut a, RET, 0);
        let ini = std::fs::read_to_string(r.join("grimacs.ini")).unwrap();
        assert!(ini.contains("bookmark=11,bk.md\tbk.md\n"), "{ini}");
        key(&mut a, 25, C);
        assert_eq!(probe(&mut a, "caret"), "0");
        key(&mut a, 45, C);
        typ(&mut a, "rb");
        assert_eq!(probe(&mut a, "mini.row.1"), "bk.md");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "file"), probe(&mut a, "caret")), ("bk.md".into(), "11".into()));
    }

    // ---- #524: C-x C-c, org-pretty, dread ----

    /// C-x C-c as Emacs's save-buffers-kill-terminal: nothing unsaved leaves at once; a buffer with edits is asked
    /// about (y saves it), and one left unsaved asks "Modified buffers exist; exit anyway?" (no stays, yes lets the
    /// edits go and leaves). Esc with nothing pending no longer leaves: it quits, as C-g does.
    #[test]
    fn c_x_c_c_leaves_as_emacs_does() {
        let (mut a, r) = front("cxcc", &[("k.md", "one\n")]);
        crate::library::library_init(&mut a);
        let cxcc = |a: &mut App| {
            key(a, 45, C);
            key(a, 46, C);
        };
        key(&mut a, 1, 0);
        assert_eq!((probe(&mut a, "echo"), a.scr), ("Quit".into(), ScreenId::Grimacs), "Esc stays");
        find_file(&mut a, "k.md");
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "dirty"), "1");
        cxcc(&mut a);
        assert_eq!(probe(&mut a, "mini"), "Save file k.md? (y or n)");
        typ(&mut a, "n");
        assert_eq!(probe(&mut a, "mini"), "Modified buffers exist; exit anyway? (yes or no) ");
        assert_eq!(probe(&mut a, "mini.row.1"), "no", "RET alone answers no");
        // (y is not yes: the row it finds is not taken, the question asked again)
        typ(&mut a, "y");
        assert_eq!(probe(&mut a, "mini.row.1"), "yes");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "mini.input"), a.scr), ("Modified buffers exist; exit anyway? (yes or no) ".into(), String::new(), ScreenId::Grimacs));
        typ(&mut a, "no");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "dirty"), a.scr), (String::new(), "1".into(), ScreenId::Grimacs));
        // y saves it, and with nothing else unsaved Grimacs is left
        cxcc(&mut a);
        typ(&mut a, "y");
        assert_eq!(std::fs::read_to_string(r.join("notes/k.md")).unwrap(), "xone\n");
        assert_eq!((a.scr, probe(&mut a, "open")), (ScreenId::Library, "0".into()));
        // again, its edits let go: the buffer killed, the file as it was
        grimacs_open(&mut a, GrimacsFrom::Library);
        assert_eq!(a.scr, ScreenId::Grimacs);
        find_file(&mut a, "k.md");
        typ(&mut a, "zz");
        cxcc(&mut a);
        typ(&mut a, "n");
        typ(&mut a, "yes");
        key(&mut a, RET, 0);
        assert_eq!(a.scr, ScreenId::Library);
        assert_eq!(std::fs::read_to_string(r.join("notes/k.md")).unwrap(), "xone\n");
        assert!(!probe(&mut a, "buffer.list").split('|').any(|b| b == "k.md"));
        // nothing unsaved: left at once; C-g at the question stays
        grimacs_open(&mut a, GrimacsFrom::Library);
        cxcc(&mut a);
        assert_eq!(a.scr, ScreenId::Library);
        grimacs_open(&mut a, GrimacsFrom::Library);
        find_file(&mut a, "k.md");
        typ(&mut a, "q");
        cxcc(&mut a);
        key(&mut a, 34, C);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "echo"), a.scr), (String::new(), "Quit".into(), ScreenId::Grimacs));
        crate::library::library_free(&mut a);
    }

    /// org-pretty, on by default: flowers for the headings' stars, emphasis without its markers, a link as its
    /// description, a bullet, `#+title:` gone, an entity; the caret's line as it is but its flower. M-x org-pretty turns it off (kept
    /// in grimacs.ini) and on again. Markdown the same.
    #[test]
    fn org_pretty_shows_flowers_away_from_the_caret() {
        let note = "#+title: Waves\n* One\n** Two /it/ and *b*\n- item [[id:X][Desc]]\n\\alpha{} \\to x\n";
        let (mut a, r) = front("pretty", &[("p.org", note), ("m.md", "## Head\n**bold** `code` [d](x.md)\n- a\n")]);
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "pretty"), "1");
        let seen = |a: &mut App| (0..5).map(|n| probe(a, &format!("line.{n}.seen"))).collect::<Vec<_>>();
        assert_eq!(seen(&mut a), ["#+title: Waves", "\u{273F} One", "\u{2740} Two it and b", "\u{2013} item Desc", "\u{3B1} \u{2192} x"]);
        assert_eq!(probe(&mut a, "line.2"), "** Two /it/ and *b*", "the text itself is untouched");
        key(&mut a, 49, C);
        assert_eq!(seen(&mut a)[..2], ["Waves", "\u{273F} One"], "the caret's heading keeps its flower (#550)");
        assert_eq!(probe(&mut a, "line.1"), "* One");
        key(&mut a, 45, M);
        typ(&mut a, "org-pretty");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "pretty")), ("Org-pretty mode disabled".into(), "0".into()));
        assert_eq!(seen(&mut a)[2], "** Two /it/ and *b*");
        assert!(std::fs::read_to_string(r.join("grimacs.ini")).unwrap().contains("pretty=0\n"));
        key(&mut a, 45, M);
        typ(&mut a, "org-pretty");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Org-pretty mode enabled");
        assert!(!std::fs::read_to_string(r.join("grimacs.ini")).unwrap().contains("pretty="));
        assert_eq!(seen(&mut a)[2], "\u{2740} Two it and b");
        find_file(&mut a, "m.md");
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        let md: Vec<String> = (0..3).map(|n| probe(&mut a, &format!("line.{n}.seen"))).collect();
        assert_eq!(md, ["\u{2740} Head", "bold code d", "\u{2013} a"], "the caret's line (the last) keeps its bullet (#561)");
    }

    /// #550: a heading typed by hand shows its flower at once, the caret on its line, where emphasis still shows its
    /// markers. A new `.org` note opened by C-x C-f starts with a node's header (its id drawer, its title from its
    /// name, today's date), modified, typing after it; a new `.md` one with front matter; an existing note as it is.
    #[test]
    fn a_typed_heading_flowers_at_once_and_a_new_note_has_its_header() {
        let (mut a, _r) = front("look", &[("p.org", "#+title: P\n")]);
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "text"), "#+title: P\\n", "an existing note as it is");
        key(&mut a, 45, C);
        key(&mut a, 33, C);
        typ(&mut a, "brand.org");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "echo")), ("brand.org".into(), "(New file)".into()));
        let text = probe(&mut a, "text");
        assert!(text.starts_with(":PROPERTIES:\\n:ID:       ") && text.contains(":END:\\n#+title: brand\\n#+date: "), "{text}");
        assert!(probe(&mut a, "modeline").contains("**"), "modified");
        let at = text.matches("\\n").count();
        typ(&mut a, "* Head /it/");
        assert_eq!(probe(&mut a, &format!("line.{at}")), "* Head /it/");
        assert_eq!(probe(&mut a, &format!("line.{at}.seen")), "\u{273F} Head it", "the flower at once; emphasis closed, the caret after it (#561)");
        key(&mut a, 48, C);
        assert_eq!(probe(&mut a, &format!("line.{at}.seen")), "\u{273F} Head /it/", "the caret inside it: its markers");
        key(&mut a, 18, C);
        key(&mut a, RET, 0);
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, &format!("line.{at}.seen")), "\u{273F} Head it");
        key(&mut a, 45, C);
        key(&mut a, 33, C);
        typ(&mut a, "mark.md");
        key(&mut a, RET, 0);
        let md = probe(&mut a, "text");
        assert!(md.starts_with("---\\n") && md.contains("title: mark"), "{md}");
    }

    /// #550: C-c n i where there is no text to link from (the start screen) asks for a node by name and opens it, a
    /// new one made, as C-c n f does.
    #[test]
    fn node_insert_on_the_start_screen_opens_the_node() {
        let (mut a, _r) = front("ninsert", &[("p.org", "#+title: P\n")]);
        key(&mut a, 46, C);
        typ(&mut a, "d");
        assert_eq!(probe(&mut a, "mode"), "Dashboard");
        key(&mut a, 46, C);
        typ(&mut a, "ni");
        assert_eq!(probe(&mut a, "mini"), "Node: ");
        typ(&mut a, "brand new");
        key(&mut a, RET, 0);
        assert!(probe(&mut a, "buffer").ends_with("-brand_new.org"), "{}", probe(&mut a, "buffer"));
        assert!(probe(&mut a, "text").contains("#+title: brand new\\n"));
    }

    /// #560: org-indent on by default in an Org buffer: a heading under its parent's title, the text under it at its
    /// title. M-x org-indent-mode turns it off and on in that buffer alone; `#+STARTUP: noindent` starts a file without
    /// it; a Markdown buffer is told it indents Org buffers only. #561: a link C-c n i inserts is drawn as its
    /// description, the caret right after it.
    #[test]
    fn org_indent_by_level_and_a_link_inserted_drawn_as_its_title() {
        let q = ":PROPERTIES:\n:ID:       7a1e0c44\n:END:\n#+title: Quay\n";
        let files = [("p.org", "* One\nbody\n** Two\nmore \n"), ("q.org", q), ("n.org", "#+STARTUP: noindent\n* One\nbody\n"), ("m.md", "# Head\ntext\n")];
        let (mut a, _r) = front("indent", &files);
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "indent"), "1");
        let x = |a: &mut App, n: usize| probe(a, &format!("line.{n}.x")).parse::<i32>().unwrap();
        let t1 = x(&mut a, 1);
        assert!(t1 > 0);
        assert_eq!((x(&mut a, 0), x(&mut a, 2)), (0, t1));
        assert!(x(&mut a, 3) > t1);
        mx(&mut a, "org-indent-mode");
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "indent")), ("Org-Indent mode disabled in current buffer".into(), "0".into()));
        assert_eq!((x(&mut a, 1), x(&mut a, 3)), (0, 0));
        find_file(&mut a, "n.org");
        assert_eq!((probe(&mut a, "indent"), x(&mut a, 2)), ("0".into(), 0));
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "indent"), "0", "p.org keeps its own");
        mx(&mut a, "org-indent-mode");
        assert_eq!((probe(&mut a, "echo"), x(&mut a, 1)), ("Org-Indent mode enabled in current buffer".into(), t1));
        // C-c n i at the end of `more `: the link drawn as its title
        for _ in 0..3 {
            key(&mut a, 49, C);
        }
        key(&mut a, 18, C);
        key(&mut a, 46, C);
        typ(&mut a, "ni");
        assert_eq!(probe(&mut a, "mini"), "Node: ");
        typ(&mut a, "Quay");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "line.3"), "more [[id:7a1e0c44][Quay]]");
        assert_eq!(probe(&mut a, "line.3.seen"), "more Quay");
        find_file(&mut a, "m.md");
        mx(&mut a, "org-indent-mode");
        assert_eq!(probe(&mut a, "echo"), "Org-Indent mode indents Org buffers only");
    }

    /// #550: Grimacs's text at 85% by default; C-x C-+ a step of 1.2 larger, then `-` alone a step smaller again,
    /// `-` once more smaller still, another key ends the repeat, C-x C-0 back to the default; grimacs.ini keeps a size
    /// that is not the default; the bounds hold.
    #[test]
    fn text_scale_keys_change_the_size_and_the_ini_keeps_it() {
        let (mut a, r) = front("tscale", &[("p.org", "* Head\nbody\n")]);
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "zoom"), "85");
        key(&mut a, 45, C);
        key(&mut a, 13, C | KEYMOD_SHIFT);
        assert_eq!((probe(&mut a, "zoom"), probe(&mut a, "echo")), ("102".into(), "Text size 102%. Use +,-,0 for further adjustment".into()));
        assert!(std::fs::read_to_string(r.join("grimacs.ini")).unwrap().contains("zoom=102\n"));
        typ(&mut a, "-");
        assert_eq!(probe(&mut a, "zoom"), "85");
        assert!(!std::fs::read_to_string(r.join("grimacs.ini")).unwrap().contains("zoom="));
        typ(&mut a, "-");
        assert_eq!(probe(&mut a, "zoom"), "71");
        // (another key ends the repeat: it types)
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "zoom"), "71");
        assert_eq!(probe(&mut a, "line.0"), "x* Head");
        key(&mut a, 45, C);
        key(&mut a, 11, C);
        assert_eq!(probe(&mut a, "zoom"), "85");
        // (the bounds)
        for _ in 0..12 {
            key(&mut a, 45, C);
            key(&mut a, 12, C);
        }
        assert_eq!(probe(&mut a, "zoom"), "50");
    }

    /// #551: M-% asks at each match (y replaces, n skips, ! replaces the rest), the case of what it replaces kept;
    /// M-x replace-string with nothing typed replaces with the last pair at once, from the caret on.
    #[test]
    fn query_replace_asks_at_each_match_and_replace_string_does_the_rest() {
        let (mut a, _r) = front("qrep", &[("q.org", "foo bar Foo baz foo\nfoo\n")]);
        find_file(&mut a, "q.org");
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 6, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "mini"), "Query replace: ");
        typ(&mut a, "foo");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), "Query replace foo with: ");
        typ(&mut a, "qux");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Query replacing foo with qux: (? for help)");
        assert_eq!(probe(&mut a, "selection"), "foo");
        typ(&mut a, "y");
        typ(&mut a, "y");
        assert_eq!(probe(&mut a, "text"), "qux bar Qux baz foo\\nfoo\\n", "Foo's capital kept");
        typ(&mut a, "n");
        assert_eq!((probe(&mut a, "selection").as_str(), probe(&mut a, "caret").as_str()), ("foo", "23"));
        typ(&mut a, "q");
        assert_eq!(probe(&mut a, "echo"), "Replaced 2 occurrences");
        // (replace-string from the buffer's start: the last pair, every match)
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 45, M);
        typ(&mut a, "replace-string");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "mini"), "Replace string (default foo -> qux): ");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "qux bar Qux baz qux\\nqux\\n");
        assert_eq!(probe(&mut a, "echo"), "Replaced 2 occurrences");
        // (`!` replaces all the rest at once)
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 6, M | KEYMOD_SHIFT);
        typ(&mut a, "qux");
        key(&mut a, RET, 0);
        typ(&mut a, "z");
        key(&mut a, RET, 0);
        key(&mut a, 2, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "text"), "z bar Z baz z\\nz\\n");
        assert_eq!(probe(&mut a, "echo"), "Replaced 4 occurrences");
    }

    /// #551: M-q fills the paragraph at the caret to fill-column (70), its lines joined and wrapped; C-t, M-t, M-u,
    /// M-c and M-l as Emacs's.
    #[test]
    fn fill_transpose_and_the_case_of_words() {
        let words: Vec<String> = (1..=15).map(|i| format!("word{i:02}")).collect();
        let para = format!("{}\n{}\n", words[..4].join(" "), words[4..].join(" "));
        let (mut a, _r) = front("fill", &[("f.org", &format!("#+title: F\n\n{para}\nab cd\n"))]);
        find_file(&mut a, "f.org");
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 16, M);
        assert_eq!(probe(&mut a, "line.2"), words[..10].join(" "));
        assert_eq!(probe(&mut a, "line.3"), words[10..].join(" "));
        assert_eq!(probe(&mut a, "line.4"), "");
        // (the title line is not a paragraph: M-q leaves it)
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 16, M);
        assert_eq!(probe(&mut a, "line.0"), "#+title: F");
        // (C-t in a word, then M-t at its end, then the case of each word from the line's start)
        key(&mut a, 52, M | KEYMOD_SHIFT);
        key(&mut a, 25, C);
        key(&mut a, 33, C);
        key(&mut a, 20, C);
        assert_eq!(probe(&mut a, "line.5"), "ba cd");
        key(&mut a, 20, M);
        assert_eq!(probe(&mut a, "line.5"), "cd ba");
        key(&mut a, 30, C);
        key(&mut a, 22, M);
        assert_eq!(probe(&mut a, "line.5"), "CD ba");
        key(&mut a, 46, M);
        assert_eq!(probe(&mut a, "line.5"), "CD Ba");
        key(&mut a, 30, C);
        key(&mut a, 38, M);
        key(&mut a, 38, M);
        assert_eq!(probe(&mut a, "line.5"), "cd ba");
    }

    /// #551: M-s o lists the matching lines in *Occur*, RET there goes to the line in the buffer, q leaves.
    #[test]
    fn occur_lists_the_lines_and_ret_goes_to_one() {
        let (mut a, _r) = front("occur", &[("o.org", "alpha\nbeta\nAlpha two\n")]);
        find_file(&mut a, "o.org");
        key(&mut a, 31, M);
        typ(&mut a, "o");
        assert_eq!(probe(&mut a, "mini"), "List lines matching: ");
        typ(&mut a, "alpha");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "*Occur*");
        assert_eq!(probe(&mut a, "mode"), "Occur");
        assert_eq!(probe(&mut a, "line.0"), "2 matches for “alpha” in buffer: o.org");
        assert_eq!(probe(&mut a, "line.2"), "      3:Alpha two");
        typ(&mut a, "n");
        typ(&mut a, "n");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "o.org");
        assert_eq!(probe(&mut a, "caret"), "11");
        key(&mut a, 31, M);
        typ(&mut a, "o");
        typ(&mut a, "zz");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Searched 1 buffer; no matches for ‘zz’");
        assert_eq!(probe(&mut a, "buffer"), "o.org");
    }

    /// #555: a table typed with TAB between its cells (a new row past the last), aligned by C-c C-c (numbers to the
    /// right), a rule by C-c -, a column moved by M-Right, S-TAB back to the first cell; C-c | makes one.
    #[test]
    fn tables_typed_aligned_and_changed() {
        let (mut a, _r) = front("table", &[("t.org", "\n\nend\n")]);
        find_file(&mut a, "t.org");
        typ(&mut a, "|Name|Qty");
        key(&mut a, 15, 0);
        assert_eq!(probe(&mut a, "text"), "| Name | Qty |\\n|      |     |\\n\\nend\\n");
        typ(&mut a, "apple");
        key(&mut a, 15, 0);
        typ(&mut a, "3");
        key(&mut a, 15, 0);
        typ(&mut a, "kiwi");
        key(&mut a, 15, 0);
        typ(&mut a, "12");
        key(&mut a, 46, C);
        key(&mut a, 46, C);
        assert_eq!(probe(&mut a, "text"), "| Name  | Qty |\\n| apple |   3 |\\n| kiwi  |  12 |\\n\\nend\\n");
        key(&mut a, 25, C);
        key(&mut a, 25, C);
        key(&mut a, 30, C);
        key(&mut a, 46, C);
        key(&mut a, 12, 0);
        key(&mut a, 106, M);
        assert_eq!(probe(&mut a, "text"), "| Qty | Name  |\\n|-----+-------|\\n|   3 | apple |\\n|  12 | kiwi  |\\n\\nend\\n");
        key(&mut a, 15, S);
        assert_eq!(probe(&mut a, "caret"), "2");
        key(&mut a, 15, S);
        assert_eq!(probe(&mut a, "echo"), "Cannot move to previous table field");
        // (RET goes down a row in the same column; past a rule a new row comes first)
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "line.1"), "|     |       |");
        key(&mut a, 103, M | S);
        assert_eq!(probe(&mut a, "text"), "| Qty | Name  |\\n|-----+-------|\\n|   3 | apple |\\n|  12 | kiwi  |\\n\\nend\\n");
        // (C-c | on the empty last line: a 3x2 table)
        key(&mut a, 52, M | S);
        key(&mut a, 46, C);
        key(&mut a, 43, S);
        assert_eq!(probe(&mut a, "mini"), "Table size Columns x Rows [e.g. 5x2]: ");
        typ(&mut a, "3x2");
        key(&mut a, RET, 0);
        assert!(probe(&mut a, "text").ends_with("end\\n|   |   |   |\\n|---+---+---|\\n|   |   |   |"), "{}", probe(&mut a, "text"));
        // (C-c - off a table: the line a list item, and back)
        key(&mut a, 25, C);
        key(&mut a, 46, C);
        key(&mut a, 12, 0);
        assert_eq!(probe(&mut a, "line.5"), "- end");
        key(&mut a, 46, C);
        key(&mut a, 12, 0);
        assert_eq!(probe(&mut a, "line.5"), "end");
    }

    /// #555: C-c C-w moves a subtree under a heading of this note or of another (its file written), a level below
    /// it; C-c $ archives one to plan_archive.org with Org's properties; C-c C-x a tags one ARCHIVE; C-c C-x A moves
    /// one under its Archive sibling.
    #[test]
    fn refile_and_archive() {
        let (mut a, r) = front("refile", &[("plan.org", "#+title: Plan\n* Inbox\n** Buy milk\n* Projects\n** Garden\n"), ("other.org", "#+title: Other\n* Box\n")]);
        find_file(&mut a, "plan.org");
        key(&mut a, 108, 0);
        key(&mut a, 108, 0);
        key(&mut a, 46, C);
        key(&mut a, 17, C);
        assert_eq!(probe(&mut a, "mini"), "Refile to: ");
        typ(&mut a, "plan.org/Projects/Garden");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "#+title: Plan\\n* Inbox\\n* Projects\\n** Garden\\n*** Buy milk\\n");
        assert_eq!(probe(&mut a, "echo"), "Refiled to plan.org/Projects/Garden");
        // (to another note: its file written; this one loses the subtree)
        key(&mut a, 46, C);
        key(&mut a, 17, C);
        typ(&mut a, "other.org/Box");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "#+title: Plan\\n* Inbox\\n");
        let other = || std::fs::read_to_string(r.join("notes").join("other.org")).unwrap();
        assert_eq!(other(), "#+title: Other\n* Box\n** Projects\n*** Garden\n**** Buy milk\n");
        // (C-c $: to plan_archive.org, made, with its line and the properties)
        key(&mut a, 46, C);
        key(&mut a, 5, S);
        assert_eq!(probe(&mut a, "echo"), "Subtree archived in file: plan_archive.org");
        assert_eq!(probe(&mut a, "text"), "#+title: Plan\\n");
        let arch = std::fs::read_to_string(r.join("notes").join("plan_archive.org")).unwrap();
        assert!(arch.starts_with("\nArchived entries from file plan.org\n\n* Inbox\n:PROPERTIES:\n:ARCHIVE_TIME: "), "{arch}");
        assert!(arch.ends_with(":ARCHIVE_FILE: plan.org\n:ARCHIVE_CATEGORY: plan\n:END:\n"), "{arch}");
        // (C-c C-x a on and off; C-c C-x A under a new Archive sibling)
        find_file(&mut a, "other.org");
        key(&mut a, 108, 0);
        key(&mut a, 46, C);
        key(&mut a, 45, C);
        typ(&mut a, "a");
        assert!(probe(&mut a, "text").starts_with("#+title: Other\\n* Box ") && probe(&mut a, "text").contains(" :ARCHIVE:\\n** Projects"), "{}", probe(&mut a, "text"));
        key(&mut a, 46, C);
        key(&mut a, 45, C);
        typ(&mut a, "a");
        assert!(probe(&mut a, "text").starts_with("#+title: Other\\n* Box\\n** Projects"), "{}", probe(&mut a, "text"));
        key(&mut a, 108, 0);
        key(&mut a, 46, C);
        key(&mut a, 45, C);
        typ(&mut a, "A");
        let t = probe(&mut a, "text");
        assert!(t.starts_with("#+title: Other\\n* Box\\n** Archive :ARCHIVE:\\n*** Projects\\n:PROPERTIES:\\n:ARCHIVE_TIME: "), "{t}");
        assert!(t.ends_with(":END:\\n**** Garden\\n***** Buy milk\\n"), "{t}");
    }

    /// #555: C-c C-e m m writes plan.md beside the note (a note, indexed); C-c C-e h H shows the HTML in a buffer
    /// that q leaves; C-c C-e t a writes plan.txt.
    #[test]
    fn export_to_a_file_and_a_buffer() {
        let (mut a, r) = front("export", &[("plan.org", "#+title: Plan\n* Shop\nBuy *milk*.\n")]);
        find_file(&mut a, "plan.org");
        key(&mut a, 46, C);
        key(&mut a, 18, C);
        typ(&mut a, "m");
        assert_eq!(probe(&mut a, "echo"), "Markdown: m to a file, M to a buffer");
        typ(&mut a, "m");
        assert_eq!(probe(&mut a, "echo"), "Exported to plan.md");
        assert_eq!(std::fs::read_to_string(r.join("notes").join("plan.md")).unwrap(), "# Plan\n\n## Shop\n\nBuy **milk**.\n");
        key(&mut a, 46, C);
        key(&mut a, 18, C);
        typ(&mut a, "hH");
        assert_eq!(probe(&mut a, "buffer"), "*Org HTML Export*");
        assert!(probe(&mut a, "text").contains("<h2>Shop</h2>\\n\\n<p>\\nBuy <b>milk</b>.\\n</p>"), "{}", probe(&mut a, "text"));
        typ(&mut a, "q");
        assert_eq!(probe(&mut a, "buffer"), "plan.org");
        key(&mut a, 46, C);
        key(&mut a, 18, C);
        typ(&mut a, "ta");
        assert_eq!(std::fs::read_to_string(r.join("notes").join("plan.txt")).unwrap(), "Plan\n====\n\nShop\n----\n\nBuy *milk*.\n");
    }

    /// #554: C-c C-s and C-c C-d put the heading's planning line in (one line for both), again on it change the date
    /// (+N from its own); C-c . and C-c ! a timestamp at the caret; the shifted arrows on one change it.
    #[test]
    fn schedule_deadline_and_timestamps() {
        let (mut a, _r) = front("dates", &[("d.org", "* TODO Task\nbody\n")]);
        find_file(&mut a, "d.org");
        key(&mut a, 108, 0);
        key(&mut a, 46, C);
        key(&mut a, 31, C);
        let today = crate::calendar::calendar_today();
        assert_eq!(probe(&mut a, "mini"), format!("Date+time [{:04}-{:02}-{:02}]: ", today.y, today.m, today.d));
        typ(&mut a, "2026-12-24");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "* TODO Task\\nSCHEDULED: <2026-12-24 Thu>\\nbody\\n");
        key(&mut a, 46, C);
        key(&mut a, 32, C);
        typ(&mut a, "2026-12-31");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "* TODO Task\\nSCHEDULED: <2026-12-24 Thu> DEADLINE: <2026-12-31 Thu>\\nbody\\n");
        key(&mut a, 46, C);
        key(&mut a, 31, C);
        assert_eq!(probe(&mut a, "mini"), "Date+time [2026-12-24]: ");
        typ(&mut a, "+2");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "* TODO Task\\nSCHEDULED: <2026-12-26 Sat> DEADLINE: <2026-12-31 Thu>\\nbody\\n");
        // (C-c . at the end of the body, with a time; C-c ! inactive)
        key(&mut a, 18, C);
        typ(&mut a, " ");
        key(&mut a, 46, C);
        key(&mut a, 52, 0);
        typ(&mut a, "2027-01-02 9:30");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "line.2"), "body <2027-01-02 Sat 09:30>");
        // (S-Up on the minutes: 5 later; S-Up on the year; S-Left a day back)
        key(&mut a, 105, 0);
        key(&mut a, 105, 0);
        key(&mut a, 103, S);
        assert_eq!(probe(&mut a, "line.2"), "body <2027-01-02 Sat 09:35>");
        key(&mut a, 18, C);
        for _ in 0..20 {
            key(&mut a, 105, 0);
        }
        key(&mut a, 103, S);
        assert_eq!(probe(&mut a, "line.2"), "body <2028-01-02 Sun 09:35>");
        key(&mut a, 105, S);
        assert_eq!(probe(&mut a, "line.2"), "body <2028-01-01 Sat 09:35>");
        key(&mut a, 18, C);
        typ(&mut a, " ");
        key(&mut a, 46, C);
        key(&mut a, 2, S);
        typ(&mut a, "2026-12-16");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "line.2"), "body <2028-01-01 Sat 09:35> [2026-12-16 Wed]");
        // (a date that is none says so; outside Org nothing is asked)
        key(&mut a, 46, C);
        key(&mut a, 52, 0);
        typ(&mut a, "soon");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Not a date: soon");
    }

    /// #554: C-c a a, the week: each day's entries, today's overdue and coming deadlines, RET to one; f and b a week
    /// on and back; C-c a t every open TODO.
    #[test]
    fn the_agenda_week_and_the_todo_list() {
        use crate::calendar::*;
        let today = calendar_today();
        let monday = civil_week_start(today, CAL_MONDAY);
        let ymd = |d: CivilDate| format!("{:04}-{:02}-{:02}", d.y, d.m, d.d);
        let text = format!(
            "#+title: Plan\n* TODO Write\nSCHEDULED: <{}>\n* Meet\n<{} 10:00>\n* DONE Old\nSCHEDULED: <{}>\n* TODO Later\n",
            ymd(civil_add_days(today, -2)),
            ymd(monday),
            ymd(civil_add_days(today, -10))
        );
        let (mut a, _r) = front("agenda", &[("plan.org", &text), ("other.org", "* TODO Elsewhere\n")]);
        find_file(&mut a, "plan.org");
        key(&mut a, 46, C);
        typ(&mut a, "a");
        assert_eq!(probe(&mut a, "echo"), "Agenda: a for the week, t for the TODO list");
        typ(&mut a, "a");
        assert_eq!(probe(&mut a, "buffer"), "*Org Agenda*");
        assert_eq!(probe(&mut a, "mode"), "Org-Agenda");
        let shown = probe(&mut a, "text");
        assert!(shown.contains("  Plan:       Sched.  2x: TODO Write"), "{shown}");
        assert!(shown.contains("  Plan:       10:00...... Meet"), "{shown}");
        assert!(!shown.contains("Old"), "{shown}");
        // (the caret on today's line: n to the first of its entries, RET to the heading)
        typ(&mut a, "n");
        let line = probe(&mut a, "caret");
        let at: usize = line.parse().unwrap();
        let unescaped = shown.replace("\\n", "\n");
        let l = &unescaped[at..unescaped[at..].find('\n').map_or(unescaped.len(), |k| at + k)];
        assert!(l.contains("Plan:"), "{l}");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "plan.org");
        // (f a week on: nothing; b back again)
        key(&mut a, 46, C);
        typ(&mut a, "aa");
        typ(&mut a, "f");
        assert!(!probe(&mut a, "text").contains("Meet"));
        typ(&mut a, "b");
        assert!(probe(&mut a, "text").contains("Meet"));
        // (the TODO list: every open one, in every note)
        key(&mut a, 46, C);
        typ(&mut a, "at");
        let todo = probe(&mut a, "text");
        assert!(todo.starts_with("Global list of TODO items of type: ALL"), "{todo}");
        assert!(todo.contains("TODO Write") && todo.contains("TODO Later") && todo.contains("TODO Elsewhere") && !todo.contains("Old"), "{todo}");
        typ(&mut a, "q");
        assert_ne!(probe(&mut a, "buffer"), "*Org Agenda*");
    }

    /// #551: C-x ( ... C-x ) records the keys as typed, C-x e plays them and `e` alone again; F3 and F4 the same,
    /// F3 inside the macro putting in its counter.
    #[test]
    fn keyboard_macros_record_and_play() {
        let (mut a, _r) = front("kmacro", &[("m.org", "a\nb\nc\nx\ny\n")]);
        find_file(&mut a, "m.org");
        key(&mut a, 45, C);
        key(&mut a, 10, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "Defining kbd macro...");
        assert!(probe(&mut a, "modeline").ends_with("(Org Def)"), "{}", probe(&mut a, "modeline"));
        key(&mut a, 30, C);
        typ(&mut a, "- ");
        key(&mut a, 49, C);
        key(&mut a, 45, C);
        key(&mut a, 11, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "Keyboard macro defined");
        assert!(probe(&mut a, "modeline").ends_with("(Org)"));
        key(&mut a, 45, C);
        typ(&mut a, "e");
        typ(&mut a, "e");
        assert_eq!(probe(&mut a, "text"), "- a\\n- b\\n- c\\nx\\ny\\n");
        // (any other key ends the repeat and does its own)
        key(&mut a, 30, C);
        typ(&mut a, "e");
        assert_eq!(probe(&mut a, "line.3"), "ex");
        key(&mut a, 61, 0);
        key(&mut a, 30, C);
        key(&mut a, 61, 0);
        key(&mut a, 49, C);
        key(&mut a, 62, 0);
        assert_eq!(probe(&mut a, "line.3"), "0ex");
        key(&mut a, 62, 0);
        assert_eq!(probe(&mut a, "line.4"), "1y");
    }

    /// #551: C-x r s and C-x r i keep and put back text, C-x r SPC and C-x r j a place; C-x r k kills a rectangle and
    /// C-x r y puts it back, C-x r t puts a text on each of its lines.
    #[test]
    fn registers_and_rectangles() {
        let (mut a, _r) = front("rect", &[("r.org", "abcdef\nghijkl\nmnopqr\n")]);
        find_file(&mut a, "r.org");
        key(&mut a, 57, C);
        for _ in 0..3 {
            key(&mut a, 33, C);
        }
        key(&mut a, 45, C);
        typ(&mut a, "rs");
        assert_eq!(probe(&mut a, "echo"), "Copy to register: ");
        typ(&mut a, "a");
        key(&mut a, 18, C);
        key(&mut a, 45, C);
        typ(&mut a, "ria");
        assert_eq!(probe(&mut a, "line.0"), "abcdefabc");
        key(&mut a, 45, C);
        typ(&mut a, "r");
        key(&mut a, 57, 0);
        typ(&mut a, "b");
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 45, C);
        typ(&mut a, "rjb");
        assert_eq!(probe(&mut a, "caret"), "6");
        key(&mut a, 45, C);
        typ(&mut a, "rjz");
        assert_eq!(probe(&mut a, "echo"), "Register ‘z’ is empty");
        // (the rectangle from column 1 of the first line to column 3 of the third)
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 33, C);
        key(&mut a, 57, C);
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 33, C);
        key(&mut a, 33, C);
        key(&mut a, 45, C);
        typ(&mut a, "rk");
        assert_eq!(probe(&mut a, "text"), "adefabc\\ngjkl\\nmpqr\\n");
        assert_eq!(probe(&mut a, "caret"), "1");
        key(&mut a, 45, C);
        typ(&mut a, "ry");
        assert_eq!(probe(&mut a, "text"), "abcdefabc\\nghijkl\\nmnopqr\\n");
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 33, C);
        key(&mut a, 57, C);
        key(&mut a, 49, C);
        key(&mut a, 33, C);
        key(&mut a, 45, C);
        typ(&mut a, "rt");
        assert_eq!(probe(&mut a, "mini"), "String rectangle: ");
        typ(&mut a, "x");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "axcdefabc\\ngxijkl\\nmnopqr\\n");
    }

    /// #552: TAB on a heading folds its subtree (ending in `...`), shows its children, then all of it; S-TAB the
    /// whole buffer; C-f from a folded heading's end goes past the fold and C-b back; a search into a fold opens it.
    #[test]
    fn tab_folds_a_subtree_and_s_tab_the_buffer() {
        let t = "#+title: T\n* A\ntext a\n** A1\nkid text\n** A2\n* B\nb text\n";
        let (mut a, _r) = front("fold", &[("t.org", t)]);
        find_file(&mut a, "t.org");
        key(&mut a, 49, C);
        key(&mut a, 15, 0);
        assert_eq!(probe(&mut a, "echo"), "FOLDED");
        assert_eq!((probe(&mut a, "line.1"), probe(&mut a, "line.2")), ("* A".to_string(), "* B".to_string()));
        assert!(probe(&mut a, "line.1.seen").ends_with("A..."), "{}", probe(&mut a, "line.1.seen"));
        key(&mut a, 15, 0);
        assert_eq!(probe(&mut a, "echo"), "CHILDREN");
        let rows = |a: &mut App| (0..6).map(|n| probe(a, &format!("line.{n}"))).collect::<Vec<_>>();
        assert_eq!(rows(&mut a), ["#+title: T", "* A", "text a", "** A1", "** A2", "* B"]);
        assert!(probe(&mut a, "line.3.seen").ends_with("A1..."));
        key(&mut a, 15, 0);
        assert_eq!(probe(&mut a, "echo"), "SUBTREE");
        assert_eq!(probe(&mut a, "line.4"), "kid text");
        key(&mut a, 15, 0);
        assert_eq!(probe(&mut a, "echo"), "FOLDED");
        assert_eq!(probe(&mut a, "text"), "#+title: T\\n* A\\ntext a\\n** A1\\nkid text\\n** A2\\n* B\\nb text\\n", "the text as it was");
        // (C-f at the folded heading's end: past the fold, to * B; C-b: back to the heading's end)
        key(&mut a, 18, C);
        assert_eq!(probe(&mut a, "caret"), "14");
        key(&mut a, 33, C);
        assert_eq!(probe(&mut a, "caret"), "43");
        key(&mut a, 48, C);
        assert_eq!(probe(&mut a, "caret"), "14");
        key(&mut a, 15, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "OVERVIEW");
        assert_eq!(rows(&mut a)[..4], ["#+title: T", "* A", "* B", ""]);
        key(&mut a, 15, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "CONTENTS...");
        assert_eq!(rows(&mut a), ["#+title: T", "* A", "** A1", "** A2", "* B", ""]);
        key(&mut a, 15, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "SHOW ALL");
        assert_eq!(probe(&mut a, "line.4"), "kid text");
        // (a search landing in a fold opens it)
        key(&mut a, 15, KEYMOD_SHIFT);
        key(&mut a, 31, C);
        typ(&mut a, "kid");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "line.4"), "kid text");
    }

    /// S-TAB from deep inside the buffer (the caret in a level-3 heading's text, its level-1 and level-2 headings open
    /// above it) folds the whole buffer to its top headings, as org-global-cycle does wherever point is; the caret is
    /// drawn on the top heading that holds it.
    #[test]
    fn s_tab_folds_the_buffer_from_deep_inside_a_subtree() {
        let t = "* A\na text\n** A1\n*** A1a\ndeep text\n** A2\n* B\nb text\n";
        let (mut a, _r) = front("deepfold", &[("d.org", t)]);
        find_file(&mut a, "d.org");
        let deep = t.find("deep").unwrap() + 2;
        cur(&mut a).doc.buf.set_caret(deep, false);
        key(&mut a, 15, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "OVERVIEW");
        let rows = |a: &mut App| (0..3).map(|n| probe(a, &format!("line.{n}"))).collect::<Vec<_>>();
        assert_eq!(rows(&mut a), ["* A", "* B", ""]);
        assert_eq!(probe(&mut a, "caret"), "3", "the caret at * A's end, where the fold hangs");
        // (the next two as from anywhere: every heading, then everything)
        key(&mut a, 15, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "CONTENTS...");
        key(&mut a, 15, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "SHOW ALL");
        assert_eq!(probe(&mut a, "line.4"), "deep text");
        assert_eq!(probe(&mut a, "text"), t.replace('\n', "\\n"), "the text as it was");
    }

    /// Ctrl or Command with + (or =) and - change the text size at once, kept in grimacs.ini; no keys follow them (a
    /// `-` typed next is a dash), as they do C-x C-+.
    #[test]
    fn ctrl_or_command_with_plus_and_minus_change_the_text_size() {
        let (mut a, _r) = front("zoom", &[("z.org", "x\n")]);
        find_file(&mut a, "z.org");
        let pct = |a: &mut App| crate::grimacscmd::text_scale_pct(&st(a).ini);
        let before = pct(&mut a);
        key(&mut a, 13, C);
        let up = pct(&mut a);
        assert!(up > before, "{before} -> {up}");
        assert_eq!(probe(&mut a, "echo"), format!("Text size {up}%"));
        typ(&mut a, "-");
        assert_eq!(pct(&mut a), up, "a dash typed is a dash");
        assert!(probe(&mut a, "text").starts_with('-'), "{}", probe(&mut a, "text"));
        key(&mut a, 12, C);
        assert_eq!(pct(&mut a), before);
        key(&mut a, 13, KEYMOD_SHIFT | C);
        assert_eq!(pct(&mut a), up, "C-+ as C-=");
        key(&mut a, 12, KEYMOD_META);
        assert_eq!(pct(&mut a), before, "Command with - (s--)");
        key(&mut a, 13, KEYMOD_META);
        assert_eq!(pct(&mut a), up, "Command with = (s-=)");
        // (C-x C-+ still offers +, - and 0 after it)
        key(&mut a, 45, C);
        key(&mut a, 13, KEYMOD_SHIFT | C);
        assert!(probe(&mut a, "echo").contains("Use +,-,0"), "{}", probe(&mut a, "echo"));
    }

    /// #552: M-Up and M-Down move a subtree past its sibling (a fold goes with it), M-S-Right and M-S-Left change the
    /// level of every heading of a subtree; at a limit Org's words.
    #[test]
    fn subtrees_move_and_change_level() {
        let (mut a, _r) = front("subtree", &[("m.org", "* A\na\n* B\nb\n** B1\n* C\n")]);
        find_file(&mut a, "m.org");
        key(&mut a, 103, M);
        assert_eq!(probe(&mut a, "echo"), "Cannot move past superior level or buffer limit");
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 103, M);
        assert_eq!(probe(&mut a, "text"), "* B\\nb\\n** B1\\n* A\\na\\n* C\\n");
        assert_eq!(probe(&mut a, "caret"), "0");
        key(&mut a, 108, M);
        key(&mut a, 108, M);
        assert_eq!(probe(&mut a, "text"), "* A\\na\\n* C\\n* B\\nb\\n** B1\\n");
        key(&mut a, 106, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "text"), "* A\\na\\n* C\\n** B\\nb\\n*** B1\\n");
        key(&mut a, 105, M | KEYMOD_SHIFT);
        key(&mut a, 105, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "echo"), "Cannot promote to level 0");
        assert_eq!(probe(&mut a, "text"), "* A\\na\\n* C\\n* B\\nb\\n** B1\\n");
        // (folded, B moves up past C and stays folded)
        key(&mut a, 15, 0);
        key(&mut a, 103, M);
        assert_eq!(probe(&mut a, "text"), "* A\\na\\n* B\\nb\\n** B1\\n* C\\n");
        assert_eq!((probe(&mut a, "line.2"), probe(&mut a, "line.3")), ("* B".to_string(), "* C".to_string()));
    }

    /// #552: on an Org heading S-Up and S-Down step its priority ([#B] first, past [#A] or [#C] none), S-Right and
    /// S-Left its TODO keyword; cookies count checkboxes (C-c C-c) and child TODOs (C-c C-t). Off a heading S-Up
    /// selects.
    #[test]
    fn priorities_todo_keywords_and_cookies() {
        let (mut a, _r) = front("prio", &[("p.org", "* TODO Task\n* Shop [/]\n- [ ] milk\n- [ ] eggs\n* Plan [%]\n** TODO x\n** DONE y\n")]);
        find_file(&mut a, "p.org");
        key(&mut a, 103, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* TODO [#B] Task");
        key(&mut a, 103, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* TODO [#A] Task");
        key(&mut a, 103, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* TODO Task");
        key(&mut a, 108, KEYMOD_SHIFT);
        key(&mut a, 108, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* TODO [#C] Task");
        key(&mut a, 108, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* TODO Task");
        key(&mut a, 106, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* DONE Task");
        key(&mut a, 105, KEYMOD_SHIFT);
        key(&mut a, 105, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* Task");
        key(&mut a, 105, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "line.0"), "* DONE Task", "back from none: the last keyword");
        // (cookies)
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 46, C);
        key(&mut a, 46, C);
        assert_eq!((probe(&mut a, "line.1"), probe(&mut a, "line.2")), ("* Shop [1/2]".to_string(), "- [X] milk".to_string()));
        for _ in 0..3 {
            key(&mut a, 49, C);
        }
        key(&mut a, 46, C);
        key(&mut a, 20, C);
        assert_eq!((probe(&mut a, "line.4"), probe(&mut a, "line.5")), ("* Plan [100%]".to_string(), "** DONE x".to_string()));
        // (off a heading, S-Up selects)
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 103, KEYMOD_SHIFT);
        assert_ne!(probe(&mut a, "selection"), "");
    }

    /// #552: C-x n s shows the subtree only (Narrow in the mode line), the caret kept inside it, what is typed at its
    /// end inside; a search outside it finds nothing; C-x n w widens; C-x n n narrows to the region's lines.
    #[test]
    fn narrowing_to_a_subtree_and_a_region() {
        let (mut a, _r) = front("narrow", &[("n.org", "intro\n* A\na text\n* B\nb text\n")]);
        find_file(&mut a, "n.org");
        key(&mut a, 49, C);
        key(&mut a, 49, C);
        key(&mut a, 45, C);
        typ(&mut a, "ns");
        assert_eq!((probe(&mut a, "line.0"), probe(&mut a, "line.1"), probe(&mut a, "lines")), ("* A".to_string(), "a text".to_string(), "2".to_string()));
        assert!(probe(&mut a, "modeline").ends_with("(Org Narrow)"), "{}", probe(&mut a, "modeline"));
        key(&mut a, 52, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "caret"), "16");
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "line.1"), "a textx");
        key(&mut a, 51, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "caret"), "6");
        key(&mut a, 31, C);
        typ(&mut a, "b text");
        assert_eq!(probe(&mut a, "caret"), "6", "outside the narrowing: no match");
        key(&mut a, 34, C);
        key(&mut a, 45, C);
        typ(&mut a, "nw");
        assert_eq!(probe(&mut a, "line.0"), "intro");
        assert!(probe(&mut a, "modeline").ends_with("(Org)"));
        key(&mut a, 51, M | KEYMOD_SHIFT);
        key(&mut a, 57, C);
        key(&mut a, 49, C);
        key(&mut a, 45, C);
        typ(&mut a, "nn");
        assert_eq!((probe(&mut a, "line.0"), probe(&mut a, "line.1"), probe(&mut a, "lines")), ("intro".to_string(), "* A".to_string(), "2".to_string()));
    }

    /// dread on C-x d: Notes listed (its folders first, `..` above them), point moved with n, p and M->, a note
    /// opened with RET, a folder made, a note moved into a folder, a file copied, one moved to the trash after a
    /// yes-or-no (never deleted: Files' Trash holds it with its record); `^`
    /// up to the data folder, whose own folders and settings are not listed, nothing written outside Notes; q back.
    #[test]
    fn dread_lists_and_acts_inside_notes() {
        let (mut a, r) = front("dread", &[("a.org", "* a\n"), ("b.md", "# b\n")]);
        std::fs::create_dir_all(r.join("notes/posts")).unwrap();
        std::fs::create_dir_all(r.join("notebooks")).unwrap();
        find_file(&mut a, "a.org");
        key(&mut a, 45, C);
        typ(&mut a, "d");
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "mini.input")), ("Dread (directory): ".into(), "/notes/".into()));
        // (the folders offered: Notes and what is below it, never Grimoire's own)
        assert_eq!((probe(&mut a, "mini.row.1"), probe(&mut a, "mini.row.2"), probe(&mut a, "mini.count")), ("/notes/".into(), "/notes/posts/".into(), "1/2".into()));
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "mode"), probe(&mut a, "buffer"), probe(&mut a, "dread.dir")), ("dread".into(), "notes/".into(), "/notes".into()));
        assert_eq!(probe(&mut a, "dread.entries"), "..,posts,a.org,b.md".replace(',', ", "));
        assert_eq!(probe(&mut a, "dread.sel"), "a.org", "point on the note dread was asked from");
        assert!(probe(&mut a, "modeline").contains("(dread)"));
        typ(&mut a, "p");
        assert_eq!(probe(&mut a, "selection"), "posts/", "point's name shown inverse");
        typ(&mut a, "n");
        assert_eq!(probe(&mut a, "dread.sel"), "a.org");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "buffer"), "a.org");
        key(&mut a, 45, C);
        typ(&mut a, "d");
        key(&mut a, RET, 0);
        // + makes a folder
        key(&mut a, 13, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "mini"), "Create directory: ");
        typ(&mut a, "new");
        key(&mut a, RET, 0);
        assert!(r.join("notes/new").is_dir());
        assert_eq!(probe(&mut a, "dread.sel"), "new");
        // R moves b.md into posts
        key(&mut a, 52, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "dread.sel"), "b.md");
        key(&mut a, 19, KEYMOD_SHIFT);
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "mini.input")), ("Rename b.md to: ".into(), "b.md".into()));
        key(&mut a, 30, C);
        key(&mut a, 37, C);
        typ(&mut a, "posts/");
        key(&mut a, RET, 0);
        assert!(r.join("notes/posts/b.md").is_file() && !r.join("notes/b.md").exists());
        // C copies a.org to c.org; m, d, u mark; x moves what d flagged to the trash after "yes"
        typ(&mut a, "p");
        key(&mut a, 52, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "dread.sel"), "a.org");
        key(&mut a, 46, KEYMOD_SHIFT);
        key(&mut a, 30, C);
        key(&mut a, 37, C);
        typ(&mut a, "c.org");
        key(&mut a, RET, 0);
        assert_eq!(std::fs::read_to_string(r.join("notes/c.org")).unwrap(), "* a\n");
        assert_eq!(probe(&mut a, "dread.entries"), "..,new,posts,a.org,c.org".replace(',', ", "));
        key(&mut a, 52, M | KEYMOD_SHIFT);
        typ(&mut a, "d");
        assert_eq!(probe(&mut a, "dread.entries"), "..,new,posts,a.org,Dc.org".replace(',', ", "));
        assert!(probe(&mut a, "text").contains("\\nD - "), "the mark in the line");
        typ(&mut a, "x");
        assert_eq!(probe(&mut a, "mini"), "Move c.org to the trash? (yes or no) ");
        // (y is not yes: nothing moved, the question asked again)
        typ(&mut a, "y");
        key(&mut a, RET, 0);
        assert!(r.join("notes/c.org").is_file());
        assert_eq!(probe(&mut a, "mini"), "Move c.org to the trash? (yes or no) ");
        typ(&mut a, "yes");
        key(&mut a, RET, 0);
        assert!(!r.join("notes/c.org").exists());
        // (in the trash, in an entry of its own beside its record, as Files' Delete leaves it: never deleted)
        let kept: Vec<std::path::PathBuf> = std::fs::read_dir(r.join("trash"))
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("files-")))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(std::fs::read_to_string(kept[0].join("c.org")).unwrap(), "* a\n");
        assert!(kept[0].join(".grimoire-trash").is_file(), "its record");
        assert!(probe(&mut a, "echo").starts_with("Moved to "), "{}", probe(&mut a, "echo"));
        assert_eq!(probe(&mut a, "dread.entries"), "..,new,posts,a.org".replace(',', ", "));
        // point follows the caret another command moved (C-s): m marks the line the caret is on
        key(&mut a, 51, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "dread.sel"), "..");
        key(&mut a, 31, C);
        typ(&mut a, "a.org");
        key(&mut a, RET, 0);
        typ(&mut a, "m");
        assert_eq!(probe(&mut a, "dread.entries"), "..,new,posts,*a.org".replace(',', ", "));
        typ(&mut a, "U");
        assert_eq!(probe(&mut a, "dread.entries"), "..,new,posts,a.org".replace(',', ", "));
        // ^ to the data folder: Grimoire's own folders and its .ini files are not listed; nothing written there
        key(&mut a, 7, KEYMOD_SHIFT);
        assert_eq!((probe(&mut a, "dread.dir"), probe(&mut a, "dread.sel")), ("/".into(), "notes".into()));
        let top = probe(&mut a, "dread.entries");
        assert!(!top.contains("notebooks") && !top.contains(".ini") && top.contains("notes"), "{top}");
        key(&mut a, 19, KEYMOD_SHIFT);
        key(&mut a, 30, C);
        key(&mut a, 37, C);
        typ(&mut a, "x");
        key(&mut a, RET, 0);
        assert!(r.join("notes").is_dir() && !r.join("x").exists());
        assert_eq!(probe(&mut a, "echo"), "dread writes inside Notes only.");
        // C-x d stays inside the data folder; q goes back to the buffer it came from
        key(&mut a, 45, C);
        typ(&mut a, "d");
        key(&mut a, 30, C);
        key(&mut a, 37, C);
        typ(&mut a, "/../..");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "dread stays inside Grimoire's data folder.");
        typ(&mut a, "q");
        assert_eq!(probe(&mut a, "buffer"), "a.org");
        // from a note in a folder, C-x d offers that folder (Emacs's default directory), point on the note
        find_file(&mut a, "posts/b.md");
        assert_eq!(probe(&mut a, "file"), "posts/b.md");
        key(&mut a, 45, C);
        typ(&mut a, "d");
        assert_eq!(probe(&mut a, "mini.input"), "/notes/posts/");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "dread.dir"), probe(&mut a, "dread.sel")), ("/notes/posts".into(), "b.md".into()));
    }

    // ---- the init file (grimacsinit.rs, grimacsrun.rs) ----

    /// Grimacs in front over a data folder of its own whose `grimacs/init.el` is `init` (before the first open).
    fn front_init(tag: &str, init: &str, files: &[(&str, &str)]) -> (App, std::path::PathBuf) {
        let r = std::env::temp_dir().join(format!("grimoire-grimacs-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("grimacs")).unwrap();
        std::fs::write(r.join("grimacs/init.el"), init).unwrap();
        front_in(&r, files)
    }

    fn mx(a: &mut App, name: &str) {
        key(a, 45, M);
        typ(a, name);
        key(a, RET, 0);
    }

    /// #610: org-roam-link-auto-replace: a save of an Org note makes its roam: links that name one node id: links
    /// (by the title or an alias, a description kept), and one undo step takes them back; a name two nodes have is
    /// left and said; the idle write leaves the link the caret is in; a Markdown note, and the init file's
    /// `(setq org-roam-link-auto-replace nil)`, keep them.
    #[test]
    fn a_save_makes_roam_links_id_links() {
        let g = ":PROPERTIES:\n:ID:       G1\n:ROAM_ALIASES: Plot\n:END:\n#+title: Garden plan\n";
        let t1 = ":PROPERTIES:\n:ID:       T1\n:END:\n#+title: Twice\n";
        let t2 = ":PROPERTIES:\n:ID:       T2\n:ROAM_ALIASES: Twice\n:END:\n#+title: Other\n";
        let files = [("g.org", g), ("t1.org", t1), ("t2.org", t2), ("w.org", "#+title: W\n"), ("m.md", "x\n")];
        let links = "[[roam:Garden plan]] [[roam:Plot][my plot]] [[roam:Twice]] [[roam:None]]";
        let (mut a, r) = front("roamsave", &files);
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        typ(&mut a, links);
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        let made = "#+title: W\n[[id:G1][Garden plan]] [[id:G1][my plot]] [[roam:Twice]] [[roam:None]]";
        assert_eq!(std::fs::read_to_string(r.join("notes/w.org")).unwrap(), made);
        assert!(probe(&mut a, "messages").contains("Multiple nodes exist with title or alias \"Twice\""), "{}", probe(&mut a, "messages"));
        assert_eq!(probe(&mut a, "caret"), made.len().to_string(), "the caret after the links");
        // one undo step takes them back
        key(&mut a, 53, C);
        assert_eq!(probe(&mut a, "text"), format!("#+title: W\\n{links}"));
        assert_eq!(probe(&mut a, "dirty"), "1");
        // the idle write: the link the caret is in is being typed, and left
        key(&mut a, 30, C);
        for _ in 0..3 {
            key(&mut a, 33, C);
        }
        grimacs_tick(&mut a, now_ms().wrapping_add(SAVE_IDLE_MS + 500));
        assert_eq!(probe(&mut a, "dirty"), "0");
        let idle = "#+title: W\n[[roam:Garden plan]] [[id:G1][my plot]] [[roam:Twice]] [[roam:None]]";
        assert_eq!(std::fs::read_to_string(r.join("notes/w.org")).unwrap(), idle);
        assert_eq!(probe(&mut a, "caret"), "14");
        // a Markdown note keeps them (md-roam)
        find_file(&mut a, "m.md");
        typ(&mut a, "[[roam:Plot]] ");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(std::fs::read_to_string(r.join("notes/m.md")).unwrap(), "[[roam:Plot]] x\n");
        let (mut a, r) = front_init("roamsave-nil", "(setq org-roam-link-auto-replace nil)\n", &files);
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        typ(&mut a, "[[roam:Plot]]");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert_eq!(std::fs::read_to_string(r.join("notes/w.org")).unwrap(), "#+title: W\n[[roam:Plot]]");
    }

    /// #610: org-roam-node-display-template from the init file (the manual's example): node-find's rows are the
    /// template's text (the title padded to `*`'s columns, the tags after `#` cut to 10), the minibuffer matches that
    /// text (`home` finds the node by its tag), an alias's row is its alias, and C-c n i takes the alias picked as
    /// the link's description. A function is a note, and the rows stay the titles.
    #[test]
    fn the_display_template_makes_node_find_s_rows() {
        let init = "(setq org-roam-node-display-template (concat \"${title:*} \" (propertize \"${tags:10}\" 'face 'org-tag)))\n";
        let p = ":PROPERTIES:\n:ID:       P1\n:ROAM_ALIASES: Plot\n:END:\n#+title: Garden plan\n#+filetags: :garden:home:\n";
        let files = [("p.org", p), ("w.org", "#+title: Work\n")];
        let (mut a, _r) = front_init("tmpl", init, &files);
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()));
        find_file(&mut a, "w.org");
        key(&mut a, 107, 0);
        key(&mut a, 46, C);
        typ(&mut a, "nf");
        // (what is cut is matched whole: `home`, the tag past the 10 columns)
        typ(&mut a, "home");
        let cols = mini_cols(&mut a);
        let row = probe(&mut a, "mini.row.1");
        assert!(row.starts_with("Garden plan  ") && row.ends_with(" #garden #h"), "{row:?}");
        // (org-roam's own count of the template is 14 columns, "0 10" and the 10 of the tags: the title has the row's
        // width less one, less 14)
        assert_eq!(row.chars().count(), (cols - 1 - 14) + 1 + 10);
        let row2 = probe(&mut a, "mini.row.2");
        assert!(row2.starts_with("Plot  ") && row2.ends_with(" #garden #h"), "{row2:?}");
        assert_eq!(probe(&mut a, "mini.row.3"), "[Create] home");
        key(&mut a, 34, C);
        key(&mut a, 46, C);
        typ(&mut a, "ni");
        typ(&mut a, "plot");
        assert!(probe(&mut a, "mini.row.1").starts_with("Plot  "));
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "text"), "#+title: Work[[id:P1][Plot]]\\n");
        let (mut a, _r) = front_init("tmpl-fn", "(setq org-roam-node-display-template #'my-format)\n", &files);
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "1".into()));
        key(&mut a, 46, C);
        typ(&mut a, "nf");
        typ(&mut a, "garden");
        assert_eq!(probe(&mut a, "mini.row.1"), "Garden plan");
    }

    /// The notes completion at point completes from (#610): Harbour (H1), Garden plan (G1, alias Plot), Gardening
    /// (GN), Vegetable garden (V1), and Twice, a title (T1) and another node's alias (T2).
    fn capf_notes() -> Vec<(&'static str, &'static str)> {
        vec![
            ("h.org", ":PROPERTIES:\n:ID:       H1\n:END:\n#+title: Harbour\n"),
            ("g.org", ":PROPERTIES:\n:ID:       G1\n:ROAM_ALIASES: Plot\n:END:\n#+title: Garden plan\n"),
            ("gn.org", ":PROPERTIES:\n:ID:       GN\n:END:\n#+title: Gardening\n"),
            ("v.org", ":PROPERTIES:\n:ID:       V1\n:END:\n#+title: Vegetable garden\n"),
            ("t1.org", ":PROPERTIES:\n:ID:       T1\n:END:\n#+title: Twice\n"),
            ("t2.org", ":PROPERTIES:\n:ID:       T2\n:ROAM_ALIASES: Twice\n:END:\n#+title: Other\n"),
            ("w.org", "#+title: W\n"),
            ("m.md", "x\n"),
        ]
    }

    /// `[[]]` typed and the caret put inside it.
    fn brackets(a: &mut App) {
        typ(a, "[[]]");
        key(a, 48, C);
        key(a, 48, C);
    }

    /// The tick `ms` after now, input drained (nothing more typed).
    fn pause(a: &mut App, ms: u32) {
        a.input_drained = true;
        grimacs_tick(a, now_ms().wrapping_add(ms));
        a.input_drained = false;
    }

    /// #610 under Evil: with the popup up in insert state, Esc closes it and the state is normal (evil-normal-state);
    /// C-n (evil-complete-next in Evil's insert map, which corfu reaches only by remapping next-line) closes it and
    /// goes on, the selection not moved; the arrows, M-n, RET and TAB stay the popup's. An init file that takes C-n
    /// out of evil's insert map gives it back to the popup, as corfu's remap then reaches it.
    #[test]
    fn under_evil_the_popup_leaves_evil_its_keys() {
        let mut files = capf_notes();
        files.push(("e.org", "#+title: E\n\nlast\n"));
        let (mut a, _r) = front_init("capf-evil", "(evil-mode 1)\n", &files);
        find_file(&mut a, "e.org");
        assert_eq!(probe(&mut a, "evil"), "normal");
        key(&mut a, 108, 0);
        typ(&mut a, "i");
        assert_eq!(probe(&mut a, "evil"), "insert");
        let open = |a: &mut App| {
            brackets(a);
            typ(a, "gar");
            key(a, 15, M);
            assert_eq!(probe(a, "corfu"), "3");
            assert_eq!(probe(a, "corfu.sel"), "1");
        };
        // the arrows and M-n move it, RET takes it
        open(&mut a);
        key(&mut a, 108, 0);
        assert_eq!(probe(&mut a, "corfu.sel"), "2");
        key(&mut a, 49, M);
        assert_eq!(probe(&mut a, "corfu.sel"), "3");
        key(&mut a, 103, 0);
        assert_eq!(probe(&mut a, "corfu.sel"), "2");
        key(&mut a, RET, 0);
        assert!(probe(&mut a, "text").contains("[[id:G1][Garden plan]]"), "{}", probe(&mut a, "text"));
        assert_eq!((probe(&mut a, "corfu"), probe(&mut a, "evil")), (String::new(), "insert".into()));
        // TAB takes it
        typ(&mut a, " ");
        open(&mut a);
        key(&mut a, 15, 0);
        assert!(probe(&mut a, "text").contains("[[id:GN][Gardening]]"), "{}", probe(&mut a, "text"));
        // C-n: Evil's; the popup closed, its selection where it was, the key gone on (evil-complete-next, #607:
        // "Garden" completed from the buffer's words, never the popup's id link)
        typ(&mut a, " ");
        open(&mut a);
        let before = (probe(&mut a, "text"), probe(&mut a, "caret"));
        key(&mut a, 49, C);
        assert_eq!(probe(&mut a, "corfu"), "", "C-n closed it");
        assert_ne!((probe(&mut a, "text"), probe(&mut a, "caret")), before, "C-n went on");
        assert!(probe(&mut a, "text").contains("[[id:GN][Gardening]] [[Gardening]]\\n"), "nothing taken: {}", probe(&mut a, "text"));
        // Esc: the popup closed and normal state
        key(&mut a, 107, 0);
        typ(&mut a, " ");
        open(&mut a);
        key(&mut a, 1, 0);
        assert_eq!((probe(&mut a, "corfu"), probe(&mut a, "evil")), (String::new(), "normal".into()));
        // with Evil off, C-n is the popup's
        mx(&mut a, "evil-mode");
        assert!(probe(&mut a, "echo").starts_with("Evil mode disabled"), "{}", probe(&mut a, "echo"));
        key(&mut a, 107, 0);
        typ(&mut a, " ");
        open(&mut a);
        key(&mut a, 49, C);
        assert_eq!((probe(&mut a, "corfu"), probe(&mut a, "corfu.sel")), ("3".into(), "2".into()));
        key(&mut a, 34, C);

        // C-n taken out of evil's insert map: corfu's remap reaches it
        let (mut a, _r) = front_init("capf-evil-nil", "(evil-mode 1)\n(define-key evil-insert-state-map (kbd \"C-n\") nil)\n", &files);
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()));
        find_file(&mut a, "e.org");
        key(&mut a, 108, 0);
        typ(&mut a, "i");
        open(&mut a);
        key(&mut a, 49, C);
        assert_eq!((probe(&mut a, "corfu"), probe(&mut a, "corfu.sel")), ("3".into(), "2".into()));
    }

    /// #610: M-TAB in `[[...]]` (org-roam-complete-link-at-point): one title found is taken at once and made an id
    /// link, the caret after its `]]`, one undo step; nothing found says "No match"; a whole title says "Sole match"
    /// (one two nodes have is put in and said, as org-roam's user-error leaves it); several put in the part they share
    /// and open corfu's popup, its keys (C-n, C-p and the arrows never round, C-g, Esc, RET, TAB, M-TAB), typing
    /// narrowing it once input pauses, a tap on a row, a press elsewhere and a move out of the field closing it.
    /// A `.md` note gets md-roam's `[[Title]]`; org-roam-completion-everywhere completes a word.
    #[test]
    fn completion_at_point_in_a_link() {
        let (mut a, _r) = front("capf", &capf_notes());
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        brackets(&mut a);
        typ(&mut a, "harb");
        key(&mut a, 15, M);
        let one = "#+title: W\n[[id:H1][Harbour]]";
        assert_eq!(probe(&mut a, "text"), one.replace('\n', "\\n"));
        assert_eq!((probe(&mut a, "caret"), probe(&mut a, "corfu")), (one.len().to_string(), String::new()));
        key(&mut a, 53, C);
        assert_eq!(probe(&mut a, "text"), "#+title: W\\n[[harb]]", "one undo step");
        key(&mut a, 107, 0);
        typ(&mut a, " [[roam:]]");
        key(&mut a, 48, C);
        key(&mut a, 48, C);
        typ(&mut a, "zq");
        key(&mut a, 15, M);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "corfu")), ("No match".into(), String::new()));
        for _ in 0..2 {
            key(&mut a, 14, 0);
        }
        // several: the part they start with put in ("gar" to "Garden"), the popup in corfu's order
        typ(&mut a, "gar");
        key(&mut a, 15, M);
        assert!(probe(&mut a, "text").ends_with("[[roam:Garden]]"), "{}", probe(&mut a, "text"));
        assert_eq!(probe(&mut a, "corfu"), "3");
        let rows: Vec<String> = (1..=3).map(|k| probe(&mut a, &format!("corfu.row.{k}"))).collect();
        assert_eq!(rows, ["Gardening", "Garden plan", "Vegetable garden"]);
        assert_eq!(probe(&mut a, "corfu.sel"), "1");
        for (k, m, sel) in [(49, C, "2"), (25, C, "1"), (25, C, "1"), (108, 0, "2"), (108, 0, "3"), (108, 0, "3"), (103, 0, "2")] {
            key(&mut a, k, m);
            assert_eq!(probe(&mut a, "corfu.sel"), sel, "{k}");
        }
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "corfu"), "", "C-g");
        assert!(probe(&mut a, "text").ends_with("[[roam:Garden]]"));
        key(&mut a, 15, M);
        key(&mut a, 1, 0);
        assert_eq!(probe(&mut a, "corfu"), "", "Esc");
        // RET takes the selected one: the roam: link made an id link from its `[[`
        key(&mut a, 15, M);
        key(&mut a, 49, C);
        key(&mut a, RET, 0);
        let two = "#+title: W\n[[harb]] [[id:G1][Garden plan]]";
        assert_eq!(probe(&mut a, "text"), two.replace('\n', "\\n"));
        assert_eq!((probe(&mut a, "caret"), probe(&mut a, "corfu")), (two.len().to_string(), String::new()));
        // typing narrows it once input pauses (never while keys come); TAB takes it
        typ(&mut a, " ");
        brackets(&mut a);
        typ(&mut a, "gar");
        key(&mut a, 15, M);
        typ(&mut a, "i");
        assert_eq!(probe(&mut a, "corfu"), "3", "found again only once typing pauses");
        pause(&mut a, 0);
        assert_eq!((probe(&mut a, "corfu"), probe(&mut a, "corfu.row.1")), ("1".into(), "Gardening".into()));
        key(&mut a, 15, 0);
        assert!(probe(&mut a, "text").ends_with(" [[id:GN][Gardening]]"), "{}", probe(&mut a, "text"));
        // a typed space that finds nothing: the "No match" row (corfu-quit-no-match's separator); a letter that finds
        // nothing closes it
        typ(&mut a, " ");
        brackets(&mut a);
        typ(&mut a, "gar");
        key(&mut a, 15, M);
        typ(&mut a, "x y");
        pause(&mut a, 0);
        assert_eq!(probe(&mut a, "corfu"), "0");
        for _ in 0..3 {
            key(&mut a, 14, 0);
        }
        typ(&mut a, "q");
        pause(&mut a, 0);
        assert_eq!(probe(&mut a, "corfu"), "");
        key(&mut a, 14, 0);
        // a tap on a row takes it; a press elsewhere, and a move out of the field, close it
        key(&mut a, 15, M);
        let (x, y) = grimacs_control_point(&a, "corfu.row.2").unwrap();
        for t in [InType::TouchDown, InType::TouchUp] {
            grimacs_event(&mut a, &InEvent { type_: t, x, y, ..Default::default() });
        }
        assert!(probe(&mut a, "text").ends_with(" [[id:G1][Garden plan]]"), "{}", probe(&mut a, "text"));
        typ(&mut a, " ");
        brackets(&mut a);
        typ(&mut a, "gar");
        key(&mut a, 15, M);
        let (x, y) = grimacs_control_point(&a, "line.0").unwrap();
        grimacs_event(&mut a, &InEvent { type_: InType::TouchDown, x: x + 30.0, y, ..Default::default() });
        assert_eq!(probe(&mut a, "corfu"), "", "a press elsewhere");
        grimacs_event(&mut a, &InEvent { type_: InType::TouchUp, x: x + 30.0, y, ..Default::default() });
        key(&mut a, 52, M | S);
        key(&mut a, 48, C);
        key(&mut a, 48, C);
        key(&mut a, 15, M);
        assert_eq!(probe(&mut a, "corfu"), "3");
        key(&mut a, 18, C);
        assert_eq!(probe(&mut a, "corfu"), "", "C-e: the caret out of the field");
        // a whole title: Sole match; one two nodes have: put in, and said
        key(&mut a, 48, C);
        key(&mut a, 48, C);
        for _ in 0..6 {
            key(&mut a, 14, 0);
        }
        typ(&mut a, "Harbour");
        key(&mut a, 15, M);
        assert_eq!(probe(&mut a, "echo"), "Sole match");
        assert!(probe(&mut a, "text").ends_with(" [[id:H1][Harbour]]"), "{}", probe(&mut a, "text"));
        typ(&mut a, " ");
        brackets(&mut a);
        typ(&mut a, "Twice");
        key(&mut a, 15, M);
        assert!(probe(&mut a, "text").ends_with(" [[Twice]]"), "{}", probe(&mut a, "text"));
        assert_eq!(probe(&mut a, "echo"), "Multiple nodes exist with title or alias \"Twice\"");
        // md-roam: `[[Title]]`, the caret after it
        find_file(&mut a, "m.md");
        brackets(&mut a);
        typ(&mut a, "harb");
        key(&mut a, 15, M);
        assert_eq!((probe(&mut a, "text"), probe(&mut a, "caret")), ("[[Harbour]]x\\n".into(), "11".into()));
        // org-roam-completion-everywhere: a word (nothing without it)
        find_file(&mut a, "w.org");
        key(&mut a, 107, 0);
        typ(&mut a, " plo");
        let before = probe(&mut a, "text");
        key(&mut a, 15, M);
        assert_eq!(probe(&mut a, "text"), before);
        let (mut a, _r) = front_init("capf-everywhere", "(setq org-roam-completion-everywhere t)\n", &capf_notes());
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        typ(&mut a, "A plo");
        key(&mut a, 15, M);
        assert_eq!(probe(&mut a, "text"), "#+title: W\\nA [[id:G1][Plot]]");
    }

    /// #610: corfu-auto with global-corfu-mode (the init file's): the popup opens by itself after
    /// corfu-auto-prefix characters (3) once typing pauses corfu-auto-delay (0.2 s), not before, not for two, not
    /// when nothing is found or its one title is the input; never without corfu-auto.
    #[test]
    fn corfu_auto_opens_the_popup_on_a_pause() {
        let (mut a, _r) = front_init("corfu-auto", "(use-package corfu\n  :custom (corfu-auto t)\n  :init (global-corfu-mode))\n", &capf_notes());
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()));
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        brackets(&mut a);
        typ(&mut a, "ga");
        pause(&mut a, 400);
        assert_eq!(probe(&mut a, "corfu"), "", "two characters");
        typ(&mut a, "r");
        pause(&mut a, 100);
        assert_eq!(probe(&mut a, "corfu"), "", "before the delay");
        pause(&mut a, 250);
        assert_eq!(probe(&mut a, "corfu"), "3");
        assert_eq!(probe(&mut a, "text"), "#+title: W\\n[[gar]]", "nothing put in");
        key(&mut a, 34, C);
        // (a delete starts it again)
        key(&mut a, 14, 0);
        typ(&mut a, "r");
        pause(&mut a, 250);
        assert_eq!(probe(&mut a, "corfu"), "3");
        key(&mut a, 34, C);
        key(&mut a, 18, C);
        for (typed, what) in [("[[zqx]]", "nothing found"), ("[[Harbour]]", "only the input")] {
            typ(&mut a, typed);
            key(&mut a, 48, C);
            key(&mut a, 48, C);
            key(&mut a, 14, 0);
            let last = typed.chars().rev().nth(2).unwrap().to_ascii_lowercase();
            typ(&mut a, &last.to_string());
            pause(&mut a, 250);
            assert_eq!(probe(&mut a, "corfu"), "", "{what}");
            key(&mut a, 18, C);
        }
        let (mut a, _r) = front("corfu-auto-off", &capf_notes());
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        brackets(&mut a);
        typ(&mut a, "gar");
        pause(&mut a, 250);
        assert_eq!(probe(&mut a, "corfu"), "", "corfu-auto is off by default");
    }

    /// #610: the popup on e-ink: it opens in one gray refresh of its rect, narrowing and the selection's moves are
    /// fast refreshes of what changed (settled in grays), and C-g refreshes exactly its rect, the lines under it drawn
    /// again; never the whole screen, the screen drawn whole the same as what was refreshed.
    #[test]
    fn the_popup_refreshes_only_what_it_covers() {
        let (mut a, _r) = front("capf-refresh", &capf_notes());
        #[cfg(feature = "sim")]
        {
            let (mut w, mut h) = (0, 0);
            crate::sim_sdl::display_set_orientation(0, &mut w, &mut h);
            (a.w, a.h) = (w, h);
            assert_eq!(canvas_init(&mut a.screen, w, h), 0);
            redraw(&mut a);
            app_flush(&mut a);
        }
        find_file(&mut a, "w.org");
        key(&mut a, 108, 0);
        typ(&mut a, "Some words.");
        for t in ["", "More words.", "", "And more.", ""] {
            key(&mut a, RET, 0);
            typ(&mut a, t);
        }
        for _ in 0..5 {
            key(&mut a, 103, 0);
        }
        key(&mut a, 102, 0);
        brackets(&mut a);
        typ(&mut a, "Garden");
        pause(&mut a, SETTLE_MS + 100);
        app_flush(&mut a);
        let whole = Rect::new(0, 0, a.w, a.h);
        let log = refreshed(&mut a, "open", |a| key(a, 15, M));
        let rect: Vec<i32> = probe(&mut a, "corfu.rect").split(' ').map(|v| v.parse().unwrap()).collect();
        let pr = Rect::new(rect[0], rect[1], rect[2], rect[3]);
        assert_eq!(log, vec![(pr, RefreshMode::Ui)], "one gray refresh of its rect");
        let body = st(&mut a).frame.body;
        assert!(rect_contains_rect(body, pr), "{pr:?} {body:?}");
        let log = refreshed(&mut a, "moved", |a| key(a, 49, C));
        assert!(!log.is_empty() && log.iter().all(|(r, m)| *m == RefreshMode::Fast && *r != whole && rect_contains_rect(pr, *r)), "{log:?}");
        let log = refreshed(&mut a, "narrowed", |a| {
            typ(a, "i");
            pause(a, 0);
        });
        assert!(!log.is_empty() && log.iter().all(|(r, m)| *m == RefreshMode::Fast && *r != whole && r.y >= body.y), "{log:?}");
        let rect: Vec<i32> = probe(&mut a, "corfu.rect").split(' ').map(|v| v.parse().unwrap()).collect();
        let pr = Rect::new(rect[0], rect[1], rect[2], rect[3]);
        pause(&mut a, SETTLE_MS + 100);
        app_flush(&mut a);
        let log = refreshed(&mut a, "closed", |a| key(a, 34, C));
        assert_eq!(log, vec![(pr, RefreshMode::Ui)], "exactly its rect");
    }

    /// #560: the init file's `(setq org-startup-indented nil)` starts an Org file without org-indent, one whose
    /// `#+STARTUP:` says indent with it; a hook's `#'org-indent-mode` turns it on (as Lisp's call does, never toggling
    /// it off); `(org-indent-mode -1)` in a hook's function turns it off in the buffer visited.
    #[test]
    fn the_init_file_decides_org_indent() {
        let files = [("p.org", "* One\nbody\n"), ("s.org", "#+startup: overview indent\n* One\nbody\n")];
        let (mut a, _r) = front_init("indent-nil", "(setq org-startup-indented nil)\n", &files);
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()));
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "indent"), "0");
        find_file(&mut a, "s.org");
        assert_eq!(probe(&mut a, "indent"), "1");
        let (mut a, _r) = front_init("indent-hook", "(add-hook 'org-mode-hook #'org-indent-mode)\n", &files);
        find_file(&mut a, "p.org");
        assert_eq!(probe(&mut a, "indent"), "1");
        let (mut a, _r) = front_init("indent-off", "(add-hook 'org-mode-hook (lambda () (org-indent-mode -1)))\n(org-indent-mode)\n", &files);
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()));
        find_file(&mut a, "s.org");
        assert_eq!(probe(&mut a, "indent"), "0");
    }

    /// The init file at the first open: its key runs its command (steps as if typed), a macro plays its keys, the
    /// reserved key stays, the errors are echoed and listed in *Warnings* with their headers.
    #[test]
    fn the_init_file_applies_at_the_first_open() {
        let init = "(setq which-key-idle-delay 0.5)\n(defun my/hi ()\n  \"Say hi.\"\n  (interactive)\n  (insert \"hi \")\n  (message \"done %s\" user-full-name))\n(setq user-full-name \"Ann\")\n(keymap-global-set \"C-c j\" #'my/hi)\n(keymap-global-set \"C-c k\" (kmacro \"C-a C-k\"))\n(keymap-global-set \"C-g\" #'undo)\n(doom-modeline-mode 1)\n";
        let (mut a, _r) = front_init("init-first", init, &[("w.md", "x\n")]);
        assert_eq!(probe(&mut a, "echo"), "/grimacs/init.el has errors (C-x b *Warnings*)");
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("1".into(), "1".into()));
        find_file(&mut a, "w.md");
        key(&mut a, 46, C);
        key(&mut a, 36, 0);
        assert_eq!((probe(&mut a, "text"), probe(&mut a, "echo")), ("hi x\\n".into(), "done Ann".into()));
        key(&mut a, 46, C);
        key(&mut a, 37, 0);
        assert_eq!(probe(&mut a, "text"), "\\n");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "echo"), "Quit");
        // C-h k tells it as it is, with the line
        key(&mut a, 35, C);
        key(&mut a, 37, 0);
        key(&mut a, 46, C);
        key(&mut a, 36, 0);
        assert_eq!(probe(&mut a, "echo"), "C-c j runs the command my/hi (init.el:8)");
        // which-key after the init file's delay
        key(&mut a, 46, C);
        let at = st(&mut a).prefix_at;
        grimacs_tick(&mut a, at.wrapping_add(600));
        assert_eq!(probe(&mut a, "whichkey"), "C-c");
        key(&mut a, 34, C);
        // M-x lists the command with its docstring
        mx(&mut a, "my/hi");
        assert_eq!(probe(&mut a, "text"), "hi \\n");
        // *Warnings* is there, for C-x b
        key(&mut a, 45, C);
        key(&mut a, 48, 0);
        key(&mut a, 9, KEYMOD_SHIFT);
        key(&mut a, 17, KEYMOD_SHIFT);
        typ(&mut a, "arnings");
        key(&mut a, 9, KEYMOD_SHIFT);
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "mode")), ("*Warnings*".into(), "Special".into()));
        assert!(probe(&mut a, "text").starts_with("Errors in /grimacs/init.el\\ninit.el:10: C-g can't be bound"), "{}", probe(&mut a, "text"));
    }

    /// *Warnings*: its headers and lines, RET visits the line, g reads the init file again.
    #[test]
    fn warnings_list_the_errors_and_visit_their_lines() {
        let init = "(setq a 1)\n(keymap-global-set \"C-c j\" #'org-todoo)\n(use-package magit)\n";
        let (mut a, r) = front_init("init-warn", init, &[]);
        crate::grimacsrun::warnings_show(&mut a);
        assert_eq!(probe(&mut a, "buffer"), "*Warnings*");
        assert_eq!(
            probe(&mut a, "text"),
            "Errors in /grimacs/init.el\\ninit.el:2: Not a command: org-todoo. Did you mean org-todo?\\n\\nNot in Grimacs (skipped)\\ninit.el:1: Not in Grimacs: a\\ninit.el:3: Package magit is not in Grimacs; its block is skipped\\n"
        );
        key(&mut a, 108, 0);
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "loc")), ("init.el".into(), "config:init.el".into()));
        assert_eq!(probe(&mut a, "caret"), "11");
        std::fs::write(r.join("grimacs/init.el"), "(setq which-key-idle-delay 2)\n").unwrap();
        key(&mut a, 45, C);
        key(&mut a, 48, 0);
        key(&mut a, 17, KEYMOD_SHIFT);
        key(&mut a, RET, 0);
        let _ = probe(&mut a, "buffer");
        crate::grimacsrun::warnings_show(&mut a);
        key(&mut a, 34, 0);
        assert_eq!((probe(&mut a, "echo"), probe(&mut a, "init.errors")), ("Loaded /grimacs/init.el".into(), "0".into()));
    }

    /// C-c I with no init file: the starter, unsaved, written by the 2 s write; C-c C-e applies it; C-x C-e applies
    /// one form; a form that is none of the init file's keeps the no-Lisp line.
    #[test]
    fn the_starter_and_applying_it() {
        let (mut a, r) = front("init-starter", &[]);
        key(&mut a, 46, C);
        key(&mut a, 23, KEYMOD_SHIFT);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "mode"), probe(&mut a, "dirty")), ("init.el".into(), "Emacs-Lisp".into(), "1".into()));
        assert_eq!(probe(&mut a, "echo"), "A starter init file. C-c C-e applies it.");
        grimacs_tick(&mut a, now_ms().wrapping_add(SAVE_IDLE_MS + 500));
        assert_eq!(std::fs::read_to_string(r.join("grimacs/init.el")).unwrap(), crate::grimacsinit::STARTER);
        key(&mut a, 46, C);
        key(&mut a, 18, C);
        assert_eq!(probe(&mut a, "echo"), "Loaded /grimacs/init.el");
        assert_eq!(probe(&mut a, "init.binds"), "3");
        // C-x C-e after a form
        key(&mut a, 103, M);
        let n = probe(&mut a, "text").len();
        let _ = n;
        let b = cur(&mut a);
        let end = b.doc.buf.len();
        b.doc.buf.set_caret(end, false);
        typ(&mut a, "x");
        key(&mut a, 14, 0);
        let b = cur(&mut a);
        let at = b.doc.buf.len();
        b.doc.buf.set_caret(at, false);
        b.doc.buf.replace_selection("(setq which-key-idle-delay 0.5)");
        key(&mut a, 45, C);
        key(&mut a, 18, C);
        assert_eq!(probe(&mut a, "echo"), "=> 0.5");
        let b = cur(&mut a);
        b.doc.buf.replace_selection("\n(+ 1 2)");
        key(&mut a, 45, C);
        key(&mut a, 18, C);
        assert_eq!(probe(&mut a, "echo"), "Grimacs has no Lisp. Try the pen.");
        // M-:
        key(&mut a, 39, M | KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "mini"), "Eval: ");
        typ(&mut a, "user-full-name");
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "=> \"\"");
        // C-c C-e is Emacs-Lisp's eval-buffer only there: in an Org note it is Org's export (#555)
        find_file(&mut a, "n.org");
        key(&mut a, 46, C);
        key(&mut a, 18, C);
        assert_eq!(probe(&mut a, "echo"), "Export: m Markdown, h HTML, t plain text");
        typ(&mut a, "z");
        assert_eq!(probe(&mut a, "echo"), "Quit");
    }

    /// Steps after a prompt wait for its answer and C-g drops them; a macro stops at a y-or-n; a command calling
    /// itself stops at the depth bound; startup hooks refuse to leave; save hooks run on C-x C-s, not the 2 s write.
    #[test]
    fn steps_prompts_macros_hooks_and_bounds() {
        let init = "(defun my/find () (interactive) (switch-to-buffer \"*scratch*\") (org-roam-node-find) (insert \"after\"))\n(defun my/loop () (interactive) (my/loop))\n(defun my/quit () (save-buffers-kill-terminal))\n(add-hook 'emacs-startup-hook #'my/quit)\n(add-hook 'before-save-hook (lambda () (message \"saving\")))\n(add-hook 'find-file-hook (lambda () (message \"visited\")))\n(keymap-global-set \"C-c q\" (kmacro \"C-x C-c y\"))\n";
        let (mut a, _r) = front_init("init-run", init, &[("w.md", "x\n")]);
        assert!(probe(&mut a, "messages").contains("save-buffers-kill-terminal can't run at start"), "{}", probe(&mut a, "messages"));
        assert!(st(&mut a).open);
        find_file(&mut a, "w.md");
        assert!(probe(&mut a, "messages").ends_with("visited"), "{}", probe(&mut a, "messages"));
        mx(&mut a, "my/find");
        assert_eq!(probe(&mut a, "mini"), "Node: ");
        key(&mut a, 34, C);
        assert_eq!(probe(&mut a, "mini"), "");
        assert!(!probe(&mut a, "text").contains("after"));
        mx(&mut a, "my/loop");
        assert_eq!(probe(&mut a, "echo"), "Limit reached: 16 levels of commands");
        // the save hooks: not on the 2 s write
        find_file(&mut a, "w.md");
        typ(&mut a, "y");
        grimacs_tick(&mut a, now_ms().wrapping_add(SAVE_IDLE_MS + 500));
        assert_eq!(probe(&mut a, "dirty"), "0");
        assert!(!probe(&mut a, "messages").contains("saving"));
        typ(&mut a, "z");
        key(&mut a, 45, C);
        key(&mut a, 31, C);
        assert!(probe(&mut a, "messages").contains("saving"));
        // a macro never answers a question: C-x C-c asks about the unsaved buffer, and the y is not played
        typ(&mut a, "q");
        key(&mut a, 46, C);
        key(&mut a, 16, 0);
        assert!(probe(&mut a, "mini").starts_with("Save file"), "{}", probe(&mut a, "mini"));
        assert!(st(&mut a).open);
        key(&mut a, 34, C);
    }

    /// A hook never runs inside itself: a find-file-hook that visits a file does not run again for that file, and
    /// runs at the next visit.
    #[test]
    fn a_hook_never_runs_inside_itself() {
        let init = "(add-hook 'find-file-hook (lambda () (message \"hooked\") (find-file \"b.md\")))\n";
        let (mut a, _r) = front_init("init-hook-self", init, &[("a.md", "a\n"), ("b.md", "b\n"), ("c.md", "c\n")]);
        find_file(&mut a, "a.md");
        assert_eq!(probe(&mut a, "buffer"), "b.md");
        assert_eq!(probe(&mut a, "messages").matches("hooked").count(), 1, "{}", probe(&mut a, "messages"));
        find_file(&mut a, "c.md");
        assert_eq!(probe(&mut a, "buffer"), "b.md");
        assert_eq!(probe(&mut a, "messages").matches("hooked").count(), 2, "{}", probe(&mut a, "messages"));
    }

    /// The bounds of a run: 10,000 steps.
    #[test]
    fn a_run_stops_at_its_step_bound() {
        let a64 = "(undo) ".repeat(60);
        let b64 = "(my/a) ".repeat(60);
        let c64 = "(my/b) ".repeat(60);
        let init = format!("(defun my/a () (interactive) {a64})\n(defun my/b () (interactive) {b64})\n(defun my/c () (interactive) {c64})\n");
        let (mut a, _r) = front_init("init-bound", &init, &[("w.md", "x\n")]);
        find_file(&mut a, "w.md");
        mx(&mut a, "my/c");
        assert_eq!(probe(&mut a, "echo"), "Limit reached: 10000 steps");
    }

    /// A load of a hostile file changes no file in the data folder, and reads none outside the init folder.
    #[test]
    fn a_hostile_init_file_changes_nothing() {
        let init = "(load \"/etc/passwd\")\n(load \"../grimacs.ini\")\n(load-file \"~/x.el\")\n(shell-command \"touch /tmp/x\")\n(call-process \"rm\")\n(write-region \"x\" nil \"/tmp/y\")\n(find-file \"/etc/hosts\")\n(add-hook 'emacs-startup-hook #'kill-emacs)\n(keymap-global-set \"ESC\" #'undo)\n(setq grimacs-file-reach 'home)\n(defun x () (interactive) (delete-file \"a\"))\n(url-retrieve \"http://example.com\")\n";
        let r = std::env::temp_dir().join(format!("grimoire-grimacs-init-hostile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("grimacs")).unwrap();
        std::fs::create_dir_all(r.join("notes")).unwrap();
        std::fs::write(r.join("grimacs/init.el"), init).unwrap();
        std::fs::write(r.join("notes/a.org"), "keep\n").unwrap();
        fn listing(p: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
            let Ok(rd) = std::fs::read_dir(p) else { return };
            for e in rd.flatten() {
                let q = e.path();
                if q.is_dir() {
                    listing(&q, out);
                } else {
                    out.push((q.display().to_string(), std::fs::read(&q).unwrap_or_default()));
                }
            }
        }
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        let mut before = Vec::new();
        listing(&r, &mut before);
        let cfg = crate::grimacsinit::load(&crate::grimacsinit::Env { computer: false, system_type: "gnu/linux", dir: crate::grimacsinit::InitDir::Data, dir_shown: "/grimacs/".into(), notes_shown: "/notes/".into() }, None);
        let mut after = Vec::new();
        listing(&r, &mut after);
        assert_eq!(before, after);
        assert_eq!(cfg.files.len(), 1);
        assert!(cfg.errors() >= 5, "{:?}", cfg.warnings);
        assert!(cfg.warnings.iter().any(|w| w.text == "Not a file Grimacs can load: /etc/passwd"), "{:?}", cfg.warnings);
    }

    /// On a computer: `~/.grimacs.d/init.el` applied at the first open; evil mode from it.
    #[test]
    fn a_computers_init_file_is_in_its_home() {
        let home = crate::gfile::tests::scratch("grimacs-init-home");
        std::fs::create_dir_all(format!("{home}/.grimacs.d")).unwrap();
        std::fs::write(format!("{home}/.grimacs.d/init.el"), "(evil-mode 1)\n(load \"keys\")\n").unwrap();
        std::fs::write(format!("{home}/.grimacs.d/keys.el"), "(keymap-global-set \"C-c j\" #'undo)\n").unwrap();
        crate::light::test_files_reach(Some(Some(crate::gfile::tests::reach_at(&home, false))));
        let (mut a, _) = front_in(std::path::Path::new(&format!("{home}/grimoire")), &[]);
        assert_eq!((probe(&mut a, "init.files"), probe(&mut a, "init.errors")), ("init.el keys.el".into(), "0".into()));
        assert!(st(&mut a).evil.on);
        key(&mut a, 46, C);
        key(&mut a, 23, KEYMOD_SHIFT);
        assert_eq!((probe(&mut a, "loc"), probe(&mut a, "mode")), ("file:~/.grimacs.d/init.el".into(), "Emacs-Lisp".into()));
        crate::light::test_files_reach(None);
    }

    /// #565: an init file whose org-roam-directory differs from the run's notes says so in *Warnings* (the move waits
    /// for the next start), and names a folder Grimacs cannot use as an error; the run's own says nothing.
    #[test]
    fn org_roam_directory_changes_wait_for_the_next_start() {
        let home = crate::gfile::tests::scratch("grimacs-roam-dir");
        std::fs::create_dir_all(format!("{home}/.grimacs.d")).unwrap();
        std::fs::create_dir_all(format!("{home}/notes")).unwrap();
        crate::light::test_files_reach(Some(Some(crate::gfile::tests::reach_at(&home, false))));
        crate::roam::test_roam_dir_unsettle();
        // (settled before the init file names it: this run keeps Grimoire's Notes)
        let (_, _) = front_in(std::path::Path::new(&format!("{home}/grimoire")), &[]);
        std::fs::write(format!("{home}/.grimacs.d/init.el"), "(setq org-roam-directory \"~/notes\")\n(setq org-roam-directory \"~/nope\")\n").unwrap();
        let (mut a, _) = front_in(std::path::Path::new(&format!("{home}/grimoire")), &[]);
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("1".into(), "1".into()));
        let w: Vec<String> = st(&mut a).config.warnings.iter().map(|w| w.text.clone()).collect();
        assert!(w.contains(&"org-roam-directory: the notes move to ~/notes/ at Grimoire's next start (until then ~/grimoire/notes/)".to_string()), "{w:?}");
        assert!(w.contains(&"org-roam-directory: ~/nope is not a folder inside your home folder; the notes stay in ~/grimoire/notes/".to_string()), "{w:?}");
        // the next start: ~/notes, and the same line says nothing
        crate::roam::test_roam_dir_unsettle();
        std::fs::write(format!("{home}/.grimacs.d/init.el"), "(setq org-roam-directory \"~/notes\")\n").unwrap();
        let (mut a, _) = front_in(std::path::Path::new(&format!("{home}/grimoire")), &[]);
        assert_eq!(crate::roam::roam_dir(), format!("{home}/notes"));
        assert_eq!((probe(&mut a, "init.errors"), probe(&mut a, "init.notes")), ("0".into(), "0".into()));
        crate::light::test_files_reach(None);
        crate::roam::test_roam_dir_unsettle();
    }

    /// On a computer with no init folder: C-c I gives the starter; C-x C-s makes ~/.grimacs.d (mode 0700) and
    /// writes it, `Wrote %s (C-c C-e applies it)`.
    #[test]
    fn a_computers_starter_makes_its_folder_at_the_save() {
        let (mut a, home) = front_computer("init-starter");
        key(&mut a, 46, C);
        key(&mut a, 23, KEYMOD_SHIFT);
        assert_eq!((probe(&mut a, "loc"), probe(&mut a, "dirty")), ("file:~/.grimacs.d/init.el".into(), "1".into()));
        save(&mut a);
        assert_eq!(probe(&mut a, "echo"), "Wrote ~/.grimacs.d/init.el (C-c C-e applies it)");
        assert_eq!(std::fs::read_to_string(format!("{home}/.grimacs.d/init.el")).unwrap(), crate::grimacsinit::STARTER);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(format!("{home}/.grimacs.d")).unwrap().permissions().mode() & 0o777, 0o700);
        }
        crate::light::test_files_reach(None);
    }

    /// On a reader, dread lists the data folder's `grimacs/`, and RET on an init file there visits it as the init
    /// file (Emacs-Lisp, its own place); another file there is no note.
    #[test]
    fn dread_visits_an_init_file_on_a_reader() {
        let (mut a, r) = front_init("init-dread", "(setq which-key-idle-delay 0.5)\n", &[("a.org", "x\n")]);
        std::fs::write(r.join("grimacs/notes.txt"), "x").unwrap();
        key(&mut a, 45, C);
        key(&mut a, 32, 0);
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "dread.dir"), "/notes");
        key(&mut a, 7, KEYMOD_SHIFT);
        assert_eq!(probe(&mut a, "dread.dir"), "/");
        assert_eq!((probe(&mut a, "dread.entries"), probe(&mut a, "dread.sel")), ("grimacs, notes, trash".into(), "notes".into()));
        key(&mut a, 25, 0);
        assert_eq!(probe(&mut a, "dread.sel"), "grimacs");
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "dread.dir"), probe(&mut a, "dread.entries"), probe(&mut a, "dread.sel")), ("/grimacs".into(), ".., init.el, notes.txt".into(), "init.el".into()));
        key(&mut a, 49, 0);
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "echo"), "Grimacs visits files in Notes only.");
        key(&mut a, 25, 0);
        key(&mut a, RET, 0);
        assert_eq!((probe(&mut a, "buffer"), probe(&mut a, "loc"), probe(&mut a, "mode")), ("init.el".into(), "config:init.el".into(), "Emacs-Lisp".into()));
        key(&mut a, 45, C);
        key(&mut a, 32, 0);
        key(&mut a, RET, 0);
        assert_eq!(probe(&mut a, "dread.dir"), "/notes");
    }

    /// recentf-max-saved-items is the recent list's length, past 20 too, and holds as files are visited (emacs-F3).
    #[test]
    fn recentf_max_saved_items_is_the_recent_lists_length() {
        let files: Vec<(String, String)> = (0..25).map(|i| (format!("n{i}.org"), "x\n".to_string())).collect();
        let refs: Vec<(&str, &str)> = files.iter().map(|(n, t)| (n.as_str(), t.as_str())).collect();
        for (max, want) in [(3, 3), (30, 25)] {
            let (mut a, r) = front_init(&format!("recentf{max}"), &format!("(setq recentf-max-saved-items {max})\n"), &refs);
            for (n, _) in &files {
                find_file(&mut a, n);
            }
            assert_eq!(st(&mut a).ini.recent.len(), want, "{max}");
            let _ = std::fs::remove_dir_all(&r);
        }
    }

    /// backup-directory-alist naming a folder that is not there: the timed save of auto-save-visited-mode makes it
    /// (mode 0700) and keeps the backup in it, and never opens a question (safety-platform-F3).
    #[test]
    fn a_missing_backup_folder_is_made_and_the_timed_save_never_asks() {
        let home = crate::gfile::tests::scratch("grimacs-bakdir");
        crate::light::test_files_reach(Some(Some(crate::gfile::tests::reach_at(&home, false))));
        std::fs::create_dir_all(format!("{home}/.grimacs.d")).unwrap();
        std::fs::write(format!("{home}/.grimacs.d/init.el"), "(setq backup-directory-alist '((\".\" . \"~/.grimacs.d/backups\")))\n(auto-save-visited-mode 1)\n").unwrap();
        std::fs::create_dir(format!("{home}/docs")).unwrap();
        std::fs::write(format!("{home}/docs/plan.txt"), "old\n").unwrap();
        let (mut a, _) = front_in(std::path::Path::new(&format!("{home}/grimoire")), &[]);
        assert_eq!(probe(&mut a, "init.errors"), "0");
        find_path(&mut a, "docs/plan.txt");
        typ(&mut a, "x");
        grimacs_tick(&mut a, now_ms().wrapping_add(6000));
        assert_eq!((probe(&mut a, "mini"), probe(&mut a, "dirty")), (String::new(), "0".to_string()));
        assert_eq!(std::fs::read_to_string(format!("{home}/docs/plan.txt")).unwrap(), "xold\n");
        assert_eq!(probe(&mut a, "backup"), "old\\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(format!("{home}/.grimacs.d/backups")).unwrap().permissions().mode() & 0o777, 0o700);
        }
        crate::light::test_files_reach(None);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// #612's: the *org-roam* buffer and org-roam's node commands (grimacs/tests/roam612.rs).
    mod roam612;
}
