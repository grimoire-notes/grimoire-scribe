//! opening.rs: the crash-loop breaker (2.4). What Grimoire is opening that could stop it (a page read and drawn, a
//! Library card read) is marked before it starts and the mark taken away once it is done: grimoire/.opening. A
//! start that finds the mark there knows the last run ended in the middle of that item (a crash, the watchdog, the
//! memory running out), and holds the item back (grimoire/.held): a held page opens as a placeholder that says so,
//! with Open anyway; a held card draws without its picture until its notebook is opened. So nothing that stopped
//! Grimoire once is opened again by itself at the next start, and a notebook that reopens on such a page no longer
//! loops.
//!
//! Both files are the UI's alone, small and read strictly: the mark one line, the held list at most HELD_MAX lines.
//! The mark is written without a sync on purpose: it has to outlive the process, not the power (a page open is
//! frequent, and a sync there is felt).

use crate::prelude::*;
use std::cell::RefCell;

/// The most items held back at once (the oldest goes first).
pub const HELD_MAX: usize = 16;

/// Something being opened: a notebook's page (its notebook's id and the page's id), or a notebook's Library card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opening {
    Page { nb: String, pid: u32 },
    Card { nb: String },
}

fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() < STORE_ID_LEN && id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

/// An item's line (in either file).
pub fn opening_line(o: &Opening) -> String {
    match o {
        Opening::Page { nb, pid } => format!("page {nb} {pid}"),
        Opening::Card { nb } => format!("card {nb}"),
    }
}

/// An item read back from its line, strictly: None for anything else.
pub fn opening_parse(line: &str) -> Option<Opening> {
    let p: Vec<&str> = line.split(' ').collect();
    match p.as_slice() {
        ["page", nb, pid] if id_ok(nb) && !pid.is_empty() && pid.len() <= 10 && pid.bytes().all(|c| c.is_ascii_digit()) => {
            Some(Opening::Page { nb: nb.to_string(), pid: pid.parse().ok()? })
        }
        ["card", nb] if id_ok(nb) => Some(Opening::Card { nb: nb.to_string() }),
        _ => None,
    }
}

const MARK_HEAD: &str = "grimoire-opening 1";
const HELD_HEAD: &str = "grimoire-held 1";

/// The held list's text.
pub fn held_text(h: &[Opening]) -> String {
    let mut s = format!("{HELD_HEAD}\n");
    for o in h {
        s.push_str(&opening_line(o));
        s.push('\n');
    }
    s
}

/// The held list read back: the lines that read (at most HELD_MAX), None for a file that is not one.
pub fn held_parse(text: &[u8]) -> Option<Vec<Opening>> {
    let text = std::str::from_utf8(text).ok()?;
    let mut lines = text.split('\n');
    if lines.next()? != HELD_HEAD {
        return None;
    }
    let mut out: Vec<Opening> = Vec::new();
    for l in lines.filter(|l| !l.is_empty()) {
        let o = opening_parse(l)?;
        if !out.contains(&o) && out.len() < HELD_MAX {
            out.push(o);
        }
    }
    Some(out)
}

#[derive(Default)]
struct State {
    /// the held items, read at the start (None before)
    held: Option<Vec<Opening>>,
    /// a mark is on disk now
    marked: bool,
}

thread_local! {
    static S: RefCell<State> = RefCell::new(State::default());
}

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    S.with(|s| f(&mut s.borrow_mut()))
}

fn mark_path() -> String {
    format!("{}/.opening", store_root())
}
fn held_path() -> String {
    format!("{}/.held", store_root())
}

fn held_save(h: &[Opening]) {
    let path = held_path();
    if h.is_empty() {
        let _ = std::fs::remove_file(&path);
    } else if write_file_atomic(&path, held_text(h).as_bytes()) != 0 {
        qlog!("opening: the held list could not be written");
    }
}

fn held_load(st: &mut State) -> &mut Vec<Opening> {
    st.held.get_or_insert_with(|| match read_file_max(&held_path(), 4096) {
        None => Vec::new(),
        Some(b) => held_parse(&b).unwrap_or_else(|| {
            qlog!("opening: the held list does not read; starting it afresh");
            Vec::new()
        }),
    })
}

/// At the start, before anything is opened: a mark the last run left is an item it never finished opening, which
/// is held back from now on (and the mark goes). Reads the held list.
pub fn opening_start() {
    let left = read_file_max(&mark_path(), 256);
    with(|st| {
        st.held = None;
        st.marked = false;
        let held = held_load(st);
        let Some(b) = left else { return };
        let text = String::from_utf8_lossy(&b);
        let mut lines = text.split('\n');
        let item = if lines.next() == Some(MARK_HEAD) { lines.next().and_then(opening_parse) } else { None };
        if let Some(o) = item {
            qlog!("opening: the last run stopped while opening a %s; it is held back", if matches!(o, Opening::Page { .. }) { "page" } else { "Library card" });
            held.retain(|h| *h != o);
            if held.len() >= HELD_MAX {
                held.remove(0);
            }
            held.push(o);
            let h = held.clone();
            held_save(&h);
        }
    });
    let _ = std::fs::remove_file(mark_path());
}

/// Before o is opened: its mark, which opening_done takes away.
pub fn opening_mark(o: &Opening) {
    let text = format!("{MARK_HEAD}\n{}\n", opening_line(o));
    // (no sync: the mark has to outlive the process, which the page cache does)
    let ok = std::fs::write(mark_path(), text.as_bytes()).is_ok();
    with(|st| st.marked = ok);
}

/// Once what opening_mark marked is open: the mark goes.
pub fn opening_done() {
    if with(|st| std::mem::take(&mut st.marked)) {
        let _ = std::fs::remove_file(mark_path());
    }
}

/// Whether o is held back (opening_start found it was what the last run stopped on).
pub fn opening_held(o: &Opening) -> bool {
    with(|st| held_load(st).contains(o))
}

/// o is no longer held back (Open anyway; a card whose notebook was opened).
pub fn opening_release(o: &Opening) {
    with(|st| {
        let held = held_load(st);
        if held.contains(o) {
            held.retain(|h| h != o);
            let h = held.clone();
            held_save(&h);
        }
    });
}

/// Tests: the state forgotten, as at a new start (the files stay).
pub fn opening_forget() {
    with(|st| *st = State::default());
}
