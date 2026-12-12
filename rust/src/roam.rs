//! The notes' nodes (Rust only, Grimacs, issue #492): the API Grimacs, the editor and the Graph ask about the
//! nodes in Grimoire's `notes` folder (docs/GRIMACS.md), its types, and the one resolver every path Grimacs opens
//! or writes goes through.
//!
//! - Paths (final): `roam_rel_ok`, `roam_resolve_rel`, `roam_abs_of` and `roam_autosave_of`. Nothing in Grimacs
//!   builds a path inside notes by hand; nothing outside notes is opened or written through them.
//! - The rest is owned by lane L2 (the index in roamindex.rs, the file reader in roamfile.rs, ids and slugs in
//!   roamid.rs). Until it lands, the lookups are naive: a synchronous scan of the `.org` files at the top of notes
//!   (a file's own node only), and a new node is made with the default template or from a page.
#![allow(dead_code)]

use crate::notelink::{link_text, LinkTo};
use crate::prelude::*;
use crate::textedit::TEXT_MAX;
use crate::textview::{Dialect, TextEdit};

pub const ROAM_FILES_MAX: usize = 4000;
pub const ROAM_NODES_MAX: usize = 20000;
pub const ROAM_LINKS_MAX: usize = 50000;
pub const ROAM_PAGE_LINKS_MAX: usize = 20000;
pub const ROAM_INDEX_FILE_MAX: usize = 4 * 1024 * 1024;
pub const ROAM_PREVIEW_MAX: usize = 1200;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoamNode {
    pub id: String,
    pub title: String,
    pub aliases: Vec<String>,
    pub tags: Vec<String>,
    pub refs: Vec<String>,
    /// relative to roam_dir(), '/'-separated
    pub file: String,
    /// 0 a file's node, else its heading's level
    pub level: u8,
    /// 0 for a file node, else the heading line's start
    pub pos: usize,
    /// a heading node's ancestors' titles, outermost first
    pub olp: Vec<String>,
    /// the file's (s)
    pub mtime: i64,
    pub dialect: Dialect,
}

#[derive(Clone, Debug, PartialEq)]
pub enum CandidateKind {
    Node { id: String, alias: bool },
    Page { nb: String, pid: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RoamCandidate {
    pub text: String,
    pub kind: CandidateKind,
    pub score: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Backlink {
    Node { src: RoamNode, pos: usize, preview: String },
    Page { nb: String, notebook: String, pid: u32, number: u32, name: String },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoamTodo {
    pub file: String,
    pub file_title: String,
    pub pos: usize,
    pub line: u32,
    pub level: u8,
    pub keyword: String,
    pub done: bool,
    pub title: String,
    pub tags: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Template {
    #[default]
    Default,
    Markdown,
    ChordChart,
    Daily,
    FromPage,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewNode {
    pub title: String,
    pub template: Template,
    /// ChordChart: ("song", ..), ("artist", ..), ("transcriber", ..)
    pub fields: Vec<(String, String)>,
    /// FromPage: notebook id, page id, description
    pub page: Option<(String, u32, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Created {
    pub path: String,
    pub rel: String,
    pub id: String,
    pub text: String,
    pub caret: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamErr {
    NoFolder,
    Exists,
    Full,
    TooBig,
    BadName,
    NotFound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamKey {
    Alias,
    Tag,
    Ref,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoamGraph {
    /// (id, title), the ones that link or are linked
    pub nodes: Vec<(String, String)>,
    /// from nodes[i]
    pub links: Vec<(u32, RoamGraphTo)>,
    /// notebook, page id, to nodes[i]
    pub page_links: Vec<(FixedStr<STORE_ID_LEN>, u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RoamGraphTo {
    Node(u32),
    Page(FixedStr<STORE_ID_LEN>, u32),
}

/// What the last pass left out, path relative to notes (at most 100 kept); L3 words them in *Messages*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoamSkip {
    Name,
    TooBig,
    NotRegular,
    PastCap,
}

// ---- paths (final) ----

/// The most components a path inside notes may have (notes' own depth for the index is 8).
const PATH_DEPTH_MAX: usize = 8;
/// The longest component and the longest path, in bytes.
const NAME_MAX: usize = 255;
const PATH_MAX: usize = 1024;

/// Whether a file's name ends `.org` or `.md`, in any ASCII case.
fn is_note_name(name: &str) -> bool {
    let n = name.as_bytes();
    let ends = |ext: &[u8]| n.len() > ext.len() && n[n.len() - ext.len()..].eq_ignore_ascii_case(ext);
    ends(b".org") || ends(b".md")
}

/// A path relative to roam_dir() Grimacs may hold (2.10's rules); with `note`, also `.org`/`.md` (ASCII case).
pub fn roam_rel_ok(rel: &str, note: bool) -> bool {
    if rel.is_empty() || rel.len() > PATH_MAX || rel.starts_with('/') || rel.starts_with('~') {
        return false;
    }
    if rel.chars().any(|c| c == '\\' || c == ':' || c.is_control()) {
        return false;
    }
    let mut n = 0;
    for part in rel.split('/') {
        n += 1;
        if n > PATH_DEPTH_MAX || part.is_empty() || part.len() > NAME_MAX || part.starts_with('.') || part.starts_with('#') {
            return false;
        }
    }
    !note || is_note_name(rel.rsplit('/').next().unwrap_or(rel))
}

/// A link's path (a `file:` target without `::search`, or an md relative link) resolved from `dir` (a folder
/// relative to roam_dir(), "" for its top): None for a leading `/` or `~`, a drive (`X:`), a scheme, any backslash;
/// `.` and `..` folded lexically; None when the result leaves roam_dir() or fails roam_rel_ok(.., true).
pub fn roam_resolve_rel(dir: &str, path: &str) -> Option<String> {
    if path.is_empty() || path.starts_with('/') || path.starts_with('~') || path.contains('\\') || path.contains(':') {
        return None;
    }
    if !dir.is_empty() && !roam_rel_ok(dir, false) {
        return None;
    }
    let mut parts: Vec<&str> = if dir.is_empty() { Vec::new() } else { dir.split('/').collect() };
    for part in path.split('/') {
        match part {
            "" => return None,
            "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    let rel = parts.join("/");
    roam_rel_ok(&rel, true).then_some(rel)
}

/// `folder` (roam_dir() and the components of `dirs` under it) checked to be real directories, never links, and
/// `name` in it absent or a regular file, never a link: the file's absolute path.
fn checked_abs(dirs: &[&str], name: &str) -> Option<String> {
    let mut p = roam_dir();
    let real_dir = |p: &str| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir());
    if !real_dir(&p) {
        return None;
    }
    for d in dirs {
        p.push('/');
        p.push_str(d);
        if !real_dir(&p) {
            return None;
        }
    }
    p.push('/');
    p.push_str(name);
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_file() => Some(p),
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(p),
        Err(_) => None,
    }
}

/// roam_dir()/rel for a rel that passes roam_rel_ok, every folder between a real directory by symlink_metadata
/// (never a link) and the file absent or a regular file (never a link). None otherwise.
pub fn roam_abs_of(rel: &str) -> Option<String> {
    if !roam_rel_ok(rel, false) {
        return None;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let (name, dirs) = parts.split_last()?;
    checked_abs(dirs, name)
}

/// The absolute path of rel's auto-save file `<folder>/#<name>#` (Emacs's name), checked as roam_abs_of does.
pub fn roam_autosave_of(rel: &str) -> Option<String> {
    if !roam_rel_ok(rel, false) {
        return None;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let (name, dirs) = parts.split_last()?;
    checked_abs(dirs, &format!("#{name}#"))
}

// ---- the index (L2) ----

/// Grimoire's `notes` folder, where the nodes are: store_root()/notes.
pub fn roam_dir() -> String {
    format!("{}/notes", store_root().trim_end_matches('/'))
}

/// One step of the index's work on an idle tick: true while there is more to do. (L2)
pub fn roam_step() -> bool {
    false
}

/// The index asked to look at the folder again (Grimacs opened). (L2)
pub fn roam_revalidate() {}

/// The index brought up to date now, for at most `budget_ms`: true when it is. (L2)
pub fn roam_sync_now(budget_ms: u32) -> bool {
    let _ = budget_ms;
    true
}

/// Whether the index has read every file. (L2)
pub fn roam_complete() -> bool {
    true
}

/// Files read, of how many. (L2)
pub fn roam_progress() -> (usize, usize) {
    (0, 0)
}

/// Moves on whenever what the index answers changes. (L2)
pub fn roam_generation() -> u32 {
    0
}

/// The index's cache written when it has changes. True when nothing is left unwritten. (L2)
pub fn roam_flush() -> bool {
    true
}

/// A note Grimacs (or the text note) has just written, `rel` inside notes, with its text. (L2)
pub fn roam_note_saved(rel: &str, text: &str) {
    let _ = (rel, text);
}

/// A note removed. (L2)
pub fn roam_note_gone(rel: &str) {
    let _ = rel;
}

/// What the last pass left out. (L2)
pub fn roam_skipped() -> Vec<(RoamSkip, String)> {
    Vec::new()
}

/// A notebook's links to nodes, as its links.ini holds them after a save (page id, target). (L2)
pub fn roam_page_links_saved(nb: &str, links: &[(u32, String)]) {
    let _ = (nb, links);
}

/// A line's text after an Org keyword `key` (`#+title:`), in any ASCII case.
fn keyword_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let l = line.trim_start();
    (l.len() >= key.len() && l.as_bytes()[..key.len()].eq_ignore_ascii_case(key.as_bytes())).then(|| l[key.len()..].trim())
}

/// A file's own node as the naive reader finds it: an `:ID:` in a property drawer before the first heading (blank
/// lines and `#` comment lines may come before the drawer), and its first `#+title:` (none: the path without its
/// extension).
fn file_node_of(rel: &str, text: &str, mtime: i64) -> Option<RoamNode> {
    let mut lines = text.lines().map(|l| l.strip_suffix('\r').unwrap_or(l)).peekable();
    while lines.peek().is_some_and(|l| l.trim().is_empty() || *l == "#" || l.starts_with("# ")) {
        lines.next();
    }
    if !lines.next()?.trim().eq_ignore_ascii_case(":PROPERTIES:") {
        return None;
    }
    let mut id = None;
    for l in lines.by_ref() {
        let t = l.trim();
        if t.eq_ignore_ascii_case(":END:") {
            break;
        }
        if let Some(v) = keyword_value(t, ":ID:").filter(|v| !v.is_empty()) {
            id.get_or_insert(v.to_string());
        }
    }
    let id = id?;
    let mut title = None;
    for l in text.lines() {
        if l.starts_with('*') {
            break;
        }
        if let Some(v) = keyword_value(l.strip_suffix('\r').unwrap_or(l), "#+title:") {
            title = Some(v.to_string());
            break;
        }
    }
    let title = title.unwrap_or_else(|| rel.rsplit_once('.').map_or(rel, |(stem, _)| stem).to_string());
    Some(RoamNode { id, title, file: rel.to_string(), mtime, dialect: Dialect::Org, ..Default::default() })
}

/// A file at the top of notes: its modification time (s) when it is a regular file roam_abs_of takes, and its
/// text when `read` (at most TEXT_MAX bytes, UTF-8).
fn top_file(rel: &str, read: bool) -> Option<(i64, Option<String>)> {
    let abs = roam_abs_of(rel)?;
    let m = std::fs::symlink_metadata(&abs).ok().filter(|m| m.file_type().is_file())?;
    let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    let text = if read { Some(String::from_utf8(read_file_max(&abs, TEXT_MAX)?).ok()?) } else { None };
    Some((mtime, text))
}

/// The notes at the top of notes (`.org` and `.md`, names roam_rel_ok takes, regular files) with their
/// modification times, newest first (by name after), at most ROAM_FILES_MAX by name.
fn scan_top() -> Vec<(String, i64)> {
    let Ok(rd) = std::fs::read_dir(roam_dir()) else { return Vec::new() };
    let mut names: Vec<String> = rd.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| roam_rel_ok(n, true)).collect();
    names.sort();
    names.truncate(ROAM_FILES_MAX);
    let mut files: Vec<(String, i64)> = names.into_iter().filter_map(|n| top_file(&n, false).map(|(t, _)| (n, t))).collect();
    files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.0.cmp(&a.0)));
    files
}

/// Every file node of the `.org` files at the top of notes, newest file first.
fn scan_nodes() -> Vec<RoamNode> {
    let mut nodes = Vec::new();
    for (rel, _) in scan_top() {
        if !rel.to_ascii_lowercase().ends_with(".org") {
            continue;
        }
        if let Some((mtime, Some(text))) = top_file(&rel, true) {
            if let Some(n) = file_node_of(&rel, &text, mtime) {
                nodes.push(n);
                if nodes.len() >= ROAM_NODES_MAX {
                    break;
                }
            }
        }
    }
    nodes
}

/// The node with id `id`. (naive: a scan of notes/*.org's file-level `:ID:` and `#+title:`)
pub fn roam_node(id: &str) -> Option<RoamNode> {
    if id.is_empty() {
        return None;
    }
    scan_nodes().into_iter().find(|n| n.id == id)
}

/// The title of node `id`. (naive: through roam_node)
pub fn roam_title_of(id: &str) -> Option<String> {
    roam_node(id).map(|n| n.title)
}

/// The node holding byte `pos` of file `rel`. (naive: the file's own node)
pub fn roam_node_at(rel: &str, pos: usize) -> Option<RoamNode> {
    let _ = pos;
    if rel.contains('/') || !rel.to_ascii_lowercase().ends_with(".org") {
        return None;
    }
    let (mtime, text) = top_file(rel, true)?;
    file_node_of(rel, &text?, mtime)
}

/// The node a title link names. (naive: the newest node whose title is exactly `name`)
pub fn roam_resolve_title(name: &str) -> Option<RoamNode> {
    scan_nodes().into_iter().find(|n| n.title == name)
}

/// One per title and alias, ranked by i18n_name_match, ties newest file first; an EMPTY (blank) query lists every
/// candidate, newest file first (never nothing). With `pages`, the named pages after the nodes. (naive: the top
/// level's `.org` titles, no pages)
pub fn roam_candidates(query: &str, pages: bool) -> Vec<RoamCandidate> {
    let _ = pages;
    let blank = query.trim().is_empty();
    let mut out: Vec<RoamCandidate> = scan_nodes()
        .into_iter()
        .map(|n| RoamCandidate { score: if blank { 0 } else { i18n_name_match(&n.title, query) }, text: n.title, kind: CandidateKind::Node { id: n.id, alias: false } })
        .filter(|c| blank || c.score > 0)
        .collect();
    // (stable: ties stay newest file first)
    out.sort_by(|a, b| b.score.cmp(&a.score));
    out
}

/// The nodes and pages that link to node `id`. (L2)
pub fn roam_backlinks(id: &str) -> Vec<Backlink> {
    let _ = id;
    Vec::new()
}

/// The nodes whose refs name node `id`'s refs. (L2)
pub fn roam_reflinks(id: &str) -> Vec<Backlink> {
    let _ = id;
    Vec::new()
}

/// The nodes that link to notebook `nb`'s page `pid`. (L2)
pub fn roam_page_backlinks(nb: &str, pid: u32) -> Vec<RoamNode> {
    let _ = (nb, pid);
    Vec::new()
}

/// Every TODO heading of the indexed `.org` files. (L2)
pub fn roam_todos() -> Vec<RoamTodo> {
    Vec::new()
}

/// The notes Grimacs may visit, with their modification times (s). (naive: the top of notes' `.org` and `.md`
/// files, newest first)
pub fn roam_files() -> Vec<(String, i64)> {
    scan_top()
}

/// The nodes and their links for the Graph. Reads the cache file first if this thread never loaded it (one file);
/// never steps. The Graph's forked layout child inherits the state and calls it through libindex_graph as the
/// parent does (2.6). (L2)
pub fn roam_graph() -> RoamGraph {
    RoamGraph::default()
}

/// A new node's id: an uppercase UUID version 4, as org-id makes them (`F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9`).
pub fn roam_new_id() -> String {
    let mut b = [0u8; 16];
    if !random_fill(&mut b) {
        // (no system randomness: the clock and a counter, still unique within this run)
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let seed = (sys_wall_clock() as u64).rotate_left(20) ^ now_ms() as u64 ^ ((N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) as u64) << 40);
        for (i, x) in b.iter_mut().enumerate() {
            *x = (seed.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(i as u32 * 8) >> 56) as u8 ^ i as u8;
        }
    }
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02X}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// A title as a file name's slug. (naive: ASCII letters and digits kept, lowercased; every other run one `_`;
/// `_` trimmed at both ends. L2 writes org-roam's whole rule.)
pub fn roam_slug(title: &str) -> String {
    let mut s = String::with_capacity(title.len());
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            s.push(c.to_ascii_lowercase());
        } else if !s.ends_with('_') {
            s.push('_');
        }
    }
    s.trim_matches('_').to_string()
}

/// A new node's file made at the top of notes with O_EXCL, named `%Y%m%d%H%M%S-<slug>.org` in local time (on a
/// clash the time moves on a second, up to 10 tries), and its text written: the id drawer, `#+title:`,
/// `#+date:` and a blank line, then for a page the link back to it; the caret where typing starts. (naive: the
/// default template and from a page; the others are L2's and give NotFound)
pub fn roam_create(n: &NewNode) -> Result<Created, RoamErr> {
    let page = match (n.template, &n.page) {
        (Template::Default, _) => None,
        (Template::FromPage, Some((nb, pid, desc))) if *pid != 0 && !nb.is_empty() => Some(link_text(&LinkTo::Page(nb.clone(), *pid), desc, Dialect::Org)),
        (Template::FromPage, _) => return Err(RoamErr::BadName),
        _ => return Err(RoamErr::NotFound),
    };
    let title = n.title.trim();
    if title.is_empty() || title.chars().any(|c| c.is_control()) {
        return Err(RoamErr::BadName);
    }
    let dir = roam_dir();
    if !std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir()) {
        return Err(RoamErr::NoFolder);
    }
    let slug = roam_slug(title);
    let t0 = sys_wall_clock();
    for k in 0..10 {
        let tm = local_tm(t0 + k);
        let (y, mo, d) = (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday);
        let rel = format!("{y:04}{mo:02}{d:02}{:02}{:02}{:02}-{slug}.org", tm.tm_hour, tm.tm_min, tm.tm_sec);
        if !roam_rel_ok(&rel, true) {
            return Err(RoamErr::BadName);
        }
        let Some(path) = roam_abs_of(&rel) else { continue };
        let id = roam_new_id();
        let mut text = format!(":PROPERTIES:\n:ID:       {id}\n:END:\n#+title: {title}\n#+date: {y:04}-{mo:02}-{d:02}\n\n");
        if let Some(link) = &page {
            text.push_str(&format!("\nFrom {link}\n\n"));
        }
        if text.len() > TEXT_MAX {
            return Err(RoamErr::TooBig);
        }
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) if e.raw_os_error() == Some(libc::ENOSPC) => return Err(RoamErr::Full),
            Err(_) => return Err(RoamErr::NoFolder),
        };
        if std::io::Write::write_all(&mut f, text.as_bytes()).is_err() {
            drop(f);
            let _ = std::fs::remove_file(&path);
            return Err(RoamErr::Full);
        }
        let caret = text.len();
        return Ok(Created { path, rel, id, text, caret });
    }
    Err(RoamErr::Exists)
}

/// The daily note of a date, made when `create`. (L2)
pub fn roam_daily(ymd: (i32, i32, i32), create: bool) -> Result<Created, RoamErr> {
    let _ = (ymd, create);
    Err(RoamErr::NotFound)
}

/// The edits that give the node at `at` an id (org-id-get-create), and the id. (L2)
pub fn roam_ensure_id(text: &str, d: Dialect, at: usize) -> (Vec<TextEdit>, String) {
    let _ = (text, d, at);
    (vec![], String::new())
}

/// The node at `at`'s aliases, tags or refs. (L2)
pub fn roam_values(text: &str, d: Dialect, at: usize, key: RoamKey) -> Vec<String> {
    let _ = (text, d, at, key);
    Vec::new()
}

/// The edits that add `value` to the node at `at`'s aliases, tags or refs. (L2)
pub fn roam_add_value(text: &str, d: Dialect, at: usize, key: RoamKey, value: &str) -> Vec<TextEdit> {
    let _ = (text, d, at, key, value);
    Vec::new()
}

/// The edits that take `value` from the node at `at`'s aliases, tags or refs. (L2)
pub fn roam_remove_value(text: &str, d: Dialect, at: usize, key: RoamKey, value: &str) -> Vec<TextEdit> {
    let _ = (text, d, at, key, value);
    Vec::new()
}

/// The edits that move the heading at `at` to its next TODO keyword. (L2)
pub fn roam_todo_cycle(text: &str, d: Dialect, at: usize) -> Vec<TextEdit> {
    let _ = (text, d, at);
    Vec::new()
}

/// The *org-roam* buffer's text for node `id`. (L2)
pub fn roam_backlinks_text(id: &str) -> Option<String> {
    let _ = id;
    None
}

/// The *Org Agenda* buffer's text: its header line, then one line per TODO heading. (the header only until L2)
pub fn roam_agenda_text() -> String {
    "Global list of TODO items of type: ALL\n".to_string()
}

/// What the runner's `roam.*` checks read (docs/SIM.md). (L2)
pub fn roam_probe(key: &str, out: &mut String, cap: usize) -> i32 {
    let _ = (key, out, cap);
    -1
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store root of the test's own, with its `notes` folder.
    fn root(tag: &str) -> std::path::PathBuf {
        let r = std::env::temp_dir().join(format!("grimoire-roam-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        std::fs::create_dir_all(r.join("notes")).unwrap();
        r
    }

    #[test]
    fn plain_paths_pass() {
        for rel in ["a.org", "posts/b.md", "daily/2026-12-12.org", "Note 2026-12-12.md", "X.ORG", "a/b/c/d/e/f/g/h.Md", "ブラ.org"] {
            assert!(roam_rel_ok(rel, true), "{rel}");
        }
        assert!(roam_rel_ok("posts", false));
        assert!(roam_rel_ok("a.txt", false));
    }

    #[test]
    fn an_empty_path_is_refused() {
        assert!(!roam_rel_ok("", false));
    }

    #[test]
    fn a_leading_slash_or_tilde_is_refused() {
        assert!(!roam_rel_ok("/a.org", true));
        assert!(!roam_rel_ok("~/a.org", true));
        assert!(!roam_rel_ok("~a.org", true));
    }

    #[test]
    fn a_drive_is_refused() {
        assert!(!roam_rel_ok("C:/a.org", true));
        assert!(!roam_rel_ok("c:a.org", true));
    }

    #[test]
    fn a_scheme_is_refused() {
        assert!(!roam_rel_ok("file:a.org", true));
        assert!(!roam_rel_ok("https://x/a.org", true));
    }

    #[test]
    fn a_backslash_is_refused() {
        assert!(!roam_rel_ok("a\\b.org", true));
        assert!(!roam_rel_ok("posts\\..\\a.org", true));
    }

    #[test]
    fn a_nul_is_refused() {
        assert!(!roam_rel_ok("a\0.org", true));
    }

    #[test]
    fn a_control_character_is_refused() {
        for rel in ["a\n.org", "a\t.org", "a\r.org", "a\u{7f}.org", "a\u{85}.org", "a\u{1b}.org"] {
            assert!(!roam_rel_ok(rel, true), "{rel:?}");
        }
    }

    #[test]
    fn a_colon_is_refused() {
        assert!(!roam_rel_ok("a:b.org", true));
        assert!(!roam_rel_ok("posts/20261212:120000.org", true));
    }

    #[test]
    fn an_empty_dot_or_dot_dot_component_is_refused() {
        for rel in ["a//b.org", "posts/", "./a.org", "posts/./a.org", "../a.org", "posts/../a.org", ".", ".."] {
            assert!(!roam_rel_ok(rel, false), "{rel}");
        }
    }

    #[test]
    fn a_component_starting_with_dot_or_hash_is_refused() {
        for rel in [".hidden.org", "posts/.a.org", ".git/a.org", "#a.org#", "#a.org", "posts/#b.org"] {
            assert!(!roam_rel_ok(rel, false), "{rel}");
        }
        assert!(roam_rel_ok("a#b.org", true));
        assert!(roam_rel_ok("a.b.org", true));
    }

    #[test]
    fn nine_components_are_refused() {
        assert!(roam_rel_ok("1/2/3/4/5/6/7/8.org", true));
        assert!(!roam_rel_ok("1/2/3/4/5/6/7/8/9.org", true));
    }

    #[test]
    fn a_256_byte_component_is_refused() {
        let ok = format!("{}.org", "a".repeat(251));
        assert_eq!(ok.len(), 255);
        assert!(roam_rel_ok(&ok, true));
        let long = format!("{}.org", "a".repeat(252));
        assert!(!roam_rel_ok(&long, true));
        assert!(!roam_rel_ok(&format!("{}/x.org", "d".repeat(256)), true));
    }

    #[test]
    fn a_1025_byte_path_is_refused() {
        let dir = "d".repeat(200);
        let at = |n: usize| format!("{dir}/{dir}/{dir}/{dir}/{}.org", "f".repeat(n));
        assert_eq!(at(216).len(), 1024);
        assert!(roam_rel_ok(&at(216), true));
        assert_eq!(at(217).len(), 1025);
        assert!(!roam_rel_ok(&at(217), true));
    }

    #[test]
    fn a_note_must_end_org_or_md() {
        for rel in ["a.txt", "a", "a.org~", "a.org.bak", "a.markdown", "posts/a.or", "a.org/b"] {
            assert!(!roam_rel_ok(rel, true), "{rel}");
        }
        for rel in ["a.org", "a.ORG", "a.Org", "a.md", "a.MD", "posts/a.mD"] {
            assert!(roam_rel_ok(rel, true), "{rel}");
        }
        // (the extension alone is no name; and with `note` false any name passes)
        assert!(!roam_rel_ok(".org", true));
        assert!(roam_rel_ok("a.txt", false));
    }

    #[test]
    fn links_resolve_folding_dots() {
        assert_eq!(roam_resolve_rel("posts", "../b.org").as_deref(), Some("b.org"));
        assert_eq!(roam_resolve_rel("posts", "../../x.org"), None);
        assert_eq!(roam_resolve_rel("", "../x.org"), None);
        assert_eq!(roam_resolve_rel("", "./x.org").as_deref(), Some("x.org"));
        assert_eq!(roam_resolve_rel("posts", "./x.org").as_deref(), Some("posts/x.org"));
        assert_eq!(roam_resolve_rel("posts", "x.org").as_deref(), Some("posts/x.org"));
        assert_eq!(roam_resolve_rel("a/b", "../../c/./d.md").as_deref(), Some("c/d.md"));
        assert_eq!(roam_resolve_rel("", "posts/../posts/a.org").as_deref(), Some("posts/a.org"));
    }

    #[test]
    fn links_out_of_notes_or_not_notes_are_refused() {
        for p in ["/etc/a.org", "~/notes/a.org", "C:/a.org", "file:a.org", "https://x.org", "a\\b.org", "a.txt", "posts/", "a//b.org", ".a.org", ""] {
            assert_eq!(roam_resolve_rel("", p), None, "{p}");
        }
        // (a folder that is no folder Grimacs may hold resolves nothing)
        assert_eq!(roam_resolve_rel("../x", "a.org"), None);
        assert_eq!(roam_resolve_rel(".git", "a.org"), None);
        assert_eq!(roam_resolve_rel("1/2/3/4/5/6/7/8", "a.org"), None);
    }

    #[test]
    fn absolute_paths_refuse_links() {
        let r = root("abs");
        let notes = r.join("notes");
        std::fs::create_dir(notes.join("posts")).unwrap();
        std::fs::write(notes.join("posts/a.org"), b"x").unwrap();
        let want = format!("{}/notes/posts/a.org", r.to_str().unwrap());
        assert_eq!(roam_abs_of("posts/a.org").as_deref(), Some(want.as_str()));
        // (absent is fine: it is where a new file goes)
        assert!(roam_abs_of("posts/new.org").is_some());
        // a folder that is a link
        let other = r.join("elsewhere");
        std::fs::create_dir(&other).unwrap();
        std::fs::write(other.join("b.org"), b"y").unwrap();
        std::os::unix::fs::symlink(&other, notes.join("linked")).unwrap();
        assert_eq!(roam_abs_of("linked/b.org"), None);
        assert_eq!(roam_autosave_of("linked/b.org"), None);
        // a file that is a link (to a file inside notes, even)
        std::os::unix::fs::symlink(notes.join("posts/a.org"), notes.join("l.org")).unwrap();
        assert_eq!(roam_abs_of("l.org"), None);
        // a folder that is absent, a folder that is a file, a name that is a folder
        assert_eq!(roam_abs_of("none/a.org"), None);
        assert_eq!(roam_abs_of("posts/a.org/b.org"), None);
        assert_eq!(roam_abs_of("posts"), None);
        // and anything roam_rel_ok refuses
        assert_eq!(roam_abs_of("../elsewhere/b.org"), None);
        assert_eq!(roam_abs_of("/etc/hosts"), None);
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_notes_folder_that_is_a_link_holds_nothing() {
        let r = root("notes-link");
        std::fs::remove_dir(r.join("notes")).unwrap();
        let other = r.join("elsewhere");
        std::fs::create_dir(&other).unwrap();
        std::os::unix::fs::symlink(&other, r.join("notes")).unwrap();
        assert_eq!(roam_abs_of("a.org"), None);
        assert!(roam_files().is_empty());
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn auto_save_files_are_named_as_emacs_names_them() {
        let r = root("autosave");
        let notes = r.join("notes");
        std::fs::create_dir(notes.join("posts")).unwrap();
        let base = format!("{}/notes", r.to_str().unwrap());
        assert_eq!(roam_autosave_of("a.org"), Some(format!("{base}/#a.org#")));
        assert_eq!(roam_autosave_of("posts/b c.md"), Some(format!("{base}/posts/#b c.md#")));
        // an auto-save file that is a link is never written through
        std::fs::write(r.join("target"), b"").unwrap();
        std::os::unix::fs::symlink(r.join("target"), notes.join("#x.org#")).unwrap();
        assert_eq!(roam_autosave_of("x.org"), None);
        assert_eq!(roam_autosave_of("../x.org"), None);
        assert_eq!(roam_autosave_of("#x.org#"), None);
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn ids_are_uppercase_uuid_v4() {
        let a = roam_new_id();
        let b = roam_new_id();
        assert_ne!(a, b);
        for id in [&a, &b] {
            assert_eq!(id.len(), 36, "{id}");
            let parts: Vec<&str> = id.split('-').collect();
            assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
            assert!(id.chars().all(|c| c == '-' || c.is_ascii_digit() || ('A'..='F').contains(&c)), "{id}");
            assert_eq!(&parts[2][..1], "4");
            assert!("89AB".contains(&parts[3][..1]), "{id}");
        }
    }

    #[test]
    fn slugs_keep_ascii_letters_and_digits() {
        assert_eq!(roam_slug("  Waves!! 2 "), "waves_2");
        assert_eq!(roam_slug("N A V I P A L E T T E"), "n_a_v_i_p_a_l_e_t_t_e");
        assert_eq!(roam_slug("Standing waves"), "standing_waves");
        assert_eq!(roam_slug("!!!"), "");
    }

    #[test]
    fn nodes_are_read_from_the_top_of_notes() {
        let r = root("nodes");
        let notes = r.join("notes");
        let w = |n: &str, t: &str| std::fs::write(notes.join(n), t).unwrap();
        w("20261201120000-waves.org", ":PROPERTIES:\n:ID:       AAA-1\n:END:\n#+title: Waves\n#+date: 2026-12-01\n\nBody\n");
        w("b.org", "\n# a comment\n:properties:\n:id: BBB-2\n:END:\n#+TITLE: Standing waves\n");
        w("notitle.org", ":PROPERTIES:\n:ID: CCC-3\n:END:\nNo title\n");
        w("noid.org", "#+title: No id\n");
        w("late.org", "#+title: Late\n:PROPERTIES:\n:ID: DDD-4\n:END:\n");
        w("note.md", "---\nid: EEE-5\ntitle: Md\n---\n");
        w(".hidden.org", ":PROPERTIES:\n:ID: FFF-6\n:END:\n");
        std::fs::create_dir(notes.join("posts")).unwrap();
        std::fs::write(notes.join("posts/deep.org"), ":PROPERTIES:\n:ID: GGG-7\n:END:\n").unwrap();
        let n = roam_node("AAA-1").unwrap();
        assert_eq!((n.title.as_str(), n.file.as_str(), n.level, n.pos, n.dialect), ("Waves", "20261201120000-waves.org", 0, 0, Dialect::Org));
        assert_eq!(roam_title_of("BBB-2").as_deref(), Some("Standing waves"));
        assert_eq!(roam_title_of("CCC-3").as_deref(), Some("notitle"));
        for id in ["DDD-4", "EEE-5", "FFF-6", "GGG-7", "", "aaa-1"] {
            assert_eq!(roam_node(id), None, "{id}");
        }
        assert_eq!(roam_resolve_title("Standing waves").map(|n| n.id).as_deref(), Some("BBB-2"));
        assert_eq!(roam_resolve_title("standing waves"), None);
        assert_eq!(roam_node_at("b.org", 40).map(|n| n.id).as_deref(), Some("BBB-2"));
        assert_eq!(roam_node_at("noid.org", 0), None);
        assert_eq!(roam_node_at("posts/deep.org", 0), None);
        let files: Vec<String> = roam_files().into_iter().map(|f| f.0).collect();
        let mut sorted = files.clone();
        sorted.sort();
        assert_eq!(sorted, ["20261201120000-waves.org", "b.org", "late.org", "noid.org", "note.md", "notitle.org"]);
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn candidates_list_all_for_a_blank_query_newest_first() {
        let r = root("cands");
        let notes = r.join("notes");
        let w = |n: &str, t: &str, age: u64| {
            let p = notes.join(n);
            std::fs::write(&p, t).unwrap();
            let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
        };
        w("old.org", ":PROPERTIES:\n:ID: A\n:END:\n#+title: Waves of old\n", 300);
        w("mid.org", ":PROPERTIES:\n:ID: B\n:END:\n#+title: Standing waves\n", 200);
        w("new.org", ":PROPERTIES:\n:ID: C\n:END:\n#+title: Optics\n", 100);
        let texts = |q: &str| roam_candidates(q, true).into_iter().map(|c| c.text).collect::<Vec<_>>();
        assert_eq!(texts(""), ["Optics", "Standing waves", "Waves of old"]);
        assert_eq!(texts("   "), ["Optics", "Standing waves", "Waves of old"]);
        // (the start of the title first, then the start of a word, newest first within each)
        assert_eq!(texts("wav"), ["Waves of old", "Standing waves"]);
        assert!(texts("zzz").is_empty());
        let c = &roam_candidates("opt", false)[0];
        assert_eq!((c.score, &c.kind), (3, &CandidateKind::Node { id: "C".into(), alias: false }));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_new_node_is_made_as_the_default_template_makes_it() {
        let r = root("create");
        let c = roam_create(&NewNode { title: " Waves ".into(), ..Default::default() }).unwrap();
        let y = &c.text[c.text.find("#+date: ").unwrap() + 8..][..10];
        assert_eq!(c.text, format!(":PROPERTIES:\n:ID:       {}\n:END:\n#+title: Waves\n#+date: {y}\n\n", c.id));
        assert_eq!(c.caret, c.text.len());
        assert!(c.rel.ends_with("-waves.org") && c.rel.len() == "20261212120000-waves.org".len(), "{}", c.rel);
        assert_eq!(&c.rel[..8], y.replace('-', ""));
        assert_eq!(std::fs::read_to_string(&c.path).unwrap(), c.text);
        assert_eq!(roam_abs_of(&c.rel).as_deref(), Some(c.path.as_str()));
        assert_eq!(roam_title_of(&c.id).as_deref(), Some("Waves"));
        // the same title again: the next second's name, never over the first
        let d = roam_create(&NewNode { title: "Waves".into(), ..Default::default() }).unwrap();
        assert_ne!(d.rel, c.rel);
        assert_ne!(d.id, c.id);
        assert_eq!(std::fs::read_to_string(&c.path).unwrap(), c.text);
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_node_from_a_page_links_back_to_it() {
        let r = root("frompage");
        let page = Some(("0a1b2c3d".to_string(), 12, "Physics / Waves".to_string()));
        let c = roam_create(&NewNode { title: "Waves".into(), template: Template::FromPage, page, ..Default::default() }).unwrap();
        assert!(c.text.ends_with("\n\n\nFrom [[grimoire:n:0a1b2c3d:p12][Physics / Waves]]\n\n"), "{:?}", c.text);
        assert_eq!(c.caret, c.text.len());
        assert_eq!(roam_create(&NewNode { title: "W".into(), template: Template::FromPage, ..Default::default() }), Err(RoamErr::BadName));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_new_node_is_refused_what_cannot_be_made() {
        let r = root("refused");
        assert_eq!(roam_create(&NewNode { title: "  ".into(), ..Default::default() }), Err(RoamErr::BadName));
        assert_eq!(roam_create(&NewNode { title: "a\nb".into(), ..Default::default() }), Err(RoamErr::BadName));
        assert_eq!(roam_create(&NewNode { title: "x".repeat(300), ..Default::default() }), Err(RoamErr::BadName));
        assert_eq!(roam_create(&NewNode { title: "M".into(), template: Template::Markdown, ..Default::default() }), Err(RoamErr::NotFound));
        std::fs::remove_dir(r.join("notes")).unwrap();
        assert_eq!(roam_create(&NewNode { title: "Waves".into(), ..Default::default() }), Err(RoamErr::NoFolder));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn the_stubs_answer_nothing() {
        assert!(!roam_step());
        assert!(roam_sync_now(10) && roam_complete() && roam_flush());
        assert_eq!((roam_progress(), roam_generation()), ((0, 0), 0));
        assert!(roam_skipped().is_empty() && roam_todos().is_empty() && roam_backlinks("X").is_empty());
        assert_eq!(roam_graph(), RoamGraph::default());
        assert_eq!(roam_daily((2026, 12, 12), true), Err(RoamErr::NotFound));
        assert_eq!(roam_agenda_text(), "Global list of TODO items of type: ALL\n");
        let mut s = String::new();
        assert_eq!(roam_probe("complete", &mut s, 64), -1);
    }
}
