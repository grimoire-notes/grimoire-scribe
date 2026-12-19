//! dread (Rust only, Grimacs, issue #524): a directory buffer on `C-x d` (and `M-x dread`), modelled on Emacs's
//! dired. It lists one folder of Grimoire's data folder, one entry a line in the fixed face (its mark, `d` for a
//! folder, its size, its date and its name), the entry at point shown inverse.
//!
//! - Keys: n, p, SPC, j, k, the arrows, C-n and C-p move; M-< and M-> go to the first and last entry; RET (also `f`
//!   and `e`) opens a note in Grimacs or goes into a folder (`..` up); `^` goes up; `g` lists again; `+` makes a
//!   folder; `R` renames or moves; `C` copies a file; `m` marks, `d` flags for deletion, `u` unmarks (each then moves
//!   on), DEL unmarks the entry above, `U` unmarks all; `x` moves the flagged to Grimoire's trash after a yes-or-no
//!   (Files' Trash lists them and puts them back); `q` goes back to
//!   the buffer dread came from. With entries marked `*`, R and C act on them (into a folder). A finger's tap opens
//!   what it lands on; a pen's tap moves point there.
//! - Where: the data folder (store_root) is `/`, and nothing above it is ever listed. Every path is walked component
//!   by component with symlink_metadata (no link is listed, entered, opened or written through; a folder on another
//!   device is not entered), and what the core's storage layer keeps to itself is never listed: dot-names, names that
//!   end in a dot or a space, sidecars (fsview's part_refused), Grimoire's own folders (notebooks, app...) and the
//!   data folder's own `.ini` files.
//! - Writes (a folder made, a rename or a move, a copy, a move to the trash) happen inside Notes only, on names
//!   Grimacs may hold (roam_rel_ok): a rename never replaces an entry (fsview's rename_noreplace), a copy never writes
//!   over one (O_EXCL), nothing is ever deleted (x goes through FsStorage::trash, as Files' Delete), and Notes itself
//!   is never renamed or trashed. Grimacs opens
//!   `.org` and `.md` notes in Notes only; anything else listed is looked at, and may be copied into Notes.

use crate::grimacs::{self as g, cur, echo, st, Ask, Buffer, Kind, Loc};
use crate::light;
use crate::grimacscmd as cmd;
use crate::grimacsmini::Cand;
use crate::prelude::*;
use crate::textedit::Sel;
use crate::textview::{Dialect, Did, TextDoc};
use std::os::unix::fs::MetadataExt;

/// The most entries one listing shows.
pub const DREAD_LIST_MAX: usize = 2000;
/// The largest file a copy takes.
const COPY_MAX: u64 = 64 << 20;
/// The deepest a path below the data folder may be, and its longest.
const DEPTH_MAX: usize = 12;
const PATH_MAX: usize = 1024;
/// The folders the `C-x d` prompt offers, and how deep it looks for them.
const DIRS_MAX: usize = 300;
const DIRS_DEPTH: usize = 3;

/// One listed entry: its name, whether it is a folder, its size and modification time, and its mark (` `, `*`
/// marked, `D` flagged for deletion).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DEntry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub mark: u8,
}

/// A dread buffer's state: its folder (relative to the data folder, "" for the data folder itself), its entries in
/// the order shown (`..` first below the top), and the entry at point. On a computer, a folder outside the data
/// folder has its real path in `real`, and `dir` holds it as shown (with `~`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Dread {
    pub dir: String,
    pub entries: Vec<DEntry>,
    pub sel: usize,
    pub real: Option<String>,
}

/// What a dread question asks for: the folder (`C-x d`), a new folder's name, where entries go (rename, copy), and
/// the yes-or-no before a delete; the entries' names in the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DreadAsk {
    Dir,
    Mkdir,
    Rename(Vec<String>),
    Copy(Vec<String>),
    Delete(Vec<String>),
}

// ---- paths ----

/// Whether one name may be in a path dread lists: not empty, `.` or `..`; no `/`, NUL or control character; none of
/// the names the storage layer refuses (fsview's part_refused); at the data folder's top (`top`), none of Grimoire's
/// own folders and none of its `.ini` files.
fn name_ok(n: &str, top: bool) -> bool {
    if n.is_empty() || n == "." || n == ".." || n.len() > 255 || n.chars().any(|c| c == '/' || c.is_control()) {
        return false;
    }
    if crate::fsview::part_refused(n.as_bytes()) {
        return false;
    }
    if top {
        let ini = n.len() >= 4 && n.as_bytes()[n.len() - 4..].eq_ignore_ascii_case(b".ini");
        if crate::fsview::fsview_own_refused(n.as_bytes()) || ini {
            return false;
        }
    }
    true
}

/// Whether `rel` (relative to the data folder, "" itself) is a path dread may list or act on: each name name_ok, at
/// most DEPTH_MAX of them and PATH_MAX bytes.
pub fn dread_rel_ok(rel: &str) -> bool {
    if rel.is_empty() {
        return true;
    }
    if rel.len() > PATH_MAX || rel.split('/').count() > DEPTH_MAX {
        return false;
    }
    rel.split('/').enumerate().all(|(i, n)| name_ok(n, i == 0))
}

/// `rel` inside Notes: what follows `notes/` ("" for Notes itself). None elsewhere.
fn in_notes(rel: &str) -> Option<&str> {
    if rel == "notes" {
        Some("")
    } else {
        rel.strip_prefix("notes/")
    }
}

/// Whether dread may write at `rel` (make it, rename or delete it, copy to it): inside Notes (never Notes itself), a
/// name Grimacs may hold (roam_rel_ok).
pub fn dread_write_ok(rel: &str) -> bool {
    in_notes(rel).is_some_and(|r| !r.is_empty() && crate::roam::roam_rel_ok(r, false)) && dread_rel_ok(rel)
}

/// What is at a path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum At {
    Dir,
    File,
    Nothing,
}

/// `rel` under the data folder `root`, walked: every folder on the way a real folder (never a link) on the data
/// folder's device; then what the last name is: a folder, a regular file, or nothing there. None for a link, any
/// other kind, or a walk that fails.
pub fn dread_walk(root: &str, rel: &str) -> Option<(String, At)> {
    if !dread_rel_ok(rel) {
        return None;
    }
    let top = std::fs::symlink_metadata(root).ok().filter(|m| m.file_type().is_dir())?;
    let mut p = root.trim_end_matches('/').to_string();
    if rel.is_empty() {
        return Some((p, At::Dir));
    }
    let names: Vec<&str> = rel.split('/').collect();
    for (i, n) in names.iter().enumerate() {
        p.push('/');
        p.push_str(n);
        let last = i + 1 == names.len();
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.file_type().is_dir() && m.dev() == top.dev() => {
                if last {
                    return Some((p, At::Dir));
                }
            }
            Ok(m) if last && m.file_type().is_file() => return Some((p, At::File)),
            Err(e) if last && e.kind() == std::io::ErrorKind::NotFound => return Some((p, At::Nothing)),
            _ => return None,
        }
    }
    None
}

/// `path` as typed (`/` the data folder; otherwise from `dir`), `.` and `..` folded: None when it climbs above the
/// data folder or names what dread_rel_ok refuses.
pub fn dread_resolve(dir: &str, path: &str) -> Option<String> {
    let path = path.trim();
    let mut parts: Vec<&str> = if path.starts_with('/') || dir.is_empty() { Vec::new() } else { dir.split('/').collect() };
    for n in path.split('/') {
        match n {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            n => parts.push(n),
        }
    }
    let rel = parts.join("/");
    dread_rel_ok(&rel).then_some(rel)
}

/// `name` in the folder `dir`.
fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// The folder a path is in ("" for one at the top).
fn parent(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(d, _)| d)
}

// ---- the listing ----

/// The folder `rel` of the data folder `root` listed: folders first, then files, each by name (case folded); `..`
/// first below the top; links, other kinds and the names dread keeps out left out; at most DREAD_LIST_MAX. None when
/// the folder cannot be walked or read.
pub fn dread_list(root: &str, rel: &str) -> Option<Vec<DEntry>> {
    let (abs, at) = dread_walk(root, rel)?;
    if at != At::Dir {
        return None;
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(&abs).ok()?.flatten() {
        let Ok(name) = e.file_name().into_string() else { continue };
        if !name_ok(&name, rel.is_empty()) {
            continue;
        }
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        let ft = m.file_type();
        if !ft.is_dir() && !ft.is_file() {
            continue;
        }
        out.push(DEntry { name, dir: ft.is_dir(), size: if ft.is_dir() { 0 } else { m.len() }, mtime: m.mtime(), mark: b' ' });
        if out.len() >= DREAD_LIST_MAX {
            break;
        }
    }
    sort_entries(&mut out);
    if !rel.is_empty() {
        out.insert(0, DEntry { name: "..".into(), dir: true, size: 0, mtime: 0, mark: b' ' });
    }
    Some(out)
}

/// Entries in dread's order: folders first, then files, each by name (case folded).
fn sort_entries(out: &mut [DEntry]) {
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())).then_with(|| a.name.cmp(&b.name)));
}

/// A size as `ls -h` writes it: bytes up to 1023, then one decimal under 10 and none after, with K, M or G.
pub fn dread_size(n: u64) -> String {
    if n < 1024 {
        return n.to_string();
    }
    let mut v = n as f64 / 1024.0;
    let mut unit = 'K';
    for u in ['M', 'G', 'T'] {
        if v < 1024.0 {
            break;
        }
        v /= 1024.0;
        unit = u;
    }
    if v < 10.0 {
        format!("{:.1}{unit}", (v * 10.0).ceil() / 10.0)
    } else {
        format!("{}{unit}", v.ceil() as u64)
    }
}

/// A date as `ls -l` writes it (its C locale's month names): the time within half a year of `now`, else the year.
pub fn dread_date(t: i64, now: i64) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let tm = local_tm(t);
    let mon = MONTHS[tm.tm_mon.clamp(0, 11) as usize];
    if (now - t).abs() < 182 * 86400 {
        format!("{mon} {:>2} {:02}:{:02}", tm.tm_mday, tm.tm_hour, tm.tm_min)
    } else {
        format!("{mon} {:>2}  {}", tm.tm_mday, tm.tm_year + 1900)
    }
}

/// One entry's line: its mark, `d` or `-`, its size, its date and its name (`/` after a folder's). With where its
/// name starts in the line.
pub fn dread_line(e: &DEntry, now: i64) -> (String, usize) {
    let size = if e.dir { "-".to_string() } else { dread_size(e.size) };
    let date = if e.name == ".." { " ".repeat(12) } else { dread_date(e.mtime, now) };
    let head = format!("{} {} {size:>6}  {date}  ", e.mark as char, if e.dir { 'd' } else { '-' });
    let at = head.len();
    (format!("{head}{}{}", e.name, if e.dir { "/" } else { "" }), at)
}

/// The listing's text: its folder's line (`  /notes:`; a computer folder's as shown, `  ~/Documents:`), then one
/// line an entry.
pub fn dread_text(d: &Dread, now: i64) -> String {
    let mut t = if d.real.is_some() { format!("  {}:", d.dir) } else { format!("  /{}:", d.dir) };
    for e in &d.entries {
        t.push('\n');
        t.push_str(&dread_line(e, now).0);
    }
    t
}

// ---- the buffer ----

/// The dread buffer's index, if there is one.
fn dread_buf(a: &mut App) -> Option<usize> {
    st(a).bufs.iter().position(|b| b.kind == Kind::Dread)
}

/// The dread buffer in front, its state.
fn here(a: &mut App) -> Option<&mut Dread> {
    let b = cur(a);
    if b.kind != Kind::Dread {
        return None;
    }
    b.dread.as_deref_mut()
}

/// Where line `k` (from 0) of `text` starts.
fn line_start(text: &str, k: usize) -> usize {
    if k == 0 {
        return 0;
    }
    text.match_indices('\n').nth(k - 1).map_or(text.len(), |(i, _)| i + 1)
}

/// Point put on the entry selected in the buffer in front: its name selected (drawn inverse).
fn put_point(a: &mut App) {
    point_of(cur(a));
}

/// Point put on buffer b's entry selected.
fn point_of(b: &mut Buffer) {
    let Some(d) = b.dread.as_deref() else { return };
    let Some(e) = d.entries.get(d.sel) else {
        b.doc.buf.set_caret(0, false);
        return;
    };
    let text = b.doc.buf.text();
    let ls = line_start(text, d.sel + 1);
    let le = text[ls..].find('\n').map_or(text.len(), |k| ls + k);
    let (_, at) = dread_line(e, 0);
    b.doc.buf.set_sel(Sel { anchor: (ls + at).min(le), caret: le, at_end: false });
}

/// Folder `rel` listed into the dread buffer (made, or the one there is filled again) and shown, point on the entry
/// named `at` when there is one. False, with the echo saying why, when it cannot be listed.
fn open_dir(a: &mut App, rel: &str, at: Option<&str>) -> bool {
    let Some(entries) = dread_list(&store_root(), rel) else {
        // TRANSLATORS: Grimacs's dread (its directory buffer, Emacs's dired) when a folder cannot be listed: %s is the
        // folder's path in Grimoire's data folder. One line of about 1200 px at 44 px.
        echo(a, &cformat!(tr("Can't list %s"), format!("/{rel}").as_str()));
        return false;
    };
    let sel = at.and_then(|n| entries.iter().position(|e| e.name == n)).unwrap_or(if rel.is_empty() || entries.len() < 2 { 0 } else { 1 });
    let d = Dread { dir: rel.to_string(), entries, sel, real: None };
    let name = if rel.is_empty() { "/".to_string() } else { format!("{}/", rel.rsplit('/').next().unwrap_or(rel)) };
    show_dread(a, d, name)
}

/// The folder `rel` of the notes listed (org-roam-dailies-find-directory): inside the data folder as dread lists it;
/// a notes folder chosen elsewhere through gfile where Grimoire reaches it.
pub(crate) fn dread_open_notes(a: &mut App, rel: &str) -> bool {
    let dir = format!("{}/{rel}", crate::roam::roam_dir().trim_end_matches('/'));
    if light::files_reach().is_some() {
        return open_real(a, &dir, None);
    }
    let root = format!("{}/", store_root().trim_end_matches('/'));
    match dir.strip_prefix(&root) {
        Some(r) => open_dir(a, r, None),
        None => {
            echo(a, &cformat!(tr("Can't list %s"), dir.as_str()));
            false
        }
    }
}

/// A listing put in the dread buffer (made, or the one there filled again) and shown.
fn show_dread(a: &mut App, d: Dread, name: String) -> bool {
    let text = dread_text(&d, sys_wall_clock());
    let back = cur(a).name.clone();
    let doc = TextDoc::new(&text, Dialect::Fixed, true);
    let was = st(a).cur;
    let i = match dread_buf(a) {
        Some(i) => {
            let b = &mut st(a).bufs[i];
            b.doc = doc;
            b.name = name;
            b.dread = Some(Box::new(d));
            // (q goes back to the buffer dread was opened from, not to a folder listed before)
            if was != i {
                b.back = back;
            }
            i
        }
        None => {
            st(a).bufs.push(Buffer { name, kind: Kind::Dread, doc, back, dread: Some(Box::new(d)), ..Default::default() });
            st(a).bufs.len() - 1
        }
    };
    point_of(&mut st(a).bufs[i]);
    cmd::show(a, i);
    if was == i {
        g::redraw(a);
    }
    true
}

// ---- folders of a computer (docs/GRIMACS.md 2.11) ----

/// The folder a dread buffer lists as a real path (inside the data folder, made canonical): the file prompts'
/// default folder. None for any other buffer.
pub(crate) fn dread_real_dir(b: &Buffer, r: &dyn crate::gfile::FileReach) -> Option<String> {
    let d = b.dread.as_deref().filter(|_| b.kind == Kind::Dread)?;
    if let Some(real) = &d.real {
        return Some(real.clone());
    }
    let root = crate::gfile::data_dir_real(r);
    Some(if d.dir.is_empty() { root } else { format!("{root}/{}", d.dir) })
}

/// A computer folder listed in dread (C-x d, RET on a folder in a file prompt or in dread): inside the data folder,
/// dread as it is over it; elsewhere its entries through gfile (dot names too, links to folders followed). False,
/// with the echo saying why, when it cannot be listed.
pub(crate) fn dread_open_real(a: &mut App, real: &str) -> bool {
    open_real(a, real, None)
}

/// A computer folder listed, point on the entry named `at` when there is one.
fn open_real(a: &mut App, real: &str, at: Option<&str>) -> bool {
    let Some(r) = light::files_reach() else { return false };
    let data = crate::gfile::data_dir_real(r);
    if let Some(rel) = crate::gfile::strip_folder(real, &data, r.fold_case()) {
        if !dread_rel_ok(rel) {
            echo(a, tr("dread stays inside Grimoire's data folder."));
            return false;
        }
        let rel = rel.to_string();
        return open_dir(a, &rel, at);
    }
    let shown = crate::gfile::abbreviate(real, r);
    let Some(list) = crate::gfile::list_long(real) else {
        echo(a, &cformat!(tr("Can't list %s"), shown.as_str()));
        return false;
    };
    let mut entries: Vec<DEntry> = list.into_iter().map(|e| DEntry { name: e.name, dir: e.dir, size: e.size, mtime: e.mtime, mark: b' ' }).collect();
    sort_entries(&mut entries);
    let top = r.split_root(real).is_some_and(|(_, rest)| rest.is_empty());
    if !top {
        entries.insert(0, DEntry { name: "..".into(), dir: true, size: 0, mtime: 0, mark: b' ' });
    }
    let sel = at.and_then(|n| entries.iter().position(|e| e.name == n)).unwrap_or(if top || entries.len() < 2 { 0 } else { 1 });
    let name = if top { shown.clone() } else { format!("{}/", real.rsplit('/').next().unwrap_or(real)) };
    show_dread(a, Dread { dir: shown, entries, sel, real: Some(real.to_string()) }, name)
}

/// C-x d's answer on a computer: a folder listed; a file's folder listed with point on it.
fn real_dir_answer(a: &mut App, text: &str, r: &'static dyn crate::gfile::FileReach) {
    let (_, dir) = cmd::prompt_dir(a, r);
    let lexical = match crate::gfile::expand(text, &dir, r) {
        Ok(l) => l,
        Err(crate::gfile::Refusal::OtherUser(u)) => {
            echo(a, &cformat!(tr("~%s: other users' folders are not opened."), u.as_str()));
            return;
        }
        Err(_) => {
            echo(a, &cformat!(tr("Can't list %s"), text));
            return;
        }
    };
    match crate::gfile::real_of(&lexical, r) {
        Some((real, 0)) if std::fs::metadata(&real).is_ok_and(|m| m.is_dir()) => {
            open_real(a, &real, None);
        }
        Some((real, 0)) => {
            let name = real.rsplit('/').next().unwrap_or("").to_string();
            open_real(a, crate::gfile::parent_of(&real), Some(&name));
        }
        _ => echo(a, &cformat!(tr("Can't list %s"), crate::gfile::abbreviate(&lexical, r).as_str())),
    }
}

/// The folders in folder `rel` dread would list, by the directory entries' own types (no stat for a file: a
/// folder of thousands of pictures costs one read). None when `rel` cannot be walked.
fn sub_dirs(root: &str, rel: &str) -> Option<Vec<String>> {
    let (abs, At::Dir) = dread_walk(root, rel)? else { return None };
    let mut out = Vec::new();
    for e in std::fs::read_dir(abs).ok()?.flatten() {
        if !e.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if let Ok(n) = e.file_name().into_string() {
            if name_ok(&n, rel.is_empty()) {
                out.push(n);
            }
        }
    }
    out.sort_by_key(|n| n.to_lowercase());
    Some(out)
}

/// The folders C-x d offers: Notes first, then the data folder and every folder below it dread lists, at most
/// DIRS_DEPTH deep and DIRS_MAX of them, each as `/path/`.
fn dir_cands(root: &str) -> Vec<String> {
    let mut out = vec!["/notes/".to_string(), "/".to_string()];
    let mut queue = vec![String::new()];
    'walk: while let Some(rel) = queue.pop() {
        let Some(list) = sub_dirs(root, &rel) else { continue };
        for name in &list {
            let r = join(&rel, name);
            let shown = format!("/{r}/");
            if !out.contains(&shown) {
                out.push(shown);
            }
            if r.split('/').count() < DIRS_DEPTH {
                queue.push(r);
            }
            if out.len() >= DIRS_MAX {
                break 'walk;
            }
        }
    }
    out[2..].sort();
    out
}

/// C-x d: "Dread (directory): " with the folder of the note visited offered, as Emacs offers default-directory
/// (Notes from any other buffer; the folder listed from dread's), and every folder below the data folder among the
/// rows, as vertico would.
pub(crate) fn dread_ask(a: &mut App) {
    if let Some(r) = crate::grimacsrun::far() {
        // (a computer: the path prompt, at the folder in front)
        cmd::open_path_mini(a, Ask::Dread(DreadAsk::Dir), tr("Dread (directory): "), r);
        return;
    }
    let cands = dir_cands(&store_root()).into_iter().enumerate().map(|(i, t)| Cand { text: t, note: String::new(), arg: i }).collect();
    let dir = match here(a) {
        Some(d) => format!("/{}/", d.dir).replace("//", "/"),
        None => {
            let b = cur(a);
            match b.rel().rsplit_once('/') {
                Some((f, _)) if b.kind == Kind::File && !f.is_empty() => format!("/notes/{f}/"),
                _ => "/notes/".into(),
            }
        }
    };
    // TRANSLATORS: Grimacs's C-x d prompt (dread, its directory buffer: Emacs's dired), a folder's path in Grimoire's
    // data folder, "/" standing for that folder. Keep "Dread" (its name). About 700 px at 44 px.
    cmd::open_mini(a, Ask::Dread(DreadAsk::Dir), tr("Dread (directory): "), &dir, cands, false);
}

/// Point moved by `n` entries (held at the first and the last).
fn step(a: &mut App, n: i64) {
    let Some(d) = here(a) else { return };
    let last = d.entries.len().saturating_sub(1) as i64;
    let to = (d.sel as i64 + n).clamp(0, last) as usize;
    if to == d.sel {
        return;
    }
    d.sel = to;
    put_point(a);
    g::after(a, Did::Moved);
}

/// The entry at point's mark set to `m` (its line's first column), the line drawn again.
fn set_mark(a: &mut App, m: u8) {
    let Some(d) = here(a) else { return };
    let k = d.sel;
    let Some(e) = d.entries.get_mut(k).filter(|e| e.name != "..") else { return };
    if e.mark == m {
        return;
    }
    e.mark = m;
    let buf = &mut cur(a).doc.buf;
    let ls = line_start(buf.text(), k + 1);
    buf.set_caret(ls, false);
    buf.set_caret(ls + 1, true);
    let mut s = [0u8; 4];
    buf.replace_selection((m as char).encode_utf8(&mut s));
    put_point(a);
    g::after(a, Did::Moved);
}

/// The names of the entries marked `m` (none but `..` ever is).
fn marked(d: &Dread, m: u8) -> Vec<String> {
    d.entries.iter().filter(|e| e.mark == m).map(|e| e.name.clone()).collect()
}

/// The names R and C act on: the marked ones, else the one at point (never `..`).
fn targets(d: &Dread) -> Vec<String> {
    let m = marked(d, b'*');
    if !m.is_empty() {
        return m;
    }
    d.entries.get(d.sel).filter(|e| e.name != "..").map(|e| vec![e.name.clone()]).unwrap_or_default()
}

/// RET: a folder entered (`..` up), a note in Notes opened in Grimacs; anything else said so.
fn open_entry(a: &mut App) {
    let Some(d) = here(a) else { return };
    let Some(e) = d.entries.get(d.sel).cloned() else { return };
    let dir = d.dir.clone();
    if e.name == ".." {
        up(a);
        return;
    }
    if let (Some(real), Some(r)) = (d.real.clone(), light::files_reach()) {
        let p = format!("{}/{}", real.trim_end_matches('/'), e.name);
        if e.dir {
            open_real(a, &p, None);
        } else {
            cmd::visit_path(a, &p, &real, r, cmd::Place::Keep);
        }
        return;
    }
    let rel = join(&dir, &e.name);
    if e.dir {
        open_dir(a, &rel, None);
        return;
    }
    match in_notes(&rel) {
        Some(r) if !r.is_empty() && crate::roam::roam_rel_ok(r, true) => {
            let r = r.to_string();
            cmd::visit(a, &r, cmd::Place::Keep);
        }
        // (an init file in the data folder's `grimacs` folder: visited as one, through config_abs_of)
        _ if rel.strip_prefix("grimacs/").is_some_and(|n| crate::roam::config_abs_of(n).is_some()) => {
            let n = rel["grimacs/".len()..].to_string();
            cmd::visit_config(a, &n, cmd::Place::Keep);
        }
        _ => echo(a, tr("Grimacs visits files in Notes only.")),
    }
}

/// `^`: the folder above, point on the one left.
fn up(a: &mut App) {
    let Some(d) = here(a) else { return };
    if let (Some(real), Some(r)) = (d.real.clone(), light::files_reach()) {
        if r.split_root(&real).is_none_or(|(_, rest)| rest.is_empty()) {
            return;
        }
        let name = real.rsplit('/').next().unwrap_or("").to_string();
        open_real(a, crate::gfile::parent_of(&real), Some(&name));
        return;
    }
    if d.dir.is_empty() {
        return;
    }
    let dir = d.dir.clone();
    let name = dir.rsplit('/').next().unwrap_or("").to_string();
    open_dir(a, parent(&dir), Some(&name));
}

/// `g`: the folder listed again, point kept on its entry, the marks kept on the names still there.
fn refresh(a: &mut App) {
    let Some(d) = here(a) else { return };
    let (dir, at, real) = (d.dir.clone(), d.entries.get(d.sel).map(|e| e.name.clone()), d.real.clone());
    let marks: Vec<(String, u8)> = d.entries.iter().filter(|e| e.mark != b' ').map(|e| (e.name.clone(), e.mark)).collect();
    let listed = match &real {
        Some(p) => open_real(a, p, at.as_deref()),
        None => open_dir(a, &dir, at.as_deref()),
    };
    if !listed || marks.is_empty() {
        return;
    }
    let Some(d) = here(a) else { return };
    for e in &mut d.entries {
        if let Some((_, m)) = marks.iter().find(|(n, _)| *n == e.name) {
            e.mark = *m;
        }
    }
    let text = dread_text(d, sys_wall_clock());
    cur(a).doc = TextDoc::new(&text, Dialect::Fixed, true);
    put_point(a);
    g::redraw(a);
}

/// Point's entry taken from the caret's line when another command moved the caret (C-s, C-f at a line's end, M-g
/// g...), so that RET, d, R and the rest act on the line the caret is on, as dired's do. The folder's line keeps the
/// entry there was.
fn follow_caret(a: &mut App) {
    let b = cur(a);
    let line = b.doc.buf.text()[..b.doc.buf.caret()].matches('\n').count();
    let Some(d) = b.dread.as_deref_mut() else { return };
    if line >= 1 && line <= d.entries.len() {
        d.sel = line - 1;
    }
}

/// A dread buffer's key with nothing pending (grimacs_key, before the keymap): true when dread took it.
pub(crate) fn dread_key(a: &mut App, ch: &str) -> bool {
    if here(a).is_none() {
        return false;
    }
    follow_caret(a);
    let page = (st(a).frame.body.h / (ui_text_size() * 1.45).max(1.0) as i32).max(1) as i64;
    match ch {
        "n" | "SPC" | "j" | "<down>" | "C-n" => step(a, 1),
        "p" | "k" | "<up>" | "C-p" => step(a, -1),
        "<next>" | "C-v" => step(a, page),
        "<prior>" | "M-v" => step(a, -page),
        "M-<" | "<home>" => step(a, i64::MIN / 2),
        "M->" | "<end>" => step(a, i64::MAX / 2),
        "RET" | "f" | "e" => open_entry(a),
        "^" => up(a),
        "g" => refresh(a),
        "q" => cmd::quit_window(a),
        "m" => {
            set_mark(a, b'*');
            step(a, 1);
        }
        "d" => {
            set_mark(a, b'D');
            step(a, 1);
        }
        "u" => {
            set_mark(a, b' ');
            step(a, 1);
        }
        "DEL" => {
            step(a, -1);
            set_mark(a, b' ');
        }
        "U" => {
            let n = here(a).map_or(0, |d| d.entries.len());
            let was = here(a).map_or(0, |d| d.sel);
            for k in 0..n {
                if let Some(d) = here(a) {
                    d.sel = k;
                }
                set_mark(a, b' ');
            }
            if let Some(d) = here(a) {
                d.sel = was;
            }
            put_point(a);
            g::after(a, Did::Moved);
        }
        // (a computer's folder outside the data folder: listed and visited; its writes are a later lane)
        "+" | "R" | "C" | "x" if here(a).is_some_and(|d| d.real.is_some()) => echo(a, tr("dread writes inside Notes only.")),
        "+" => {
            // TRANSLATORS: Grimacs's dread (Emacs's dired), the `+` prompt: a new folder's name, made in the folder
            // listed. About 600 px at 44 px.
            cmd::open_mini(a, Ask::Dread(DreadAsk::Mkdir), tr("Create directory: "), "", Vec::new(), false);
        }
        "R" | "C" => ask_where(a, ch == "R"),
        "x" => ask_delete(a),
        _ => return false,
    }
    true
}

/// R and C: where the entries go (the one at point's name offered; a folder for marked ones).
fn ask_where(a: &mut App, rename: bool) {
    let Some(d) = here(a) else { return };
    let t = targets(d);
    if t.is_empty() {
        return;
    }
    let initial = if t.len() == 1 { t[0].clone() } else { String::new() };
    let what = if t.len() == 1 { t[0].clone() } else { cformat!(ng_("%d file", "%d files", t.len() as i64), t.len() as i32) };
    let (ask, p) = if rename {
        // TRANSLATORS: Grimacs's dread (Emacs's dired), the R prompt: where the entry goes (%s its name, or "2 files").
        // About 900 px at 44 px.
        (DreadAsk::Rename(t), cformat!(tr("Rename %s to: "), what.as_str()))
    } else {
        // TRANSLATORS: Grimacs's dread, the C prompt: where a copy of the file goes (%s its name, or "2 files").
        // About 900 px at 44 px.
        (DreadAsk::Copy(t), cformat!(tr("Copy %s to: "), what.as_str()))
    };
    cmd::open_mini(a, Ask::Dread(ask), &p, &initial, Vec::new(), false);
}

/// x: the flagged entries moved to Grimoire's trash, after a yes-or-no.
fn ask_delete(a: &mut App) {
    let Some(d) = here(a) else { return };
    let names = marked(d, b'D');
    if names.is_empty() {
        // TRANSLATORS: Grimacs's dread (Emacs's dired), x with nothing flagged with d (Emacs's words). One line.
        echo(a, tr("(No deletions requested)"));
        return;
    }
    let (p, short) = if names.len() == 1 {
        (
            // TRANSLATORS: Grimacs's dread, x's question for one entry (%s its name): it goes to Grimoire's trash, from
            // where Files puts it back. Keep "(yes or no)" and the answers yes and no as they are. About 1200 px at 44 px.
            cformat!(tr("Move %s to the trash? (yes or no) "), names[0].as_str()),
            // TRANSLATORS: as "Move %s to the trash? (yes or no) ", asked when the init file sets use-short-answers:
            // keep "(y or n)" and the answers y and n as they are.
            cformat!(tr("Move %s to the trash? (y or n) "), names[0].as_str()),
        )
    } else {
        (
            // TRANSLATORS: as "Move %s to the trash? (yes or no) ", for %d entries.
            cformat!(ng_("Move %d file to the trash? (yes or no) ", "Move %d files to the trash? (yes or no) ", names.len() as i64), names.len() as i32),
            // TRANSLATORS: as "Move %s to the trash? (y or n) ", for %d entries.
            cformat!(ng_("Move %d file to the trash? (y or n) ", "Move %d files to the trash? (y or n) ", names.len() as i64), names.len() as i32),
        )
    };
    cmd::open_yes_or_no(a, Ask::Dread(DreadAsk::Delete(names)), &p, &short);
}

/// A dread question's answer (grimacscmd's answer).
pub(crate) fn dread_answer(a: &mut App, q: DreadAsk, text: &str) {
    if let (DreadAsk::Dir, Some(r)) = (&q, crate::grimacsrun::far()) {
        real_dir_answer(a, text, r);
        return;
    }
    if let DreadAsk::Dir = q {
        let t = if text.trim().is_empty() { "/notes/" } else { text };
        match dread_resolve("", t) {
            Some(rel) => {
                // (point on the note dread was asked from, when it is in that folder, as dired-jump would)
                let b = cur(a);
                let from = (b.kind == Kind::File && format!("notes/{}", b.rel()).rsplit_once('/').map(|(d, _)| d) == Some(rel.as_str()))
                    .then(|| cmd::base_name(b.rel()).to_string());
                open_dir(a, &rel, from.as_deref());
            }
            // TRANSLATORS: Grimacs's dread (Emacs's dired) when the folder typed at C-x d is above Grimoire's data
            // folder, or one of its own it keeps to itself. Keep "dread" (its name). One line of about 1200 px at 44 px.
            None => echo(a, tr("dread stays inside Grimoire's data folder.")),
        }
        return;
    }
    let Some(i) = dread_buf(a) else { return };
    if st(a).bufs[i].dread.as_ref().is_some_and(|d| d.real.is_some()) {
        echo(a, tr("dread writes inside Notes only."));
        return;
    }
    let dir = st(a).bufs[i].dread.as_ref().map_or(String::new(), |d| d.dir.clone());
    if matches!(q, DreadAsk::Rename(_) | DreadAsk::Copy(_)) && text.trim().is_empty() {
        return;
    }
    let root = store_root();
    let mut keep: Option<String> = None;
    match q {
        DreadAsk::Mkdir => {
            let Some(rel) = dread_resolve(&dir, text).filter(|r| dread_write_ok(r)) else {
                // TRANSLATORS: Grimacs's dread when a folder would be made, or an entry renamed or moved, outside the
                // Notes folder (dread changes nothing else). Keep "dread". One line of about 1200 px at 44 px.
                echo(a, tr("dread writes inside Notes only."));
                return;
            };
            match dread_walk(&root, &rel) {
                Some((abs, At::Nothing)) if std::fs::create_dir(&abs).is_ok() => keep = Some(rel.rsplit('/').next().unwrap_or("").to_string()),
                _ => {
                    // TRANSLATORS: Grimacs's dread when a folder could not be made (%s its path). One line.
                    echo(a, &cformat!(tr("Can't make %s"), format!("/{rel}").as_str()));
                    return;
                }
            }
        }
        DreadAsk::Rename(names) => {
            let mut n = 0;
            for name in &names {
                if let Some(to) = destination(&root, &dir, name, text, names.len() > 1) {
                    if rename_entry(a, &root, &join(&dir, name), &to) {
                        n += 1;
                        keep = Some(to.rsplit('/').next().unwrap_or("").to_string());
                    }
                }
            }
            if n < names.len() {
                echo(a, tr("dread writes inside Notes only."));
            }
        }
        DreadAsk::Copy(names) => {
            let mut n = 0;
            for name in &names {
                if let Some(to) = destination(&root, &dir, name, text, names.len() > 1) {
                    if copy_file(&root, &join(&dir, name), &to) {
                        n += 1;
                    }
                }
            }
            if n < names.len() {
                // TRANSLATORS: Grimacs's dread when a copy could not be made: a folder, a file over 64 MB, a name taken,
                // or a place outside Notes. One line of about 1200 px at 44 px.
                echo(a, tr("Couldn't copy: dread copies files into Notes, never over one."));
            }
        }
        DreadAsk::Delete(names) => {
            match text.trim() {
                "yes" => {}
                "no" => return,
                _ => {
                    // (yes-or-no asks again, as Emacs's does)
                    if dread_buf(a) == Some(st(a).cur) {
                        ask_delete(a);
                    }
                    return;
                }
            }
            let mut failed = None;
            let mut moved = 0;
            for name in &names {
                if trash_entry(a, &root, &join(&dir, name)) {
                    moved += 1;
                } else {
                    failed = Some(name.clone());
                }
            }
            if let Some(f) = failed {
                // TRANSLATORS: Grimacs's dread when an entry could not be moved to the trash (%s its name): outside
                // Notes, or the storage refused it. One line of about 1200 px at 44 px.
                echo(a, &cformat!(tr("Couldn't move %s to the trash"), f.as_str()));
            } else if moved > 0 {
                // TRANSLATORS: Grimacs's dread after x: where the entries went (%s the trash folder as the owner finds
                // it, "grimoire/trash" on the Kindle); Files' Trash puts them back. One line of about 1200 px at 44 px.
                echo(a, &cformat!(tr("Moved to %s"), crate::pdfimport::own_folder_shown("trash").as_str()));
            }
        }
        DreadAsk::Dir => {}
    }
    crate::roam::roam_revalidate();
    if dread_buf(a) == Some(st(a).cur) {
        let at = keep.or_else(|| here(a).and_then(|d| d.entries.get(d.sel).map(|e| e.name.clone())));
        open_dir(a, &dir, at.as_deref());
    }
}

/// Where entry `name` of folder `dir` goes for R or C typed `to`: into a folder that is there (or must be, for
/// `many`), else at that path. None when dread may not write there or something is there already.
fn destination(root: &str, dir: &str, name: &str, to: &str, many: bool) -> Option<String> {
    let t = dread_resolve(dir, to)?;
    let into = to.trim_end().ends_with('/') || many || matches!(dread_walk(root, &t), Some((_, At::Dir)));
    let rel = if into { join(&t, name) } else { t };
    (dread_write_ok(&rel) && matches!(dread_walk(root, &rel), Some((_, At::Nothing)))).then_some(rel)
}

/// `from` renamed to `to` (both inside Notes; never over an entry), the buffers visiting it (or a note inside it)
/// following it.
fn rename_entry(a: &mut App, root: &str, from: &str, to: &str) -> bool {
    if !dread_write_ok(from) || !dread_write_ok(to) {
        return false;
    }
    let (Some((fa, fk)), Some((ta, At::Nothing))) = (dread_walk(root, from), dread_walk(root, to)) else { return false };
    if fk == At::Nothing || to.starts_with(&format!("{from}/")) {
        return false;
    }
    let (Some((fd, fname)), Some((td, tname))) = (fa.rsplit_once('/'), ta.rsplit_once('/')) else { return false };
    let (Ok(od), Ok(nd)) = (std::fs::File::open(fd), std::fs::File::open(td)) else { return false };
    let (Ok(on), Ok(nn)) = (std::ffi::CString::new(fname), std::ffi::CString::new(tname)) else { return false };
    use std::os::fd::AsRawFd;
    if crate::fsview::rename_noreplace(od.as_raw_fd(), &on, nd.as_raw_fd(), &nn).is_err() {
        return false;
    }
    // (the buffers of what moved: their paths in Notes, folders and names)
    let (fr, tr_) = (in_notes(from).unwrap_or("").to_string(), in_notes(to).unwrap_or("").to_string());
    for k in 0..st(a).bufs.len() {
        let b = &st(a).bufs[k];
        if b.kind != Kind::File {
            continue;
        }
        let new = if b.rel() == fr {
            tr_.clone()
        } else if let Some(rest) = b.rel().strip_prefix(&format!("{fr}/")) {
            format!("{tr_}/{rest}")
        } else {
            continue;
        };
        let base = cmd::base_name(&new).to_string();
        let name = if base == cmd::base_name(st(a).bufs[k].rel()) { st(a).bufs[k].name.clone() } else { cmd::unique_name(a, &base) };
        let b = &mut st(a).bufs[k];
        b.folder = parent(&new).to_string();
        b.loc = Loc::Note(new);
        b.name = name;
    }
    true
}

/// The file `from` (anywhere dread lists) copied to `to` (inside Notes), never over an entry: at most COPY_MAX.
fn copy_file(root: &str, from: &str, to: &str) -> bool {
    use std::io::Write;
    if !dread_write_ok(to) {
        return false;
    }
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let (Some((fa, At::File)), Some((ta, At::Nothing))) = (dread_walk(root, from), dread_walk(root, to)) else { return false };
    // (read through a handle that is no link and a regular file, at most COPY_MAX)
    let Ok(src) = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(&fa) else { return false };
    if !src.metadata().is_ok_and(|m| m.file_type().is_file() && m.len() <= COPY_MAX) {
        return false;
    }
    let mut bytes = Vec::new();
    if src.take(COPY_MAX + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > COPY_MAX {
        return false;
    }
    let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&ta) else { return false };
    if f.write_all(&bytes).and_then(|_| f.sync_all()).is_err() {
        drop(f);
        let _ = std::fs::remove_file(&ta);
        return false;
    }
    true
}

/// `rel` (inside Notes only, a file or a folder with what is in it) moved to Grimoire's trash as Files' Delete moves
/// it (FsStorage::trash: one rename beside its record, never deleted; Files' Trash lists it and puts it back). The
/// saved buffers that visited it, or a note inside it, killed.
fn trash_entry(a: &mut App, root: &str, rel: &str) -> bool {
    if !dread_write_ok(rel) || !matches!(dread_walk(root, rel), Some((_, At::File | At::Dir))) {
        return false;
    }
    let ok = (|| {
        let fs = crate::stickers::sticker_storage()?;
        let mut p = fs.grimoire_rel()?.clone();
        for part in rel.split('/') {
            if part.is_empty() {
                return None;
            }
            p = p.join(part.as_bytes())?;
        }
        let stat = fs.stat(&p, false).ok()?;
        fs.trash(&p, &stat).ok()
    })()
    .is_some();
    if ok {
        let r = in_notes(rel).unwrap_or("").to_string();
        let inside = format!("{r}/");
        let gone: Vec<usize> =
            st(a).bufs.iter().enumerate().filter(|(_, b)| b.kind == Kind::File && (b.rel() == r || b.rel().starts_with(&inside)) && !b.dirty).map(|(i, _)| i).collect();
        for i in gone.into_iter().rev() {
            cmd::kill_at(a, i);
        }
    }
    ok
}

/// A tap on the dread buffer at (x, y): point on the entry it lands on, and with `open` the entry opened.
pub(crate) fn dread_tap(a: &mut App, x: f32, y: f32, open: bool) {
    let Some(d) = here(a) else { return };
    let n = d.entries.len();
    let off = match crate::textview::textview_hit(&cur(a).doc, x as i32, y as i32) {
        crate::textview::ViewHit::Text(off, _) => off,
        _ => return,
    };
    let line = cur(a).doc.buf.text()[..off].matches('\n').count();
    if line == 0 || line > n {
        return;
    }
    if let Some(d) = here(a) {
        d.sel = line - 1;
    }
    put_point(a);
    g::after(a, Did::Moved);
    if open {
        open_entry(a);
    }
}

/// The focus ring went onto entry `k` (from 0; issue #526, grimacs_focus_front): point on it, as a finger's tap
/// puts it, so dread's own highlight is where the ring is.
pub(crate) fn dread_focus_select(a: &mut App, k: usize) {
    let Some(d) = here(a) else { return };
    if k >= d.entries.len() || d.sel == k {
        return;
    }
    d.sel = k;
    put_point(a);
    g::after(a, Did::Moved);
}

/// The focus ring on entry `k` and a controller's arrow past the listing's last row shown (`dir` 1) or its first
/// (-1), issue #526: the listing brings the next entry that way into view, point staying on entry `k` while it is
/// still shown, so the ring and point stay together and the next arrow goes on to the entry just shown. True when
/// the listing moved.
pub(crate) fn dread_focus_scroll(a: &mut App, k: usize, dir: i32) -> bool {
    let Some(d) = here(a) else { return false };
    let n = d.entries.len();
    let to = k as i64 + dir.signum() as i64;
    if dir == 0 || to < 0 || to as usize >= n {
        return false;
    }
    let before = crate::textview::textview_shown(&cur(a).doc).0;
    if let Some(d) = here(a) {
        d.sel = to as usize;
    }
    put_point(a);
    g::after(a, Did::Moved);
    if crate::textview::textview_shown(&cur(a).doc).0 == before {
        return false;
    }
    if entry_shown(cur(a), k) {
        if let Some(d) = here(a) {
            d.sel = k;
        }
        put_point(a);
        g::after(a, Did::Moved);
    }
    true
}

/// Whether entry `k`'s line is on the screen.
fn entry_shown(b: &Buffer, k: usize) -> bool {
    let (first, n) = crate::textview::textview_shown(&b.doc);
    let text = b.doc.buf.text();
    (first..first + n).any(|v| {
        crate::textview::textview_line(&b.doc, v).is_some_and(|l| l.row.is_some() && text.get(..l.start).map_or(0, |t| t.matches('\n').count()) == k + 1)
    })
}

/// What the runner's `grimacs.dread.*` keys read: `dir` (the folder, "/" + its path), `sel` (the entry at point's
/// name), `entries` (the names in order, marks before them, comma-separated), `count`.
pub(crate) fn dread_probe(b: &Buffer, key: &str) -> Option<String> {
    let d = b.dread.as_deref().filter(|_| b.kind == Kind::Dread)?;
    Some(match key {
        "dir" if d.real.is_some() => d.dir.clone(),
        "dir" => format!("/{}", d.dir),
        "sel" => d.entries.get(d.sel).map_or(String::new(), |e| e.name.clone()),
        "count" => d.entries.len().to_string(),
        "entries" => d.entries.iter().map(|e| if e.mark == b' ' { e.name.clone() } else { format!("{}{}", e.mark as char, e.name) }).collect::<Vec<_>>().join(", "),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(tag: &str) -> std::path::PathBuf {
        let r = std::env::temp_dir().join(format!("grimoire-dread-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        for d in ["notes/posts", "notebooks/A", "photos", ".cache", "app"] {
            std::fs::create_dir_all(r.join(d)).unwrap();
        }
        std::fs::write(r.join("notes/a.org"), "* a\n").unwrap();
        std::fs::write(r.join("notes/B.md"), "# b\n").unwrap();
        std::fs::write(r.join("notes/.hidden"), "x").unwrap();
        std::fs::write(r.join("settings.ini"), "x").unwrap();
        std::fs::write(r.join("photos/p.jpg"), vec![0u8; 3000]).unwrap();
        r
    }

    // The names dread keeps out, and the paths it takes: the data folder's own internals refused at its top only.
    #[test]
    fn paths_stay_inside_and_away_from_internals() {
        assert!(dread_rel_ok("") && dread_rel_ok("notes") && dread_rel_ok("notes/posts") && dread_rel_ok("photos/x.jpg"));
        for bad in ["notebooks", "notebooks/A", "app", ".cache", "settings.ini", "notes/.git", "notes/x.sdr", "notes/a.", "notes//a", "notes/../x", "/notes"] {
            assert!(!dread_rel_ok(bad), "{bad}");
        }
        assert!(dread_rel_ok("notes/settings.ini"), "an .ini below the top is the user's");
        assert_eq!(dread_resolve("notes/posts", "..").as_deref(), Some("notes"));
        assert_eq!(dread_resolve("notes", "/photos/").as_deref(), Some("photos"));
        assert_eq!(dread_resolve("notes", "./x/../y.org").as_deref(), Some("notes/y.org"));
        assert_eq!(dread_resolve("notes", "../.."), None, "never above the data folder");
        assert_eq!(dread_resolve("", "/notebooks/A"), None);
        assert!(dread_write_ok("notes/x.org") && dread_write_ok("notes/posts/y"));
        for bad in ["notes", "photos/x.jpg", "notes/#a.org#", "notes/a:b", ""] {
            assert!(!dread_write_ok(bad), "{bad}");
        }
    }

    // A listing: folders first, `..` below the top, internals and dot-names left out; a link never listed or walked.
    #[test]
    fn a_listing_leaves_out_what_the_core_hides() {
        let r = tree("list");
        let root = r.to_str().unwrap();
        let top: Vec<String> = dread_list(root, "").unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(top, ["notes", "photos"]);
        let notes = dread_list(root, "notes").unwrap();
        assert_eq!(notes.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["..", "posts", "a.org", "B.md"]);
        assert!(notes[1].dir && !notes[2].dir && notes[2].size == 4);
        std::os::unix::fs::symlink(r.join("notebooks"), r.join("notes/link")).unwrap();
        std::os::unix::fs::symlink(r.join("settings.ini"), r.join("notes/f.org")).unwrap();
        let names: Vec<String> = dread_list(root, "notes").unwrap().into_iter().map(|e| e.name).collect();
        assert!(!names.iter().any(|n| n == "link" || n == "f.org"), "{names:?}");
        assert_eq!(dread_walk(root, "notes/link"), None);
        assert_eq!(dread_walk(root, "notes/link/A"), None);
        assert_eq!(dread_walk(root, "notes/f.org"), None);
        assert!(dread_list(root, "notebooks").is_none());
        let _ = std::fs::remove_dir_all(&r);
    }

    // Lines as ls -l writes them: the mark, the kind, the size, the date, the name (a folder's with `/`).
    #[test]
    fn lines_sizes_and_dates() {
        assert_eq!([0, 1023, 1024, 1200, 10 * 1024, 3 << 20].map(dread_size), ["0", "1023", "1.0K", "1.2K", "10K", "3.0M"]);
        let now = 1_765_700_000;
        assert!(dread_date(now - 3600, now).contains(':'));
        assert!(!dread_date(now - 400 * 86400, now).contains(':'));
        let e = DEntry { name: "a.org".into(), dir: false, size: 12, mtime: now, mark: b'*' };
        let (l, at) = dread_line(&e, now);
        assert!(l.starts_with("* -     12  ") && l.ends_with("a.org") && &l[at..] == "a.org", "{l}");
        let d = DEntry { name: "posts".into(), dir: true, size: 0, mtime: now, mark: b' ' };
        assert!(dread_line(&d, now).0.ends_with(" posts/"));
        let all = dread_text(&Dread { dir: "notes".into(), entries: vec![e, d], sel: 0, real: None }, now);
        assert_eq!(all.lines().count(), 3);
        assert_eq!(all.lines().next(), Some("  /notes:"));
    }
}
