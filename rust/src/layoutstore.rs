//! layoutstore.rs: where Custom layouts live (#493; docs/FORMAT.md, Page layouts): a page's `lout` chunk (its
//! layout and bindings), a notebook's layouts/ (content-keyed, write-once files and index.ini), how a page finds its
//! layout (cached), the owner's library in root/layouts/ (My layouts), the last layout used and the builder's
//! draft, Copy to notebook's hook, the raw zip's files and a new notebook started on a layout.
//!
//! Every byte read here may come from somewhere untrusted (a page copied in over USB, a zip put back, a file the share
//! page added): chunks are walked with bounds checked at each step, files are read as plain files only and within
//! their caps, and a layout is believed only once lyt_parse takes it. Names the owner types are never logged.

use crate::prelude::*;
use std::sync::Arc;

pub const LYT_DIR: &str = "layouts";
pub const LYT_EXT: &str = ".layout";
pub const LYT_CHUNK_TAG: &[u8; 4] = b"lout";
pub const LYT_CHUNK_VERSION: u8 = 1;
pub const LYT_CHUNK_MAX: usize = 72 * 1024;
pub const LYT_LIBRARY_MAX: usize = 500;
pub const LYT_PER_NOTEBOOK_MAX: usize = 1_024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LytChunk {
    pub id: u32,
    pub key: u64,
    pub doc: Vec<u8>,
    pub vars: Vec<u8>,
}

// ---- the page chunk ----
//
// `lout` (lowercase: safe to copy, so every version since 1.1.0-beta.1 carries it unread): u32 tag, u32 length, then
// the data: u8 version 1, u8 flags 0, u16 0, u32 the layout's id (the paper value's), u64 its key (lyt_key), u32 n
// and the description's n bytes (canonical text), u32 n and the bindings' n bytes (lyt_vars_write), and reserved
// bytes after them, kept as they are.

/// the fixed part of `lout`'s data before the description: version, flags, reserved u16, id, key, length
const CHUNK_HEAD: usize = 1 + 1 + 2 + 4 + 8 + 4;

fn le_u32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn le_u64(b: &[u8], at: usize) -> u64 {
    let mut x = [0u8; 8];
    x.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(x)
}

// A chunk's tag as store.rs read_tail takes one: four ASCII letters or digits, the first a letter.
fn tag_ok(t: &[u8]) -> bool {
    t.len() == 4 && t[0].is_ascii_alphabetic() && t[1..].iter().all(|c| c.is_ascii_alphanumeric())
}

/// One chunk of a tail: where its tag starts, where its data starts and ends.
#[derive(Clone, Copy)]
struct Span {
    at: usize,
    data: usize,
    end: usize,
}

/// The chunks of a tail in order, walked as store.rs read_tail walks them (tag, u32 length, data; every length
/// checked against what is left), and whether the walk reached the tail's very end (false: bytes that are no chunk,
/// or a chunk longer than the tail, follow the last one listed).
fn walk(tail: &[u8]) -> (Vec<Span>, bool) {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < tail.len() {
        if tail.len() - at < 8 || !tag_ok(&tail[at..at + 4]) {
            return (out, false);
        }
        let len = le_u32(tail, at + 4) as usize;
        if len > tail.len() - at - 8 {
            return (out, false);
        }
        out.push(Span { at, data: at + 8, end: at + 8 + len });
        at += 8 + len;
    }
    (out, true)
}

/// The first `lout` chunk of a tail (before any bytes that are no chunk), however it reads.
fn first_lout(tail: &[u8]) -> Option<Span> {
    walk(tail).0.into_iter().find(|s| &tail[s.at..s.at + 4] == LYT_CHUNK_TAG)
}

/// A `lout` chunk as version 1 lays it out, borrowed from its tail.
struct ChunkRef<'a> {
    span: Span,
    flags: u8,
    reserved: u16,
    id: u32,
    key: u64,
    doc: &'a [u8],
    vars: &'a [u8],
    /// the reserved bytes after the bindings
    rest: &'a [u8],
}

// The first `lout` chunk read as version 1: None for another version, data past LYT_CHUNK_MAX, or lengths that
// run past the chunk's end.
fn chunk_ref(tail: &[u8]) -> Option<ChunkRef<'_>> {
    let span = first_lout(tail)?;
    let d = &tail[span.data..span.end];
    if d.len() > LYT_CHUNK_MAX || d.len() < CHUNK_HEAD || d[0] != LYT_CHUNK_VERSION {
        return None;
    }
    let n = le_u32(d, 16) as usize;
    if n > d.len() - CHUNK_HEAD || d.len() - CHUNK_HEAD - n < 4 {
        return None;
    }
    let vat = CHUNK_HEAD + n;
    let m = le_u32(d, vat) as usize;
    if m > d.len() - vat - 4 {
        return None;
    }
    Some(ChunkRef {
        span,
        flags: d[1],
        reserved: u16::from_le_bytes([d[2], d[3]]),
        id: le_u32(d, 4),
        key: le_u64(d, 8),
        doc: &d[CHUNK_HEAD..vat],
        vars: &d[vat + 4..vat + 4 + m],
        rest: &d[vat + 4 + m..],
    })
}

/// The tail's first `lout` chunk, read as version 1 lays it out (bounds checked at every step). None when there is
/// none before bytes that are no chunk, or when the first one is another version's, longer than LYT_CHUNK_MAX or
/// cut short (a second `lout` is never looked at). The tail is not changed.
pub fn lyt_chunk_get(tail: &[u8]) -> Option<LytChunk> {
    let c = chunk_ref(tail)?;
    Some(LytChunk { id: c.id, key: c.key, doc: c.doc.to_vec(), vars: c.vars.to_vec() })
}

/// Puts ch in the tail: in the first `lout` chunk's place (a version 1 chunk keeps its flags, its reserved u16 and
/// the reserved bytes after its bindings), else after the last chunk. Every other chunk stays byte for byte, in its
/// order. False, with the tail unchanged, when the chunk would pass LYT_CHUNK_MAX, or when there is no `lout` to
/// replace and the tail ends in bytes that are no chunk (a page such bytes make read-only).
pub fn lyt_chunk_set(tail: &mut Vec<u8>, ch: &LytChunk) -> bool {
    let (flags, reserved, rest, span) = match chunk_ref(tail) {
        Some(c) => (c.flags, c.reserved, c.rest.to_vec(), Some(c.span)),
        None => (0, 0, Vec::new(), first_lout(tail)),
    };
    let len = CHUNK_HEAD as u64 + ch.doc.len() as u64 + 4 + ch.vars.len() as u64 + rest.len() as u64;
    if len > LYT_CHUNK_MAX as u64 {
        return false;
    }
    let mut c = Vec::with_capacity(8 + len as usize);
    c.extend_from_slice(LYT_CHUNK_TAG);
    c.extend_from_slice(&(len as u32).to_le_bytes());
    c.push(LYT_CHUNK_VERSION);
    c.push(flags);
    c.extend_from_slice(&reserved.to_le_bytes());
    c.extend_from_slice(&ch.id.to_le_bytes());
    c.extend_from_slice(&ch.key.to_le_bytes());
    c.extend_from_slice(&(ch.doc.len() as u32).to_le_bytes());
    c.extend_from_slice(&ch.doc);
    c.extend_from_slice(&(ch.vars.len() as u32).to_le_bytes());
    c.extend_from_slice(&ch.vars);
    c.extend_from_slice(&rest);
    match span {
        Some(s) => {
            tail.splice(s.at..s.end, c);
        }
        None => {
            if !walk(tail).1 {
                return false;
            }
            tail.extend_from_slice(&c);
        }
    }
    true
}

/// Takes every `lout` chunk out of the tail (those before any bytes that are no chunk); the other chunks stay byte
/// for byte, in their order.
pub fn lyt_chunk_remove(tail: &mut Vec<u8>) {
    let (spans, _) = walk(tail);
    for s in spans.iter().rev() {
        if &tail[s.at..s.at + 4] == LYT_CHUNK_TAG {
            tail.drain(s.at..s.end);
        }
    }
}

/// whether a page tail holds only chunks this version reads: `lout` (version 1, within caps) and the typed text's
/// `TEXT` (a page whose `TEXT` does not read is read-only, which compaction leaves alone before this). Then it is no
/// newer data for compaction (bgwork_compact.rs holds_newer_data). False for an empty tail too (the caller checks
/// that). The tail must walk as chunks to its very end, and the first `lout`, if there is one, must read
/// (lyt_chunk_get): a later one is the copy no version reads, carried.
pub fn lyt_tail_known(tail: &[u8]) -> bool {
    if tail.is_empty() {
        return false;
    }
    let (spans, whole) = walk(tail);
    let is = |s: &Span, tag: &[u8; 4]| &tail[s.at..s.at + 4] == tag;
    whole && spans.iter().all(|s| is(s, LYT_CHUNK_TAG) || is(s, TEXT_TAG)) && (chunk_ref(tail).is_some() || !spans.iter().any(|s| is(s, LYT_CHUNK_TAG)))
}

// ---- resolution (3.2 of the design), cached ----

/// FNV-1a 64 (the plain offset basis): a chunk's description bytes, as the cache keys them.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// What a cached description was parsed from: a chunk's description (by its bytes' hash, the bytes kept and
/// compared, so no crafted chunk can stand for another's layout), or a notebook's layout file (by its path: the
/// notebook and the id; files are written once).
enum Source {
    Chunk(u64, Vec<u8>),
    File(String),
}

const CACHE_MAX: usize = 16;

thread_local! {
    /// the descriptions parsed last, the most recent first (at most CACHE_MAX)
    static CACHE: std::cell::RefCell<Vec<(Source, Arc<LytDoc>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn cache_find(hit: impl Fn(&Source) -> bool) -> Option<Arc<LytDoc>> {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        let i = c.iter().position(|(s, _)| hit(s))?;
        let e = c.remove(i);
        let doc = e.1.clone();
        c.insert(0, e);
        Some(doc)
    })
}
fn cache_put(src: Source, doc: Arc<LytDoc>) {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.insert(0, (src, doc));
        c.truncate(CACHE_MAX);
    });
}
/// A layout file just written: whatever was cached under its path (a file deleted by hand and its id given to other
/// content) is forgotten.
fn cache_forget(path: &str) {
    CACHE.with(|c| c.borrow_mut().retain(|(s, _)| !matches!(s, Source::File(p) if p == path)));
}

fn chunk_doc(desc: &[u8]) -> Option<Arc<LytDoc>> {
    let h = fnv1a(desc);
    if let Some(d) = cache_find(|s| matches!(s, Source::Chunk(k, b) if *k == h && b.as_slice() == desc)) {
        return Some(d);
    }
    let doc = Arc::new(lyt_parse(desc).ok()?);
    cache_put(Source::Chunk(h, desc.to_vec()), doc.clone());
    Some(doc)
}

fn nb_layouts(nb: &str) -> Option<String> {
    let mut dir = String::new();
    if store_notebook_dir(nb, &mut dir, 700) != 0 {
        return None;
    }
    Some(format!("{dir}/{LYT_DIR}"))
}
fn layout_file(dir: &str, id: u32) -> String {
    format!("{dir}/{id:06x}{LYT_EXT}")
}
fn id_ok(id: u32) -> bool {
    (1..=ID_MASK).contains(&id)
}
const ID_MASK: u32 = 0xFF_FFFF;

fn file_doc(nb: &str, id: u32) -> Option<Arc<LytDoc>> {
    if !id_ok(id) {
        return None;
    }
    let path = layout_file(&nb_layouts(nb)?, id);
    if let Some(d) = cache_find(|s| matches!(s, Source::File(p) if *p == path)) {
        return Some(d);
    }
    let doc = Arc::new(lyt_parse(&read_file_max(&path, LYT_FILE_MAX)?).ok()?);
    cache_put(Source::File(path), doc.clone());
    Some(doc)
}

/// The layout a page draws and its bindings (3.2): none unless its paper is a well-formed layout value; then its
/// `lout` chunk's description when the chunk reads and names the value's id, else its notebook's (Page.nb)
/// layouts/<id>.layout, with the chunk's bindings whenever a chunk reads (else none); else none (the page draws
/// white and keeps everything).
pub fn lyt_of_page(p: &Page) -> Option<(Arc<LytDoc>, LytVars)> {
    if !paper_is_layout(p.paper) {
        return None;
    }
    let id = paper_layout_id(p.paper);
    let ch = chunk_ref(&p.tail);
    let vars = ch.as_ref().and_then(|c| lyt_vars_parse(c.vars)).unwrap_or_default();
    if let Some(doc) = ch.as_ref().filter(|c| c.id == id).and_then(|c| chunk_doc(c.doc)) {
        return Some((doc, vars));
    }
    Some((file_doc(p.nb.as_str(), id)?, vars))
}

/// a notebook's layout paper with no page (notebook.ini's paper, a card's fallback)
pub fn lyt_of_paper(nb: &str, k: PaperKind) -> Option<Arc<LytDoc>> {
    if !paper_is_layout(k) {
        return None;
    }
    file_doc(nb, paper_layout_id(k))
}

// ---- a notebook's layout files ----

/// index.ini: `<6 hex>=<16 hex>` lines, a layout's id and its key. A cache: the files are the truth.
const INDEX_FILE: &str = "index.ini";
const INDEX_FILE_MAX: usize = 64 * 1024;
/// a generated planner's spec and page map (planner.rs), carried in raw zips
const PLANNER_FILE: &str = "planner.ini";
const PLANNER_FILE_MAX: usize = 256 * 1024;
/// at most this many names of a layouts/ folder are looked at (a folder holding more is taken as full)
const DIR_SCAN_MAX: usize = 4 * LYT_PER_NOTEBOOK_MAX;

fn hex_val(s: &[u8]) -> Option<u64> {
    if s.is_empty() || !s.iter().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c)) {
        return None;
    }
    u64::from_str_radix(std::str::from_utf8(s).ok()?, 16).ok()
}

/// The id of a layout file's name, `[0-9a-f]{6}.layout` (0 is no id).
fn file_id(name: &str) -> Option<u32> {
    let stem = name.strip_suffix(LYT_EXT)?;
    if stem.len() != 6 {
        return None;
    }
    hex_val(stem.as_bytes()).map(|v| v as u32).filter(|&v| id_ok(v))
}

fn index_read(dir: &str) -> Vec<(u32, u64)> {
    let mut out: Vec<(u32, u64)> = Vec::new();
    let Some(t) = read_file_max(&format!("{dir}/{INDEX_FILE}"), INDEX_FILE_MAX) else { return out };
    for line in t.split(|&c| c == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.len() != 6 + 1 + 16 || line[6] != b'=' {
            continue;
        }
        let (Some(id), Some(key)) = (hex_val(&line[..6]), hex_val(&line[7..])) else { continue };
        let id = id as u32;
        if id_ok(id) && !out.iter().any(|l| l.0 == id) && out.len() < LYT_PER_NOTEBOOK_MAX {
            out.push((id, key));
        }
    }
    out
}

/// The ids of the layout files in dir, ascending; None when it cannot be listed or holds more names than are
/// looked at.
fn layout_ids(dir: &str) -> Option<Vec<u32>> {
    let mut out = Vec::new();
    for (n, e) in std::fs::read_dir(dir).ok()?.enumerate() {
        if n >= DIR_SCAN_MAX {
            return None;
        }
        let Ok(e) = e else { continue };
        if let Some(id) = e.file_name().to_str().and_then(file_id) {
            out.push(id);
        }
    }
    out.sort_unstable();
    Some(out)
}

enum Held {
    /// a plain file with exactly the text
    Same,
    /// nothing at the name
    Missing,
    /// something else: other bytes, a link, a folder, a file that does not read
    Other,
}
fn held(path: &str, text: &[u8]) -> Held {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Held::Missing,
        Err(_) => Held::Other,
        Ok(_) => match read_file_max(path, LYT_FILE_MAX) {
            Some(b) if b == text => Held::Same,
            _ => Held::Other,
        },
    }
}

/// Writes a layout file where nothing is (never over another file).
fn write_new(path: &str, text: &[u8]) -> bool {
    if !matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound) {
        return false;
    }
    if write_file_atomic(path, text) != 0 {
        return false;
    }
    cache_forget(path);
    true
}

/// index.ini again, atomically: the lines whose files are there (each id once, in their order, but not `drop`'s),
/// then `add`.
fn index_write(dir: &str, lines: &[(u32, u64)], have: &[u32], drop: &[u32], add: (u32, u64)) -> i32 {
    let mut keep: Vec<(u32, u64)> = lines
        .iter()
        .copied()
        .filter(|l| l.0 != add.0 && have.binary_search(&l.0).is_ok() && !drop.contains(&l.0))
        .collect();
    keep.push(add);
    let from = keep.len().saturating_sub(LYT_PER_NOTEBOOK_MAX);
    let mut t = String::with_capacity((keep.len() - from) * 24);
    for (id, key) in &keep[from..] {
        t.push_str(&format!("{id:06x}={key:016x}\n"));
    }
    write_file_atomic(&format!("{dir}/{INDEX_FILE}"), t.as_bytes())
}

/// The one claim behind lyt_claim, lyt_claim_in and lyt_copy_across: doc's id in the notebook folder nbdir, and the
/// path of the layout file this wrote, if it wrote one. The files are the truth and index.ini a cache: an id comes
/// back only for a file whose bytes were just compared with doc's canonical text, or one just written. index.ini's
/// ids for doc's key come first (a file missing there is written again with the same text: pages may name that
/// id), then ids from the key's low 24 bits (0 becomes 1), stepping by 1 (within 1..=0xFFFFFF) past files of other
/// content; a line whose file is missing frees its id and goes at the next rewrite. None for a description lyt_check
/// refuses, a full notebook (LYT_PER_NOTEBOOK_MAX files) or a write that failed.
fn claim(nbdir: &str, doc: &LytDoc) -> Option<(u32, Option<String>)> {
    if lyt_check(doc).is_err() {
        return None;
    }
    let text = lyt_write(doc);
    let key = lyt_key(doc);
    let text = text.as_bytes();
    if !std::fs::metadata(nbdir).is_ok_and(|m| m.is_dir()) {
        return None; // (no notebook folder is made here)
    }
    let dir = format!("{nbdir}/{LYT_DIR}");
    if mkdir_p(&dir) != 0 {
        qlog!("layout: cannot make %s", &dir);
        return None;
    }
    let lines = index_read(&dir);
    let Some(have) = layout_ids(&dir) else {
        qlog!("layout: %s cannot be listed, or holds too much", &dir);
        return None;
    };
    let full = have.len() >= LYT_PER_NOTEBOOK_MAX;
    let mut wrong: Vec<u32> = Vec::new();
    for &(id, _) in lines.iter().filter(|l| l.1 == key) {
        let path = layout_file(&dir, id);
        match held(&path, text) {
            Held::Same => return Some((id, None)),
            Held::Missing if full => return None,
            Held::Missing => return write_new(&path, text).then_some((id, Some(path))),
            Held::Other => wrong.push(id),
        }
    }
    let mut id = (key as u32 & ID_MASK).max(1);
    // (each step passes a name that is there: at most as many as were listed)
    for _ in 0..have.len() + 2 {
        let path = layout_file(&dir, id);
        match held(&path, text) {
            Held::Same => {
                if !lines.contains(&(id, key)) || !wrong.is_empty() {
                    let _ = index_write(&dir, &lines, &have, &wrong, (id, key)); // (a cache: the file is there)
                }
                return Some((id, None));
            }
            Held::Missing => {
                if full {
                    qlog!("layout: %s holds %d layouts; no more", &dir, have.len() as i32);
                    return None;
                }
                if !write_new(&path, text) {
                    return None;
                }
                if index_write(&dir, &lines, &have, &wrong, (id, key)) != 0 {
                    let _ = std::fs::remove_file(&path);
                    cache_forget(&path);
                    return None;
                }
                return Some((id, Some(path)));
            }
            Held::Other => id = if id >= ID_MASK { 1 } else { id + 1 },
        }
    }
    None
}

/// content-keyed: the id of doc in nb's layouts/, written there when new. index.ini is a cache; the files are the
/// truth: an id is returned only for a file just verified byte for byte or just written; a line whose file is
/// missing is dropped at the next rewrite (its id free again)
pub fn lyt_claim(nb: &str, doc: &LytDoc) -> Option<u32> {
    let mut dir = String::new();
    if store_notebook_dir(nb, &mut dir, 700) != 0 {
        return None;
    }
    claim(&dir, doc).map(|c| c.0)
}

/// the same in a notebook folder by path (a planner's work folder), which must exist. lyt_claim, lyt_claim_in and
/// lyt_copy_across share one claim (the last also needs the path of a file it newly wrote).
pub fn lyt_claim_in(nbdir: &str, doc: &LytDoc) -> Option<u32> {
    claim(nbdir, doc).map(|c| c.0)
}

/// nb's layouts/<id>.layout, read as a plain file within LYT_FILE_MAX and parsed.
pub fn lyt_load(nb: &str, id: u32) -> Option<LytDoc> {
    if !id_ok(id) {
        return None;
    }
    lyt_parse(&read_file_max(&layout_file(&nb_layouts(nb)?, id), LYT_FILE_MAX)?).ok()
}

/// puts the layout on p: paper value and chunk; bindings kept unless `vars` is given; boxes of typed text bound to its
/// regions put where they are now (pagetextdraw.rs). Pure: the caller saves.
/// The chunk holds doc's canonical text and key, and the bindings: `vars` written out, else the page's chunk's as
/// they are, else none. False, with p unchanged, for an id outside 1..=0xFFFFFF, a role other than repeat or fixed,
/// a description lyt_check refuses, or a chunk that would not fit (lyt_chunk_set).
pub fn lyt_page_set(p: &mut Page, id: u32, role: i32, doc: &LytDoc, vars: Option<&LytVars>) -> bool {
    if !id_ok(id) || !(role == LYT_ROLE_REPEAT || role == LYT_ROLE_FIXED) || lyt_check(doc).is_err() {
        return false;
    }
    let vars = match vars {
        Some(v) => lyt_vars_write(v).into_bytes(),
        None => chunk_ref(&p.tail).map(|c| c.vars.to_vec()).unwrap_or_default(),
    };
    let ch = LytChunk { id, key: lyt_key(doc), doc: lyt_write(doc).into_bytes(), vars };
    let mut tail = p.tail.clone();
    if !lyt_chunk_set(&mut tail, &ch) {
        return false;
    }
    p.tail = tail;
    p.paper = paper_layout(role, id);
    page_text_follow_layout(p, store_dpi());
    true
}

/// A page just made on a custom layout gets its own date (#527: the day it was added, `day`): when its paper is a layout
/// that repeats (a planner's dated page, LYT_ROLE_FIXED, is never made here) in a notebook that is not a generated
/// planner (planner.ini: the planner dates its own pages) and the layout resolves (the notebook's layouts/<id>), its
/// chunk is written with that layout and date=`day`, its other bindings kept. Pure: the caller writes the page. False
/// (p as it was) otherwise.
pub fn lyt_date_new_page(nb: &NotebookInfo, p: &mut Page, day: CivilDate) -> bool {
    if !paper_is_layout(p.paper) || paper_layout_role(p.paper) != LYT_ROLE_REPEAT || crate::planner::planner_is_planner(nb.id.as_str()) {
        return false;
    }
    let id = paper_layout_id(p.paper);
    let Some((doc, vars)) = lyt_of_page(p).or_else(|| Some((lyt_of_paper(nb.id.as_str(), p.paper)?, LytVars::default()))) else {
        return false;
    };
    if vars.date().is_some() {
        return false;
    }
    lyt_page_set(p, id, LYT_ROLE_REPEAT, &doc, Some(&lyt_vars_dated(&vars, day)))
}

/// page ids of nb, in notebook order, whose paper is a layout with this id: store_page_paper (the first 20 bytes;
/// a missing file counts as nb.paper) for each page. Complete here (lane A keeps it): All pages with this layout
/// (the editor) and a planner's relink start from it, and it never reads a page's strokes.
pub fn lyt_pages_using(nb: &NotebookInfo, id: u32) -> Vec<u32> {
    let mut out = Vec::new();
    for (i, &pid) in nb.page_ids.iter().enumerate() {
        let k = store_page_paper(nb, i as i32);
        if paper_is_layout(k) && paper_layout_id(k) == id {
            out.push(pid);
        }
    }
    out
}

/// a new notebook's first page and notebook.ini paper on doc (after store_create_oriented), as store_start_on puts
/// one on a template: doc claimed in its layouts/, its first page on it (repeat, dated `day` since #527: the day it
/// was made unless the Custom layout sheet chose another or none) and saved, then its own paper (what new pages get)
/// and notebook.ini. 0, or -1 with nothing more done once a step fails.
pub fn lyt_start_notebook(nb: &mut NotebookInfo, doc: &LytDoc, day: Option<CivilDate>) -> i32 {
    let (mut w, mut h) = (0, 0);
    store_notebook_page_size(nb, &mut w, &mut h);
    let mut p: Option<Box<Page>> = None;
    if store_load_page(nb, 0, w, h, &mut p) != 0 {
        return -1;
    }
    let Some(mut p) = p else { return -1 };
    let Some(id) = lyt_claim(nb.id.as_str(), doc) else { return -1 };
    // (its own date, #527)
    let dated = day.map(|d| lyt_vars_dated(&LytVars::default(), d)).unwrap_or_default();
    if !lyt_page_set(&mut p, id, LYT_ROLE_REPEAT, doc, Some(&dated)) {
        return -1;
    }
    let rc = store_save_page(nb, 0, &p);
    drop(p);
    if rc != 0 {
        return -1;
    }
    nb.paper = paper_layout(LYT_ROLE_REPEAT, id);
    store_save_info(nb)
}

/// what store_copy_pages_to does with a page after lyt_copy_across (3.4)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytCopy {
    /// write the source file's bytes as they are
    Unchanged,
    /// p was changed (value and/or chunk): serialize p (data = None); refused for a read-only page
    Changed,
    /// the copy cannot go on (the claim failed): bail
    Refuse,
}

/// store_copy_pages_to's hook: p (a page of src) is about to be written into dst. Resolves p's layout exactly as
/// lyt_of_page does (a chunk only when its id equals the value's), claims it in dst and points p at it; a layout page
/// that does not resolve becomes Blank with no chunk. Pushes the path of every layout file it newly wrote into dst to
/// `written` (the host removes them on a bail).
///
/// The layout is the chunk's when it reads and names the value's id, else src's layouts/<id> (never one of dst's).
/// It is claimed in dst by its content, and p wants the value of the same role with dst's id and a chunk of dst's id,
/// the key, the canonical text and the bindings lyt_of_page draws with (the chunk's whenever one reads and its
/// bindings parse, a stale one's too). Unchanged when p has exactly that already (value and tail), else Changed with
/// both set. Never writes the page.
pub fn lyt_copy_across(src: &NotebookInfo, dst: &NotebookInfo, p: &mut Page, written: &mut Vec<String>) -> LytCopy {
    if !paper_is_layout(p.paper) {
        return LytCopy::Unchanged;
    }
    let (id, role) = (paper_layout_id(p.paper), paper_layout_role(p.paper));
    let ch = chunk_ref(&p.tail);
    let vars = match &ch {
        Some(c) if lyt_vars_parse(c.vars).is_some() => c.vars.to_vec(),
        _ => Vec::new(),
    };
    let doc = ch.as_ref().filter(|c| c.id == id).and_then(|c| chunk_doc(c.doc)).or_else(|| file_doc(src.id.as_str(), id));
    let Some(doc) = doc else {
        // (the source draws it white: so does the copy, never on a layout of dst's that has its id)
        p.paper = PAPER_BLANK;
        lyt_chunk_remove(&mut p.tail);
        return LytCopy::Changed;
    };
    let mut dir = String::new();
    if store_notebook_dir(dst.id.as_str(), &mut dir, 700) != 0 {
        return LytCopy::Refuse;
    }
    let Some((nid, wrote)) = claim(&dir, &doc) else { return LytCopy::Refuse };
    if let Some(w) = wrote {
        written.push(w);
    }
    let want = paper_layout(role, nid);
    let chunk = LytChunk { id: nid, key: lyt_key(&doc), doc: lyt_write(&doc).into_bytes(), vars };
    let mut tail = p.tail.clone();
    if !lyt_chunk_set(&mut tail, &chunk) {
        // (no room for the chunk after bytes that are no chunk: only a read-only page has those, and the host refuses
        // to change one)
        p.paper = want;
        return LytCopy::Changed;
    }
    if p.paper == want && tail == p.tail {
        return LytCopy::Unchanged;
    }
    p.paper = want;
    p.tail = tail;
    LytCopy::Changed
}

/// (relative name, bytes) of every file under the notebook folder's layouts/: the plain files named
/// `[0-9a-f]{6}.layout` (at most LYT_PER_NOTEBOOK_MAX), index.ini and planner.ini, each read within its cap (one
/// past it is left out), sorted by name.
pub fn lyt_raw_files(nbdir: &str) -> Vec<(String, Vec<u8>)> {
    let dir = format!("{nbdir}/{LYT_DIR}");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    let mut names: Vec<String> = Vec::new();
    for e in rd.take(DIR_SCAN_MAX) {
        let Ok(e) = e else { continue };
        let Some(n) = e.file_name().to_str().map(str::to_string) else { continue };
        if file_id(&n).is_some() || n == INDEX_FILE || n == PLANNER_FILE {
            names.push(n);
        }
    }
    names.sort();
    let mut out = Vec::new();
    let mut taken = 0usize;
    for n in names {
        let cap = match n.as_str() {
            INDEX_FILE => INDEX_FILE_MAX,
            PLANNER_FILE => PLANNER_FILE_MAX,
            _ => {
                if taken >= LYT_PER_NOTEBOOK_MAX {
                    continue;
                }
                LYT_FILE_MAX
            }
        };
        // (plain files only: read_file_max opens with no link followed and refuses anything else)
        if let Some(b) = read_file_max(&format!("{dir}/{n}"), cap) {
            if cap == LYT_FILE_MAX {
                taken += 1;
            }
            out.push((n, b));
        }
    }
    out
}

// ---- the owner's library: root/layouts/ (My layouts), the last layout used and the builder's draft ----

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LytEntry {
    pub name: String,
    pub file: String,
    pub key: u64,
    pub bad: Option<LytErr>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LytSaveErr {
    Name,
    Full,
    Exists,
    Write,
}

/// the longest library name, bytes of UTF-8 (the file is that and ".layout")
const LIB_NAME_MAX: usize = 95;
const LAST_FILE: &str = ".last.layout";
const DRAFT_FILE: &str = ".draft.layout";

pub fn lyt_library_dir() -> String {
    format!("{}/{}", store_root(), LYT_DIR)
}

/// A library file's name as the functions below take it: a name in root/layouts/ (no folder), `<name>.layout`, not
/// hidden.
fn lib_file_ok(file: &str) -> bool {
    file.len() > LYT_EXT.len() && file.ends_with(LYT_EXT) && !file.starts_with('.') && !file.contains('/') && !file.contains('\0')
}

/// A name the owner typed, trimmed, as a library file can have it on a FAT card: 1 to LIB_NAME_MAX bytes, none of
/// / \ : * ? " < > | or a control character, no dot first, no dot or space last.
fn lib_name(name: &str) -> Option<&str> {
    let t = name.trim();
    if t.is_empty() || t.len() > LIB_NAME_MAX || t.starts_with('.') || t.ends_with('.') || t.ends_with(' ') {
        return None;
    }
    if t.chars().any(|c| c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')) {
        return None;
    }
    Some(t)
}

/// The library's layout files (not hidden), as they are named; at most DIR_SCAN_MAX names are looked at.
fn lib_files(dir: &str) -> Vec<String> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    rd.take(DIR_SCAN_MAX)
        .filter_map(|e| e.ok()?.file_name().to_str().map(str::to_string))
        .filter(|n| lib_file_ok(n))
        .collect()
}

/// The same name on a card's file system, which ignores case.
fn same_name(a: &str, b: &str) -> bool {
    a == b || a.to_lowercase() == b.to_lowercase()
}

fn lib_read(path: &str) -> Result<LytDoc, LytErr> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() > LYT_FILE_MAX as u64 => return Err(LytErr::TooBig),
        Ok(m) if m.is_file() => {}
        _ => return Err(LytErr::Header),
    }
    match read_file_max(path, LYT_FILE_MAX) {
        Some(b) => lyt_parse(&b),
        None => Err(LytErr::Header),
    }
}

/// My layouts: the plain `*.layout` files of root/layouts/ (dot files are the app's own), at most LYT_LIBRARY_MAX,
/// each parsed: a file that does not read, or that a newer Grimoire made (lyt_newer: LytErr::Newer), is listed with
/// why. The name is the file's without ".layout"; sorted by name, case ignored.
pub fn lyt_library_list() -> Vec<LytEntry> {
    let dir = lyt_library_dir();
    // (sorted as "name in lower case NUL name": by name, case ignored, then as written; a file name holds no NUL)
    let mut keyed: Vec<String> = lib_files(&dir).into_iter().map(|f| format!("{}\0{f}", f.to_lowercase())).collect();
    keyed.sort();
    let files = keyed.into_iter().filter_map(|k| k.split_once('\0').map(|(_, f)| f.to_string()));
    let mut out = Vec::new();
    for f in files {
        if out.len() >= LYT_LIBRARY_MAX {
            break;
        }
        let path = format!("{dir}/{f}");
        if std::fs::symlink_metadata(&path).map_or(true, |m| !m.is_file()) {
            continue;
        }
        let (key, bad) = match lib_read(&path) {
            Ok(d) => (lyt_key(&d), lyt_newer(&d).then_some(LytErr::Newer)),
            Err(e) => (0, Some(e)),
        };
        let name = f[..f.len() - LYT_EXT.len()].to_string();
        out.push(LytEntry { name, file: f, key, bad });
    }
    out
}

/// A My layouts file (LytEntry.file), parsed. LytErr::Header for a name that is no library file's or a file that does
/// not read, TooBig past LYT_FILE_MAX.
pub fn lyt_library_read(file: &str) -> Result<LytDoc, LytErr> {
    if !lib_file_ok(file) {
        return Err(LytErr::Header);
    }
    lib_read(&format!("{}/{file}", lyt_library_dir()))
}

/// Whether two paths are one file (a card or a disk that ignores case gives one file two spellings).
fn same_file(a: &str, b: &str) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

/// Saves doc in My layouts as `name` (trimmed; the head's `name` set to it) and gives its file. Name: a name no FAT
/// card takes (lib_name). Exists: another file has that name (case ignored). Full: LYT_LIBRARY_MAX files already, for
/// a new one. Write: the file could not be written. `replace` names the file this overwrites (an edit of a saved
/// layout), which is renamed when the name changed.
pub fn lyt_library_save(doc: &LytDoc, name: &str, replace: Option<&str>) -> Result<String, LytSaveErr> {
    let Some(name) = lib_name(name) else { return Err(LytSaveErr::Name) };
    let replace = replace.filter(|f| lib_file_ok(f));
    let dir = lyt_library_dir();
    if store_root().is_empty() {
        return Err(LytSaveErr::Write);
    }
    let file = format!("{name}{LYT_EXT}");
    let files = lib_files(&dir);
    if files.iter().any(|f| same_name(f, &file) && replace.is_none_or(|r| !same_name(f, r))) {
        return Err(LytSaveErr::Exists);
    }
    let replacing = replace.is_some_and(|r| files.iter().any(|f| f == r));
    if !replacing && files.len() >= LYT_LIBRARY_MAX {
        return Err(LytSaveErr::Full);
    }
    let mut d = doc.clone();
    d.set_head("name", name);
    if lyt_check(&d).is_err() {
        return Err(LytSaveErr::Write);
    }
    if mkdir_p(&dir) != 0 {
        return Err(LytSaveErr::Write);
    }
    let path = format!("{dir}/{file}");
    // A new name that differs from the replaced file's in case alone: written over that file, then renamed through a
    // hidden name (FAT and other case-blind file systems take a case-only rename, or a write, as no change of name).
    if let Some(old) = replace.filter(|r| replacing && *r != file && same_name(r, &file)) {
        let at = format!("{dir}/{old}");
        if write_file_atomic(&at, lyt_write(&d).as_bytes()) != 0 {
            return Err(LytSaveErr::Write);
        }
        let mid = format!("{dir}/.rename{LYT_EXT}");
        if std::fs::rename(&at, &mid).is_err() {
            return Ok(old.to_string());
        }
        if std::fs::rename(&mid, &path).is_err() {
            return if std::fs::rename(&mid, &at).is_ok() { Ok(old.to_string()) } else { Err(LytSaveErr::Write) };
        }
        return Ok(file);
    }
    if write_file_atomic(&path, lyt_write(&d).as_bytes()) != 0 {
        return Err(LytSaveErr::Write);
    }
    if let Some(old) = replace.filter(|r| *r != file) {
        let old = format!("{dir}/{old}");
        if !same_file(&old, &path) {
            let _ = std::fs::remove_file(&old);
        }
    }
    Ok(file)
}

/// A My layouts file renamed to `name` (its head's `name` too), with lyt_library_save's errors; a file that does not
/// read is renamed as it is. Its new file.
pub fn lyt_library_rename(file: &str, name: &str) -> Result<String, LytSaveErr> {
    if !lib_file_ok(file) {
        return Err(LytSaveErr::Write);
    }
    let Some(n) = lib_name(name) else { return Err(LytSaveErr::Name) };
    let dir = lyt_library_dir();
    let path = format!("{dir}/{file}");
    if std::fs::symlink_metadata(&path).map_or(true, |m| !m.is_file()) {
        return Err(LytSaveErr::Write);
    }
    if let Ok(doc) = lib_read(&path) {
        return lyt_library_save(&doc, n, Some(file));
    }
    let to = format!("{n}{LYT_EXT}");
    if lib_files(&dir).iter().any(|f| same_name(f, &to) && !same_name(f, file)) {
        return Err(LytSaveErr::Exists);
    }
    let dest = format!("{dir}/{to}");
    if same_name(file, &to) && file != to {
        let mid = format!("{dir}/.rename{LYT_EXT}");
        if std::fs::rename(&path, &mid).is_err() {
            return Err(LytSaveErr::Write);
        }
        if std::fs::rename(&mid, &dest).is_err() {
            let _ = std::fs::rename(&mid, &path);
            return Err(LytSaveErr::Write);
        }
        return Ok(to);
    }
    if std::fs::rename(&path, &dest).is_err() {
        return Err(LytSaveErr::Write);
    }
    Ok(to)
}

/// A My layouts file deleted; false when it is no library file's name or could not be removed.
pub fn lyt_library_delete(file: &str) -> bool {
    lib_file_ok(file) && std::fs::remove_file(format!("{}/{file}", lyt_library_dir())).is_ok()
}

fn hidden_get(file: &str) -> Option<LytDoc> {
    if store_root().is_empty() {
        return None;
    }
    lib_read(&format!("{}/{file}", lyt_library_dir())).ok()
}
fn hidden_set(file: &str, doc: &LytDoc) {
    if store_root().is_empty() || lyt_check(doc).is_err() {
        return;
    }
    let dir = lyt_library_dir();
    if mkdir_p(&dir) == 0 && write_file_atomic(&format!("{dir}/{file}"), lyt_write(doc).as_bytes()) != 0 {
        qlog!("layout: cannot write %s", file);
    }
}

/// the layout used last (Use layout), from root/layouts/.last.layout
pub fn lyt_last_get() -> Option<LytDoc> {
    hidden_get(LAST_FILE)
}

/// root/layouts/.last.layout, written atomically
pub fn lyt_last_set(doc: &LytDoc) {
    hidden_set(LAST_FILE, doc);
}

/// the builder's unsaved work, from root/layouts/.draft.layout
pub fn lyt_draft_get() -> Option<LytDoc> {
    hidden_get(DRAFT_FILE)
}

/// root/layouts/.draft.layout written atomically; None deletes it
pub fn lyt_draft_set(doc: Option<&LytDoc>) {
    match doc {
        Some(d) => hidden_set(DRAFT_FILE, d),
        None => {
            if !store_root().is_empty() {
                let _ = std::fs::remove_file(format!("{}/{DRAFT_FILE}", lyt_library_dir()));
            }
        }
    }
}
