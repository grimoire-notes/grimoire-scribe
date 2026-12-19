//! root/roam-index.ini: the notes' nodes, links and TODOs, and the notebooks' links to nodes, kept between runs
//! (Rust only, Grimacs, issue #492; DESIGN 2.6, docs/GRIMACS.md section 4). A cache in backlinks.rs's pattern:
//! deleting it loses nothing, a file that does not read (a line that does not parse, past ROAM_INDEX_FILE_MAX,
//! another `v=`) is built again, and every answer comes from the files.
//!
//! ```text
//! # Grimoire: notes' nodes and links for Grimacs (a cache: deleting it loses nothing)
//! v=1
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
//! ```
//!
//! Lines after a `file=` belong to it; `olp=`, `alias=`, `tag=` and `ref=` to the `node=` before them; `page=` to
//! the `book=` before it. Files come in path order, notebooks in id order. Tabs and line breaks in a value are
//! kept as spaces (a cache only). `todo=` carries the heading's line, its file's title and its tags (DESIGN 2.6's
//! line has neither), kept for the agenda (cut from 2.5 for the zip: DESIGN 8).
//!
//! Kept current by steps on idle ticks (roam_step): the cache read; or one folder listed; or 16 files' stamps
//! checked with at most one changed file read and parsed; or 8 notebooks' links.ini stamps checked with at most one
//! read. A pass starts when the state is loaded and at roam_revalidate; at its end the missing are dropped and the
//! file written atomically when what it holds changed. Queries never step: each loads the state first (the cache
//! read) when this thread has not. When the cache did not read, loading also reads the top of notes (at most 64
//! files) so the first query finds the nodes there at once, as the lookups before the index did. The state is per
//! thread and starts again when the store's root changes.

use crate::prelude::*;
use crate::roam::*;
use crate::roamfile::{link_context, parse, FileLink, TextEntry};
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

#[derive(Default)]
struct Pass {
    /// folders still to list, relative to notes ("" notes itself), and their depth
    dirs: Vec<(String, usize)>,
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
fn clean(s: &str) -> String {
    if s.contains(['\t', '\n', '\r']) {
        s.replace(['\t', '\n', '\r'], " ")
    } else {
        s.to_string()
    }
}

fn clean_all(v: &mut [String]) {
    for s in v.iter_mut() {
        if s.contains(['\t', '\n', '\r']) {
            *s = clean(s);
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

/// The cache's text for these files and notebooks.
pub fn roamindex_text(files: &[FileEnt], books: &[BookEnt]) -> String {
    let mut o = String::with_capacity(4096);
    o.push_str(HEADER);
    o.push_str("\nv=1\n");
    for f in files {
        o.push_str(&format!("file={:016x},{},{},{}\n", f.stamp, f.mtime, ext_char(f.dialect), f.rel));
        for n in &f.nodes {
            o.push_str(&format!("node={},{},{}\t{}\n", n.level, n.pos, n.id, clean(&n.title)));
            if !n.olp.is_empty() {
                o.push_str(&format!("olp={}", n.id));
                for a in &n.olp {
                    o.push('\t');
                    o.push_str(&clean(a));
                }
                o.push('\n');
            }
            for (key, list) in [("alias", &n.aliases), ("tag", &n.tags), ("ref", &n.refs)] {
                for v in list {
                    o.push_str(&format!("{key}={}\t{}\n", n.id, clean(v)));
                }
            }
        }
        for l in &f.links {
            o.push_str(&format!("link={},{},{}\t{}\n", l.pos, l.kind as char, l.src.as_deref().unwrap_or("-"), clean(&l.target)));
        }
        for t in &f.todos {
            o.push_str(&format!("todo={},{},{},{}\t{}\t{}\t{}", t.pos, t.level, t.done as u8, t.line, clean(&t.keyword), clean(&t.title), clean(&t.file_title)));
            for g in &t.tags {
                o.push('\t');
                o.push_str(&clean(g));
            }
            o.push('\n');
        }
    }
    for b in books {
        o.push_str(&format!("book={},{:016x}\n", b.nb, b.stamp));
        for (pid, id) in &b.pages {
            o.push_str(&format!("page={pid}\t{id}\n"));
        }
    }
    o
}

/// The cache's text read strictly: None for any line that does not parse, another version, files or notebooks out
/// of order or twice, or past a cap.
pub fn roamindex_parse(text: &[u8]) -> Option<(Vec<FileEnt>, Vec<BookEnt>)> {
    if text.len() > ROAM_INDEX_FILE_MAX {
        return None;
    }
    let text = std::str::from_utf8(text).ok()?;
    let body = text.strip_suffix('\n')?;
    let mut lines = body.split('\n');
    if lines.next()? != HEADER || lines.next()? != "v=1" {
        return None;
    }
    let mut files: Vec<FileEnt> = Vec::new();
    let mut books: Vec<BookEnt> = Vec::new();
    let (mut nn, mut nl, mut np) = (0usize, 0usize, 0usize);
    // (in a file until a book= line)
    let mut in_books = false;
    for line in lines {
        let (key, v) = line.split_once('=')?;
        if line.contains('\r') {
            return None;
        }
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
                if !roam_rel_ok(rel, true) || dialect_of(rel) != dialect || files.last().is_some_and(|f| f.rel.as_str() >= rel) || files.len() >= ROAM_FILES_MAX {
                    return None;
                }
                files.push(FileEnt { rel: rel.to_string(), stamp, mtime, dialect, nodes: Vec::new(), links: Vec::new(), todos: Vec::new() });
            }
            "node" if !in_books => {
                let f = files.last_mut()?;
                let (head, title) = v.split_once('\t')?;
                let mut p = head.splitn(3, ',');
                let level: u8 = p.next()?.parse().ok()?;
                let pos: usize = p.next()?.parse().ok()?;
                let id = p.next()?;
                if !id_ok(id) || (level == 0 && pos != 0) || (f.dialect == Dialect::Md && (level != 0 || pos != 0)) {
                    return None;
                }
                nn += 1;
                if nn > ROAM_NODES_MAX {
                    return None;
                }
                f.nodes.push(RoamNode { id: id.to_string(), title: title.to_string(), file: f.rel.clone(), level, pos, mtime: f.mtime, dialect: f.dialect, ..Default::default() });
            }
            "olp" | "alias" | "tag" | "ref" if !in_books => {
                let n = files.last_mut()?.nodes.last_mut()?;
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
                let f = files.last_mut()?;
                let (head, target) = v.split_once('\t')?;
                let mut p = head.splitn(3, ',');
                let pos: usize = p.next()?.parse().ok()?;
                let kind = p.next()?;
                let src = p.next()?;
                if kind.len() != 1 || !b"nptfw".contains(&kind.as_bytes()[0]) || target.is_empty() || src.is_empty() {
                    return None;
                }
                nl += 1;
                if nl > ROAM_LINKS_MAX {
                    return None;
                }
                let src = (src != "-").then(|| src.to_string());
                if src.as_deref().is_some_and(|s| !id_ok(s)) {
                    return None;
                }
                f.links.push(FileLink { pos, kind: kind.as_bytes()[0], src, target: target.to_string() });
            }
            "todo" if !in_books => {
                let f = files.last_mut()?;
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
                in_books = true;
                let (nb, stamp) = v.split_once(',')?;
                let stamp = hex16(stamp)?;
                if !nb_ok(nb) || books.last().is_some_and(|b| b.nb.as_str() >= nb) {
                    return None;
                }
                books.push(BookEnt { nb: nb.to_string(), stamp, pages: Vec::new() });
            }
            "page" => {
                let b = books.last_mut()?;
                let (pid, id) = v.split_once('\t')?;
                let pid: u32 = pid.parse().ok()?;
                if pid == 0 || !id_ok(id) || b.pages.last().is_some_and(|(p, i)| (*p, i.as_str()) >= (pid, id)) {
                    return None;
                }
                np += 1;
                if np > ROAM_PAGE_LINKS_MAX {
                    return None;
                }
                b.pages.push((pid, id.to_string()));
            }
            _ => return None,
        }
    }
    Some((files, books))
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
    let mut nodes = p.nodes;
    for n in &mut nodes {
        n.title = clean(&n.title);
        clean_all(&mut n.aliases);
        clean_all(&mut n.tags);
        clean_all(&mut n.refs);
        clean_all(&mut n.olp);
    }
    let mut links = p.links;
    for l in &mut links {
        l.target = clean(&l.target);
    }
    let mut todos = p.todos;
    for t in &mut todos {
        t.title = clean(&t.title);
        t.file_title = clean(&t.file_title);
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
        if x.files[i].stamp != e.stamp && (FileEnt { stamp: e.stamp, ..x.files[i].clone() }) == e {
            // (only the stamp moved: the cache's line changes, no answer does)
            x.files[i].stamp = e.stamp;
            x.dirty = true;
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
    x.dirty = true;
    x.maps = false;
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
            x.dirty = true;
            if links_changed {
                changed(x);
            }
        }
        Err(i) => {
            let has = !b.pages.is_empty();
            x.books.insert(i, b);
            x.dirty = true;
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

fn load(x: &mut Index) {
    if x.loaded {
        return;
    }
    x.loaded = true;
    let path = cache_path();
    x.had_file = std::fs::symlink_metadata(&path).is_ok();
    let parsed = if x.had_file {
        x.reads += 1;
        read_file_max(&path, ROAM_INDEX_FILE_MAX).and_then(|b| roamindex_parse(&b))
    } else {
        None
    };
    match parsed {
        Some((files, books)) => {
            x.files = files;
            x.books = books;
            x.generation = x.generation.wrapping_add(1);
            x.maps = false;
        }
        None => {
            // (no cache, or one that does not read: built again)
            x.dirty = x.had_file;
            seed(x);
            x.generation = x.generation.wrapping_add(1);
        }
    }
    x.pass = Some(Pass { dirs: vec![(String::new(), 0)], ..Pass::default() });
}

/// One folder listed: its notes found, its folders queued, what it leaves out recorded.
fn list_dir(p: &mut Pass, dir: &str, depth: usize) {
    if !dir.is_empty() && !roam_rel_ok(dir, false) {
        return;
    }
    let abs = if dir.is_empty() { roam_dir() } else { format!("{}/{dir}", roam_dir()) };
    // (a folder that is a link is never listed: each was a real folder when the one above it was listed, and is
    // checked again now)
    if !std::fs::symlink_metadata(&abs).is_ok_and(|m| m.file_type().is_dir()) {
        return;
    }
    let Ok(rd) = std::fs::read_dir(&abs) else { return };
    let mut ents: Vec<(String, std::fs::FileType)> = rd.filter_map(|e| e.ok()).filter_map(|e| Some((e.file_name().into_string().ok()?, e.file_type().ok()?))).collect();
    ents.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, ft) in ents {
        let rel = if dir.is_empty() { name.clone() } else { format!("{dir}/{name}") };
        if emacs_own(&name) {
            continue;
        }
        let note = note_named(&name);
        if ft.is_dir() {
            if !roam_rel_ok(&rel, false) {
                skip(&mut p.skipped, RoamSkip::Name, &rel);
            } else if depth < DEPTH_MAX {
                p.dirs.push((rel, depth + 1));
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
            x.dirty = true;
            if lost_links {
                changed(x);
            }
        }
    }
    x.skipped = p.skipped;
    flush(x);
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
        load(x);
        return x.pass.is_some();
    }
    let Some(mut p) = x.pass.take() else { return false };
    if !p.dirs.is_empty() {
        step_kind("list");
        let (dir, depth) = p.dirs.remove(0);
        list_dir(&mut p, &dir, depth);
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
        let mut read = false;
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
                Some(_) => {
                    if read {
                        break;
                    }
                    read = true;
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
    false
}

/// Whether the cache is worth a file: notes indexed, a notebook's link to a node, or a file there already.
fn worth(x: &Index) -> bool {
    x.had_file || !x.files.is_empty() || x.books.iter().any(|b| !b.pages.is_empty())
}

fn flush(x: &mut Index) -> bool {
    if !x.loaded || !x.dirty {
        return true;
    }
    if !worth(x) {
        x.dirty = false;
        return true;
    }
    let text = roamindex_text(&x.files, &x.books);
    if text.len() > ROAM_INDEX_FILE_MAX {
        // (past the file's cap: kept in memory only, and the next load builds it again)
        return false;
    }
    if write_file_atomic(&cache_path(), text.as_bytes()) == 0 {
        x.dirty = false;
        x.had_file = true;
        return true;
    }
    false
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
        if !x.loaded {
            load(x);
        } else if x.pass.is_none() {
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

/// Previews for links (file index, pos): each file read once, at most PREVIEW_FILES_MAX of them.
fn previews(x: &Index, at: &[(usize, usize)]) -> Vec<(String, Vec<String>)> {
    let mut texts: HashMap<usize, Option<String>> = HashMap::new();
    at.iter()
        .map(|&(fi, pos)| {
            let f = &x.files[fi];
            let n = texts.len();
            let t = texts.entry(fi).or_insert_with(|| {
                if n >= PREVIEW_FILES_MAX {
                    return None;
                }
                let abs = roam_abs_of(&f.rel)?;
                read_file_max(&abs, TEXT_MAX).map(|b| String::from_utf8_lossy(&b).into_owned())
            });
            match t {
                Some(t) if pos <= t.len() => link_context(t, f.dialect, pos),
                _ => (String::new(), Vec::new()),
            }
        })
        .collect()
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

/// The `*org-roam*` buffer's text for node `id`: each entry's outline path is the one where its link is.
pub fn ix_backlinks_text(id: &str) -> Option<String> {
    let (node, back, refl) = query(|x| {
        let node = node_of(x, id)?;
        let back = node_entries(x, &node_links(x, id), true);
        let refl = node_entries(x, &ref_links(x, id), true);
        Some((node, back, refl))
    })?;
    let entries = |v: &'_ [(RoamNode, usize, String, Vec<String>)]| -> Vec<(String, String, Vec<String>, String)> {
        v.iter().map(|(n, _, p, o)| (n.id.clone(), n.title.clone(), o.clone(), p.clone())).collect()
    };
    let (be, re) = (entries(&back), entries(&refl));
    fn text_entry(e: &(String, String, Vec<String>, String)) -> TextEntry<'_> {
        TextEntry { id: &e.0, title: &e.1, olp: &e.2, preview: &e.3 }
    }
    let back_e: Vec<TextEntry> = be.iter().map(text_entry).collect();
    let refl_e: Vec<TextEntry> = re.iter().map(text_entry).collect();
    let pages: Vec<(String, u32, String)> = ix_backlinks(id, true)
        .into_iter()
        .filter_map(|b| match b {
            Backlink::Page { nb, notebook, pid, number, name } => {
                let label = if name.trim().is_empty() { format!("{notebook}, page {number}") } else { format!("{notebook} / {name}") };
                Some((nb, pid, label))
            }
            _ => None,
        })
        .collect();
    Some(crate::roamfile::backlinks_text(&node.title, &back_e, &refl_e, &pages))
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
