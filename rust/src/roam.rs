//! The notes' nodes (Rust only, Grimacs, issue #492): the API Grimacs, the editor and the Graph ask about the
//! nodes in Grimoire's `notes` folder (docs/GRIMACS.md), its types, and the one resolver every path Grimacs opens
//! or writes goes through.
//!
//! - Paths (final): `roam_rel_ok`, `roam_resolve_rel`, `roam_abs_of` and `roam_autosave_of`. Nothing in Grimacs
//!   builds a path inside notes by hand; nothing outside notes is opened or written through them.
//! - The rest calls the index (roamindex.rs: root/roam-index.ini, its steps and queries), the file reader and its
//!   edits (roamfile.rs) and ids, slugs and new files (roamid.rs).
#![allow(dead_code)]

use crate::prelude::*;
use crate::roamfile;
use crate::roamid;
use crate::roamindex;
use crate::textedit::TEXT_MAX;
use crate::textview::{dialect_of, Dialect, TextEdit};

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
    /// a cloud file not on this computer yet (FileReach::online_only): never read, so never waited on (#565)
    OnlineOnly,
}

// ---- paths (final) ----

/// The most components a path inside notes may have (notes' own depth for the index is 8).
const PATH_DEPTH_MAX: usize = 8;
/// The longest component and the longest path, in bytes.
const NAME_MAX: usize = 255;
const PATH_MAX: usize = 1024;
/// The longest note name a save can write: a save writes `<name>.tmp` first, and the auto-save file is `#<name>#`,
/// written through `#<name>#.tmp`, so each still fits in NAME_MAX.
pub const ROAM_NOTE_NAME_MAX: usize = NAME_MAX - 6;

/// Whether the note `rel`'s file name is short enough for its saves and its auto-save file (ROAM_NOTE_NAME_MAX). A
/// note with a longer name (made elsewhere) opens read only.
pub fn roam_name_saves(rel: &str) -> bool {
    rel.rsplit('/').next().unwrap_or(rel).len() <= ROAM_NOTE_NAME_MAX
}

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

// ---- Grimacs's init folder on a device without a files reach (docs/GRIMACS.md 2.12) ----

/// The longest name of a file in the init folder, in bytes.
const CONFIG_NAME_MAX: usize = 64;

/// Grimacs's init folder in the data root: store_root()/grimacs, beside grimacs.ini.
pub fn config_dir() -> String {
    format!("{}/grimacs", store_root().trim_end_matches('/'))
}

/// A plain name of the init folder: one part, not starting with `.` or `#`, ending in `.el`, at most
/// CONFIG_NAME_MAX bytes, with no `/`, `\`, `:` or control character.
fn config_name_ok(name: &str) -> bool {
    name.len() > 3 && name.len() <= CONFIG_NAME_MAX && name.ends_with(".el") && !name.starts_with('.') && !name.starts_with('#') && !name.chars().any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
}

/// `file` joined to config_dir(), the folder a real directory by symlink_metadata (never a link) or missing, the file
/// absent or a regular file (never a link).
fn config_checked(file: &str) -> Option<String> {
    let dir = config_dir();
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.file_type().is_dir() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        _ => return None,
    }
    let p = format!("{dir}/{file}");
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.file_type().is_file() => Some(p),
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(p),
        Err(_) => None,
    }
}

/// config_dir()/name for a plain name (config_name_ok), the folder a real directory or missing and the file absent or
/// a regular file, never a link. None otherwise.
pub fn config_abs_of(name: &str) -> Option<String> {
    if !config_name_ok(name) {
        return None;
    }
    config_checked(name)
}

/// The absolute path of name's auto-save file `<folder>/#<name>#`, checked as config_abs_of does.
pub fn config_autosave_of(name: &str) -> Option<String> {
    if !config_name_ok(name) {
        return None;
    }
    config_checked(&format!("#{name}#"))
}

/// The init folder made when it is not there (create_dir), then checked to be a real folder by symlink_metadata. A
/// file or a link in its place is never replaced: Err, as when it cannot be made. Only an init file's first write
/// calls it.
pub fn config_dir_ensure() -> Result<(), ()> {
    let dir = config_dir();
    if std::fs::symlink_metadata(&dir).is_err() {
        let _ = std::fs::create_dir(&dir);
    }
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir()) {
        Ok(())
    } else {
        Err(())
    }
}

// ---- the index (roamindex.rs) ----

/// The folder where the nodes are: on a computer, the one chosen for this run (roam_dir_chosen, #565); else
/// Grimoire's own `notes` folder, store_root()/notes.
pub fn roam_dir() -> String {
    roam_dir_chosen().unwrap_or_else(roam_dir_own)
}

/// Grimoire's own `notes` folder: store_root()/notes.
pub fn roam_dir_own() -> String {
    format!("{}/notes", store_root().trim_end_matches('/'))
}

// The run's choice (#565): None until settled; Some(None) for Grimoire's own Notes. Per thread in unit tests (each
// test its own reach and root), for the whole process otherwise.
#[cfg(not(test))]
static CHOSEN: std::sync::Mutex<Option<Option<String>>> = std::sync::Mutex::new(None);
#[cfg(test)]
thread_local! {
    static CHOSEN: std::cell::RefCell<Option<Option<String>>> = const { std::cell::RefCell::new(None) };
}

fn chosen_get() -> Option<Option<String>> {
    #[cfg(not(test))]
    return CHOSEN.lock().map(|c| c.clone()).unwrap_or(Some(None));
    #[cfg(test)]
    return CHOSEN.with(|c| c.borrow().clone());
}

fn chosen_set(v: Option<Option<String>>) {
    #[cfg(not(test))]
    if let Ok(mut c) = CHOSEN.lock() {
        *c = v;
    }
    #[cfg(test)]
    CHOSEN.with(|c| *c.borrow_mut() = v);
}

/// On a computer, the notes folder this run uses in place of Grimoire's own, settled at the first call and kept to
/// the run's end (open buffers hold paths inside it): the init file's org-roam-directory, else org-roam's own
/// default `~/org-roam`, when either is a folder roam_dir_of takes (grimacsinit::notes_folder_of_init). None: Grimoire's
/// Notes (no files reach: the Kindle, the Supernote, Windows; or neither folder).
pub fn roam_dir_chosen() -> Option<String> {
    if let Some(c) = chosen_get() {
        return c;
    }
    // (while it settles, roam_dir() answers Grimoire's Notes: the init file's load asks it)
    chosen_set(Some(None));
    let c = crate::light::files_reach().and_then(crate::grimacsinit::notes_folder_of_init);
    if let Some(d) = &c {
        qlog!("roam: notes are %s for this run (org-roam-directory)", d.as_str());
    }
    chosen_set(Some(c.clone()));
    c
}

/// On a computer (#565), the folder `typed` names (as org-roam-directory: `~/...`, absolute, or under home), real:
/// links followed, a folder that is there, inside home and not home itself; not Grimoire's data folder or anything
/// in it but its own Notes, nor a folder holding it. It looks the folder up and reads nothing in it.
pub fn roam_dir_of(typed: &str, r: &dyn crate::gfile::FileReach) -> Result<String, ()> {
    let home = r.home();
    let lexical = crate::gfile::expand(typed, home, r).map_err(|_| ())?;
    let real = r.canonical(&lexical).ok_or(())?;
    if !std::fs::metadata(&real).is_ok_and(|m| m.is_dir()) {
        return Err(());
    }
    let fold = r.fold_case();
    let home_real = r.canonical(home).unwrap_or_else(|| home.to_string());
    if !crate::gfile::strip_folder(&real, &home_real, fold).is_some_and(|rest| !rest.is_empty()) {
        return Err(());
    }
    if let Some(data) = r.canonical(&store_root()) {
        let own = r.canonical(&roam_dir_own());
        let inside_data = crate::gfile::strip_folder(&real, &data, fold).is_some();
        let holds_data = crate::gfile::strip_folder(&data, &real, fold).is_some();
        if holds_data || (inside_data && own.as_deref() != Some(real.as_str())) {
            return Err(());
        }
    }
    Ok(real)
}

/// Unit tests: the next roam_dir() settles the choice again (from the reach and the init file then).
#[cfg(test)]
pub fn test_roam_dir_unsettle() {
    chosen_set(None);
}

/// Notes made when it is not there (create_dir, its mode from the umask), then checked to be a real folder by
/// symlink_metadata. A file or a link in its place is never replaced: Err, as when it cannot be made. Grimacs's
/// enter, a new node, a daily and a new note's first write call it; store_init does not (Files would show an empty
/// `notes` to everyone).
pub fn roam_dir_ensure() -> Result<(), ()> {
    let dir = roam_dir();
    if std::fs::symlink_metadata(&dir).is_err() {
        // (made a moment ago by someone else: the check below takes it)
        let _ = std::fs::create_dir(&dir);
    }
    if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.file_type().is_dir()) {
        Ok(())
    } else {
        Err(())
    }
}

/// A note's absolute path while its folders may not be there yet, and how many of them are missing. `rel` passes
/// roam_rel_ok(rel, true); roam_dir() and each folder on the way that is there are real directories by
/// symlink_metadata (never a link); the first missing folder ends the walk (every one after it is missing too); with
/// none missing, the file is absent or a regular file, as roam_abs_of says. None otherwise.
pub fn roam_abs_planned(rel: &str) -> Option<(String, usize)> {
    if !roam_rel_ok(rel, true) {
        return None;
    }
    let parts: Vec<&str> = rel.split('/').collect();
    let (name, dirs) = parts.split_last()?;
    let mut p = roam_dir();
    if !std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_dir()) {
        return None;
    }
    for (k, d) in dirs.iter().enumerate() {
        p.push('/');
        p.push_str(d);
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_dir() => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                for rest in &dirs[k + 1..] {
                    p.push('/');
                    p.push_str(rest);
                }
                p.push('/');
                p.push_str(name);
                return Some((p, dirs.len() - k));
            }
            _ => return None,
        }
    }
    roam_abs_of(rel).map(|p| (p, 0))
}

/// The folders of `rel_dir` (a folder's path relative to notes, as roam_rel_ok takes it) made one at a time under
/// roam_dir() with create_dir, each then checked to be a real directory by symlink_metadata, so none is gone through
/// when it is a link; at most PATH_DEPTH_MAX levels. Err at the first that is not one or cannot be made (those made
/// before it stay, as Emacs's make-directory leaves them).
pub fn roam_mkdirs(rel_dir: &str) -> Result<(), ()> {
    if !roam_rel_ok(rel_dir, false) {
        return Err(());
    }
    let real_dir = |p: &str| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_dir());
    let mut p = roam_dir();
    if !real_dir(&p) {
        return Err(());
    }
    for d in rel_dir.split('/').take(PATH_DEPTH_MAX) {
        p.push('/');
        p.push_str(d);
        if std::fs::symlink_metadata(&p).is_err() {
            let _ = std::fs::create_dir(&p);
        }
        if !real_dir(&p) {
            return Err(());
        }
    }
    Ok(())
}

/// One step of the index's work on an idle tick (the cache read; or a folder listed; or 16 notes' stamps checked
/// with at most one read; or 8 notebooks' links.ini stamps with at most one read): true while there is more to do.
pub fn roam_step() -> bool {
    roamindex::ix_step()
}

/// The index asked to look at the folder again (Grimacs opened, a notebook opened, the Graph of all notebooks).
pub fn roam_revalidate() {
    roamindex::ix_revalidate()
}

/// The index brought up to date now, for at most `budget_ms`: true when it is.
pub fn roam_sync_now(budget_ms: u32) -> bool {
    roamindex::ix_sync_now(budget_ms)
}

/// Whether the index has checked every file (no pass under way).
pub fn roam_complete() -> bool {
    roamindex::ix_complete()
}

/// Whether the index has something from before to answer with while a pass runs: its cache was read, or a pass
/// has ended in this run. Until then a question waits for it a little (node-find's 300 ms); after, it never does.
pub fn roam_warm() -> bool {
    roamindex::ix_warm()
}

/// Files checked, of how many.
pub fn roam_progress() -> (usize, usize) {
    roamindex::ix_progress()
}

/// Moves on whenever what the index answers changes (only then).
pub fn roam_generation() -> u32 {
    roamindex::ix_generation()
}

/// The index's cache written when it has changes. True when nothing is left unwritten.
pub fn roam_flush() -> bool {
    roamindex::ix_flush()
}

/// A note Grimacs (or the text note) has just written, `rel` inside notes, with its text: indexed from it at once.
pub fn roam_note_saved(rel: &str, text: &str) {
    roamindex::ix_note_saved(rel, text)
}

/// A note removed.
pub fn roam_note_gone(rel: &str) {
    roamindex::ix_note_gone(rel)
}

/// What the last pass left out (at most 100), path relative to notes.
pub fn roam_skipped() -> Vec<(RoamSkip, String)> {
    roamindex::ix_skipped()
}

/// A notebook's links to nodes, as its links.ini holds them after a save (page id, target `id:X`).
pub fn roam_page_links_saved(nb: &str, links: &[(u32, String)]) {
    roamindex::ix_page_links_saved(nb, links)
}

/// The node with id `id` (ids compared exactly).
pub fn roam_node(id: &str) -> Option<RoamNode> {
    roamindex::ix_node(id)
}

/// The title of node `id`.
pub fn roam_title_of(id: &str) -> Option<String> {
    roam_node(id).map(|n| n.title)
}

/// The node holding byte `pos` of file `rel` (the nearest enclosing one), read from the file now.
pub fn roam_node_at(rel: &str, pos: usize) -> Option<RoamNode> {
    let (text, mtime) = read_note(rel).ok()?;
    roamfile::node_at(&text, dialect_of(rel), rel, pos, mtime)
}

/// A note's text and mtime (s): NotFound when it is not there (or not a regular file inside notes), TooBig past
/// TEXT_MAX.
fn read_note(rel: &str) -> Result<(String, i64), RoamErr> {
    let abs = roam_abs_of(rel).ok_or(RoamErr::NotFound)?;
    let m = std::fs::symlink_metadata(&abs).ok().filter(|m| m.file_type().is_file()).ok_or(RoamErr::NotFound)?;
    if m.len() as usize > TEXT_MAX {
        return Err(RoamErr::TooBig);
    }
    let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    let bytes = read_file_max(&abs, TEXT_MAX).ok_or(RoamErr::NotFound)?;
    Ok((String::from_utf8_lossy(&bytes).into_owned(), mtime))
}

/// The node a title link names: the newest whose title is `name`, else whose alias is, else the same with white
/// space folded, else the node whose id it is (md-roam's order).
pub fn roam_resolve_title(name: &str) -> Option<RoamNode> {
    roamindex::ix_resolve_title(name)
}

/// One per title and alias, ranked by i18n_name_match, ties newest file first; an EMPTY (blank) query lists every
/// candidate, newest file first (never nothing). With `pages`, the named pages after the nodes.
pub fn roam_candidates(query: &str, pages: bool) -> Vec<RoamCandidate> {
    roamindex::ix_candidates(query, pages)
}

/// The nodes (one per link, sorted by the source's title, with previews) and pages that link to node `id`.
pub fn roam_backlinks(id: &str) -> Vec<Backlink> {
    roamindex::ix_backlinks(id, true)
}

/// The nodes with a web link to one of node `id`'s refs.
pub fn roam_reflinks(id: &str) -> Vec<Backlink> {
    roamindex::ix_reflinks(id)
}

/// The nodes that link to notebook `nb`'s page `pid`.
pub fn roam_page_backlinks(nb: &str, pid: u32) -> Vec<RoamNode> {
    roamindex::ix_page_backlinks(nb, pid)
}

/// Every TODO heading of the indexed `.org` files, by file then position.
pub fn roam_todos() -> Vec<RoamTodo> {
    roamindex::ix_todos()
}

/// The notes the index holds, with their modification times (s), newest first.
pub fn roam_files() -> Vec<(String, i64)> {
    roamindex::ix_files()
}

/// The nodes and their links for the Graph. Reads the cache file first if this thread never loaded it (one file);
/// never steps. The Graph's forked layout child inherits the state and calls it through libindex_graph as the
/// parent does (2.6).
pub fn roam_graph() -> RoamGraph {
    roamindex::ix_graph()
}

/// A new node's id: an uppercase UUID version 4, as org-id makes them (`F1E2D3C4-B5A6-4978-8695-A4B3C2D1E0F9`).
pub fn roam_new_id() -> String {
    roamid::new_id()
}

/// A title as a file name's slug: org-roam-node-slugify (DESIGN 2.9).
pub fn roam_slug(title: &str) -> String {
    roamid::slug(title)
}

/// Whether notes is a real folder (never a link).
fn notes_ok() -> bool {
    std::fs::symlink_metadata(roam_dir()).is_ok_and(|m| m.file_type().is_dir())
}

/// A new node's file made at the top of notes with O_EXCL, named `%Y%m%d%H%M%S-<slug>.<org|md>` in local time (on
/// a clash the time moves on a second, up to 10 tries), its template's text written (DESIGN 2.9) and indexed; the
/// caret where typing starts. Daily: the daily note of the date the title gives (`YYYY-MM-DD`; none: today), made
/// with its head (Exists when there is one).
pub fn roam_create(n: &NewNode) -> Result<Created, RoamErr> {
    if roam_dir_ensure().is_err() {
        return Err(RoamErr::NoFolder);
    }
    let t0 = sys_wall_clock();
    if n.template == Template::Daily {
        let ymd = ymd_of_title(n.title.trim()).unwrap_or_else(|| {
            let tm = local_tm(t0);
            (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday)
        });
        return daily("daily", ymd, true, true);
    }
    let id = roamid::new_id();
    // (the template checked first: a title that cannot be made is BadName whatever the time)
    roamfile::template(n, &id, &roamid::ymd_of(t0))?;
    let (path, rel, text, t) = roamid::create_timed(t0, |t| {
        let (text, _, title, ext) = roamfile::template(n, &id, &roamid::ymd_of(t))?;
        Ok((roamid::stamp_name(t, &roamid::slug(&title), ext), text))
    })?;
    let caret = roamfile::template(n, &id, &roamid::ymd_of(t))?.1;
    roam_note_saved(&rel, &text);
    Ok(Created { path, rel, id, text, caret })
}

/// The header a new note opened by name starts with (Grimacs's C-x C-f in Notes, #550): a node's template text for
/// `title` (`.org`'s, or Markdown's front matter when `md`), with a new id and today's date, and where typing starts.
/// None for a title the template refuses.
pub fn roam_new_file_text(title: &str, md: bool) -> Option<(String, usize)> {
    let n = NewNode { title: title.to_string(), template: if md { Template::Markdown } else { Template::Default }, ..Default::default() };
    let id = roamid::new_id();
    roamfile::template(&n, &id, &roamid::ymd_of(sys_wall_clock())).ok().map(|(text, caret, _, _)| (text, caret))
}

/// `YYYY-MM-DD` read as a date.
fn ymd_of_title(s: &str) -> Option<(i32, i32, i32)> {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i32> { s.get(r).filter(|x| x.bytes().all(|c| c.is_ascii_digit()))?.parse().ok() };
    Some((num(0..4)?, num(5..7)?, num(8..10)?))
}

/// The daily note of a date, `daily/YYYY-MM-DD.org`: the file's text (the caret at its end) when it is there; else
/// made with the daily head when `create` (the folder made first, never through a link), else NotFound.
pub fn roam_daily(ymd: (i32, i32, i32), create: bool) -> Result<Created, RoamErr> {
    daily("daily", ymd, create, false)
}

/// roam_daily in another folder of Notes (Grimacs's org-roam-dailies-directory, checked by roam_rel_ok; nested
/// folders made by roam_mkdirs).
pub fn roam_daily_in(dir: &str, ymd: (i32, i32, i32), create: bool) -> Result<Created, RoamErr> {
    daily(dir, ymd, create, false)
}

fn daily(dir: &str, ymd: (i32, i32, i32), create: bool, must_be_new: bool) -> Result<Created, RoamErr> {
    let (y, m, d) = ymd;
    if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(RoamErr::BadName);
    }
    if !roam_rel_ok(dir, false) {
        return Err(RoamErr::BadName);
    }
    // (Notes made for a daily that is to be made; a look for one makes nothing)
    if if create { roam_dir_ensure().is_err() } else { !notes_ok() } {
        return Err(RoamErr::NoFolder);
    }
    let date = format!("{y:04}-{m:02}-{d:02}");
    let rel = format!("{dir}/{date}.org");
    match read_note(&rel) {
        Ok((text, _)) => {
            if must_be_new {
                return Err(RoamErr::Exists);
            }
            let id = roamfile::parse(&rel, &text, Dialect::Org, 0).nodes.into_iter().find(|n| n.level == 0).map(|n| n.id).unwrap_or_default();
            let path = roam_abs_of(&rel).ok_or(RoamErr::NotFound)?;
            let caret = text.len();
            return Ok(Created { path, rel, id, text, caret });
        }
        Err(RoamErr::TooBig) => return Err(RoamErr::TooBig),
        Err(_) => {}
    }
    if !create {
        return Err(RoamErr::NotFound);
    }
    if dir.contains('/') && roam_mkdirs(dir).is_err() {
        return Err(RoamErr::NoFolder);
    }
    let dir_abs = format!("{}/{dir}", roam_dir());
    match std::fs::symlink_metadata(&dir_abs) {
        Ok(md) if md.file_type().is_dir() => {}
        Ok(_) => return Err(RoamErr::NoFolder),
        Err(_) => match std::fs::create_dir(&dir_abs) {
            Ok(()) => {}
            Err(e) if e.raw_os_error() == Some(libc::ENOSPC) => return Err(RoamErr::Full),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(RoamErr::NoFolder),
        },
    }
    let id = roamid::new_id();
    let (text, caret, _, _) = roamfile::template(&NewNode { template: Template::Daily, ..Default::default() }, &id, &date)?;
    match roamid::write_new(&rel, &text) {
        Ok(path) => {
            roam_note_saved(&rel, &text);
            Ok(Created { path, rel, id, text, caret })
        }
        // (made a moment ago by someone else: that one)
        Err(RoamErr::Exists) if !must_be_new => daily(dir, ymd, false, false),
        Err(e) => Err(e),
    }
}

/// The edits that give the node at `at` an id (org-id-get-create: the heading's drawer, or the file's before the
/// first heading; md: the front matter's `id:`), and the id. No edits when it has one.
pub fn roam_ensure_id(text: &str, d: Dialect, at: usize) -> (Vec<TextEdit>, String) {
    roamfile::ensure_id(text, d, at)
}

/// The node at `at`'s aliases, tags or refs.
pub fn roam_values(text: &str, d: Dialect, at: usize, key: RoamKey) -> Vec<String> {
    roamfile::values(text, d, at, key)
}

/// The edits that add `value` to the node at `at`'s aliases, tags or refs (prepended; a drawer made first).
pub fn roam_add_value(text: &str, d: Dialect, at: usize, key: RoamKey, value: &str) -> Vec<TextEdit> {
    roamfile::add_value(text, d, at, key, value)
}

/// The edits that take `value` from the node at `at`'s aliases, tags or refs.
pub fn roam_remove_value(text: &str, d: Dialect, at: usize, key: RoamKey, value: &str) -> Vec<TextEdit> {
    roamfile::remove_value(text, d, at, key, value)
}

/// The edits that move the heading at `at` to its next TODO keyword (the file's `#+TODO:` sequences honoured).
pub fn roam_todo_cycle(text: &str, d: Dialect, at: usize) -> Vec<TextEdit> {
    roamfile::todo_cycle(text, d, at)
}

/// The *org-roam* buffer's text for node `id`: its title, then Backlinks:, Reflinks: and Pages:.
pub fn roam_backlinks_text(id: &str) -> Option<String> {
    roamindex::ix_backlinks_text(id)
}

/// What the runner's `roam.*` checks read (docs/SIM.md).
pub fn roam_probe(key: &str, out: &mut String, cap: usize) -> i32 {
    roamindex::ix_probe(key, out, cap)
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

    /// Grimacs's init folder on a reader (docs/GRIMACS.md 2.12): config_abs_of and config_autosave_of take a plain
    /// `.el` name only, in a `grimacs` folder that is a real one (or not there yet), the file a regular one (or not
    /// there yet), never a link; config_dir_ensure makes the folder and refuses a file or a link in its place.
    #[test]
    fn the_init_folder_takes_plain_el_names_only() {
        let r = root("config");
        let dir = r.join("grimacs");
        assert_eq!(config_abs_of("init.el"), Some(format!("{}/init.el", dir.display())));
        assert_eq!(config_autosave_of("init.el"), Some(format!("{}/#init.el#", dir.display())));
        let long = format!("{}.el", "k".repeat(62));
        for bad in ["", ".el", "init", "init.txt", ".init.el", "#init.el#", "a/init.el", "../init.el", "a\\b.el", "a:b.el", "a\tb.el", long.as_str()] {
            assert_eq!(config_abs_of(bad), None, "{bad}");
            assert_eq!(config_autosave_of(bad), None, "{bad}");
        }
        assert!(config_abs_of(&format!("{}.el", "k".repeat(61))).is_some());
        // the folder: made by config_dir_ensure; a file in its place refused
        assert_eq!(config_dir_ensure(), Ok(()));
        assert!(dir.is_dir());
        std::fs::write(dir.join("keys.el"), "x").unwrap();
        assert!(config_abs_of("keys.el").is_some());
        // a link, as the file or as the folder, refused
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/hosts", dir.join("hosts.el")).unwrap();
            assert_eq!(config_abs_of("hosts.el"), None);
            std::fs::create_dir(dir.join("sub.el")).unwrap();
            assert_eq!(config_abs_of("sub.el"), None);
            std::fs::remove_dir_all(&dir).unwrap();
            std::os::unix::fs::symlink(r.join("notes"), &dir).unwrap();
            assert_eq!(config_abs_of("init.el"), None);
            assert_eq!(config_dir_ensure(), Err(()));
            std::fs::remove_file(&dir).unwrap();
        }
        std::fs::write(&dir, "a file").unwrap();
        assert_eq!(config_abs_of("init.el"), None);
        assert_eq!(config_dir_ensure(), Err(()));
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

    /// #565: on a computer the run's notes are the init file's org-roam-directory (a link to the folder followed:
    /// a Dropbox folder linked from home), else org-roam's own ~/org-roam; never home itself, a folder outside home,
    /// Grimoire's data folder, one in it (but its own Notes) or one holding it. Settled once: a change waits for the
    /// next run. The index keeps a cache per folder, and a cloud placeholder is skipped, never read.
    #[test]
    fn a_computers_notes_are_the_init_files_org_roam_directory() {
        struct Cloudy {
            home: String,
        }
        impl crate::gfile::FileReach for Cloudy {
            fn home(&self) -> &str {
                &self.home
            }
            fn online_only(&self, real: &str) -> bool {
                real.ends_with("/c.org")
            }
        }
        let home = crate::gfile::tests::scratch("roam-dir-565");
        let data = format!("{home}/grimoire");
        assert_eq!(store_init(&data), 0);
        std::fs::create_dir_all(format!("{data}/notes")).unwrap();
        let cloud = format!("{home}/Library/Cloud/notes");
        std::fs::create_dir_all(&cloud).unwrap();
        std::os::unix::fs::symlink(&cloud, format!("{home}/notes")).unwrap();
        let note = |n: &str, t: &str| std::fs::write(format!("{cloud}/{n}"), t).unwrap();
        note("a.org", ":PROPERTIES:\n:ID: ID-A\n:END:\n#+title: Alpha\n\nSee [[id:ID-B][Beta]].\n");
        note("b.org", ":PROPERTIES:\n:ID: ID-B\n:END:\n#+title: Beta\n");
        note("c.org", ":PROPERTIES:\n:ID: ID-C\n:END:\n#+title: Gamma\n");
        let init = format!("{home}/.grimacs.d/init.el");
        std::fs::create_dir_all(format!("{home}/.grimacs.d")).unwrap();
        std::fs::write(&init, "(setq org-roam-directory \"~/notes\")\n").unwrap();
        let reach: &'static Cloudy = Box::leak(Box::new(Cloudy { home: home.clone() }));
        crate::light::test_files_reach(Some(Some(reach)));
        test_roam_dir_unsettle();
        assert_eq!((roam_dir(), roam_dir_chosen()), (cloud.clone(), Some(cloud.clone())));
        assert_eq!(roam_dir_own(), format!("{data}/notes"));
        assert!(roam_sync_now(10_000));
        assert_eq!((roam_title_of("ID-A").as_deref(), roam_title_of("ID-B").as_deref()), (Some("Alpha"), Some("Beta")));
        assert_eq!(roam_title_of("ID-C"), None);
        assert!(roam_skipped().contains(&(RoamSkip::OnlineOnly, "c.org".to_string())), "{:?}", roam_skipped());
        let g = roam_graph();
        assert!(["ID-A", "ID-B"].iter().all(|id| g.nodes.iter().any(|(n, _)| n == id)), "{:?}", g.nodes);
        // (its own cache, beside Notes' one)
        assert!(roam_flush());
        let caches: Vec<String> = std::fs::read_dir(&data)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.starts_with("roam-index"))
            .collect();
        assert!(caches.len() == 1 && caches[0].starts_with("roam-index-") && caches[0].ends_with(".ini"), "{caches:?}");
        // A change in the init file waits for the next run; there, a folder that is not there leaves Notes.
        std::fs::write(&init, "(setq org-roam-directory \"~/elsewhere\")\n").unwrap();
        assert_eq!(roam_dir(), cloud);
        test_roam_dir_unsettle();
        assert_eq!((roam_dir(), roam_dir_chosen()), (format!("{data}/notes"), None));
        // org-roam's own default when the init file names none, and Notes when that is not there either
        std::fs::write(&init, "(setq org-startup-indented nil)\n").unwrap();
        std::fs::create_dir(format!("{home}/org-roam")).unwrap();
        test_roam_dir_unsettle();
        assert_eq!(roam_dir(), format!("{home}/org-roam"));
        std::fs::remove_dir(format!("{home}/org-roam")).unwrap();
        test_roam_dir_unsettle();
        assert_eq!(roam_dir(), format!("{data}/notes"));
        // the folders org-roam-directory may not name
        std::fs::write(format!("{home}/a.txt"), "x").unwrap();
        std::fs::create_dir_all(format!("{data}/notebooks")).unwrap();
        for typed in ["~", "~/", "/", "/tmp", "~/missing", "~/a.txt", "~/grimoire", "~/grimoire/notebooks", "~/Library/..", "~bob/notes"] {
            assert_eq!(roam_dir_of(typed, reach), Err(()), "{typed}");
        }
        assert_eq!(roam_dir_of("~/grimoire/notes", reach), Ok(format!("{data}/notes")));
        assert_eq!(roam_dir_of("Library/Cloud/notes", reach), Ok(cloud.clone()));
        crate::light::test_files_reach(None);
        test_roam_dir_unsettle();
        let _ = std::fs::remove_dir_all(&home);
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
        w("b.org", "# a comment\n:properties:\n:id: BBB-2\n:END:\n#+TITLE: Standing waves\n");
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
        // (a Markdown node is one; a title before the drawer, a hidden name and the empty or other-case id are not;
        // posts/ is read by the index's steps, not by the first look at the top of notes)
        assert_eq!(roam_title_of("EEE-5").as_deref(), Some("Md"));
        for id in ["DDD-4", "FFF-6", "GGG-7", "", "aaa-1"] {
            assert_eq!(roam_node(id), None, "{id}");
        }
        assert_eq!(roam_resolve_title("Standing waves").map(|n| n.id).as_deref(), Some("BBB-2"));
        assert_eq!(roam_resolve_title("standing waves"), None);
        assert_eq!(roam_node_at("b.org", 40).map(|n| n.id).as_deref(), Some("BBB-2"));
        assert_eq!(roam_node_at("noid.org", 0), None);
        assert_eq!(roam_node_at("posts/deep.org", 0).map(|n| n.id).as_deref(), Some("GGG-7"));
        let files: Vec<String> = roam_files().into_iter().map(|f| f.0).collect();
        let mut sorted = files.clone();
        sorted.sort();
        assert_eq!(sorted, ["20261201120000-waves.org", "b.org", "late.org", "noid.org", "note.md", "notitle.org"]);
        while roam_step() {}
        assert!(roam_complete());
        assert_eq!(roam_node("GGG-7").map(|n| n.title).as_deref(), Some("posts/deep"));
        assert_eq!(roam_skipped(), [(RoamSkip::Name, ".hidden.org".to_string())]);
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

    /// A title too long for a file name makes a note whose name is cut so that a save (`<name>.tmp`) and the
    /// auto-save file (`#<name>#.tmp`) still fit in 255 bytes; the title is kept whole in the note.
    #[test]
    fn a_long_title_makes_a_name_every_save_can_write() {
        let r = root("longtitle");
        for title in ["x".repeat(300), "x".repeat(236), "\u{8a9e}".repeat(80), format!("{}\u{e9}", "a".repeat(229))] {
            let c = roam_create(&NewNode { title: title.clone(), ..Default::default() }).unwrap();
            let name = c.rel.rsplit('/').next().unwrap();
            assert!(name.len() <= ROAM_NOTE_NAME_MAX && name.ends_with(".org") && !name.contains("_.org"), "{name}");
            assert!(c.text.contains(&format!("#+title: {title}\n")));
            assert_eq!(crate::util::write_file_atomic(&c.path, c.text.as_bytes()), 0, "{name}");
            let auto = roam_autosave_of(&c.rel).unwrap();
            assert_eq!(crate::util::write_file_atomic(&auto, b"x"), 0, "{name}");
        }
        // a name longer than that is never made, and is not one a save can write
        assert_eq!(roamid::write_new(&format!("{}.org", "y".repeat(250)), "a"), Err(RoamErr::BadName));
        assert!(!roam_name_saves(&format!("d/{}.org", "y".repeat(246))) && roam_name_saves(&format!("d/{}.org", "y".repeat(245))));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_new_node_is_refused_what_cannot_be_made() {
        let r = root("refused");
        assert_eq!(roam_create(&NewNode { title: "  ".into(), ..Default::default() }), Err(RoamErr::BadName));
        assert_eq!(roam_create(&NewNode { title: "a\nb".into(), ..Default::default() }), Err(RoamErr::BadName));
        assert_eq!(roam_create(&NewNode { title: "M".into(), template: Template::ChordChart, ..Default::default() }), Err(RoamErr::BadName));
        // (Notes made again when it is gone; a file in its place is never replaced)
        std::fs::remove_dir(r.join("notes")).unwrap();
        assert!(roam_create(&NewNode { title: "Waves".into(), ..Default::default() }).is_ok());
        std::fs::remove_dir_all(r.join("notes")).unwrap();
        std::fs::write(r.join("notes"), b"x").unwrap();
        assert_eq!(roam_create(&NewNode { title: "Waves".into(), ..Default::default() }), Err(RoamErr::NoFolder));
        assert_eq!(roam_daily((2026, 12, 12), true), Err(RoamErr::NoFolder));
        assert_eq!(std::fs::read(r.join("notes")).unwrap(), b"x");
        let _ = std::fs::remove_dir_all(&r);
    }

    /// Notes made when it is missing (store_init makes none); never in place of a file or a link.
    #[test]
    fn the_notes_folder_is_made_when_missing() {
        let r = std::env::temp_dir().join(format!("grimoire-roam-ensure-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        assert_eq!(store_init(r.to_str().unwrap()), 0);
        let notes = r.join("notes");
        assert!(!notes.exists(), "store_init makes no notes folder");
        assert_eq!(roam_dir_ensure(), Ok(()));
        assert!(notes.is_dir());
        assert_eq!(roam_dir_ensure(), Ok(()));
        std::fs::remove_dir(&notes).unwrap();
        std::fs::write(&notes, b"keep").unwrap();
        assert_eq!(roam_dir_ensure(), Err(()));
        assert_eq!(std::fs::read(&notes).unwrap(), b"keep");
        std::fs::remove_file(&notes).unwrap();
        #[cfg(unix)]
        {
            std::fs::create_dir(r.join("elsewhere")).unwrap();
            std::os::unix::fs::symlink(r.join("elsewhere"), &notes).unwrap();
            assert_eq!(roam_dir_ensure(), Err(()));
            assert!(std::fs::symlink_metadata(&notes).unwrap().file_type().is_symlink());
        }
        let _ = std::fs::remove_dir_all(&r);
    }

    /// A note in folders not made yet: its path and how many are missing; the folders made one at a time, never
    /// through a link or a file, at most 8 levels.
    #[test]
    fn a_note_in_new_folders_is_planned_and_its_folders_made() {
        let r = root("planned");
        let notes = r.join("notes");
        let n = notes.to_str().unwrap().to_string();
        assert_eq!(roam_abs_planned("x.org"), Some((format!("{n}/x.org"), 0)));
        assert_eq!(roam_abs_planned("ideas/2026/x.org"), Some((format!("{n}/ideas/2026/x.org"), 2)));
        for bad in ["ideas/x.txt", "../x.org", ".a/x.org", "a/#b/x.org", "/x.org", "a/b/c/d/e/f/g/h/x.org"] {
            assert_eq!(roam_abs_planned(bad), None, "{bad}");
        }
        std::fs::write(notes.join("ideas"), b"").unwrap();
        assert_eq!(roam_abs_planned("ideas/2026/x.org"), None, "a file on the way");
        assert_eq!(roam_mkdirs("ideas/2026"), Err(()));
        std::fs::remove_file(notes.join("ideas")).unwrap();
        assert_eq!(roam_mkdirs("ideas/2026"), Ok(()));
        assert!(notes.join("ideas/2026").is_dir());
        assert_eq!(roam_abs_planned("ideas/2026/x.org"), Some((format!("{n}/ideas/2026/x.org"), 0)));
        assert_eq!(roam_abs_of("ideas/2026/x.org"), Some(format!("{n}/ideas/2026/x.org")));
        assert_eq!(roam_mkdirs("ideas/2026"), Ok(()), "made already");
        assert_eq!(roam_mkdirs("a/b/c/d/e/f/g/h"), Ok(()), "eight levels");
        assert_eq!(roam_mkdirs("b/c/d/e/f/g/h/i/j"), Err(()), "nine levels");
        assert!(!notes.join("b").exists());
        for bad in ["", "../out", "a/../b", ".hidden", "a\\b"] {
            assert_eq!(roam_mkdirs(bad), Err(()), "{bad}");
        }
        #[cfg(unix)]
        {
            let out = r.join("out");
            std::fs::create_dir(&out).unwrap();
            std::os::unix::fs::symlink(&out, notes.join("link")).unwrap();
            assert_eq!(roam_abs_planned("link/new/x.org"), None);
            assert_eq!(roam_mkdirs("link/new"), Err(()));
            assert!(!out.join("new").exists());
        }
        // (no notes folder: nothing planned, nothing made)
        std::fs::remove_dir_all(&notes).unwrap();
        assert_eq!(roam_abs_planned("x.org"), None);
        assert_eq!(roam_mkdirs("a"), Err(()));
        assert!(!notes.exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    /// The dailies in a folder of Notes named by Grimacs's org-roam-dailies-directory: nested folders made, the
    /// same note found again, a folder leaving Notes refused.
    #[test]
    fn a_daily_goes_in_the_folder_named_for_it() {
        let r = root("dailies-dir");
        let c = roam_daily_in("journal/2026", (2026, 12, 15), true).unwrap();
        assert_eq!(c.rel, "journal/2026/2026-12-15.org");
        assert!(r.join("notes/journal/2026/2026-12-15.org").is_file());
        assert_eq!(roam_daily_in("journal/2026", (2026, 12, 15), false).map(|c| c.rel), Ok("journal/2026/2026-12-15.org".into()));
        assert_eq!(roam_daily_in("journal/2026", (2026, 12, 16), false).map(|c| c.rel), Err(RoamErr::NotFound));
        for bad in ["../x", "/abs", "", "a//b"] {
            assert_eq!(roam_daily_in(bad, (2026, 12, 15), true).map(|c| c.rel), Err(RoamErr::BadName), "{bad}");
        }
        assert!(!r.join("x").exists());
        assert_eq!(roam_daily((2026, 12, 15), true).map(|c| c.rel), Ok("daily/2026-12-15.org".into()));
        let _ = std::fs::remove_dir_all(&r);
    }

    /// A cache bigger than a step's part (#606): written a part a step and begun again when a note changes under
    /// the write, the file then what memory holds; read back a part a step, each step's part at most 64 KiB, to the
    /// same state a query's whole load gives.
    #[test]
    fn a_big_cache_is_written_and_read_a_part_a_step() {
        let r = root("parts");
        let notes = r.join("notes");
        for k in 0..1200 {
            let links: String = (0..4).map(|j| format!("[[id:P{}][to {}]] ", (k * 7 + j) % 1200, j)).collect();
            std::fs::write(notes.join(format!("n{k:03}.org")), format!(":PROPERTIES:\n:ID: P{k}\n:END:\n#+title: Note number {k}\n\n{links}\n* A heading\n:PROPERTIES:\n:ID: P{k}-h\n:END:\n")).unwrap();
        }
        let cache = r.join("roam-index.ini");
        // the pass, then the write's parts (the last one's step answers false); a note saved under the write begins
        // it again
        let mut kinds = Vec::new();
        let mut saved = false;
        while roam_step() {
            let k = crate::roamindex::roamindex_step_kind();
            if k == "write" && !saved {
                roam_note_saved("n000.org", ":PROPERTIES:\n:ID: P0\n:END:\n#+title: Zero, saved under the write\n");
                saved = true;
            }
            kinds.push(k);
        }
        assert!(saved, "{kinds:?}");
        let writes = kinds.iter().filter(|k| **k == "write").count() + 1;
        let (files, books) = crate::roamindex::roamindex_snapshot();
        let text = crate::roamindex::roamindex_text(&files, &books);
        assert!(text.len() > 3 * 64 * 1024, "{}", text.len());
        assert!(writes > text.len() / (64 * 1024) + 1, "{writes} parts for {} bytes, one of them before the save", text.len());
        assert_eq!(std::fs::read(&cache).unwrap(), text.as_bytes(), "the file is what memory holds, the save in it");
        assert!(!r.join("roam-index.ini.tmp").exists());
        // read again a part a step: each step's part at most 64 KiB, the same state at its end
        crate::roamindex::roamindex_forget();
        let before = crate::roamindex::roamindex_reads();
        let mut loads = 0;
        loop {
            roam_step();
            if crate::roamindex::roamindex_step_kind() != "load" {
                break;
            }
            loads += 1;
        }
        assert_eq!(crate::roamindex::roamindex_reads() - before, 1, "the cache, and no note");
        assert!(loads > text.len() / (64 * 1024), "{loads} parts for {} bytes", text.len());
        assert_eq!(crate::roamindex::roamindex_snapshot(), (files.clone(), books.clone()));
        assert!(roam_warm());
        assert_eq!(roam_title_of("P0").as_deref(), Some("Zero, saved under the write"));
        // a query's load reads it whole, the same
        crate::roamindex::roamindex_forget();
        assert_eq!(roam_title_of("P1199").as_deref(), Some("Note number 1199"));
        assert_eq!(crate::roamindex::roamindex_snapshot(), (files, books));
        let _ = std::fs::remove_dir_all(&r);
    }

    /// A note saved, and a notebook made with a link to a note, while a pass is under way, after any of its steps: both are in the
    /// index at the pass's end, though the folders may have been listed before they were there. (Issue #690.)
    #[test]
    fn what_is_made_during_a_pass_is_kept_by_it() {
        let note = |id: &str, t: &str| format!(":PROPERTIES:\n:ID: {id}\n:END:\n#+title: {t}\n");
        let mut steps = 0;
        for after in 0.. {
            let r = root("during");
            std::fs::create_dir_all(r.join("notes/deep")).unwrap();
            for (rel, id, t) in [("a.org", "A", "One"), ("deep/b.org", "B", "Two")] {
                std::fs::write(r.join("notes").join(rel), note(id, t)).unwrap();
            }
            crate::roamindex::roamindex_forget();
            roam_revalidate();
            let more = (0..after).all(|_| roam_step());
            std::fs::write(r.join("notes/deep/c.org"), note("C", "Three")).unwrap();
            roam_note_saved("deep/c.org", &note("C", "Three"));
            let mut nb = crate::store::NotebookInfo::default();
            assert_eq!(crate::store::store_create("A", "", crate::paper::PAPER_BLANK, &mut nb), 0);
            let (id, page) = (nb.id.as_str().to_string(), nb.page_ids[0]);
            std::fs::write(r.join(format!("notebooks/{id}/links.ini")), format!("link.{page}=00000001,id:C\n")).unwrap();
            roam_page_links_saved(&id, &[(page, "id:C".into())]);
            while roam_step() {}
            assert_eq!(["A", "B", "C"].map(|n| roam_title_of(n)), ["One", "Two", "Three"].map(|t| Some(t.to_string())), "after {after} steps");
            let (_, books) = crate::roamindex::roamindex_snapshot();
            assert_eq!(books.iter().map(|b| (b.nb.as_str(), &b.pages[..])).collect::<Vec<_>>(), [(id.as_str(), &[(page, "C".to_string())][..])], "after {after} steps");
            let _ = std::fs::remove_dir_all(&r);
            if !more {
                break;
            }
            steps = after;
        }
        assert!(steps >= 5, "the pass was over after {steps} steps");
    }

    /// A note written again in one step of the storage's clock, at one size: its file says the same both times, and
    /// the second is found. Once it has settled it is read once more, which finds nothing new, so the cache is not
    /// written for it; and the same for a note saved here (filestamp.rs, #660).
    #[test]
    fn a_note_written_again_in_the_same_second_is_found() {
        use crate::filestamp::tests_clock::Clock;
        let r = root("second");
        let note = |t: &str| format!(":PROPERTIES:\n:ID: N\n:END:\n#+title: {t}\n");
        let pass = || {
            roam_revalidate();
            let before = crate::roamindex::roamindex_reads();
            while roam_step() {}
            crate::roamindex::roamindex_reads() - before
        };
        let clock = Clock::in_steps(2);
        for t in ["One", "Two", "Six", "Ten"] {
            std::fs::write(r.join("notes/n.org"), note(t)).unwrap();
            assert_eq!(pass(), 1);
            assert_eq!(roam_title_of("N").as_deref(), Some(t));
        }
        roam_note_saved("n.org", &note("Ten"));
        assert!(roam_flush());
        let file = || std::fs::metadata(r.join("roam-index.ini")).unwrap().modified().unwrap();
        let (written, gen) = (file(), roam_generation());
        clock.set_later(5);
        assert_eq!([pass(), pass(), pass()], [1, 0, 0]);
        assert_eq!((file(), roam_generation()), (written, gen));
        // a restart: the cache as it was written knows the note was not settled, so it is read once more
        crate::roamindex::roamindex_forget();
        assert_eq!(roam_title_of("N").as_deref(), Some("Ten"));
        while roam_step() {}
        assert_eq!([pass(), pass()], [0, 0]);
        let _ = std::fs::remove_dir_all(&r);
    }

    /// The same of a notebook's links to notes: links.ini written again in one step of the storage's clock, at one size,
    /// with the time it has then or each with one old time.
    #[test]
    fn a_notebooks_links_to_notes_written_again_in_the_same_second_are_found() {
        use crate::filestamp::tests_clock::Clock;
        let r = root("second-book");
        let mut nb = crate::store::NotebookInfo::default();
        assert_eq!(crate::store::store_create("A", "", crate::paper::PAPER_BLANK, &mut nb), 0);
        let path = r.join(format!("notebooks/{}/links.ini", nb.id.as_str()));
        let _clock = Clock::in_steps(2);
        for time in Clock::times() {
            let (mut was, mut alike) = (0, 0);
            for k in 0..6 {
                std::fs::write(&path, format!("link.{}=00000001,id:N{k}\n", nb.page_ids[0])).unwrap();
                if let Some(t) = time {
                    std::fs::File::options().write(true).open(&path).unwrap().set_modified(t).unwrap();
                }
                let now = crate::backlinks::backlinks_stamp(nb.id.as_str());
                alike += (now == was) as i32;
                was = now;
                roam_revalidate();
                while roam_step() {}
                let (_, books) = crate::roamindex::roamindex_snapshot();
                assert_eq!(books.iter().map(|b| &b.pages[..]).collect::<Vec<_>>(), [&[(nb.page_ids[0], format!("N{k}"))][..]], "{time:?}");
            }
            assert!(alike >= 3, "the times moved on under the test: {alike} of 5 alike");
        }
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn an_empty_notes_folder_answers_nothing_and_writes_no_cache() {
        let r = root("empty");
        while roam_step() {}
        assert!(roam_sync_now(10) && roam_complete() && roam_flush());
        assert_eq!(roam_progress(), (0, 0));
        assert!(roam_skipped().is_empty() && roam_todos().is_empty() && roam_backlinks("X").is_empty());
        assert_eq!(roam_graph(), RoamGraph::default());
        assert_eq!(roam_daily((2026, 12, 12), false), Err(RoamErr::NotFound));
        let mut s = String::new();
        assert_eq!(roam_probe("complete", &mut s, 64), 0);
        assert_eq!(s, "1");
        assert_eq!(roam_probe("nope", &mut s, 64), -1);
        assert!(!r.join("roam-index.ini").exists());
        let _ = std::fs::remove_dir_all(&r);
    }
}
