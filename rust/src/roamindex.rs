//! root/roam-index.ini: the notes' nodes, links and TODOs, and the notebooks' links to nodes, kept between runs
//! (Rust only, Grimacs, issue #492; DESIGN 2.6, docs/GRIMACS.md section 4). A cache in backlinks.rs's pattern:
//! deleting it loses nothing, a file that does not read (a line that does not parse, past ROAM_INDEX_FILE_MAX,
//! another `v=`, a checksum that does not match) is built again, and every answer comes from the files.
//!
//! ```text
//! # Grimoire: notes' nodes and links for Grimacs (a cache: deleting it loses nothing)
//! v=2
//! file=<stamp, 16 hex>,<mtime s>,<o|m>,<path relative to notes>
//! node=<level>,<pos>,<id>\t<title>
//! olp=<id>\t<ancestor>\t<ancestor>...
//! alias=<id>\t<alias>
//! tag=<id>\t<tag>
//! ref=<id>\t<ref>
//! link=<pos>,<n|p|t|f|w>,<source id, or ->\t<target>
//! todo=<pos>,<level>,<0|1 done>,<line>\t<KEYWORD>\t<title>\t<file title>[\t<tag>...]
//! book=<notebook id>,<links.ini stamp, 16 hex>
//! page=<page id>\t<node id>
//! end=<checksum of every byte before this line, 16 hex>
//! ```
//!
//! Lines after a `file=` belong to it; `olp=`, `alias=`, `tag=` and `ref=` to the `node=` before them; `page=` to
//! the `book=` before it. Files come in path order, notebooks in id order. Tabs and line breaks in a value are
//! kept as spaces (a cache only). `todo=` carries the heading's line, its file's title and its tags (DESIGN 2.6's
//! line has neither), kept for the agenda (cut from 2.5 for the zip: DESIGN 8).
//!
//! Kept current by steps on idle ticks (roam_step), each short however big the notes are (#606): 64 KiB of the cache
//! read and parsed; or 128 entries of a folder read, or looked at; or up to 16 files' stamps checked, stopping at a
//! changed one; or that one file read and parsed, alone in its step; or 8 notebooks' links.ini stamps checked with at
//! most one read; or about 64 KiB of the cache written (a long note's lines a part of their own). A pass starts when the state is loaded and at roam_revalidate (which never loads: a state not
//! loaded is loaded by the steps or the first query); at its end the missing are dropped and, when what the file
//! holds changed, its write begins: to `<file>.tmp`, a part a step, renamed over the file, never fsynced (Sum), begun
//! again when the index changes under it. Queries never step: each reads what of the cache is unread first. When the
//! cache did not read and no pass has ended, the first query also reads the top of notes (at most 64 files) so it
//! finds the nodes there at once, as the lookups before the index did. The state is per thread and starts again when
//! the store's root changes.

use crate::prelude::*;
use crate::roam::*;
use crate::roamfile::{link_contexts, parse, FileLink};
use crate::textedit::TEXT_MAX;
use crate::textview::{dialect_of, Dialect};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

const HEADER: &str = "# Grimoire: notes' nodes and links for Grimacs (a cache: deleting it loses nothing)";
/// Files whose stamps a step checks (reading at most one).
pub const ROAM_STATS_PER_STEP: usize = 16;
/// Notebooks whose links.ini stamps a step checks (reading at most one).
pub const ROAM_BOOKS_PER_STEP: usize = 8;
/// The most folders deep the index looks (notes itself is 0): a note's path has at most 8 components.
const DEPTH_MAX: usize = 7;
/// The most skipped paths kept for roam_skipped.
pub const ROAM_SKIPPED_MAX: usize = 100;
/// The most files read when the state is loaded with no cache (the top of notes).
pub const ROAM_SEED_READS: usize = 64;
/// The most source files a backlinks query reads for its previews.
const PREVIEW_FILES_MAX: usize = 32;
/// The bytes of the cache a step reads and parses, or writes (#606: a step stays short however big the cache).
const CACHE_STEP_BYTES: usize = 64 * 1024;
/// The entries of a folder a step reads, or looks at.
const LIST_PER_STEP: usize = 128;

/// A note as the index holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct FileEnt {
    pub rel: String,
    pub stamp: u64,
    pub mtime: i64,
    pub dialect: Dialect,
    pub nodes: Vec<RoamNode>,
    pub links: Vec<FileLink>,
    pub todos: Vec<RoamTodo>,
}

/// A notebook's links.ini as the index holds it: its stamp and its links to nodes (page id, node id), sorted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BookEnt {
    pub nb: String,
    pub stamp: u64,
    pub pages: Vec<(u32, String)>,
}

/// A folder being listed: its entries read a part at a time (`rd`, then None once all are read, sorted), then
/// looked at a part at a time from `at`.
struct Listing {
    dir: String,
    depth: usize,
    rd: Option<std::fs::ReadDir>,
    ents: Vec<(String, std::fs::FileType)>,
    at: usize,
}

#[derive(Default)]
struct Pass {
    /// folders still to list, relative to notes ("" notes itself), and their depth
    dirs: Vec<(String, usize)>,
    /// the folder being listed
    cur: Option<Listing>,
    /// the notes found, sorted once the listing ends
    found: Vec<String>,
    listed: bool,
    /// the next of `found` to check
    at: usize,
    /// the paths checked and kept
    kept: HashSet<String>,
    /// the notebooks, once listed
    books: Option<Vec<String>>,
    book_at: usize,
    skipped: Vec<(RoamSkip, String)>,
}

#[derive(Default)]
struct Index {
    root: String,
    loaded: bool,
    files: Vec<FileEnt>,
    books: Vec<BookEnt>,
    pass: Option<Pass>,
    generation: u32,
    /// what the file holds differs from memory
    dirty: bool,
    /// the cache file was there when loaded
    had_file: bool,
    skipped: Vec<(RoamSkip, String)>,
    /// id -> (file, node), rebuilt when `maps` is false
    ids: HashMap<String, (usize, usize)>,
    maps: bool,
    reads: u32,
    /// the cache was read, or a pass has ended: queries have something from before to answer with (roam_warm)
    warm: bool,
    /// changes to what the file holds, counted: a write under way begins again when this moved
    edits: u64,
    /// the cache being read, a part a step
    ld: Option<Load>,
    /// the cache being written, a part a step
    out: Option<Out>,
    /// no cache read and no pass ended yet: the first query reads the top of notes (seed)
    seed_due: bool,
}

/// The cache being read: the parts read so far parsed (Parser), summed, and the `end=` line kept.
struct Load {
    f: std::fs::File,
    size: u64,
    got: u64,
    carry: Vec<u8>,
    p: Parser,
    sum: Sum,
    end: Vec<u8>,
}

/// The cache being written to `<file>.tmp`, then renamed over it: the next note to write, then notebook.
struct Out {
    edits: u64,
    f: Option<std::fs::File>,
    fi: usize,
    bi: usize,
    sum: Sum,
    buf: String,
    bytes: usize,
}

thread_local! {
    static IX: RefCell<Index> = RefCell::new(Index::default());
}

fn with<R>(f: impl FnOnce(&mut Index) -> R) -> R {
    // (a state per data folder and notes folder: a test's own root, or the notes a computer's run chose; worked out
    // before the borrow, as the run's first roam_dir() reads the init file)
    let root = format!("{}\n{}", store_root(), roam_dir());
    IX.with(|x| {
        let mut x = x.borrow_mut();
        if x.root != root {
            *x = Index { root, ..Index::default() };
        }
        f(&mut x)
    })
}

/// roam-index.ini for Grimoire's own Notes; for a notes folder a computer chose (#565), roam-index-<16 hex of its
/// path>.ini, so each folder keeps its own and going back to Notes finds Notes' as it was.
fn cache_path() -> String {
    let root = store_root();
    let root = root.trim_end_matches('/');
    match crate::roam::roam_dir_chosen() {
        None => format!("{root}/roam-index.ini"),
        Some(dir) => {
            let h = dir.bytes().fold(1469598103934665603u64, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
            format!("{root}/roam-index-{h:016x}.ini")
        }
    }
}

fn hex16(s: &str) -> Option<u64> {
    (s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit())).then(|| u64::from_str_radix(s, 16).ok()).flatten()
}

/// A value as the cache keeps it: tabs and line breaks as spaces.
fn clean(s: &str) -> std::borrow::Cow<'_, str> {
    // (borrowed when there is nothing to change: the cache's writing makes no copy of each value, #606)
    if s.contains(['\t', '\n', '\r']) {
        std::borrow::Cow::Owned(s.replace(['\t', '\n', '\r'], " "))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

fn clean_all(v: &mut [String]) {
    for s in v.iter_mut() {
        if s.contains(['\t', '\n', '\r']) {
            *s = clean(s).into_owned();
        }
    }
}

/// An id the cache can hold: not empty, no control character.
fn id_ok(id: &str) -> bool {
    !id.is_empty() && !id.chars().any(char::is_control)
}

/// A notebook id as store.rs names its folders.
fn nb_ok(s: &str) -> bool {
    !s.is_empty() && s.len() < STORE_ID_LEN && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
}

fn ext_char(d: Dialect) -> char {
    match d {
        Dialect::Org => 'o',
        Dialect::Md | Dialect::Fixed => 'm',
    }
}

// ---- the cache's text ----

/// The cache's last line: `end=` and the checksum of every byte before it (Sum), 16 hex.
const END_LEN: usize = "end=0123456789abcdef\n".len();

/// The cache's checksum: its bytes as little-endian words, each mixed in, then the length. The file is renamed
/// into place without an fsync (a cache, as the page previews are: each fsync on the Kindle waits 15-25 ms, and
/// this one would wait for megabytes), so a file a crash tore (cut short, or a block of zeros or of another file's
/// bytes in it) is told by this and built again.
#[derive(Clone, Copy)]
struct Sum {
    h: u64,
    tail: u64,
    n: u32,
    len: u64,
}

impl Sum {
    fn new() -> Sum {
        Sum { h: 0x9E37_79B9_7F4A_7C15, tail: 0, n: 0, len: 0 }
    }

    fn word(&mut self, w: u64) {
        self.h = (self.h ^ w).wrapping_mul(0xFF51_AFD7_ED55_8CCD).rotate_left(31);
    }

    fn feed(&mut self, mut b: &[u8]) {
        self.len += b.len() as u64;
        while self.n != 0 && !b.is_empty() {
            self.tail |= (b[0] as u64) << (8 * self.n);
            self.n += 1;
            b = &b[1..];
            if self.n == 8 {
                let t = self.tail;
                self.word(t);
                (self.tail, self.n) = (0, 0);
            }
        }
        let mut words = b.chunks_exact(8);
        for w in &mut words {
            self.word(u64::from_le_bytes([w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7]]));
        }
        for &c in words.remainder() {
            self.tail |= (c as u64) << (8 * self.n);
            self.n += 1;
        }
    }

    /// The `end=` line for what was fed.
    fn line(mut self) -> String {
        let (t, len) = (self.tail, self.len);
        self.word(t);
        self.word(len);
        format!("end={:016x}\n", self.h ^ (self.h >> 29))
    }
}

/// The cache's first lines.
fn head_text(o: &mut String) {
    o.push_str(HEADER);
    o.push_str("\nv=2\n");
}

/// A note's lines in the cache.
fn file_text(o: &mut String, f: &FileEnt) {
    use std::fmt::Write as _;
    let _ = writeln!(o, "file={:016x},{},{},{}", f.stamp, f.mtime, ext_char(f.dialect), f.rel);
    for n in &f.nodes {
        let _ = writeln!(o, "node={},{},{}\t{}", n.level, n.pos, n.id, clean(&n.title));
        if !n.olp.is_empty() {
            o.push_str("olp=");
            o.push_str(&n.id);
            for a in &n.olp {
                o.push('\t');
                o.push_str(&clean(a));
            }
            o.push('\n');
        }
        for (key, list) in [("alias", &n.aliases), ("tag", &n.tags), ("ref", &n.refs)] {
            for v in list {
                let _ = writeln!(o, "{key}={}\t{}", n.id, clean(v));
            }
        }
    }
    for l in &f.links {
        let _ = writeln!(o, "link={},{},{}\t{}", l.pos, l.kind as char, l.src.as_deref().unwrap_or("-"), clean(&l.target));
    }
    for t in &f.todos {
        let _ = write!(o, "todo={},{},{},{}\t{}\t{}\t{}", t.pos, t.level, t.done as u8, t.line, clean(&t.keyword), clean(&t.title), clean(&t.file_title));
        for g in &t.tags {
            o.push('\t');
            o.push_str(&clean(g));
        }
        o.push('\n');
    }
}

/// A notebook's lines in the cache.
fn book_text(o: &mut String, b: &BookEnt) {
    use std::fmt::Write as _;
    let _ = writeln!(o, "book={},{:016x}", b.nb, b.stamp);
    for (pid, id) in &b.pages {
        let _ = writeln!(o, "page={pid}\t{id}");
    }
}

/// The cache's text for these files and notebooks.
pub fn roamindex_text(files: &[FileEnt], books: &[BookEnt]) -> String {
    let mut o = String::with_capacity(4096);
    head_text(&mut o);
    for f in files {
        file_text(&mut o, f);
    }
    for b in books {
        book_text(&mut o, b);
    }
    let mut sum = Sum::new();
    sum.feed(o.as_bytes());
    o.push_str(&sum.line());
    o
}

/// A cache's text with its `end=` line made again for what is before it (the tests' way to change a line and see
/// that the line, not the checksum, is what fails).
#[doc(hidden)]
pub fn roamindex_resealed(text: &str) -> String {
    let body = text.rfind("\nend=").map_or(text, |i| &text[..i + 1]);
    let mut sum = Sum::new();
    sum.feed(body.as_bytes());
    format!("{body}{}", sum.line())
}

/// The cache's lines read in order, strictly (roamindex_parse whole; a load a part at a time).
#[derive(Default)]
struct Parser {
    files: Vec<FileEnt>,
    books: Vec<BookEnt>,
    nn: usize,
    nl: usize,
    np: usize,
    /// in a file until a book= line
    in_books: bool,
    /// the header's lines read
    head: u8,
}

impl Parser {
    /// One line (without its `\n`): None when it does not parse.
    fn line(&mut self, line: &[u8]) -> Option<()> {
        let line = std::str::from_utf8(line).ok()?;
        if self.head < 2 {
            let want = if self.head == 0 { HEADER } else { "v=2" };
            self.head += 1;
            return (line == want).then_some(());
        }
        let (key, v) = line.split_once('=')?;
        if line.contains('\r') {
            return None;
        }
        let in_books = self.in_books;
        match key {
            "file" if !in_books => {
                let mut p = v.splitn(4, ',');
                let stamp = hex16(p.next()?)?;
                let mtime: i64 = p.next()?.parse().ok()?;
                let ext = p.next()?;
                let rel = p.next()?;
                let dialect = match ext {
                    "o" => Dialect::Org,
                    "m" => Dialect::Md,
                    _ => return None,
                };
                if !roam_rel_ok(rel, true) || dialect_of(rel) != dialect || self.files.last().is_some_and(|f| f.rel.as_str() >= rel) || self.files.len() >= ROAM_FILES_MAX {
                    return None;
                }
                self.files.push(FileEnt { rel: rel.to_string(), stamp, mtime, dialect, nodes: Vec::new(), links: Vec::new(), todos: Vec::new() });
            }
            "node" if !in_books => {
                let f = self.files.last_mut()?;
                let (head, title) = v.split_once('\t')?;
                let mut p = head.splitn(3, ',');
                let level: u8 = p.next()?.parse().ok()?;
                let pos: usize = p.next()?.parse().ok()?;
                let id = p.next()?;
                if !id_ok(id) || (level == 0 && pos != 0) || (f.dialect == Dialect::Md && (level != 0 || pos != 0)) {
                    return None;
                }
                self.nn += 1;
                if self.nn > ROAM_NODES_MAX {
                    return None;
                }
                f.nodes.push(RoamNode { id: id.to_string(), title: title.to_string(), file: f.rel.clone(), level, pos, mtime: f.mtime, dialect: f.dialect, ..Default::default() });
            }
            "olp" | "alias" | "tag" | "ref" if !in_books => {
                let n = self.files.last_mut()?.nodes.last_mut()?;
                let (id, rest) = v.split_once('\t')?;
                if id != n.id {
                    return None;
                }
                match key {
                    "olp" => {
                        if !n.olp.is_empty() {
                            return None;
                        }
                        n.olp = rest.split('\t').map(str::to_string).collect();
                    }
                    "alias" => n.aliases.push(rest.to_string()),
                    "tag" => n.tags.push(rest.to_string()),
                    _ => n.refs.push(rest.to_string()),
                }
            }
            "link" if !in_books => {
                let f = self.files.last_mut()?;
                let (head, target) = v.split_once('\t')?;
                let mut p = head.splitn(3, ',');
                let pos: usize = p.next()?.parse().ok()?;
                let kind = p.next()?;
                let src = p.next()?;
                if kind.len() != 1 || !b"nptfw".contains(&kind.as_bytes()[0]) || target.is_empty() || src.is_empty() {
                    return None;
                }
                self.nl += 1;
                if self.nl > ROAM_LINKS_MAX {
                    return None;
                }
                let src = (src != "-").then(|| src.to_string());
                if src.as_deref().is_some_and(|s| !id_ok(s)) {
                    return None;
                }
                f.links.push(FileLink { pos, kind: kind.as_bytes()[0], src, target: target.to_string() });
            }
            "todo" if !in_books => {
                let f = self.files.last_mut()?;
                if f.dialect != Dialect::Org {
                    return None;
                }
                let mut parts = v.split('\t');
                let mut p = parts.next()?.split(',');
                let pos: usize = p.next()?.parse().ok()?;
                let level: u8 = p.next()?.parse().ok()?;
                let done = match p.next()? {
                    "0" => false,
                    "1" => true,
                    _ => return None,
                };
                let line: u32 = p.next()?.parse().ok()?;
                if p.next().is_some() || level == 0 || line == 0 {
                    return None;
                }
                let keyword = parts.next()?.to_string();
                let title = parts.next()?.to_string();
                let file_title = parts.next()?.to_string();
                let tags: Vec<String> = parts.map(str::to_string).collect();
                if keyword.is_empty() {
                    return None;
                }
                f.todos.push(RoamTodo { file: f.rel.clone(), file_title, pos, line, level, keyword, done, title, tags });
            }
            "book" => {
                self.in_books = true;
                let (nb, stamp) = v.split_once(',')?;
                let stamp = hex16(stamp)?;
                if !nb_ok(nb) || self.books.last().is_some_and(|b| b.nb.as_str() >= nb) {
                    return None;
                }
                self.books.push(BookEnt { nb: nb.to_string(), stamp, pages: Vec::new() });
            }
            "page" => {
                let b = self.books.last_mut()?;
                let (pid, id) = v.split_once('\t')?;
                let pid: u32 = pid.parse().ok()?;
                if pid == 0 || !id_ok(id) || b.pages.last().is_some_and(|(p, i)| (*p, i.as_str()) >= (pid, id)) {
                    return None;
                }
                self.np += 1;
                if self.np > ROAM_PAGE_LINKS_MAX {
                    return None;
                }
                b.pages.push((pid, id.to_string()));
            }
            _ => return None,
        }
        Some(())
    }

    /// The lines of `chunk` that end in it, parsed (`carry` holds the line begun before it, and keeps the one
    /// begun at its end).
    fn feed(&mut self, carry: &mut Vec<u8>, chunk: &[u8]) -> Option<()> {
        let mut rest = chunk;
        while let Some(i) = rest.iter().position(|&c| c == b'\n') {
            if carry.is_empty() {
                self.line(&rest[..i])?;
            } else {
                carry.extend_from_slice(&rest[..i]);
                let l = std::mem::take(carry);
                self.line(&l)?;
            }
            rest = &rest[i + 1..];
        }
        carry.extend_from_slice(rest);
        Some(())
    }

    fn done(self) -> Option<(Vec<FileEnt>, Vec<BookEnt>)> {
        (self.head == 2).then_some((self.files, self.books))
    }
}

/// The cache's text read strictly: None for a checksum that does not match, any line that does not parse, another
/// version, files or notebooks out of order or twice, or past a cap.
pub fn roamindex_parse(text: &[u8]) -> Option<(Vec<FileEnt>, Vec<BookEnt>)> {
    if text.len() > ROAM_INDEX_FILE_MAX {
        return None;
    }
    let (body, end) = text.split_at(text.len().checked_sub(END_LEN)?);
    let mut sum = Sum::new();
    sum.feed(body);
    if end != sum.line().as_bytes() || body.last() != Some(&b'\n') {
        return None;
    }
    let mut p = Parser::default();
    let mut carry = Vec::new();
    p.feed(&mut carry, body)?;
    p.done()
}

// ---- reading notes and notebooks ----

/// A note's stamp (backlinks.rs's file_stamp: identity, size and times hashed), its size and mtime; None when it is
/// not a regular file (a link, a folder, not there).
fn stat_of(abs: &str) -> Option<(u64, u64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let st = std::fs::symlink_metadata(abs).ok()?;
    if !st.file_type().is_file() {
        return None;
    }
    let v = [st.dev(), st.ino(), st.size(), st.mtime() as u64, st.mtime_nsec() as u64, st.ctime() as u64];
    let mut h: u64 = 1469598103934665603; // FNV-1a
    for x in v {
        for b in (0..64).step_by(8) {
            h = (h ^ ((x >> b) & 0xFF)).wrapping_mul(1099511628211);
        }
    }
    Some((h | 1, st.size(), st.mtime()))
}

/// A note's entry from its text.
fn entry_of(rel: &str, stamp: u64, mtime: i64, text: &str) -> FileEnt {
    let d = dialect_of(rel);
    let p = parse(rel, text, d, mtime);
    // (each value made again only when it holds a tab or a line break)
    let mut nodes = p.nodes;
    for n in &mut nodes {
        clean_all(std::slice::from_mut(&mut n.title));
        clean_all(&mut n.aliases);
        clean_all(&mut n.tags);
        clean_all(&mut n.refs);
        clean_all(&mut n.olp);
    }
    let mut links = p.links;
    for l in &mut links {
        clean_all(std::slice::from_mut(&mut l.target));
    }
    let mut todos = p.todos;
    for t in &mut todos {
        clean_all(std::slice::from_mut(&mut t.title));
        clean_all(std::slice::from_mut(&mut t.file_title));
        clean_all(&mut t.tags);
    }
    FileEnt { rel: rel.to_string(), stamp, mtime, dialect: d, nodes, links, todos }
}

/// A note read and parsed: None when it is not a regular file inside notes, or too big (Err with why).
fn read_note(x: &mut Index, rel: &str) -> Result<FileEnt, RoamSkip> {
    let abs = roam_abs_of(rel).ok_or(RoamSkip::NotRegular)?;
    let (stamp, size, mtime) = stat_of(&abs).ok_or(RoamSkip::NotRegular)?;
    if size as usize > TEXT_MAX {
        return Err(RoamSkip::TooBig);
    }
    // (a cloud placeholder is never read: a read would wait for the download, or fail; the next pass looks again)
    if crate::light::files_reach().is_some_and(|r| r.online_only(&abs)) {
        return Err(RoamSkip::OnlineOnly);
    }
    x.reads += 1;
    let bytes = read_file_max(&abs, TEXT_MAX).ok_or(RoamSkip::TooBig)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(entry_of(rel, stamp, mtime, &text))
}

/// A notebook's links to nodes from its links.ini's `link.` lines (nav::link_key, so a line any version carried is
/// read too): the last line for a page's link wins; only `id:` targets kept.
pub fn roamindex_book_links(text: &[u8]) -> Vec<(u32, String)> {
    let mut by_key: Vec<((u32, u32), Option<String>)> = Vec::new();
    let mut at: HashMap<(u32, u32), usize> = HashMap::new();
    for line in text.split(|&c| c == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let Some((pid, seed, target)) = crate::nav::link_key(line) else { continue };
        let id = target
            .strip_prefix(b"id:")
            .filter(|t| !t.is_empty() && t.len() <= 60 && t.iter().all(|c| (b'!'..=b'~').contains(c)))
            .and_then(|t| std::str::from_utf8(t).ok())
            .map(str::to_string);
        match at.get(&(pid, seed)) {
            Some(&i) => by_key[i].1 = id,
            None => {
                at.insert((pid, seed), by_key.len());
                by_key.push(((pid, seed), id));
            }
        }
    }
    let mut out: Vec<(u32, String)> = by_key.into_iter().filter_map(|((pid, _), id)| Some((pid, id?))).collect();
    out.sort();
    out.dedup();
    out
}

fn read_book(x: &mut Index, nb: &str) -> Vec<(u32, String)> {
    let mut dir = String::new();
    if store_notebook_dir(nb, &mut dir, 600) != 0 {
        return Vec::new();
    }
    x.reads += 1;
    match read_file_max(&format!("{dir}/links.ini"), crate::nav::NAV_LINKS_FILE_MAX) {
        Some(b) => roamindex_book_links(&b),
        None => Vec::new(),
    }
}

fn skip(list: &mut Vec<(RoamSkip, String)>, why: RoamSkip, rel: &str) {
    if list.len() < ROAM_SKIPPED_MAX && !list.iter().any(|(_, r)| r == rel) {
        list.push((why, rel.to_string()));
    }
}

/// Whether a name is one the index lists: Emacs's auto-save (`#name#`) and lock (`.#name`) files are left out
/// without a word.
fn emacs_own(name: &str) -> bool {
    (name.len() >= 2 && name.starts_with('#') && name.ends_with('#')) || name.starts_with(".#")
}

fn note_named(name: &str) -> bool {
    let n = name.as_bytes();
    let ends = |ext: &[u8]| n.len() > ext.len() && n[n.len() - ext.len()..].eq_ignore_ascii_case(ext);
    ends(b".org") || ends(b".md")
}

// ---- the state ----

/// The file's entry put in (or replaced), the caps kept: the generation moves on when it changed.
fn put(x: &mut Index, mut e: FileEnt, skipped: &mut Vec<(RoamSkip, String)>) {
    let at = x.files.binary_search_by(|f| f.rel.as_str().cmp(&e.rel));
    if let Ok(i) = at {
        if x.files[i] == e {
            return;
        }
        // (compared field by field, every field named so a new one is not missed, the old entry never copied for
        // it: a long note's is hundreds of links, #606)
        let FileEnt { rel, stamp, mtime, dialect, nodes, links, todos } = &x.files[i];
        if *stamp != e.stamp && *rel == e.rel && *mtime == e.mtime && *dialect == e.dialect && *nodes == e.nodes && *links == e.links && *todos == e.todos {
            // (only the stamp moved: the cache's line changes, no answer does)
            x.files[i].stamp = e.stamp;
            mark(x);
            return;
        }
    } else if x.files.len() >= ROAM_FILES_MAX {
        skip(skipped, RoamSkip::PastCap, &e.rel);
        return;
    }
    let old = at.ok().map(|i| (x.files[i].nodes.len(), x.files[i].links.len())).unwrap_or((0, 0));
    let nodes: usize = x.files.iter().map(|f| f.nodes.len()).sum::<usize>() - old.0;
    let links: usize = x.files.iter().map(|f| f.links.len()).sum::<usize>() - old.1;
    if nodes + e.nodes.len() > ROAM_NODES_MAX {
        skip(skipped, RoamSkip::PastCap, &e.rel);
        if let Ok(i) = at {
            x.files.remove(i);
            changed(x);
        }
        return;
    }
    let room = ROAM_LINKS_MAX.saturating_sub(links);
    if e.links.len() > room {
        e.links.truncate(room);
        skip(skipped, RoamSkip::PastCap, &e.rel);
    }
    match at {
        Ok(i) => x.files[i] = e,
        Err(i) => x.files.insert(i, e),
    }
    changed(x);
}

fn changed(x: &mut Index) {
    x.generation = x.generation.wrapping_add(1);
    mark(x);
    x.maps = false;
}

/// What the file holds differs from memory now.
fn mark(x: &mut Index) {
    x.dirty = true;
    x.edits = x.edits.wrapping_add(1);
}

fn put_book(x: &mut Index, mut b: BookEnt, skipped: &mut Vec<(RoamSkip, String)>) {
    let at = x.books.binary_search_by(|o| o.nb.as_str().cmp(&b.nb));
    let others: usize = x.books.iter().filter(|o| o.nb != b.nb).map(|o| o.pages.len()).sum();
    let room = ROAM_PAGE_LINKS_MAX.saturating_sub(others);
    if b.pages.len() > room {
        b.pages.truncate(room);
        skip(skipped, RoamSkip::PastCap, &format!("n:{}", b.nb));
    }
    match at {
        Ok(i) if x.books[i] == b => {}
        Ok(i) => {
            let links_changed = x.books[i].pages != b.pages;
            x.books[i] = b;
            mark(x);
            if links_changed {
                changed(x);
            }
        }
        Err(i) => {
            let has = !b.pages.is_empty();
            x.books.insert(i, b);
            mark(x);
            if has {
                changed(x);
            }
        }
    }
}

/// The notes at the top of notes, read now (at most ROAM_SEED_READS): the state loaded with no cache.
fn seed(x: &mut Index) {
    let Ok(rd) = std::fs::read_dir(roam_dir()) else { return };
    let mut names: Vec<String> = rd.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| roam_rel_ok(n, true)).collect();
    names.sort();
    names.truncate(ROAM_SEED_READS);
    let mut sk = Vec::new();
    for n in names {
        if let Ok(e) = read_note(x, &n) {
            put(x, e, &mut sk);
        }
    }
}

/// The state loaded whole (a query's: the cache read to its end), and with no cache read the top of notes read
/// for the first query (seed), unless a pass has ended since.
fn load(x: &mut Index) {
    while !x.loaded {
        load_part(x, true);
    }
    if x.seed_due {
        x.seed_due = false;
        seed(x);
    }
}

/// A part of the load (a step's: CACHE_STEP_BYTES of the cache), or the rest of it (`whole`).
fn load_part(x: &mut Index, whole: bool) {
    if x.loaded {
        return;
    }
    let mut l = match x.ld.take() {
        Some(l) => l,
        None => {
            let path = cache_path();
            x.had_file = std::fs::symlink_metadata(&path).is_ok();
            let opened = if x.had_file {
                x.reads += 1;
                open_read_nofollow(&path).ok()
            } else {
                None
            };
            match opened {
                Some((f, md)) if md.len() <= ROAM_INDEX_FILE_MAX as u64 && md.len() >= END_LEN as u64 => {
                    Load { f, size: md.len(), got: 0, carry: Vec::new(), p: Parser::default(), sum: Sum::new(), end: Vec::with_capacity(END_LEN) }
                }
                _ => {
                    load_end(x, None);
                    return;
                }
            }
        }
    };
    let mut buf = vec![0u8; CACHE_STEP_BYTES];
    loop {
        match load_read(&mut l, &mut buf) {
            Some(true) if !whole => {
                x.ld = Some(l);
                return;
            }
            Some(true) => {}
            Some(false) => {
                let ok = l.got == l.size && l.carry.is_empty() && l.end == l.sum.line().as_bytes();
                load_end(x, if ok { l.p.done() } else { None });
                return;
            }
            None => {
                load_end(x, None);
                return;
            }
        }
    }
}

/// One read of the cache into `buf`, parsed and summed: Some(true) while there is more, Some(false) at its end,
/// None when it does not read (an error, a line that does not parse, more than its size).
fn load_read(l: &mut Load, buf: &mut [u8]) -> Option<bool> {
    use std::io::Read;
    let n = loop {
        match l.f.read(buf) {
            Ok(n) => break n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    };
    if n == 0 {
        return Some(false);
    }
    let body_end = l.size - END_LEN as u64;
    let chunk = &buf[..n];
    let in_body = body_end.saturating_sub(l.got).min(n as u64) as usize;
    l.got += n as u64;
    if l.got > l.size {
        return None;
    }
    l.sum.feed(&chunk[..in_body]);
    l.p.feed(&mut l.carry, &chunk[..in_body])?;
    l.end.extend_from_slice(&chunk[in_body..]);
    Some(true)
}

/// The load's end: what the cache held, or (None) nothing and the cache built again; the pass begins.
fn load_end(x: &mut Index, r: Option<(Vec<FileEnt>, Vec<BookEnt>)>) {
    x.loaded = true;
    x.ld = None;
    match r {
        Some((files, books)) => {
            x.files = files;
            x.books = books;
            x.maps = false;
            x.warm = true;
        }
        None => {
            // (no cache, or one that does not read: built again)
            x.dirty = x.had_file;
            x.seed_due = true;
        }
    }
    x.generation = x.generation.wrapping_add(1);
    x.pass = Some(Pass { dirs: vec![(String::new(), 0)], ..Pass::default() });
}

/// A folder opened for listing: None when it is not one the index lists (a bad name, a link, not a folder).
fn list_open(dir: String, depth: usize) -> Option<Listing> {
    if !dir.is_empty() && !roam_rel_ok(&dir, false) {
        return None;
    }
    let abs = if dir.is_empty() { roam_dir() } else { format!("{}/{dir}", roam_dir()) };
    // (a folder that is a link is never listed: each was a real folder when the one above it was listed, and is
    // checked again now)
    if !std::fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_dir()) {
        return None;
    }
    let rd = std::fs::read_dir(&abs).ok()?;
    Some(Listing { dir, depth, rd: Some(rd), ents: Vec::new(), at: 0 })
}

/// A part of a folder's listing: LIST_PER_STEP entries read; or, all read, LIST_PER_STEP of them looked at in
/// name order (their notes found, their folders queued, what they leave out recorded). False once it is done.
fn list_part(p: &mut Pass, c: &mut Listing) -> bool {
    if let Some(rd) = &mut c.rd {
        let mut n = 0;
        for e in rd.by_ref().take(LIST_PER_STEP) {
            n += 1;
            if let Some((name, ft)) = e.ok().and_then(|e| Some((e.file_name().into_string().ok()?, e.file_type().ok()?))) {
                c.ents.push((name, ft));
            }
        }
        // (fewer than asked for: the folder is read)
        if n < LIST_PER_STEP {
            c.rd = None;
            c.ents.sort_by(|a, b| a.0.cmp(&b.0));
        }
        return true;
    }
    let end = (c.at + LIST_PER_STEP).min(c.ents.len());
    for (name, ft) in &c.ents[c.at..end] {
        let rel = if c.dir.is_empty() { name.clone() } else { format!("{}/{name}", c.dir) };
        if emacs_own(name) {
            continue;
        }
        let note = note_named(name);
        if ft.is_dir() {
            if !roam_rel_ok(&rel, false) {
                skip(&mut p.skipped, RoamSkip::Name, &rel);
            } else if c.depth < DEPTH_MAX {
                p.dirs.push((rel, c.depth + 1));
            }
            continue;
        }
        if !note {
            continue;
        }
        if !roam_rel_ok(&rel, true) {
            skip(&mut p.skipped, RoamSkip::Name, &rel);
        } else if !ft.is_file() {
            skip(&mut p.skipped, RoamSkip::NotRegular, &rel);
        } else {
            p.found.push(rel);
        }
    }
    c.at = end;
    c.at < c.ents.len()
}

/// The pass's end: the notes and notebooks not seen dropped, the skipped kept, the file written when it changed.
fn finish(x: &mut Index, p: Pass) {
    let before = x.files.len();
    x.files.retain(|f| p.kept.contains(&f.rel));
    if x.files.len() != before {
        changed(x);
    }
    if let Some(books) = &p.books {
        let seen: HashSet<&String> = books.iter().collect();
        let gone: Vec<bool> = x.books.iter().map(|b| !seen.contains(&b.nb)).collect();
        if gone.iter().any(|g| *g) {
            let lost_links = x.books.iter().zip(&gone).any(|(b, g)| *g && !b.pages.is_empty());
            let mut i = 0;
            x.books.retain(|_| {
                i += 1;
                !gone[i - 1]
            });
            mark(x);
            if lost_links {
                changed(x);
            }
        }
    }
    x.skipped = p.skipped;
    x.warm = true;
    x.seed_due = false;
    out_begin(x);
}

#[cfg(test)]
thread_local! {
    /// What the last step did (the roam bench names the slowest one by it).
    static STEP_KIND: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// What a step does, for the roam bench.
#[inline]
fn step_kind(_k: &'static str) {
    #[cfg(test)]
    STEP_KIND.with(|c| c.set(_k));
}

/// What the last step did: "load", "list", "stat", "books" or "finish" (the roam bench's).
#[cfg(test)]
pub(crate) fn roamindex_step_kind() -> &'static str {
    STEP_KIND.with(|c| c.get())
}

/// One step of the pass: true while there is more to do.
fn step(x: &mut Index) -> bool {
    if !x.loaded {
        step_kind("load");
        load_part(x, false);
        return true;
    }
    let Some(mut p) = x.pass.take() else {
        // (the pass over: the cache written, a part a step)
        if x.out.is_some() {
            step_kind("write");
            return out_part(x, false);
        }
        return false;
    };
    if p.cur.is_some() || !p.dirs.is_empty() {
        step_kind("list");
        let mut c = match p.cur.take() {
            Some(c) => Some(c),
            None => {
                let (dir, depth) = p.dirs.remove(0);
                list_open(dir, depth)
            }
        };
        if let Some(cl) = &mut c {
            if list_part(&mut p, cl) {
                p.cur = c;
            }
        }
        x.pass = Some(p);
        return true;
    }
    if !p.listed {
        p.listed = true;
        p.found.sort();
        p.found.dedup();
        if p.found.len() > ROAM_FILES_MAX {
            for rel in p.found.split_off(ROAM_FILES_MAX) {
                skip(&mut p.skipped, RoamSkip::PastCap, &rel);
            }
        }
        // (what the listing did not find is gone now: dropped before the checks, so the caps count only what is
        // there)
        let before = x.files.len();
        let found = &p.found;
        x.files.retain(|f| found.binary_search(&f.rel).is_ok());
        if x.files.len() != before {
            changed(x);
        }
    }
    if p.at < p.found.len() {
        step_kind("stat");
        let mut n = 0;
        while p.at < p.found.len() && n < ROAM_STATS_PER_STEP {
            let rel = p.found[p.at].clone();
            let cur = x.files.binary_search_by(|f| f.rel.as_str().cmp(&rel)).ok();
            let st = roam_abs_of(&rel).and_then(|a| stat_of(&a));
            match st {
                // (gone since the listing: nothing to say)
                None if roam_abs_of(&rel).is_some_and(|a| std::fs::symlink_metadata(a).is_err()) => {}
                None => skip(&mut p.skipped, RoamSkip::NotRegular, &rel),
                Some((_, size, _)) if size as usize > TEXT_MAX => skip(&mut p.skipped, RoamSkip::TooBig, &rel),
                Some((stamp, _, _)) if cur.is_some_and(|i| x.files[i].stamp == stamp) => {
                    p.kept.insert(rel);
                }
                // (a changed note found after other stamps: read first thing in the next step, on its own)
                Some(_) if n > 0 => break,
                Some(_) => {
                    match read_note(x, &rel) {
                        Ok(e) => {
                            let mut sk = std::mem::take(&mut p.skipped);
                            put(x, e, &mut sk);
                            p.skipped = sk;
                            if x.files.binary_search_by(|f| f.rel.as_str().cmp(&rel)).is_ok() {
                                p.kept.insert(rel);
                            }
                        }
                        Err(why) => skip(&mut p.skipped, why, &rel),
                    }
                    // (a note read ends the step: the stamps after it wait for the next, so a long note's parse is
                    // the step's whole cost, #606)
                    p.at += 1;
                    break;
                }
            }
            p.at += 1;
            n += 1;
        }
        x.pass = Some(p);
        return true;
    }
    if p.books.is_none() {
        step_kind("books");
        let mut ids = Vec::new();
        if let Ok(rd) = std::fs::read_dir(format!("{}/notebooks", store_root().trim_end_matches('/'))) {
            for e in rd.flatten() {
                if let Ok(name) = e.file_name().into_string() {
                    if !name.starts_with('.') && nb_ok(&name) {
                        ids.push(name);
                    }
                }
            }
        }
        ids.sort();
        p.books = Some(ids);
        x.pass = Some(p);
        return true;
    }
    let books = p.books.as_ref().map_or(0, Vec::len);
    if p.book_at < books {
        step_kind("books");
        let mut read = false;
        let mut n = 0;
        while p.book_at < books && n < ROAM_BOOKS_PER_STEP {
            let nb = p.books.as_ref().unwrap()[p.book_at].clone();
            let stamp = crate::backlinks::backlinks_stamp(&nb);
            let cur = x.books.binary_search_by(|b| b.nb.as_str().cmp(&nb)).ok();
            if !cur.is_some_and(|i| x.books[i].stamp == stamp) {
                if read {
                    break;
                }
                read = true;
                let pages = if stamp == 0 { Vec::new() } else { read_book(x, &nb) };
                let mut sk = std::mem::take(&mut p.skipped);
                put_book(x, BookEnt { nb, stamp, pages }, &mut sk);
                p.skipped = sk;
            }
            p.book_at += 1;
            n += 1;
        }
        x.pass = Some(p);
        return true;
    }
    step_kind("finish");
    finish(x, p);
    x.out.is_some()
}

/// Whether the cache is worth a file: notes indexed, a notebook's link to a node, or a file there already.
fn worth(x: &Index) -> bool {
    x.had_file || !x.files.is_empty() || x.books.iter().any(|b| !b.pages.is_empty())
}

/// The cache written now, whole (the rest of a write under way, or one begun): true when the file holds what memory
/// does.
fn flush(x: &mut Index) -> bool {
    if !x.loaded || !x.dirty {
        return true;
    }
    out_begin(x);
    while out_part(x, true) {}
    !x.dirty
}

/// A write of the cache begun, when what it holds changed and it is worth a file.
fn out_begin(x: &mut Index) {
    if !x.dirty || x.out.is_some() {
        return;
    }
    if !worth(x) {
        x.dirty = false;
        return;
    }
    x.out = Some(Out { edits: x.edits, f: None, fi: 0, bi: 0, sum: Sum::new(), buf: String::new(), bytes: 0 });
}

/// A part of the write (a step's: CACHE_STEP_BYTES of the text), or the rest of it (`whole`): true while there is
/// more. Written to `<file>.tmp` (made afresh) and renamed over the file, never fsynced (Sum). Begun again when the
/// index changed under it; given up past ROAM_INDEX_FILE_MAX (kept in memory only, and the next load builds it
/// again) or on an error (tried again at the next pass's end).
fn out_part(x: &mut Index, whole: bool) -> bool {
    use std::io::Write;
    let Some(mut o) = x.out.take() else { return false };
    let path = cache_path();
    let tmp = format!("{path}.tmp");
    if o.edits != x.edits {
        if o.f.take().is_some() {
            let _ = std::fs::remove_file(&tmp);
        }
        out_begin(x);
        return x.out.is_some();
    }
    if o.f.is_none() {
        #[cfg(feature = "sim")]
        if crate::util::SIM_STORAGE_FULL.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        match create_fresh_nofollow(&tmp) {
            Ok(f) => o.f = Some(f),
            Err(e) => {
                crate::qlog!("write %s: %s", &tmp, &e.to_string());
                return false;
            }
        }
        head_text(&mut o.buf);
    }
    loop {
        while o.buf.len() < CACHE_STEP_BYTES && o.fi < x.files.len() {
            // (a note whose lines would take the part past its size, by a guess of 64 bytes a line, starts the next
            // part: a long note's hundreds of links are a part of their own, #606)
            let f = &x.files[o.fi];
            if !whole && !o.buf.is_empty() && o.buf.len() + 64 * (1 + f.nodes.len() + f.links.len() + f.todos.len()) > CACHE_STEP_BYTES {
                break;
            }
            file_text(&mut o.buf, f);
            o.fi += 1;
        }
        while o.buf.len() < CACHE_STEP_BYTES && o.fi == x.files.len() && o.bi < x.books.len() {
            book_text(&mut o.buf, &x.books[o.bi]);
            o.bi += 1;
        }
        let last = o.fi == x.files.len() && o.bi == x.books.len();
        o.sum.feed(o.buf.as_bytes());
        if last {
            o.buf.push_str(&o.sum.line());
        }
        o.bytes += o.buf.len();
        let ok = o.bytes <= ROAM_INDEX_FILE_MAX && o.f.as_mut().is_some_and(|f| f.write_all(o.buf.as_bytes()).is_ok());
        o.buf.clear();
        if !ok {
            drop(o.f.take());
            let _ = std::fs::remove_file(&tmp);
            return false;
        }
        if last {
            drop(o.f.take());
            if std::fs::rename(&tmp, &path).is_ok() {
                x.dirty = false;
                x.had_file = true;
            } else {
                crate::qlog!("rename %s: %s", &path, &strerror(errno()));
                let _ = std::fs::remove_file(&tmp);
            }
            return false;
        }
        if !whole {
            x.out = Some(o);
            return true;
        }
    }
}

fn maps(x: &mut Index) {
    if x.maps {
        return;
    }
    x.ids.clear();
    for (fi, f) in x.files.iter().enumerate() {
        for (ni, n) in f.nodes.iter().enumerate() {
            x.ids.entry(n.id.clone()).or_insert((fi, ni));
        }
    }
    x.maps = true;
}

/// The state, loaded (the cache read) and its id map current, for a query.
fn query<R>(f: impl FnOnce(&mut Index) -> R) -> R {
    with(|x| {
        load(x);
        maps(x);
        f(x)
    })
}

// ---- the API (roam.rs's functions call these) ----

pub fn ix_step() -> bool {
    with(step)
}

pub fn ix_revalidate() {
    with(|x| {
        // (a state not loaded yet is loaded on idle ticks, a part a step, or at its first query; its pass follows)
        if x.loaded && x.pass.is_none() {
            x.pass = Some(Pass { dirs: vec![(String::new(), 0)], ..Pass::default() });
        }
    })
}

pub fn ix_sync_now(budget_ms: u32) -> bool {
    let t0 = now_ms();
    loop {
        if !ix_step() {
            return ix_complete();
        }
        if now_ms().wrapping_sub(t0) >= budget_ms {
            return ix_complete();
        }
    }
}

pub fn ix_complete() -> bool {
    with(|x| {
        load(x);
        x.pass.is_none()
    })
}

pub fn ix_warm() -> bool {
    with(|x| x.warm)
}

pub fn ix_progress() -> (usize, usize) {
    with(|x| match &x.pass {
        None => (x.files.len(), x.files.len()),
        Some(p) if !p.listed => (0, p.found.len()),
        Some(p) => (p.at, p.found.len()),
    })
}

pub fn ix_generation() -> u32 {
    with(|x| x.generation)
}

pub fn ix_flush() -> bool {
    with(flush)
}

/// Files read (notes, links.ini and the cache) since this thread's state started: what the tests count steps by.
pub fn roamindex_reads() -> u32 {
    with(|x| x.reads)
}

/// This thread's state let go, as at a new run (the roam bench's cold and warm starts).
#[cfg(test)]
pub(crate) fn roamindex_forget() {
    IX.with(|x| *x.borrow_mut() = Index::default());
}

/// The notes and notebooks the index holds now (the tests' view of it).
pub fn roamindex_snapshot() -> (Vec<FileEnt>, Vec<BookEnt>) {
    with(|x| (x.files.clone(), x.books.clone()))
}

pub fn ix_note_saved(rel: &str, text: &str) {
    if !roam_rel_ok(rel, true) {
        return;
    }
    with(|x| {
        load(x);
        let st = roam_abs_of(rel).and_then(|a| stat_of(&a));
        let (stamp, mtime) = st.map_or((0, sys_wall_clock()), |(s, _, m)| (s, m));
        if text.len() > TEXT_MAX {
            return;
        }
        let e = entry_of(rel, stamp, mtime, text);
        let mut sk = std::mem::take(&mut x.skipped);
        put(x, e, &mut sk);
        x.skipped = sk;
        if let Some(p) = &mut x.pass {
            p.kept.insert(rel.to_string());
        }
    })
}

pub fn ix_note_gone(rel: &str) {
    with(|x| {
        load(x);
        if let Ok(i) = x.files.binary_search_by(|f| f.rel.as_str().cmp(rel)) {
            x.files.remove(i);
            changed(x);
        }
        if let Some(p) = &mut x.pass {
            p.kept.remove(rel);
        }
    })
}

pub fn ix_skipped() -> Vec<(RoamSkip, String)> {
    with(|x| x.skipped.clone())
}

pub fn ix_page_links_saved(nb: &str, links: &[(u32, String)]) {
    if !nb_ok(nb) {
        return;
    }
    let mut pages: Vec<(u32, String)> =
        links.iter().filter_map(|(pid, t)| Some((*pid, t.strip_prefix("id:").unwrap_or(t).to_string())).filter(|(p, id)| *p != 0 && id_ok(id) && !id.contains(['\t', ' ']))).collect();
    pages.sort();
    pages.dedup();
    let stamp = crate::backlinks::backlinks_stamp(nb);
    with(|x| {
        load(x);
        let mut sk = std::mem::take(&mut x.skipped);
        put_book(x, BookEnt { nb: nb.to_string(), stamp, pages }, &mut sk);
        x.skipped = sk;
    })
}

fn node_of(x: &Index, id: &str) -> Option<RoamNode> {
    let &(fi, ni) = x.ids.get(id)?;
    Some(x.files[fi].nodes[ni].clone())
}

pub fn ix_node(id: &str) -> Option<RoamNode> {
    if id.is_empty() {
        return None;
    }
    query(|x| node_of(x, id))
}

/// The files, newest first (by path after, the later name first).
fn file_order(x: &Index) -> Vec<usize> {
    let mut v: Vec<usize> = (0..x.files.len()).collect();
    v.sort_by(|&a, &b| x.files[b].mtime.cmp(&x.files[a].mtime).then_with(|| x.files[b].rel.cmp(&x.files[a].rel)));
    v
}

fn fold_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn ix_resolve_title(name: &str) -> Option<RoamNode> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    query(|x| {
        let order = file_order(x);
        let find = |m: &dyn Fn(&RoamNode) -> bool| order.iter().flat_map(|&fi| x.files[fi].nodes.iter()).find(|n| m(n)).cloned();
        find(&|n| n.title == name)
            .or_else(|| find(&|n| n.aliases.iter().any(|a| a == name)))
            .or_else(|| {
                let f = fold_ws(name);
                find(&|n| fold_ws(&n.title) == f || n.aliases.iter().any(|a| fold_ws(a) == f))
            })
            .or_else(|| node_of(x, name))
    })
}

pub fn ix_candidates(query_s: &str, pages: bool) -> Vec<RoamCandidate> {
    let blank = query_s.trim().is_empty();
    let score = |t: &str| if blank { 0 } else { i18n_name_match(t, query_s) };
    let mut out: Vec<RoamCandidate> = query(|x| {
        let mut out = Vec::new();
        for fi in file_order(x) {
            for n in &x.files[fi].nodes {
                for (text, alias) in std::iter::once((&n.title, false)).chain(n.aliases.iter().map(|a| (a, true))) {
                    let s = score(text);
                    if blank || s > 0 {
                        out.push(RoamCandidate { text: text.clone(), kind: CandidateKind::Node { id: n.id.clone(), alias }, score: s });
                    }
                }
            }
        }
        out
    });
    out.sort_by(|a, b| b.score.cmp(&a.score));
    if pages {
        crate::libindex::libindex_load();
        let mut pg: Vec<RoamCandidate> = crate::libindex::libindex_with(|entries| {
            let mut v = Vec::new();
            for e in entries.iter().filter(|e| e.readable() && !e.left_out) {
                for (pid, name) in &e.book.names {
                    if name.trim().is_empty() || !e.book.pages.contains(pid) {
                        continue;
                    }
                    let text = format!("{} / {}", e.book.name, name);
                    let s = score(&text);
                    if blank || s > 0 {
                        v.push(RoamCandidate { text, kind: CandidateKind::Page { nb: e.book.id.as_str().to_string(), pid: *pid }, score: s });
                    }
                }
            }
            v
        });
        pg.sort_by(|a, b| b.score.cmp(&a.score));
        out.extend(pg);
    }
    out
}

/// Every node's title and each of its aliases in ix_candidates's order (the newest file first), with the node: what
/// org-roam-node-display-template's rows are made from (#610), the nodes not copied.
pub fn ix_each_node_text(f: &mut dyn FnMut(&RoamNode, &str)) {
    query(|x| {
        for fi in file_order(x) {
            for n in &x.files[fi].nodes {
                f(n, &n.title);
                for a in &n.aliases {
                    f(n, a);
                }
            }
        }
    })
}

/// For each name, the ids of the nodes whose title or an alias is that name, exactly (org-roam-node-from-title-or-alias:
/// case kept, each node once): one pass over the nodes for all of a save's roam: links (#610).
pub fn ix_ids_named(names: &[String]) -> Vec<Vec<String>> {
    let mut out = vec![Vec::new(); names.len()];
    let mut at: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, n) in names.iter().enumerate() {
        at.entry(n.as_str()).or_default().push(k);
    }
    query(|x| {
        for f in &x.files {
            for n in &f.nodes {
                for name in std::iter::once(&n.title).chain(&n.aliases) {
                    for &k in at.get(name.as_str()).map_or(&[][..], |v| v.as_slice()) {
                        if !out[k].contains(&n.id) {
                            out[k].push(n.id.clone());
                        }
                    }
                }
            }
        }
    });
    out
}

/// The node of a link's source and the link, for each link to node `id` (Org: id links; Markdown: id links and
/// title links that name it), sorted by the source's title.
fn node_links(x: &Index, id: &str) -> Vec<(RoamNode, usize, usize)> {
    let mut out = Vec::new();
    let mut titles: HashMap<&str, Option<String>> = HashMap::new();
    for (fi, f) in x.files.iter().enumerate() {
        for l in &f.links {
            let Some(src) = &l.src else { continue };
            let to = match l.kind {
                b'n' => l.target == id,
                b't' if f.dialect == Dialect::Md => {
                    let r = titles.entry(l.target.as_str()).or_insert_with(|| resolve_in(x, &l.target).map(|n| n.id));
                    r.as_deref() == Some(id)
                }
                _ => false,
            };
            if to {
                if let Some(n) = node_of(x, src) {
                    out.push((n, l.pos, fi));
                }
            }
        }
    }
    out.sort_by(|a, b| a.0.title.cmp(&b.0.title).then_with(|| a.0.file.cmp(&b.0.file)).then_with(|| a.1.cmp(&b.1)));
    out
}

/// roam_resolve_title on the state at hand.
fn resolve_in(x: &Index, name: &str) -> Option<RoamNode> {
    let name = name.trim();
    let order = file_order(x);
    let find = |m: &dyn Fn(&RoamNode) -> bool| order.iter().flat_map(|&fi| x.files[fi].nodes.iter()).find(|n| m(n)).cloned();
    find(&|n| n.title == name).or_else(|| find(&|n| n.aliases.iter().any(|a| a == name))).or_else(|| {
        let f = fold_ws(name);
        find(&|n| fold_ws(&n.title) == f || n.aliases.iter().any(|a| fold_ws(a) == f))
    })
}

/// Previews for links (file index, pos): each file read once, at most PREVIEW_FILES_MAX of them (the first ones
/// named), and its links' sections made in one go (roamfile::link_contexts).
fn previews(x: &Index, at: &[(usize, usize)]) -> Vec<(String, Vec<String>)> {
    let mut out = vec![(String::new(), Vec::new()); at.len()];
    let mut by_file: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut slot: HashMap<usize, usize> = HashMap::new();
    for (j, &(fi, _)) in at.iter().enumerate() {
        let k = *slot.entry(fi).or_insert_with(|| {
            by_file.push((fi, Vec::new()));
            by_file.len() - 1
        });
        by_file[k].1.push(j);
    }
    for (fi, js) in by_file.into_iter().take(PREVIEW_FILES_MAX) {
        let f = &x.files[fi];
        let Some(text) = roam_abs_of(&f.rel).and_then(|abs| read_file_max(&abs, TEXT_MAX)).map(|b| String::from_utf8_lossy(&b).into_owned()) else { continue };
        let js: Vec<usize> = js.into_iter().filter(|&j| at[j].1 <= text.len()).collect();
        let pos: Vec<usize> = js.iter().map(|&j| at[j].1).collect();
        for (j, v) in js.into_iter().zip(link_contexts(&text, f.dialect, &pos)) {
            out[j] = v;
        }
    }
    out
}

/// A notebook's name, and page `pid`'s number (from 1; 0: not one of its pages) and name: from the Graph's index
/// when it has the notebook, else backlinks_book.
fn page_label(nb: &str, pid: u32) -> (String, u32, String) {
    let from_ix = crate::libindex::libindex_with(|entries| {
        let e = entries.iter().find(|e| e.readable() && e.book.id.as_str() == nb)?;
        let number = e.book.pages.iter().position(|p| *p == pid).map_or(0, |i| i as u32 + 1);
        let name = e.book.names.iter().find(|(p, _)| *p == pid).map(|(_, n)| n.clone()).unwrap_or_default();
        Some((e.book.name.clone(), number, name))
    });
    if let Some(v) = from_ix {
        return v;
    }
    match crate::backlinks::backlinks_book(nb) {
        Some(b) => {
            let number = b.info.page_ids.iter().position(|p| *p == pid).map_or(0, |i| i as u32 + 1);
            (b.info.name.as_str().to_string(), number, crate::nav::nav_name(&b.names, pid).to_string())
        }
        None => (String::new(), 0, String::new()),
    }
}

fn page_backlinks(x: &Index, id: &str) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    for b in &x.books {
        for (pid, to) in &b.pages {
            if to == id {
                out.push((b.nb.clone(), *pid));
            }
        }
    }
    out
}

/// Backlinks of node `id`: the nodes (with previews when `full`) then the pages (labelled when `full`).
pub fn ix_backlinks(id: &str, full: bool) -> Vec<Backlink> {
    let (nodes, pages) = query(|x| (node_entries(x, &node_links(x, id), full), page_backlinks(x, id)));
    let mut out: Vec<Backlink> = nodes.into_iter().map(|(src, pos, preview, _)| Backlink::Node { src, pos, preview }).collect();
    for (nb, pid) in pages {
        let (notebook, number, name) = if full { page_label(&nb, pid) } else { (String::new(), 1, String::new()) };
        if number == 0 {
            continue;
        }
        out.push(Backlink::Page { nb, notebook, pid, number, name });
    }
    out
}

/// Each link (source node, pos, file) with its preview and the outline path where it is, when `full`.
fn node_entries(x: &Index, links: &[(RoamNode, usize, usize)], full: bool) -> Vec<(RoamNode, usize, String, Vec<String>)> {
    let pv = if full { previews(x, &links.iter().map(|(_, pos, fi)| (*fi, *pos)).collect::<Vec<_>>()) } else { Vec::new() };
    links.iter().enumerate().map(|(i, (n, pos, _))| {
        let (p, o) = pv.get(i).cloned().unwrap_or_default();
        (n.clone(), *pos, p, o)
    }).collect()
}

/// Web links to node `id`'s refs (not its own), sorted by the source's title.
fn ref_links(x: &Index, id: &str) -> Vec<(RoamNode, usize, usize)> {
    let Some(n) = node_of(x, id) else { return Vec::new() };
    let refs: Vec<&str> = n.refs.iter().filter_map(|r| after_scheme(r)).collect();
    let mut found = Vec::new();
    if refs.is_empty() {
        return found;
    }
    for (fi, f) in x.files.iter().enumerate() {
        for l in f.links.iter().filter(|l| l.kind == b'w') {
            let Some(src) = &l.src else { continue };
            if src == id || !after_scheme(&l.target).is_some_and(|t| refs.contains(&t)) {
                continue;
            }
            if let Some(s) = node_of(x, src) {
                found.push((s, l.pos, fi));
            }
        }
    }
    found.sort_by(|a, b| a.0.title.cmp(&b.0.title).then_with(|| a.0.file.cmp(&b.0.file)).then_with(|| a.1.cmp(&b.1)));
    found
}

/// The part of a ref or web address after its scheme (`https://x` -> `//x`); None for a citation key.
fn after_scheme(r: &str) -> Option<&str> {
    if r.starts_with('@') {
        return None;
    }
    let (s, rest) = r.split_once(':')?;
    (!s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'-' || c == b'.')).then_some(rest)
}

pub fn ix_reflinks(id: &str) -> Vec<Backlink> {
    let found = query(|x| node_entries(x, &ref_links(x, id), true));
    found.into_iter().map(|(src, pos, preview, _)| Backlink::Node { src, pos, preview }).collect()
}

pub fn ix_page_backlinks(nb: &str, pid: u32) -> Vec<RoamNode> {
    let target = format!("n:{nb}:p{pid}");
    query(|x| {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for f in &x.files {
            for l in f.links.iter().filter(|l| l.kind == b'p' && l.target == target) {
                if let Some(src) = &l.src {
                    if seen.insert(src.clone()) {
                        if let Some(n) = node_of(x, src) {
                            out.push(n);
                        }
                    }
                }
            }
        }
        out
    })
}

pub fn ix_todos() -> Vec<RoamTodo> {
    query(|x| x.files.iter().flat_map(|f| f.todos.iter().cloned()).collect())
}

pub fn ix_files() -> Vec<(String, i64)> {
    query(|x| file_order(x).into_iter().map(|i| (x.files[i].rel.clone(), x.files[i].mtime)).collect())
}

pub fn ix_graph() -> RoamGraph {
    query(|x| {
        let mut g = RoamGraph::default();
        let mut index: HashMap<String, u32> = HashMap::new();
        let mut idx = |g: &mut RoamGraph, n: &RoamNode| -> u32 {
            *index.entry(n.id.clone()).or_insert_with(|| {
                g.nodes.push((n.id.clone(), n.title.clone()));
                g.nodes.len() as u32 - 1
            })
        };
        let mut titles: HashMap<&str, Option<RoamNode>> = HashMap::new();
        for f in &x.files {
            for l in &f.links {
                let Some(src) = l.src.as_deref().and_then(|s| node_of(x, s)) else { continue };
                match l.kind {
                    b'n' | b't' => {
                        let to = if l.kind == b'n' {
                            node_of(x, &l.target)
                        } else if f.dialect == Dialect::Md {
                            titles.entry(l.target.as_str()).or_insert_with(|| resolve_in(x, &l.target)).clone()
                        } else {
                            None
                        };
                        if let Some(to) = to {
                            let a = idx(&mut g, &src);
                            let b = idx(&mut g, &to);
                            g.links.push((a, RoamGraphTo::Node(b)));
                        }
                    }
                    b'p' => {
                        let Some((nb, pid)) = l.target.strip_prefix("n:").and_then(|t| t.rsplit_once(":p")).and_then(|(nb, p)| Some((nb, p.parse::<u32>().ok()?))) else { continue };
                        if nb_ok(nb) {
                            let a = idx(&mut g, &src);
                            g.links.push((a, RoamGraphTo::Page(FixedStr::from_str(nb), pid)));
                        }
                    }
                    _ => {}
                }
            }
        }
        for b in &x.books {
            for (pid, id) in &b.pages {
                if let Some(n) = node_of(x, id) {
                    let i = idx(&mut g, &n);
                    g.page_links.push((FixedStr::from_str(&b.nb), *pid, i));
                }
            }
        }
        g
    })
}

/// The *org-roam* buffer's lists for node `id` (grimacsroambuf.rs builds its text from them): the backlinks and the
/// reflinks, each as (source node, the link's place), sorted by the source's title; and the notebook pages that
/// link, labelled (notebook id, page id, "Notebook, page N" or "Notebook / Name"). None for no such node.
pub fn ix_buffer_lists(id: &str) -> Option<(Vec<(RoamNode, usize)>, Vec<(RoamNode, usize)>, Vec<(String, u32, String)>)> {
    let (back, refl) = query(|x| {
        node_of(x, id)?;
        let strip = |v: Vec<(RoamNode, usize, usize)>| v.into_iter().map(|(n, pos, _)| (n, pos)).collect::<Vec<_>>();
        Some((strip(node_links(x, id)), strip(ref_links(x, id))))
    })?;
    let pages: Vec<(String, u32, String)> = query(|x| page_backlinks(x, id))
        .into_iter()
        .filter_map(|(nb, pid)| {
            let (notebook, number, name) = page_label(&nb, pid);
            if number == 0 {
                return None;
            }
            let label = if name.trim().is_empty() { format!("{notebook}, page {number}") } else { format!("{notebook} / {name}") };
            Some((nb, pid, label))
        })
        .collect();
    Some((back, refl, pages))
}

/// Every ref a node has, as org-roam's refs table keeps it (a citation's key without its `@`, a web address
/// without its scheme: `//example.org`), with its node: org-roam-ref-find's list, by ref.
pub fn ix_refs() -> Vec<(String, RoamNode)> {
    let mut out = query(|x| {
        let mut v = Vec::new();
        for f in &x.files {
            for n in &f.nodes {
                for r in &n.refs {
                    let shown = match r.strip_prefix('@') {
                        Some(k) => Some(k.to_string()),
                        None => after_scheme(r).map(str::to_string),
                    };
                    if let Some(s) = shown {
                        v.push((s, n.clone()));
                    }
                }
            }
        }
        v
    });
    out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.cmp(&b.1.title)));
    out
}


/// What the runner's `roam.*` checks read: complete, files, nodes, links, pagelinks, title.<id>, backlinks.<id>.
pub fn ix_probe(key: &str, out: &mut String, cap: usize) -> i32 {
    let v: String = match key {
        "complete" => (ix_complete() as u8).to_string(),
        "files" => query(|x| x.files.len()).to_string(),
        "nodes" => query(|x| x.files.iter().map(|f| f.nodes.len()).sum::<usize>()).to_string(),
        "links" => query(|x| x.files.iter().map(|f| f.links.len()).sum::<usize>()).to_string(),
        "pagelinks" => query(|x| x.books.iter().map(|b| b.pages.len()).sum::<usize>()).to_string(),
        "generation" => ix_generation().to_string(),
        "skipped" => ix_skipped().len().to_string(),
        _ => {
            if let Some(id) = key.strip_prefix("title.") {
                ix_node(id).map(|n| n.title).unwrap_or_default()
            } else if let Some(id) = key.strip_prefix("backlinks.") {
                ix_backlinks(id, false).len().to_string()
            } else {
                return -1;
            }
        }
    };
    csnprintf!(out, cap, "%s", &v);
    0
}
