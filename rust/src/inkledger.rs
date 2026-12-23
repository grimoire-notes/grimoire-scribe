//! inkledger: what the ink in the library adds up to, for a profile page (Rust only, 2.5, issue #625): how many
//! strokes show and which pen made them, how long the line is, how long the pen was down, and what the ink went into.
//! Reading every page for that takes seconds to minutes on the Kindle, so what each page adds up to is kept in
//! root/ink-ledger.ini, and only a page whose file changed is read again:
//!
//! ```text
//! # Grimoire: what the ink adds up to, page by page (a cache: deleting it loses nothing)
//! v=1
//! notes=12,48210
//! nb=20261010-143205-a3f1
//! pg=1,9f3c22d05b1e4471,-,n,5210,412000,0:12,10:640
//! pg=2,1b2c3d4e5f607182,e,d,2204,96000,8:210
//! pg=3,77aa66bb55cc44dd,-,-,0,0
//! ```
//!
//! docs/FORMAT.md (Ink ledger) has the fields. It is a cache, never data: deleting it, or a file that does not read,
//! loses nothing, and no other version reads it. It holds totals only: no name, no date, nothing by hour or by day.
//!
//! **Only ink that shows counts.** A stroke erased entirely stays in its page's file until compaction takes it out
//! (docs/FORMAT.md, Compaction), so the strokes in a file can be more than the page shows. Judging that means drawing
//! (page.rs `page_droppable`: tens of seconds for a heavily erased page on the Kindle), and is needed on few pages:
//! the editor lists a page in its notebook's erased.txt when it writes an erase stroke, and compaction takes the page
//! off once nothing erased is left in it. So a page that is not listed is counted as it is, and a listed one is judged
//! exactly as compaction judges it. Compacting it then changes nothing here: it takes out the very strokes that were
//! not counted. (This job runs behind every other kind, so a compaction that waits runs first, and the pages left to
//! judge are the ones it leaves listed: a page with a lasso's floors, say.) The editor writes a page before it lists
//! it, so an entry says whether its page was listed when it was read, and one listed since is read again.
//!
//! **What counts as a stroke** is one stroke of a pen, white ink too (a colour, not an eraser). Not counted: the
//! precise eraser's, the lasso's and the layers' markers, strokes off the page, and pixel art's cell strokes (a piece
//! is thousands of them, made by one Done): pixel art counts as what a page is for, by the length of its cells.
//!
//! **The pass** is BgKind::InkLedger, a background child: nothing here runs on the UI thread but reading the file
//! (`inkledger_totals`). Nothing starts it but `inkledger_refresh`, which a screen that shows the numbers calls. It
//! works INKLEDGER_SLICE_MS at a time, writes what it has, and is queued again behind whatever ranks higher.

use crate::filestamp::stamp_holds;
use crate::prelude::*;

/// The version of the file, and of what it says: a change of the format or of how a page is judged takes the next
/// number, and the file is built again.
const VERSION: &str = "v=1";
const HEADER: &str = "# Grimoire: what the ink adds up to, page by page (a cache: deleting it loses nothing)\n";
/// ink-ledger.ini is read up to this size; a bigger one is not read (and is built again). A page's line is at most 200
/// bytes and usually 45: 4 MiB is some 90,000 pages.
pub const INKLEDGER_FILE_MAX: usize = 4 * 1024 * 1024;
/// How long one run of the job reads pages before it writes what it has and lets another job go first.
pub const INKLEDGER_SLICE_MS: u32 = 4000;
/// A run's exit status when pages are left for the next (bgjob.rs queues it again).
pub const INKLEDGER_MORE: i32 = 3;
/// The job's path, its only one: one pass at a time.
pub const INKLEDGER_JOB: &str = "ledger";
/// A stroke whose clock says it took longer took no time: a real one ends long before, and a pasted or converted
/// stroke's times may say anything.
const STROKE_MS_MAX: u32 = 10 * 60 * 1000;
/// Typed text counts as a page for every so many bytes: about 25 lines of 48 letters, a full page of handwriting.
pub const INKLEDGER_TYPED_PAGE: u64 = 1200;

/// What a page's ink is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InkKind {
    /// handwriting
    Notes,
    Drawing,
    /// ink on a page of a document
    MarkedUp,
    PixelArt,
    /// typed notes (the files in root/notes; never a notebook's page)
    Typed,
}
pub const INK_KINDS: [InkKind; 5] = [InkKind::Notes, InkKind::Drawing, InkKind::MarkedUp, InkKind::PixelArt, InkKind::Typed];

impl InkKind {
    fn letter(self) -> u8 {
        match self {
            InkKind::Notes => b'n',
            InkKind::Drawing => b'd',
            InkKind::MarkedUp => b'm',
            InkKind::PixelArt => b'x',
            InkKind::Typed => b't',
        }
    }
    fn of_letter(c: &[u8]) -> Option<InkKind> {
        INK_KINDS.into_iter().find(|k| *k != InkKind::Typed && c == [k.letter()])
    }
}

/// What one page's ink adds up to.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageInk {
    /// what it is for; None for a page no ink shows on
    pub kind: Option<InkKind>,
    /// the length of its pens' strokes, in mm
    pub mm: u32,
    /// how long the pen was down for them
    pub ms: u32,
    /// its strokes by the pen that made them (ToolKind's number)
    pub pens: [u32; TOOL_COUNT],
}

/// A page's line in the ledger.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LedgerPage {
    pub pid: u32,
    /// its file's stamp when it was read (filestamp.rs; 0 for a page with no file: nothing written on it yet)
    pub stamp: u64,
    /// it was listed in erased.txt when it was read, so its strokes were judged
    pub judged: bool,
    pub ink: PageInk,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LedgerBook {
    pub id: FixedStr<STORE_ID_LEN>,
    /// sorted by page id
    pub pages: Vec<LedgerPage>,
}

/// The file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ledger {
    /// sorted by id
    pub books: Vec<LedgerBook>,
    /// the typed notes: files, and the bytes in them
    pub typed: (u32, u64),
    /// where the next run goes on: the pass that wrote this stopped before this notebook's page of this id
    pub at: Option<(FixedStr<STORE_ID_LEN>, u32)>,
}

// ---- one page ----

// How far the pen went over s, in px.
fn stroke_length(s: &Stroke) -> f64 {
    s.pts.windows(2).map(|q| ((q[1].x - q[0].x) as f64).hypot((q[1].y - q[0].y) as f64)).sum()
}

fn stroke_ms(s: &Stroke) -> u32 {
    let (Some(a), Some(b)) = (s.pts.first(), s.pts.last()) else { return 0 };
    let ms = b.t_ms.wrapping_sub(a.t_ms);
    if ms > STROKE_MS_MAX {
        0
    } else {
        ms
    }
}

/// The pen that made s, for a count of strokes: its own, or white ink's. None for a stroke no pen made (the precise
/// eraser, a marker, white ink of a texture this version lacks) and for pixel art's cells.
pub fn stroke_pen(s: &Stroke) -> Option<ToolKind> {
    if s.pts.is_empty() || is_floor_marker(s) || stroke_cells(s) {
        return None;
    }
    let t = stroke_render_tool(s);
    (t != TOOL_ERASER && (t.0 as u32) < TOOL_COUNT as u32).then_some(t)
}

/// What page p's ink adds up to, the strokes marked in `gone` (page_droppable's marks; empty for none) left out. `dpi`
/// is the one its strokes were read at.
pub fn page_ink(p: &Page, gone: &[bool], dpi: f32) -> PageInk {
    let page = Rect { x: 0, y: 0, w: p.w, h: p.h };
    let mm = |px: f64| px * 25.4 / dpi as f64;
    let mut k = PageInk::default();
    let (mut len, mut ms) = (0f64, 0u64);
    // (a piece's white base lies under every cell it painted, its grays under some: the longer of the two is the piece)
    let (mut base, mut gray) = (0f64, 0f64);
    let mut shown: Vec<&Stroke> = Vec::new();
    for (i, s) in p.strokes.iter().enumerate() {
        if gone.get(i) == Some(&true) || rect_is_empty(rect_intersect(s.bbox, page)) {
            continue;
        }
        if stroke_cells(s) && !is_floor_marker(s) {
            let cells = brush_cells_count(&s.params, &s.pts, dpi) * s.params.size_max_mm as f64;
            *(if stroke_is_erase(s) { &mut base } else { &mut gray }) += cells;
        } else if let Some(t) = stroke_pen(s) {
            k.pens[t.0 as usize] += 1;
            len += stroke_length(s);
            ms += stroke_ms(s) as u64;
            if shown.try_reserve(1).is_ok() {
                shown.push(s);
            }
        }
    }
    let (len, cells) = (mm(len), base.max(gray));
    k.mm = len.min(u32::MAX as f64) as u32;
    k.ms = ms.min(u32::MAX as u64) as u32;
    let inked = !shown.is_empty();
    k.kind = if !inked && cells == 0.0 {
        None
    } else if paper_is_document(p.paper) {
        Some(InkKind::MarkedUp)
    } else if cells > len {
        Some(InkKind::PixelArt)
    } else if written_share(&shown, dpi) >= WRITTEN_SHARE {
        Some(InkKind::Notes)
    } else {
        Some(InkKind::Drawing)
    };
    k
}

/// The largest stroke that may be handwriting, in mm: a little taller than a wide rule's 9 mm, and wider than any
/// phrase joined up in one (a rule drawn across the page is wider).
const WRITTEN_MM: (f32, f32) = (100.0, 12.0);
/// The share of a page's ink (by its length) that is in such strokes from which the page is handwriting.
const WRITTEN_SHARE: f32 = 0.58;

/// The share of these strokes' length that is in strokes within WRITTEN_MM: handwriting is made of small ones, a
/// drawing's long lines and shading are not. Nothing is asked of their direction or their rows, so it is the same for
/// every script. A highlighter's strokes and white ink say nothing of the page they are on, unless they are all
/// there is.
///
/// Measured on 180 real pages of one hand, labelled by eye first: the two numbers fitted on 89 of them told those
/// apart without a miss, and 86 of the other 91 (issue #625). A page of small shading reads as writing, and a page of
/// large lettering as drawing.
pub fn written_share(shown: &[&Stroke], dpi: f32) -> f32 {
    let tells = |s: &Stroke| !stroke_is_erase(s) && picker_tool(s.tool) != TOOL_HIGHLIGHTER;
    let all = !shown.iter().any(|s| tells(s));
    let (mut small, mut total) = (0f64, 0f64);
    for s in shown.iter().filter(|s| all || tells(s)) {
        let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
        for q in &s.pts {
            a = (a.0.min(q.x), a.1.min(q.y));
            b = (b.0.max(q.x), b.1.max(q.y));
        }
        // (a dot has no length: it counts as a short one, so a page of nothing else has a share too)
        let len = stroke_length(s).max(1.0);
        total += len;
        if (b.0 - a.0) * 25.4 / dpi <= WRITTEN_MM.0 && (b.1 - a.1) * 25.4 / dpi <= WRITTEN_MM.1 {
            small += len;
        }
    }
    if total > 0.0 {
        (small / total) as f32
    } else {
        0.0
    }
}

// ---- the file ----

fn hex16(v: &[u8]) -> Option<u64> {
    if v.is_empty() || v.len() > 16 || !v.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    u64::from_str_radix(std::str::from_utf8(v).ok()?, 16).ok()
}

fn dec(v: &[u8]) -> Option<u64> {
    if v.is_empty() || v.len() > 19 || !v.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(v).ok()?.parse().ok()
}

fn dec32(v: &[u8]) -> Option<u32> {
    dec(v).and_then(|n| u32::try_from(n).ok())
}

fn id_of(v: &[u8]) -> Option<FixedStr<STORE_ID_LEN>> {
    let s = std::str::from_utf8(v).ok()?;
    (!s.is_empty() && s.len() < STORE_ID_LEN && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')).then(|| FixedStr::from_str(s))
}

fn page_of(v: &[u8]) -> Option<LedgerPage> {
    let mut f = v.split(|&c| c == b',');
    let mut e = LedgerPage { pid: dec32(f.next()?)?, stamp: hex16(f.next()?)?, ..LedgerPage::default() };
    e.judged = match f.next()? {
        b"e" => true,
        b"-" => false,
        _ => return None,
    };
    e.ink.kind = match f.next()? {
        b"-" => None,
        c => Some(InkKind::of_letter(c)?),
    };
    e.ink.mm = dec32(f.next()?)?;
    e.ink.ms = dec32(f.next()?)?;
    for pen in f {
        let colon = pen.iter().position(|&c| c == b':')?;
        let n = e.ink.pens.get_mut(dec(&pen[..colon])? as usize)?;
        if *n != 0 {
            return None;
        }
        *n = dec32(&pen[colon + 1..])?;
    }
    Some(e)
}

/// ink-ledger.ini's text read, or None when it does not read: another version's, a line that does not parse, a
/// notebook or a page twice or out of order. A ledger that does not read is built again.
pub fn inkledger_parse(text: &[u8]) -> Option<Ledger> {
    let mut l = Ledger::default();
    let mut lines = text.split(|&c| c == b'\n').map(|x| x.strip_suffix(b"\r").unwrap_or(x)).filter(|x| !x.is_empty() && x[0] != b'#');
    if lines.next()? != VERSION.as_bytes() {
        return None;
    }
    for line in lines {
        let eq = line.iter().position(|&c| c == b'=')?;
        let v = &line[eq + 1..];
        match &line[..eq] {
            b"notes" => {
                let comma = v.iter().position(|&c| c == b',')?;
                l.typed = (dec32(&v[..comma])?, dec(&v[comma + 1..])?);
            }
            b"at" => {
                let comma = v.iter().position(|&c| c == b',')?;
                l.at = Some((id_of(&v[..comma])?, dec32(&v[comma + 1..])?));
            }
            b"nb" => {
                let id = id_of(v)?;
                if l.books.last().is_some_and(|b| b.id.as_bytes() >= id.as_bytes()) {
                    return None;
                }
                l.books.try_reserve(1).ok()?;
                l.books.push(LedgerBook { id, pages: Vec::new() });
            }
            b"pg" => {
                let e = page_of(v)?;
                let b = l.books.last_mut()?;
                if b.pages.last().is_some_and(|q| q.pid >= e.pid) {
                    return None;
                }
                b.pages.try_reserve(1).ok()?;
                b.pages.push(e);
            }
            _ => return None,
        }
    }
    Some(l)
}

/// The text ink-ledger.ini holds for l.
pub fn inkledger_text(l: &Ledger) -> String {
    use std::fmt::Write;
    let mut t = format!("{HEADER}{VERSION}\n");
    if let Some((id, pid)) = &l.at {
        let _ = writeln!(t, "at={},{pid}", id.as_str());
    }
    let _ = writeln!(t, "notes={},{}", l.typed.0, l.typed.1);
    for b in &l.books {
        let _ = writeln!(t, "nb={}", b.id.as_str());
        for e in &b.pages {
            let kind = e.ink.kind.map_or('-', |k| k.letter() as char);
            let _ = write!(t, "pg={},{:016x},{},{},{},{}", e.pid, e.stamp, if e.judged { 'e' } else { '-' }, kind, e.ink.mm, e.ink.ms);
            for (pen, n) in e.ink.pens.iter().enumerate().filter(|(_, n)| **n > 0) {
                let _ = write!(t, ",{pen}:{n}");
            }
            t.push('\n');
        }
    }
    t
}

fn path() -> String {
    format!("{}/ink-ledger.ini", store_root())
}

fn load() -> Option<Ledger> {
    let md = std::fs::symlink_metadata(path()).ok()?;
    if !md.is_file() {
        return None;
    }
    let l = read_file_max(&path(), INKLEDGER_FILE_MAX).and_then(|t| inkledger_parse(&t));
    if l.is_none() {
        qlog!("ink ledger: the cache does not read; building it again");
    }
    l
}

// ---- the pass (in the background child) ----

/// What a run did (the log's line, and the tests).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LedgerRun {
    /// pages whose stamp was looked at, read, and judged as compaction judges them
    pub looked: u32,
    pub read: u32,
    pub judged: u32,
    /// pages (or whole notebooks) that did not read this time: what the ledger said of them stays
    pub unread: u32,
    pub more: bool,
}

fn book_ids() -> Vec<FixedStr<STORE_ID_LEN>> {
    let mut ids: Vec<FixedStr<STORE_ID_LEN>> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(format!("{}/notebooks", store_root())) {
        ids.extend(rd.flatten().filter_map(|e| e.file_name().to_str().filter(|n| !n.starts_with('.')).and_then(|n| id_of(n.as_bytes()))));
    }
    ids.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    ids
}

// Page pid's file read and added up: None when it is there but does not read now (tried again at the next pass).
fn read_page(dir: &str, pid: u32, listed: bool) -> Option<PageInk> {
    let path = format!("{dir}/p{pid}.qpg");
    let mut p: Option<Box<Page>> = None;
    match read_file_max(&path, PAGE_FILE_MAX) {
        Some(data) => {
            // (damage holds no ink: the editor sets such a file aside when it opens it)
            if page_deserialize_quiet(&data, &mut p) != 0 {
                return Some(PageInk::default());
            }
        }
        // (a file past the limit is too heavy to show: its strokes are not known, and none show)
        None => return std::fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file() || m.len() > PAGE_FILE_MAX as u64).then(PageInk::default),
    }
    let p = p?;
    let mut gone: Vec<bool> = Vec::new();
    if listed && p.strokes.iter().any(|s| stroke_is_erase(s)) {
        gone.try_reserve_exact(p.strokes.len()).ok()?;
        gone.resize(p.strokes.len(), false);
        if page_droppable(&p, store_dpi(), &mut gone) < 0 {
            return None;
        }
    }
    Some(page_ink(&p, &gone, store_dpi()))
}

// The typed notes under dir (root/notes, `deep` more levels down): text files and their bytes, by their sizes alone.
// Names Grimacs never reads as notes are none here (docs/FORMAT.md, Grimacs), and no link is followed.
fn typed_in(dir: &std::path::Path, deep: u32, sum: &mut (u32, u64)) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        let Ok(md) = e.metadata() else { continue }; // (the entry's own: a link is no file and no folder)
        if name.starts_with(['.', '#']) || name == "README.txt" {
            continue;
        }
        if md.is_dir() && deep > 0 {
            typed_in(&e.path(), deep - 1, sum);
        } else if md.is_file() && md.len() > 0 && [".md", ".txt", ".org"].iter().any(|x| name.ends_with(x)) {
            sum.0 = sum.0.saturating_add(1);
            sum.1 = sum.1.saturating_add(md.len());
        }
    }
}

/// One run over l: the pages that changed since it was written read again, for about `slice_ms` (at least one is read,
/// so every run gets on), from where the run before stopped. At the end of the pass, notebooks no longer there go.
pub fn inkledger_run(l: &mut Ledger, slice_ms: u32, keep_on: &mut dyn FnMut() -> bool) -> LedgerRun {
    let t0 = now_ms();
    let mut r = LedgerRun::default();
    let ids = book_ids();
    let from = l.at.take();
    for id in &ids {
        if from.as_ref().is_some_and(|(at, _)| id.as_bytes() < at.as_bytes()) {
            continue;
        }
        // (from its page on, so a page that never reads is tried once a pass and the runs get past it)
        let first = from.as_ref().map_or(0, |(at, pid)| if at == id { *pid } else { 0 });
        let mut nb = NotebookInfo::default();
        let mut dir = String::new();
        if store_load_info(id.as_str(), &mut nb) != 0 || store_notebook_dir(id.as_str(), &mut dir, 600) != 0 {
            r.unread += 1;
            continue;
        }
        let at = match l.books.binary_search_by(|b| b.id.as_bytes().cmp(id.as_bytes())) {
            Ok(i) => i,
            Err(i) => {
                l.books.insert(i, LedgerBook { id: *id, pages: Vec::new() });
                i
            }
        };
        let book = &mut l.books[at];
        let mut pids = nb.page_ids.clone();
        pids.sort_unstable();
        pids.dedup();
        book.pages.retain(|e| pids.binary_search(&e.pid).is_ok());
        // (asked before any page is looked at: a page listed after that is read again at the next pass, never missed.
        // None: a list that does not read now, so any page may be on it)
        let listed = compact_listed_pages(id.as_str());
        let listed = |pid: u32| listed.as_ref().is_none_or(|v| v.contains(&pid));
        for &pid in pids.iter().filter(|p| **p >= first) {
            let stamp = backlinks_file_stamp(id.as_str(), &format!("p{pid}.qpg"));
            r.looked += 1;
            let known = book.pages.binary_search_by_key(&pid, |e| e.pid);
            // (a page listed since it was read may hide ink that was counted)
            if let Ok(i) = known {
                let e = &book.pages[i];
                if stamp_holds(e.stamp, stamp) && (e.judged || stamp == 0 || !listed(pid)) {
                    continue;
                }
            }
            if r.read > 0 && now_ms().wrapping_sub(t0) >= slice_ms || !keep_on() {
                l.at = Some((*id, pid));
                r.more = true;
                return r;
            }
            let listed = stamp != 0 && listed(pid);
            let ink = if stamp == 0 { Some(PageInk::default()) } else { read_page(&dir, pid, listed) };
            r.read += 1;
            r.judged += listed as u32;
            let Some(ink) = ink else {
                r.unread += 1;
                continue;
            };
            let e = LedgerPage { pid, stamp, judged: listed, ink };
            match known {
                Ok(i) => book.pages[i] = e,
                Err(i) => book.pages.insert(i, e),
            }
        }
    }
    l.books.retain(|b| ids.binary_search_by(|x| x.as_bytes().cmp(b.id.as_bytes())).is_ok());
    l.typed = (0, 0);
    typed_in(std::path::Path::new(&format!("{}/notes", store_root())), 7, &mut l.typed);
    r
}

/// The job (in the child): one run over the ledger's file. 0 when the pass is done, INKLEDGER_MORE when pages are left,
/// 1 when the file could not be written.
pub fn bg_ink_ledger() -> i32 {
    // SAFETY: getppid has no preconditions.
    let parent = unsafe { libc::getppid() };
    #[allow(unused_mut)] // (only the simulator's tests change it)
    let mut slice = INKLEDGER_SLICE_MS;
    #[cfg(feature = "sim")]
    if let Some(ms) = std::env::var("GRIMOIRE_LEDGER_SLICE_MS").ok().and_then(|v| v.parse().ok()) {
        slice = ms;
    }
    let t0 = now_ms();
    let was = load();
    let mut l = was.clone().unwrap_or_default();
    // (Grimoire gone: another one may be at the same file already, so this run stops, and writes nothing)
    // SAFETY: as above.
    let mut here = || parent != 1 && unsafe { libc::getppid() } == parent;
    let r = inkledger_run(&mut l, slice, &mut here);
    if !here() {
        return 1;
    }
    if was.as_ref() != Some(&l) && write_file_atomic(&path(), inkledger_text(&l).as_bytes()) != 0 {
        qlog!("ink ledger: could not be written");
        return 1;
    }
    if r.read > 0 || r.unread > 0 {
        qlog!(
            "ink ledger: %u pages looked at, %u read (%u judged), %u did not read, %u ms%s",
            r.looked,
            r.read,
            r.judged,
            r.unread,
            now_ms().wrapping_sub(t0),
            if r.more { " (more in the next run)" } else { "" }
        );
    }
    if r.more {
        INKLEDGER_MORE
    } else {
        0
    }
}

// ---- what a screen asks ----

/// The library's ink, added up.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InkTotals {
    /// strokes that show, and by the pen that made them (ToolKind's number)
    pub strokes: u64,
    pub pens: [u64; TOOL_COUNT],
    /// the length of the line, in mm, and how long the pen was down
    pub mm: u64,
    pub ms: u64,
    /// the pages with ink, by what it is for (INK_KINDS' order), and the typed notes as pages
    pub pages: [u32; INK_KINDS.len()],
    /// a pass is under way: more pages are to be added
    pub partial: bool,
}

/// l added up.
pub fn inkledger_sum(l: &Ledger) -> InkTotals {
    let mut t = InkTotals { partial: l.at.is_some(), ..InkTotals::default() };
    for e in l.books.iter().flat_map(|b| &b.pages) {
        for (n, k) in t.pens.iter_mut().zip(&e.ink.pens) {
            *n += *k as u64;
        }
        t.mm += e.ink.mm as u64;
        t.ms += e.ink.ms as u64;
        if let Some(i) = e.ink.kind.and_then(|k| INK_KINDS.iter().position(|x| *x == k)) {
            t.pages[i] += 1;
        }
    }
    t.strokes = t.pens.iter().sum();
    // (the notes together, so many short ones are as many pages as the same text in one)
    t.pages[INK_KINDS.len() - 1] = l.typed.1.div_ceil(INKLEDGER_TYPED_PAGE).min(u32::MAX as u64) as u32;
    t
}

impl InkTotals {
    /// The pen that made the most strokes that show (the first in ToolKind's order of two alike); None with no ink. The
    /// Shader is the Highlighter's other tip, one button in the picker, and counts as it; a pen the picker no longer has is
    /// itself.
    pub fn favourite(&self) -> Option<ToolKind> {
        let mut by = [0u64; TOOL_COUNT];
        self.pens.iter().enumerate().for_each(|(t, n)| by[picker_tool(ToolKind(t as i32)).0 as usize] += n);
        let most = *by.iter().max()?;
        (most > 0).then(|| ToolKind(by.iter().position(|n| *n == most).unwrap_or(0) as i32))
    }

    /// What the ink went into, the most first, each with its share of the pages in percent; the shares add up to 100
    /// and never disagree with the order. What has no page is left out, and one with a page never shows as 0. Empty
    /// with nothing in the library.
    pub fn mostly(&self) -> Vec<(InkKind, u32)> {
        let total: u64 = self.pages.iter().map(|n| *n as u64).sum();
        let mut v: Vec<(InkKind, u32)> = INK_KINDS.into_iter().zip(self.pages).filter(|(_, n)| *n > 0).collect();
        v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        // (what rounding down leaves goes to the largest remainders, one each; a share lifted to 1 has had its own)
        let mut rest: Vec<u64> = v.iter().map(|(_, n)| *n as u64 * 100).map(|n| if n < total { 0 } else { n % total }).collect();
        for (_, n) in &mut v {
            *n = (*n as u64 * 100 / total).max(1) as u32;
        }
        let mut sum: u32 = v.iter().map(|(_, n)| n).sum();
        while sum < 100 && !v.is_empty() {
            let most = rest.iter().max().copied().unwrap_or(0);
            let i = rest.iter().position(|r| *r == most).unwrap_or(0);
            v[i].1 += 1;
            rest[i] = 0;
            sum += 1;
        }
        // (and what rounding small ones up to 1 took too much comes off the largest, the last of several alike)
        while sum > 100 {
            let i = v.iter().rposition(|(_, n)| *n == v[0].1).unwrap_or(0);
            v[i].1 -= 1;
            sum -= 1;
        }
        v
    }
}

/// What the ledger says now, or None when there is none yet (or it does not read). One small file read; nothing is
/// started.
pub fn inkledger_totals() -> Option<InkTotals> {
    load().map(|l| inkledger_sum(&l))
}

/// Brings the ledger up to date in the background: a screen that shows its numbers calls this as it opens, shows what
/// inkledger_totals says, and asks again once no BgKind::InkLedger is pending. Nothing is queued twice, nor into a
/// full queue.
pub fn inkledger_refresh() {
    if !bg_pending(BgKind::InkLedger, "") {
        bg_queue(BgKind::InkLedger, None, Some(INKLEDGER_JOB), store_dpi(), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(pid: u32, stamp: u64, judged: bool, kind: Option<InkKind>, mm: u32, ms: u32, pens: &[(usize, u32)]) -> LedgerPage {
        let mut ink = PageInk { kind, mm, ms, ..PageInk::default() };
        for (t, n) in pens {
            ink.pens[*t] = *n;
        }
        LedgerPage { pid, stamp, judged, ink }
    }
    fn sample() -> Ledger {
        Ledger {
            books: vec![
                LedgerBook {
                    id: FixedStr::from_str("20261010-143205-a3f1"),
                    pages: vec![
                        page(1, 0x9f3c22d05b1e4471, false, Some(InkKind::Notes), 5210, 412_000, &[(0, 12), (10, 640)]),
                        page(2, u64::MAX, true, Some(InkKind::Drawing), u32::MAX, u32::MAX, &[(8, u32::MAX)]),
                        page(7, 0, false, None, 0, 0, &[]),
                    ],
                },
                LedgerBook { id: FixedStr::from_str("20261012-090000-b2c4"), pages: vec![page(3, 5, false, Some(InkKind::PixelArt), 0, 0, &[])] },
                LedgerBook { id: FixedStr::from_str("n"), pages: Vec::new() },
            ],
            typed: (12, 48_210),
            at: Some((FixedStr::from_str("20261012-090000-b2c4"), 4)),
        }
    }

    #[test]
    fn the_file_reads_back_as_it_was_written() {
        for l in [Ledger::default(), sample(), Ledger { at: None, ..sample() }] {
            let t = inkledger_text(&l);
            assert_eq!(inkledger_parse(t.as_bytes()).as_ref(), Some(&l));
            assert_eq!(inkledger_parse(t.replace('\n', "\r\n").as_bytes()), Some(l));
        }
        assert!(inkledger_text(&sample()).contains("\npg=1,9f3c22d05b1e4471,-,n,5210,412000,0:12,10:640\n"));
    }

    #[test]
    fn a_file_that_is_not_one_does_not_read() {
        let ok = "v=1\nnotes=0,0\nnb=a\npg=1,5,-,n,1,1,0:3\n";
        assert!(inkledger_parse(ok.as_bytes()).is_some());
        for bad in [
            "", "\n\n", "v=2\n", "nb=a\n", "v=1\nv=1\n", "v=1\npg=1,5,-,n,1,1\n", "v=1\nnb=\n", "v=1\nnb=../a\n", "v=1\nnb=a b\n",
            "v=1\nnb=b\nnb=a\n", "v=1\nnb=a\nnb=a\n", "v=1\nwhat=1\n", "v=1\nnotes=1\n", "v=1\nnotes=1,x\n", "v=1\nat=a\n", "v=1\nat=a,-1\n",
            "v=1\nnb=a\npg=2,5,-,n,1,1\npg=1,5,-,n,1,1\n", "v=1\nnb=a\npg=1,5,-,n,1,1\npg=1,5,-,n,1,1\n",
            "v=1\nnb=a\npg=1,5,x,n,1,1\n", "v=1\nnb=a\npg=1,5,-,t,1,1\n", "v=1\nnb=a\npg=1,5,-,q,1,1\n", "v=1\nnb=a\npg=1,5,-,n,1\n",
            "v=1\nnb=a\npg=1,5,-,n,1,1,13:1\n", "v=1\nnb=a\npg=1,5,-,n,1,1,0:1,0:1\n", "v=1\nnb=a\npg=1,5,-,n,1,1,0\n", "v=1\nnb=a\npg=1,5,-,n,1,1,\n",
            "v=1\nnb=a\npg=4294967296,5,-,n,1,1\n", "v=1\nnb=a\npg=1,12345678901234567,-,n,1,1\n", "v=1\nnb=a\npg=1,+5,-,n,1,1\n",
        ] {
            assert_eq!(inkledger_parse(bad.as_bytes()), None, "{bad:?}");
        }
    }

    // Whatever a byte of the file becomes, it reads as nothing or as a ledger that writes and reads back as itself.
    #[test]
    fn a_damaged_file_never_reads_as_something_else_twice() {
        let t = inkledger_text(&sample()).into_bytes();
        let mut read = 0;
        let mut look = |b: &[u8]| {
            if let Some(l) = inkledger_parse(b) {
                read += 1;
                assert_eq!(inkledger_parse(inkledger_text(&l).as_bytes()), Some(l.clone()));
                let _ = (inkledger_sum(&l).mostly(), inkledger_sum(&l).favourite());
            }
        };
        for i in 0..t.len() {
            look(&t[..i]);
            for c in [0u8, b'\n', b',', b':', b'-', b'0', b'9', b'f', 0xFF] {
                let mut b = t.clone();
                b[i] = c;
                look(&b);
            }
        }
        assert!(read > 100, "{read}");
    }

    #[test]
    fn shares_add_up_and_nothing_with_a_page_is_nothing() {
        let shares = |pages: [u32; 5]| InkTotals { pages, ..InkTotals::default() }.mostly();
        assert!(shares([0; 5]).is_empty());
        assert_eq!(shares([1, 1, 1, 0, 0]), [(InkKind::Notes, 34), (InkKind::Drawing, 33), (InkKind::MarkedUp, 33)]);
        assert_eq!(shares([1, 999, 0, 1, 0]), [(InkKind::Drawing, 98), (InkKind::Notes, 1), (InkKind::PixelArt, 1)]);
        assert_eq!(shares([0, 0, 3, 0, 9]), [(InkKind::Typed, 75), (InkKind::MarkedUp, 25)]);
        assert_eq!(shares([0, 0, 2, 103, 1]), [(InkKind::PixelArt, 97), (InkKind::MarkedUp, 2), (InkKind::Typed, 1)]);
        // (three small ones lifted to 1 come off the two large ones by turns, which stay in order)
        assert_eq!(
            shares([2, 5, 423_319, 406_849, 19]),
            [(InkKind::MarkedUp, 49), (InkKind::PixelArt, 48), (InkKind::Typed, 1), (InkKind::Drawing, 1), (InkKind::Notes, 1)]
        );
        let mut n = 7u32;
        for _ in 0..5000 {
            let mut pages = [0; 5];
            for p in &mut pages {
                n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *p = if n >> 30 == 0 { 0 } else { (n >> 8) >> (n >> 27 & 23) };
            }
            let v = shares(pages);
            assert_eq!(v.len(), pages.iter().filter(|p| **p > 0).count(), "{pages:?}");
            let of = |k: InkKind| pages[INK_KINDS.iter().position(|x| *x == k).unwrap()];
            assert!(v.windows(2).all(|w| of(w[0].0) >= of(w[1].0)), "{pages:?} {v:?}");
            if !v.is_empty() {
                assert_eq!(v.iter().map(|(_, s)| s).sum::<u32>(), 100, "{pages:?} {v:?}");
                assert!(v.iter().all(|(_, s)| *s > 0) && v.windows(2).all(|w| w[0].1 >= w[1].1), "{pages:?} {v:?}");
            }
        }
    }

    #[test]
    fn the_favourite_is_the_pen_with_the_most_strokes() {
        let mut t = InkTotals::default();
        assert_eq!(t.favourite(), None);
        t.pens[TOOL_MARKER.0 as usize] = 4;
        t.pens[TOOL_FINELINER.0 as usize] = 5;
        assert_eq!(t.favourite(), Some(TOOL_FINELINER));
        t.pens[TOOL_MARKER.0 as usize] = 6;
        assert_eq!(t.favourite(), Some(TOOL_MARKER));
        // (the Highlighter's two tips together)
        (t.pens[TOOL_SHADER.0 as usize], t.pens[TOOL_HIGHLIGHTER.0 as usize]) = (4, 3);
        assert_eq!(t.favourite(), Some(TOOL_HIGHLIGHTER));
    }

    // A full queue takes no ledger, and a ledger in a queue that fills is the first to go: no other job is lost to it.
    #[test]
    fn the_ledger_pushes_no_job_out() {
        crate::bgjob::bg_test_hold(true);
        let compact = |i: i32| bg_queue(BgKind::CompactPages, Some(&format!("c{i}")), None, 300.0, false);
        let queued = || (bg_kind_count(BgKind::InkLedger), bg_kind_count(BgKind::CompactPages));
        (0..15).for_each(compact);
        inkledger_refresh();
        inkledger_refresh();
        assert!(queued() == (1, 15) && bg_queue_full());
        compact(15); // (the 16th takes the ledger's place)
        assert_eq!(queued(), (0, 16));
        inkledger_refresh();
        assert_eq!(queued(), (0, 16));
        crate::bgjob::bg_test_hold(false);
    }

    // Two pages of one size written in one step of the storage's clock, one over the other: the file says the same both
    // times. A pass that read the first reads the second, and once the file has settled no pass reads it again, nor
    // does the first one after a restart.
    #[test]
    fn a_page_written_again_in_the_same_second_is_read_again() {
        use crate::filestamp::tests_clock::Clock;
        let base = std::env::var("GRIMOIRE_TEST_TMP").map(std::path::PathBuf::from).unwrap_or_else(|_| std::env::temp_dir());
        let r = base.join(format!("grimoire-inkledger-second-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        let mut nb = NotebookInfo::default();
        assert_eq!(store_create("A", "", PAPER_BLANK, &mut nb), 0);
        // (one stroke of 20 points, `mm` long)
        let write = |mm: u32| {
            let mut prm = ToolParams::default();
            tool_params_default(TOOL_PENCIL, &mut prm);
            let mut s = stroke_new(TOOL_PENCIL, &prm, 1);
            for i in 0..20 {
                let x = 100.0 + i as f32 * mm as f32 * store_dpi() / 25.4 / 19.0;
                s.pts.push(PenSample { x, y: 300.0, pressure: 0.5, t_ms: i * 7, ..Default::default() });
            }
            s.bbox = Rect { x: 90, y: 290, w: 1000, h: 20 };
            let mut p = page_new(1860, 2480, PAPER_BLANK);
            p.strokes.push(s);
            assert_eq!(store_save_page(&nb, 0, &p), 0);
            backlinks_file_stamp(nb.id.as_str(), &format!("p{}.qpg", nb.page_ids[0]))
        };
        let clock = Clock::in_steps(2);
        let mut l = Ledger::default();
        let (mut was, mut alike) = (0, 0);
        for mm in [10, 20, 30, 40, 50, 60] {
            let now = write(mm);
            alike += (now == was) as i32;
            was = now;
            assert_eq!(inkledger_run(&mut l, 600_000, &mut || true).read, 1);
            let got = inkledger_sum(&l).mm as u32;
            assert!(got == mm || got + 1 == mm, "{got} of {mm} mm");
        }
        assert!(alike >= 3, "the times moved on under the test, or the pages are of other sizes: {alike} of 5 alike");
        clock.set_later(5);
        assert_eq!(inkledger_run(&mut l, 600_000, &mut || true).read, 1);
        for _ in 0..2 {
            assert_eq!(inkledger_run(&mut l, 600_000, &mut || true).read, 0);
            l = inkledger_parse(inkledger_text(&l).as_bytes()).unwrap();
        }
        let _ = std::fs::remove_dir_all(&r);
    }

    // By hand, on a copy of a library (GRIMOIRE_LEDGER_ROOT): how long a pass takes and the memory it needs, what it
    // finds, and that a page not listed in erased.txt really has no stroke compaction would leave out, which is what
    // the pass counts on. Nothing in the library is written.
    #[test]
    #[ignore = "by hand, on a copy of a real library"]
    fn a_real_library_is_read_and_its_unlisted_pages_hide_nothing() {
        let Ok(root) = std::env::var("GRIMOIRE_LEDGER_ROOT") else { return };
        assert_eq!(store_init(&root), 0);
        let peak_kb = || {
            // SAFETY: getrusage fills the rusage we own.
            let u = unsafe {
                let mut u: libc::rusage = std::mem::zeroed();
                libc::getrusage(libc::RUSAGE_SELF, &mut u);
                u
            };
            u.ru_maxrss / if cfg!(target_os = "macos") { 1024 } else { 1 }
        };
        let mut l = Ledger::default();
        for pass in ["first", "again"] {
            let (t, kb) = (std::time::Instant::now(), peak_kb());
            let r = inkledger_run(&mut l, 600_000, &mut || true);
            println!("PASS {pass}: {:.1} ms, {r:?}, peak {} kB (was {kb})", t.elapsed().as_secs_f64() * 1000.0, peak_kb());
        }
        println!("FILE {} bytes", inkledger_text(&l).len());
        println!("SUM {:?}", inkledger_sum(&l));
        println!("MOSTLY {:?}, {:?}", inkledger_sum(&l).mostly(), inkledger_sum(&l).favourite().map(tool_name));
        let mut erased = 0;
        for b in &l.books {
            let listed = compact_listed_pages(b.id.as_str()).unwrap_or_default();
            for e in &b.pages {
                println!("PAGE\t{}\t{}\t{:?}", b.id.as_str(), e.pid, e.ink.kind);
                let mut p: Option<Box<Page>> = None;
                let data = read_file_max(&format!("{root}/notebooks/{}/p{}.qpg", b.id.as_str(), e.pid), PAGE_FILE_MAX).unwrap_or_default();
                if listed.contains(&e.pid) || page_deserialize_quiet(&data, &mut p) != 0 {
                    continue;
                }
                let p = p.unwrap();
                if p.strokes.iter().any(|s| stroke_is_erase(s)) {
                    erased += 1;
                    assert_eq!(page_droppable(&p, store_dpi(), &mut vec![false; p.strokes.len()]), 0, "{} p{}", b.id.as_str(), e.pid);
                }
            }
        }
        println!("UNLISTED pages with erase strokes: {erased}, none hides a stroke");
    }
}
